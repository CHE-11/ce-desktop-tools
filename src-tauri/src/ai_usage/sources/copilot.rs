//! GitHub Copilot usage comes from two places: Copilot CLI's per-session `events.jsonl`
//! and VS Code's saved chat sessions. Plan limits come from the Copilot user endpoint.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use super::{file_stem, first_num, first_text, generic_tokens, num, text};
use crate::ai_usage::cache::{self, home};
use crate::ai_usage::http::{self, Failure};
use crate::ai_usage::model::{LimitAccount, LimitState, LimitWindow, Tokens, Tool, UsageRecord};
use crate::ai_usage::time::{now_ms, value_ms};

const USER_URL: &str = "https://api.github.com/copilot_internal/user";

pub fn cli_root() -> PathBuf {
    home().join(".copilot")
}

fn vscode_roots() -> Vec<PathBuf> {
    let Some(appdata) = cache::env_path("APPDATA") else {
        return Vec::new();
    };
    ["Code", "Code - Insiders", "VSCodium"]
        .iter()
        .map(|name| appdata.join(name).join("User"))
        .filter(|path| path.is_dir())
        .collect()
}

pub fn files() -> (Vec<PathBuf>, PathBuf) {
    let root = cli_root();
    let mut found = cache::find_files(&root.join("session-state"), &|path| {
        cache::has_extension(path, "jsonl")
    });
    for user in vscode_roots() {
        let is_chat = |path: &Path| {
            (cache::has_extension(path, "json") || cache::has_extension(path, "jsonl"))
                && path
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|name| name == "chatSessions" || name == "emptyWindowChatSessions")
        };
        found.extend(cache::find_files(&user.join("workspaceStorage"), &is_chat));
        found.extend(cache::find_files(
            &user.join("globalStorage").join("emptyWindowChatSessions"),
            &is_chat,
        ));
    }
    (found, root.join("session-state"))
}

pub fn parse(path: &Path, bytes: &[u8]) -> Vec<UsageRecord> {
    let in_vscode = path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == "chatSessions" || name == "emptyWindowChatSessions");
    if in_vscode {
        parse_vscode(path, bytes)
    } else {
        parse_cli(path, bytes)
    }
}

/// Copilot CLI writes `assistant.message` events as it goes and per-model totals in
/// `session.shutdown`. A finished run counts the totals; a run still going counts the messages.
fn parse_cli(path: &Path, bytes: &[u8]) -> Vec<UsageRecord> {
    let text_all = String::from_utf8_lossy(bytes);
    let mut session: Arc<str> = Arc::from(
        path.parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .filter(|name| *name != "session-state")
            .map(str::to_string)
            .unwrap_or_else(|| file_stem(path)),
    );
    let mut project: Arc<str> = Arc::from("");
    let mut fallback_model = String::from("unknown");
    let mut out = Vec::new();
    let mut pending: Vec<UsageRecord> = Vec::new();
    for line in text_all.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let data = event.get("data").unwrap_or(&Value::Null);
        let at = event.get("timestamp").and_then(value_ms);
        match text(&event, "type") {
            Some("session.start") => {
                if let Some(id) = text(data, "sessionId") {
                    session = Arc::from(id);
                }
                if let Some(model) = text(data, "selectedModel") {
                    fallback_model = model.to_string();
                }
                if let Some(cwd) = data
                    .get("context")
                    .and_then(|context| first_text(context, &["gitRoot", "cwd"]))
                {
                    project = Arc::from(cwd);
                }
            }
            Some("assistant.message") => {
                let output = num(data, "outputTokens").unwrap_or(0);
                let Some(at) = at else {
                    continue;
                };
                pending.push(UsageRecord {
                    tool: Tool::Copilot,
                    at,
                    model: Arc::from(text(data, "model").unwrap_or(&fallback_model)),
                    session: Arc::clone(&session),
                    project: Arc::clone(&project),
                    tokens: Tokens {
                        output,
                        ..Tokens::default()
                    },
                    cost: None,
                    requests: 1,
                    dedupe: None,
                });
            }
            Some("session.shutdown") => {
                let Some(at) = at else {
                    continue;
                };
                let Some(metrics) = data.get("modelMetrics").and_then(Value::as_object) else {
                    continue;
                };
                pending.clear();
                for (model, metric) in metrics {
                    let usage = metric.get("usage").unwrap_or(&Value::Null);
                    let reasoning = num(usage, "reasoningTokens").unwrap_or(0);
                    let tokens = Tokens {
                        input: num(usage, "inputTokens").unwrap_or(0),
                        output: num(usage, "outputTokens").unwrap_or(0),
                        cache_read: num(usage, "cacheReadTokens").unwrap_or(0),
                        cache_write: num(usage, "cacheWriteTokens").unwrap_or(0),
                        reasoning,
                    };
                    let requests = metric
                        .get("requests")
                        .and_then(|requests| num(requests, "count"))
                        .unwrap_or(0) as u32;
                    if tokens.is_empty() && requests == 0 {
                        continue;
                    }
                    out.push(UsageRecord {
                        tool: Tool::Copilot,
                        at,
                        model: Arc::from(model.as_str()),
                        session: Arc::clone(&session),
                        project: Arc::clone(&project),
                        tokens,
                        cost: None,
                        requests: requests.max(1),
                        dedupe: None,
                    });
                }
            }
            _ => {}
        }
    }
    out.extend(pending);
    out
}

/// VS Code stores a chat as one JSON document, or in newer builds as a JSONL log whose first
/// line is the document and whose later lines set or append values inside it.
fn parse_vscode(path: &Path, bytes: &[u8]) -> Vec<UsageRecord> {
    let document = if cache::has_extension(path, "jsonl") {
        replay_jsonl(bytes)
    } else {
        serde_json::from_slice::<Value>(bytes).ok()
    };
    let Some(document) = document else {
        return Vec::new();
    };
    let session: Arc<str> = Arc::from(
        text(&document, "sessionId")
            .map(str::to_string)
            .unwrap_or_else(|| file_stem(path)),
    );
    let project: Arc<str> = Arc::from(workspace_folder(path).unwrap_or_default());
    let fallback_at = document
        .get("lastMessageDate")
        .or_else(|| document.get("creationDate"))
        .and_then(value_ms);
    let mut out = Vec::new();
    let Some(requests) = document.get("requests").and_then(Value::as_array) else {
        return out;
    };
    for request in requests {
        let Some(at) = request.get("timestamp").and_then(value_ms).or(fallback_at) else {
            continue;
        };
        let result = request.get("result").unwrap_or(&Value::Null);
        let metadata = result.get("metadata").unwrap_or(&Value::Null);
        let tokens = [result.get("usage"), metadata.get("usage"), Some(metadata)]
            .into_iter()
            .flatten()
            .find_map(generic_tokens)
            .or_else(|| {
                let input = first_num(metadata, &["promptTokens", "inputTokens"]);
                let output = first_num(metadata, &["outputTokens", "completionTokens"]);
                (input.is_some() || output.is_some()).then(|| Tokens {
                    input: input.unwrap_or(0),
                    output: output.unwrap_or(0),
                    ..Tokens::default()
                })
            })
            .unwrap_or_default();
        let model = text(request, "modelId")
            .or_else(|| text(metadata, "modelId"))
            .map(|model| model.trim_start_matches("copilot/"))
            .unwrap_or("copilot");
        out.push(UsageRecord {
            tool: Tool::Copilot,
            at,
            model: Arc::from(model),
            session: Arc::clone(&session),
            project: Arc::clone(&project),
            tokens,
            cost: None,
            requests: 1,
            dedupe: text(request, "requestId").map(|id| cache::hash_key(&["copilot", id])),
        });
    }
    out
}

fn replay_jsonl(bytes: &[u8]) -> Option<Value> {
    let mut document: Option<Value> = None;
    for line in String::from_utf8_lossy(bytes).lines() {
        let Ok(entry) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let kind = entry.get("kind").and_then(Value::as_u64);
        let value = entry.get("v").cloned().unwrap_or(Value::Null);
        match kind {
            Some(0) => document = Some(value),
            Some(1) | Some(2) => {
                let Some(root) = document.as_mut() else {
                    continue;
                };
                let keys = entry
                    .get("k")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let Some(target) = pointer_mut(root, &keys) else {
                    continue;
                };
                if kind == Some(1) {
                    *target = value;
                } else if let (Some(list), Value::Array(items)) = (target.as_array_mut(), value) {
                    list.extend(items);
                }
            }
            _ => {}
        }
    }
    document
}

fn pointer_mut<'a>(root: &'a mut Value, keys: &[Value]) -> Option<&'a mut Value> {
    let mut current = root;
    for key in keys {
        current = match key {
            Value::String(name) => {
                let object = current.as_object_mut()?;
                object.entry(name.clone()).or_insert(Value::Null)
            }
            Value::Number(index) => current.as_array_mut()?.get_mut(index.as_u64()? as usize)?,
            _ => return None,
        };
    }
    Some(current)
}

/// `workspaceStorage/<hash>/workspace.json` names the folder VS Code had open.
fn workspace_folder(path: &Path) -> Option<String> {
    let storage = path.parent()?.parent()?;
    let bytes = std::fs::read(storage.join("workspace.json")).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let uri = text(&value, "folder").or_else(|| text(&value, "workspace"))?;
    Some(file_uri_to_path(uri))
}

fn file_uri_to_path(uri: &str) -> String {
    let rest = uri.strip_prefix("file:///").unwrap_or(uri);
    let mut bytes = Vec::with_capacity(rest.len());
    let raw = rest.as_bytes();
    let mut index = 0;
    while index < raw.len() {
        if raw[index] == b'%' && index + 2 < raw.len() {
            if let Ok(byte) = u8::from_str_radix(&rest[index + 1..index + 3], 16) {
                bytes.push(byte);
                index += 3;
                continue;
            }
        }
        bytes.push(raw[index]);
        index += 1;
    }
    String::from_utf8_lossy(&bytes).replace('/', "\\")
}

/// Copilot sign-ins that can be read without a keychain: the Copilot apps file used by
/// JetBrains, Vim and older CLIs, and the GitHub CLI's hosts file.
fn token() -> Option<String> {
    let mut files = Vec::new();
    if let Some(local) = cache::env_path("LOCALAPPDATA") {
        files.push(local.join("github-copilot").join("apps.json"));
        files.push(local.join("github-copilot").join("hosts.json"));
    }
    files.push(
        home()
            .join(".config")
            .join("github-copilot")
            .join("apps.json"),
    );
    files.push(
        home()
            .join(".config")
            .join("github-copilot")
            .join("hosts.json"),
    );
    for path in files {
        let Some(value) = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        else {
            continue;
        };
        if let Some(entries) = value.as_object() {
            for (host, entry) in entries {
                if !host.starts_with("github.com") {
                    continue;
                }
                if let Some(token) = text(entry, "oauth_token") {
                    return Some(token.to_string());
                }
            }
        }
    }
    let gh = cache::env_path("APPDATA")?
        .join("GitHub CLI")
        .join("hosts.yml");
    let text = std::fs::read_to_string(gh).ok()?;
    let mut in_github = false;
    for line in text.lines() {
        if !line.starts_with(' ') && !line.starts_with('\t') {
            in_github = line.trim_end_matches(':').trim() == "github.com";
            continue;
        }
        if in_github {
            if let Some(token) = line.trim().strip_prefix("oauth_token:") {
                let token = token.trim().trim_matches('"');
                if !token.is_empty() {
                    return Some(token.to_string());
                }
            }
        }
    }
    None
}

pub async fn limits(client: &reqwest::Client) -> LimitAccount {
    let Some(token) = token() else {
        return LimitAccount::status(
            Tool::Copilot,
            LimitState::NotSignedIn,
            "No readable GitHub sign-in found. VS Code keeps Copilot's sign-in in secure storage; sign in with the GitHub CLI (gh auth login) to show Copilot limits.",
        );
    };
    let request = client
        .get(USER_URL)
        .header("Authorization", format!("token {token}"))
        .header("Accept", "application/json")
        .header("Editor-Version", "vscode/1.99.0")
        .header("Editor-Plugin-Version", "copilot-chat/0.26.0")
        .header("X-Github-Api-Version", "2025-04-01");
    match http::json(request, "GitHub").await {
        Ok(body) => parse_limits(&body, now_ms()),
        Err(Failure::Unauthorized) => LimitAccount::status(
            Tool::Copilot,
            LimitState::Expired,
            "GitHub didn't accept the saved sign-in for Copilot. Sign in again with gh auth login.",
        ),
        Err(Failure::Other(message)) => {
            LimitAccount::status(Tool::Copilot, LimitState::Error, message)
        }
    }
}

pub fn parse_limits(body: &Value, now: i64) -> LimitAccount {
    let resets_at = body
        .get("quota_reset_date_utc")
        .or_else(|| body.get("quota_reset_date"))
        .and_then(value_ms);
    let mut windows = Vec::new();
    if let Some(snapshots) = body.get("quota_snapshots").and_then(Value::as_object) {
        for (key, label) in [
            ("premium_interactions", "Premium requests"),
            ("chat", "Chat"),
            ("completions", "Completions"),
        ] {
            let Some(snapshot) = snapshots.get(key) else {
                continue;
            };
            let unlimited = snapshot
                .get("unlimited")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if unlimited {
                if key == "premium_interactions" {
                    windows.push(LimitWindow {
                        id: key.into(),
                        label: label.into(),
                        detail: Some("Unlimited".into()),
                        ..LimitWindow::default()
                    });
                }
                continue;
            }
            let entitlement = snapshot.get("entitlement").and_then(Value::as_f64);
            let remaining = snapshot.get("remaining").and_then(Value::as_f64);
            let percent_remaining = snapshot.get("percent_remaining").and_then(Value::as_f64);
            let used = match (entitlement, remaining) {
                (Some(total), Some(left)) => Some((total - left).max(0.0)),
                _ => None,
            };
            let used_percent = percent_remaining
                .map(|left| (100.0 - left).clamp(0.0, 100.0))
                .or_else(|| match (used, entitlement) {
                    (Some(used), Some(total)) if total > 0.0 => Some(used / total * 100.0),
                    _ => None,
                });
            let overage = snapshot
                .get("overage_count")
                .and_then(Value::as_f64)
                .filter(|count| *count > 0.0);
            windows.push(LimitWindow {
                id: key.into(),
                label: label.into(),
                used_percent,
                used,
                limit: entitlement,
                unit: Some("requests".into()),
                resets_at,
                detail: overage.map(|count| format!("{count:.0} over the allowance")),
                ..LimitWindow::default()
            });
        }
    }
    let plan =
        text(body, "copilot_plan").map(|plan| super::claude::title_case(&plan.replace('_', " ")));
    LimitAccount {
        tool: Tool::Copilot,
        label: Tool::Copilot.label().into(),
        plan,
        state: LimitState::Ok,
        message: if windows.is_empty() {
            Some("GitHub didn't report Copilot quotas for this account.".into())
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

    #[test]
    fn a_finished_cli_session_counts_its_model_totals() {
        let log = br#"{"type":"session.start","data":{"sessionId":"c1","selectedModel":"claude-sonnet-4.5","context":{"cwd":"C:\\Repos\\app","gitRoot":"C:\\Repos\\app"}},"timestamp":"2026-12-10T01:00:00Z"}
{"type":"assistant.message","data":{"model":"claude-sonnet-4.5","outputTokens":30},"timestamp":"2026-12-10T01:00:05Z"}
{"type":"session.shutdown","data":{"modelMetrics":{"claude-sonnet-4.5":{"requests":{"count":2,"cost":1},"usage":{"inputTokens":100,"outputTokens":30,"cacheReadTokens":500,"cacheWriteTokens":0,"reasoningTokens":0}}}},"timestamp":"2026-12-10T01:10:00Z"}
"#;
        let records = parse(
            Path::new("C:/u/.copilot/session-state/c1/events.jsonl"),
            log,
        );
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].tokens.total(), 630);
        assert_eq!(records[0].requests, 2);
        assert_eq!(records[0].project.as_ref(), "C:\\Repos\\app");
    }

    #[test]
    fn a_running_cli_session_counts_its_messages() {
        let log = br#"{"type":"session.start","data":{"sessionId":"c2"},"timestamp":"2026-12-10T01:00:00Z"}
{"type":"assistant.message","data":{"model":"gpt-5","outputTokens":12},"timestamp":"2026-12-10T01:00:05Z"}
"#;
        let records = parse(
            Path::new("C:/u/.copilot/session-state/c2/events.jsonl"),
            log,
        );
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].tokens.output, 12);
    }

    #[test]
    fn vscode_jsonl_sessions_are_replayed() {
        let log = br#"{"kind":0,"v":{"sessionId":"v1","creationDate":1796885645023,"requests":[]}}
{"kind":2,"k":["requests"],"v":[{"requestId":"r1","modelId":"copilot/gpt-4.1","timestamp":1796885645023}]}
{"kind":1,"k":["requests",0,"result"],"v":{"metadata":{"promptTokens":120,"outputTokens":30}}}
"#;
        let records = parse(
            Path::new("C:/u/Code/User/workspaceStorage/abc/chatSessions/v1.jsonl"),
            log,
        );
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].model.as_ref(), "gpt-4.1");
        assert_eq!(records[0].tokens.input, 120);
        assert_eq!(records[0].tokens.output, 30);
    }

    #[test]
    fn quota_snapshots_become_windows() {
        let account = parse_limits(
            &json!({
                "copilot_plan": "individual_pro",
                "quota_reset_date": "2027-01-01",
                "quota_snapshots": {
                    "premium_interactions": { "entitlement": 300, "remaining": 225, "percent_remaining": 75.0, "unlimited": false },
                    "chat": { "unlimited": true },
                    "completions": { "unlimited": true }
                }
            }),
            1,
        );
        assert_eq!(account.plan.as_deref(), Some("Individual pro"));
        assert_eq!(account.windows.len(), 1);
        assert_eq!(account.windows[0].used, Some(75.0));
        assert_eq!(account.windows[0].used_percent, Some(25.0));
        assert!(account.windows[0].resets_at.is_some());
    }

    #[test]
    fn file_uris_become_windows_paths() {
        assert_eq!(
            file_uri_to_path("file:///c%3A/Users/Me/My%20App"),
            "c:\\Users\\Me\\My App"
        );
    }
}
