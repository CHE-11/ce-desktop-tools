//! Claude Code writes one JSONL file per session under `projects/<folder>/`.
//! Plan limits come from the account's OAuth usage endpoint.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;

use super::{file_stem, reuse};
use crate::ai_usage::cache::{self, LineParser, env_path, home};
use crate::ai_usage::http::{self, Failure};
use crate::ai_usage::model::{LimitAccount, LimitState, LimitWindow, Tokens, Tool, UsageRecord};
use crate::ai_usage::time::{now_ms, parse_iso, value_ms};

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";

/// `CLAUDE_CONFIG_DIR` may list several folders separated by commas.
pub fn roots() -> Vec<PathBuf> {
    if let Some(value) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        let list: Vec<PathBuf> = value
            .to_string_lossy()
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(PathBuf::from)
            .collect();
        if !list.is_empty() {
            return list;
        }
    }
    let home = home();
    vec![home.join(".claude"), home.join(".config").join("claude")]
}

pub fn files() -> (Vec<PathBuf>, Option<PathBuf>) {
    let mut found = Vec::new();
    let mut root_seen = None;
    for root in roots() {
        let projects = root.join("projects");
        if projects.is_dir() {
            root_seen.get_or_insert(projects.clone());
            found.extend(cache::find_files(&projects, &|path| {
                cache::has_extension(path, "jsonl")
            }));
        }
    }
    (
        found,
        root_seen.or_else(|| roots().into_iter().next().map(|root| root.join("projects"))),
    )
}

#[derive(Deserialize)]
struct Line {
    timestamp: Option<String>,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    cwd: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    #[serde(rename = "costUSD")]
    cost_usd: Option<f64>,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
}

#[derive(Default, Clone)]
pub struct ClaudeParser {
    seen: HashSet<u64>,
    session: Option<Arc<str>>,
    project: Option<Arc<str>>,
    model: Option<Arc<str>>,
}

impl LineParser for ClaudeParser {
    fn line(&mut self, path: &Path, line: &str, out: &mut Vec<UsageRecord>) {
        if !line.contains("\"usage\"") {
            return;
        }
        let Ok(entry) = serde_json::from_str::<Line>(line) else {
            return;
        };
        let Some(message) = entry.message else {
            return;
        };
        let Some(usage) = message.usage else {
            return;
        };
        let model = message.model.as_deref().unwrap_or("").trim();
        if model.is_empty() || model == "<synthetic>" {
            return;
        }
        let tokens = Tokens {
            input: usage.input_tokens.unwrap_or(0),
            output: usage.output_tokens.unwrap_or(0),
            cache_read: usage.cache_read_input_tokens.unwrap_or(0),
            cache_write: usage.cache_creation_input_tokens.unwrap_or(0),
            reasoning: 0,
        };
        if tokens.is_empty() {
            return;
        }
        let Some(at) = entry.timestamp.as_deref().and_then(parse_iso) else {
            return;
        };
        // Streaming writes one line per content block, all with the same message id and usage.
        let dedupe = message
            .id
            .as_deref()
            .map(|id| cache::hash_key(&["claude", id, entry.request_id.as_deref().unwrap_or("")]));
        if dedupe.is_some_and(|key| !self.seen.insert(key)) {
            return;
        }
        let session = entry.session_id.unwrap_or_else(|| file_stem(path));
        let project = entry.cwd.unwrap_or_default();
        out.push(UsageRecord {
            tool: Tool::Claude,
            at,
            model: reuse(&mut self.model, model),
            session: reuse(&mut self.session, &session),
            project: reuse(&mut self.project, &project),
            tokens,
            cost: entry.cost_usd.filter(|cost| *cost > 0.0),
            requests: 1,
            dedupe,
        });
    }
}

struct Credentials {
    token: String,
    expires_at: Option<i64>,
    plan: Option<String>,
}

fn credentials() -> Result<Option<Credentials>, String> {
    let mut candidates: Vec<PathBuf> = roots()
        .into_iter()
        .map(|root| root.join(".credentials.json"))
        .collect();
    if let Some(dir) = env_path("CLAUDE_CONFIG_DIR") {
        candidates.insert(0, dir.join(".credentials.json"));
    }
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("Couldn't read the Claude Code sign-in: {error}"))?;
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|_| "The Claude Code sign-in file isn't valid JSON.".to_string())?;
        let oauth = value.get("claudeAiOauth").unwrap_or(&Value::Null);
        let Some(token) = oauth
            .get("accessToken")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
        else {
            continue;
        };
        return Ok(Some(Credentials {
            token: token.to_string(),
            expires_at: oauth.get("expiresAt").and_then(value_ms),
            plan: oauth
                .get("subscriptionType")
                .and_then(Value::as_str)
                .map(title_case),
        }));
    }
    Ok(None)
}

pub fn title_case(text: &str) -> String {
    let mut chars = text.trim().chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

pub async fn limits(client: &reqwest::Client) -> LimitAccount {
    let credentials = match credentials() {
        Ok(Some(credentials)) => credentials,
        Ok(None) => {
            return LimitAccount::status(
                Tool::Claude,
                LimitState::NotSignedIn,
                "No Claude account sign-in found. Run claude and sign in with your Claude subscription to see plan limits. API-key sign-ins have no plan limits.",
            );
        }
        Err(error) => return LimitAccount::status(Tool::Claude, LimitState::Error, error),
    };
    let now = now_ms();
    if credentials.expires_at.is_some_and(|expires| expires <= now) {
        let mut account = LimitAccount::status(
            Tool::Claude,
            LimitState::Expired,
            "The Claude Code sign-in has expired. Open Claude Code once to refresh it.",
        );
        account.plan = credentials.plan;
        return account;
    }
    let request = client
        .get(USAGE_URL)
        .bearer_auth(&credentials.token)
        .header("anthropic-beta", "oauth-2025-04-20")
        .header("Accept", "application/json");
    let mut account = match http::json(request, "Anthropic").await {
        Ok(body) => parse_limits(&body, now),
        Err(Failure::Unauthorized) => LimitAccount::status(
            Tool::Claude,
            LimitState::Expired,
            "Anthropic didn't accept the Claude Code sign-in. Open Claude Code once to refresh it.",
        ),
        Err(Failure::Other(message)) => {
            LimitAccount::status(Tool::Claude, LimitState::Error, message)
        }
    };
    account.plan = credentials.plan;
    account
}

pub fn parse_limits(body: &Value, now: i64) -> LimitAccount {
    let mut windows = Vec::new();
    for (key, label, minutes) in [
        ("five_hour", "5-hour", Some(300)),
        ("seven_day", "Weekly", Some(10_080)),
        ("seven_day_opus", "Weekly Opus", Some(10_080)),
        ("seven_day_sonnet", "Weekly Sonnet", Some(10_080)),
        ("seven_day_oauth_apps", "Weekly apps", Some(10_080)),
    ] {
        let Some(window) = body.get(key).filter(|window| window.is_object()) else {
            continue;
        };
        let Some(used) = window.get("utilization").and_then(Value::as_f64) else {
            continue;
        };
        windows.push(LimitWindow {
            id: key.to_string(),
            label: label.to_string(),
            used_percent: Some(used),
            resets_at: window.get("resets_at").and_then(value_ms),
            window_minutes: minutes,
            ..LimitWindow::default()
        });
    }
    if let Some(extra) = body.get("extra_usage").filter(|extra| {
        extra
            .get("is_enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }) {
        let used = extra
            .get("used_credits")
            .and_then(Value::as_f64)
            .map(|cents| cents / 100.0);
        let limit = extra
            .get("monthly_limit")
            .and_then(Value::as_f64)
            .map(|cents| cents / 100.0);
        windows.push(LimitWindow {
            id: "extra_usage".into(),
            label: "Extra usage".into(),
            used_percent: extra.get("utilization").and_then(Value::as_f64),
            used,
            limit,
            unit: Some("usd".into()),
            ..LimitWindow::default()
        });
    }
    LimitAccount {
        tool: Tool::Claude,
        label: Tool::Claude.label().into(),
        plan: None,
        state: LimitState::Ok,
        message: if windows.is_empty() {
            Some("Anthropic didn't report any plan limits for this account.".into())
        } else {
            None
        },
        as_of: Some(now),
        windows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(lines: &[&str]) -> Vec<UsageRecord> {
        let mut parser = ClaudeParser::default();
        let mut out = Vec::new();
        for line in lines {
            parser.line(Path::new("C:/x/abc.jsonl"), line, &mut out);
        }
        out
    }

    #[test]
    fn assistant_usage_lines_become_records_once() {
        let line = r#"{"type":"assistant","timestamp":"2026-12-09T04:19:18.163Z","sessionId":"s1","cwd":"C:\\Repos\\app","requestId":"r1","message":{"id":"m1","model":"claude-sonnet-4-5","usage":{"input_tokens":10,"output_tokens":20,"cache_creation_input_tokens":30,"cache_read_input_tokens":40,"output_tokens_details":null}}}"#;
        let records = parse(&[line, line]);
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.tokens.total(), 100);
        assert_eq!(record.session.as_ref(), "s1");
        assert_eq!(record.project.as_ref(), "C:\\Repos\\app");
        assert_eq!(record.model.as_ref(), "claude-sonnet-4-5");
    }

    #[test]
    fn synthetic_and_empty_messages_are_skipped() {
        let synthetic = r#"{"timestamp":"2026-12-09T04:19:18.163Z","message":{"id":"m2","model":"<synthetic>","usage":{"input_tokens":5,"output_tokens":5}}}"#;
        let empty = r#"{"timestamp":"2026-12-09T04:19:18.163Z","message":{"id":"m3","model":"claude-opus-4-5","usage":{"input_tokens":0,"output_tokens":0}}}"#;
        let user = r#"{"type":"user","message":{"role":"user","content":"hi"}}"#;
        assert!(parse(&[synthetic, empty, user]).is_empty());
    }

    #[test]
    fn oauth_usage_windows_are_read() {
        let account = parse_limits(
            &json!({
                "five_hour": { "utilization": 12.5, "resets_at": "2026-12-10T10:00:00Z" },
                "seven_day": { "utilization": 40.0, "resets_at": "2026-12-14T00:00:00Z" },
                "seven_day_opus": null,
                "extra_usage": { "is_enabled": true, "used_credits": 250, "monthly_limit": 1000, "utilization": 25.0 }
            }),
            1,
        );
        assert_eq!(account.windows.len(), 3);
        assert_eq!(account.windows[0].label, "5-hour");
        assert_eq!(account.windows[0].used_percent, Some(12.5));
        assert!(account.windows[0].resets_at.is_some());
        assert_eq!(account.windows[2].used, Some(2.5));
        assert_eq!(account.windows[2].limit, Some(10.0));
    }
}
