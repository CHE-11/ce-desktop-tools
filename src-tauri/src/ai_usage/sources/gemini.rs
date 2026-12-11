//! Gemini CLI saves each chat as one JSON file under `tmp/<project>/chats/`.
//! Plan limits come from the Code Assist quota endpoint used by the CLI.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use super::{file_stem, first_text, num, text};
use crate::ai_usage::cache::{self, env_path, home};
use crate::ai_usage::http::{self, Failure};
use crate::ai_usage::model::{LimitAccount, LimitState, LimitWindow, Tokens, Tool, UsageRecord};
use crate::ai_usage::time::{now_ms, value_ms};

const CODE_ASSIST: &str = "https://cloudcode-pa.googleapis.com/v1internal";

pub fn root() -> PathBuf {
    env_path("GEMINI_CLI_HOME")
        .map(|path| path.join(".gemini"))
        .unwrap_or_else(|| home().join(".gemini"))
}

pub fn files() -> (Vec<PathBuf>, PathBuf) {
    let tmp = root().join("tmp");
    let found = cache::find_files(&tmp, &|path| {
        cache::has_extension(path, "json")
            && path
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == "chats")
    });
    (found, tmp)
}

pub fn parse(path: &Path, bytes: &[u8]) -> Vec<UsageRecord> {
    let Ok(chat) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let session: Arc<str> = Arc::from(
        text(&chat, "sessionId")
            .map(str::to_string)
            .unwrap_or_else(|| file_stem(path)),
    );
    // `tmp/<project>/chats/<file>.json`. Gemini names the folder after a hash or a short project name.
    let project: Arc<str> = Arc::from(
        path.parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or_default(),
    );
    let fallback_at = chat
        .get("lastUpdated")
        .or_else(|| chat.get("startTime"))
        .and_then(value_ms);
    let mut out = Vec::new();
    let Some(messages) = chat.get("messages").and_then(Value::as_array) else {
        return out;
    };
    for message in messages {
        let Some(tokens) = message.get("tokens").filter(|tokens| tokens.is_object()) else {
            continue;
        };
        let input = num(tokens, "input").unwrap_or(0);
        let cached = num(tokens, "cached").unwrap_or(0);
        let thoughts = num(tokens, "thoughts").unwrap_or(0);
        let tokens = Tokens {
            input: input.saturating_sub(cached) + num(tokens, "tool").unwrap_or(0),
            output: num(tokens, "output").unwrap_or(0) + thoughts,
            cache_read: cached,
            cache_write: 0,
            reasoning: thoughts,
        };
        if tokens.is_empty() {
            continue;
        }
        let Some(at) = message.get("timestamp").and_then(value_ms).or(fallback_at) else {
            continue;
        };
        out.push(UsageRecord {
            tool: Tool::Gemini,
            at,
            model: Arc::from(first_text(message, &["model"]).unwrap_or("gemini")),
            session: Arc::clone(&session),
            project: Arc::clone(&project),
            tokens,
            cost: None,
            requests: 1,
            dedupe: text(message, "id").map(|id| cache::hash_key(&["gemini", &session, id])),
        });
    }
    out
}

pub async fn limits(client: &reqwest::Client) -> LimitAccount {
    let path = root().join("oauth_creds.json");
    let Ok(bytes) = std::fs::read(&path) else {
        return LimitAccount::status(
            Tool::Gemini,
            LimitState::NotSignedIn,
            "No Gemini CLI Google sign-in found. Plan limits need the \"Login with Google\" sign-in, not an API key.",
        );
    };
    let Ok(creds) = serde_json::from_slice::<Value>(&bytes) else {
        return LimitAccount::status(
            Tool::Gemini,
            LimitState::Error,
            "The Gemini CLI sign-in file isn't valid JSON.",
        );
    };
    let Some(token) = text(&creds, "access_token").map(str::to_string) else {
        return LimitAccount::status(
            Tool::Gemini,
            LimitState::NotSignedIn,
            "The Gemini CLI sign-in has no access token.",
        );
    };
    let now = now_ms();
    if creds
        .get("expiry_date")
        .and_then(value_ms)
        .is_some_and(|expiry| expiry <= now)
    {
        return LimitAccount::status(
            Tool::Gemini,
            LimitState::Expired,
            "The Gemini CLI sign-in has expired. Run gemini once to refresh it.",
        );
    }

    let load = client
        .post(format!("{CODE_ASSIST}:loadCodeAssist"))
        .bearer_auth(&token)
        .json(&json!({
            "metadata": { "ideType": "IDE_UNSPECIFIED", "platform": "PLATFORM_UNSPECIFIED", "pluginType": "GEMINI" }
        }));
    let assist = match http::json(load, "Google").await {
        Ok(body) => body,
        Err(failure) => return failed(failure),
    };
    let tier = assist
        .get("currentTier")
        .and_then(|tier| first_text(tier, &["name", "id"]))
        .map(str::to_string);
    let project = std::env::var("GOOGLE_CLOUD_PROJECT")
        .ok()
        .filter(|project| !project.trim().is_empty())
        .or_else(|| match assist.get("cloudaicompanionProject") {
            Some(Value::String(id)) => Some(id.clone()),
            Some(object) => text(object, "id").map(str::to_string),
            None => None,
        });
    let Some(project) = project else {
        let mut account = LimitAccount::status(
            Tool::Gemini,
            LimitState::Unavailable,
            "Google didn't name a Code Assist project for this sign-in, so there are no quotas to show.",
        );
        account.plan = tier;
        return account;
    };

    let quota = client
        .post(format!("{CODE_ASSIST}:retrieveUserQuota"))
        .bearer_auth(&token)
        .json(&json!({ "project": project }));
    let mut account = match http::json(quota, "Google").await {
        Ok(body) => parse_limits(&body, now),
        Err(failure) => failed(failure),
    };
    account.plan = tier;
    account
}

fn failed(failure: Failure) -> LimitAccount {
    match failure {
        Failure::Unauthorized => LimitAccount::status(
            Tool::Gemini,
            LimitState::Expired,
            "Google didn't accept the Gemini CLI sign-in. Run gemini once to refresh it.",
        ),
        Failure::Other(message) => LimitAccount::status(Tool::Gemini, LimitState::Error, message),
    }
}

pub fn parse_limits(body: &Value, now: i64) -> LimitAccount {
    let mut windows: Vec<LimitWindow> = Vec::new();
    if let Some(buckets) = body.get("buckets").and_then(Value::as_array) {
        for bucket in buckets {
            let Some(remaining) = bucket.get("remainingFraction").and_then(Value::as_f64) else {
                continue;
            };
            let model = text(bucket, "modelId").unwrap_or("All models");
            let kind = text(bucket, "tokenType").unwrap_or("");
            let label = if kind.is_empty() || kind.eq_ignore_ascii_case("requests") {
                model.to_string()
            } else {
                format!("{model} ({})", kind.to_ascii_lowercase())
            };
            windows.push(LimitWindow {
                id: format!("{model}:{kind}"),
                label,
                used_percent: Some(((1.0 - remaining) * 100.0).clamp(0.0, 100.0)),
                resets_at: bucket.get("resetTime").and_then(value_ms),
                detail: text(bucket, "remainingAmount").map(|amount| format!("{amount} left")),
                ..LimitWindow::default()
            });
        }
    }
    windows.sort_by(|a, b| {
        b.used_percent
            .partial_cmp(&a.used_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    LimitAccount {
        tool: Tool::Gemini,
        label: Tool::Gemini.label().into(),
        plan: None,
        state: LimitState::Ok,
        message: if windows.is_empty() {
            Some("Google didn't report any quotas for this sign-in.".into())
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

    #[test]
    fn chat_messages_with_tokens_become_records() {
        let chat = br#"{"sessionId":"g1","startTime":"2026-12-10T01:00:00Z","messages":[
            {"id":"u1","type":"user","content":"hi","timestamp":"2026-12-10T01:00:00Z"},
            {"id":"a1","type":"gemini","model":"gemini-2.5-pro","timestamp":"2026-12-10T01:00:05Z",
             "tokens":{"input":1000,"output":100,"cached":600,"thoughts":40,"tool":0,"total":1140}}
        ]}"#;
        let records = parse(
            Path::new("C:/u/.gemini/tmp/abc123/chats/session-1.json"),
            chat,
        );
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.tokens.input, 400);
        assert_eq!(record.tokens.cache_read, 600);
        assert_eq!(record.tokens.output, 140);
        assert_eq!(record.tokens.reasoning, 40);
        assert_eq!(record.project.as_ref(), "abc123");
        assert_eq!(record.session.as_ref(), "g1");
    }

    #[test]
    fn quota_buckets_become_windows() {
        let account = parse_limits(
            &serde_json::json!({ "buckets": [
                { "remainingFraction": 0.75, "resetTime": "2026-12-11T00:00:00Z", "tokenType": "REQUESTS", "modelId": "gemini-2.5-pro" },
                { "remainingFraction": 1.0, "modelId": "gemini-2.5-flash" }
            ]}),
            1,
        );
        assert_eq!(account.windows.len(), 2);
        assert_eq!(account.windows[0].label, "gemini-2.5-pro");
        assert_eq!(account.windows[0].used_percent, Some(25.0));
    }
}
