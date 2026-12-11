//! Codex writes one `rollout-*.jsonl` per session. Each `token_count` event carries the
//! request's usage and the account's current rate-limit windows, so limits need no network.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use super::{file_stem, num, reuse, text};
use crate::ai_usage::cache::{self, LineParser, env_path, home};
use crate::ai_usage::model::{LimitAccount, LimitState, LimitWindow, Tokens, Tool, UsageRecord};
use crate::ai_usage::time::value_ms;

/// Limits older than this are shown as stale.
const STALE_MS: i64 = 6 * 3_600_000;

pub fn root() -> PathBuf {
    env_path("CODEX_HOME").unwrap_or_else(|| home().join(".codex"))
}

pub fn files() -> (Vec<PathBuf>, PathBuf) {
    let root = root();
    let mut found = Vec::new();
    for folder in ["sessions", "archived_sessions"] {
        found.extend(cache::find_files(&root.join(folder), &|path| {
            cache::has_extension(path, "jsonl")
        }));
    }
    (found, root.join("sessions"))
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub at: i64,
    pub value: Value,
}

#[derive(Default, Clone)]
pub struct CodexParser {
    session: Option<Arc<str>>,
    project: Option<Arc<str>>,
    model: Option<Arc<str>>,
    last_total: Option<u64>,
    pub limits: Option<Snapshot>,
}

impl LineParser for CodexParser {
    fn line(&mut self, path: &Path, line: &str, out: &mut Vec<UsageRecord>) {
        if !(line.contains("token_count")
            || line.contains("session_meta")
            || line.contains("turn_context"))
        {
            return;
        }
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let payload = entry.get("payload").unwrap_or(&Value::Null);
        match text(&entry, "type") {
            Some("session_meta") => {
                if let Some(id) = text(payload, "id").or_else(|| text(payload, "session_id")) {
                    reuse(&mut self.session, id);
                }
                if let Some(cwd) = text(payload, "cwd") {
                    reuse(&mut self.project, cwd);
                }
                if let Some(model) = find_model(payload, 0) {
                    reuse(&mut self.model, model);
                }
            }
            Some("turn_context") => {
                if let Some(model) = find_model(payload, 0) {
                    reuse(&mut self.model, model);
                }
                if let Some(cwd) = text(payload, "cwd") {
                    reuse(&mut self.project, cwd);
                }
            }
            Some("event_msg") if text(payload, "type") == Some("token_count") => {
                let at = entry.get("timestamp").and_then(value_ms);
                if let (Some(at), Some(limits)) = (
                    at,
                    payload.get("rate_limits").filter(|value| value.is_object()),
                ) {
                    if self.limits.as_ref().is_none_or(|current| current.at <= at) {
                        self.limits = Some(Snapshot {
                            at,
                            value: limits.clone(),
                        });
                    }
                }
                let Some(info) = payload.get("info").filter(|info| info.is_object()) else {
                    return;
                };
                // Codex repeats the last event when nothing new was used.
                let total = info
                    .get("total_token_usage")
                    .and_then(|usage| num(usage, "total_tokens"));
                if total.is_some() && total == self.last_total {
                    return;
                }
                self.last_total = total;
                let Some(last) = info.get("last_token_usage") else {
                    return;
                };
                let input = num(last, "input_tokens").unwrap_or(0);
                let cached = num(last, "cached_input_tokens").unwrap_or(0);
                let tokens = Tokens {
                    input: input.saturating_sub(cached),
                    output: num(last, "output_tokens").unwrap_or(0),
                    cache_read: cached,
                    cache_write: num(last, "cache_write_input_tokens").unwrap_or(0),
                    reasoning: num(last, "reasoning_output_tokens").unwrap_or(0),
                };
                let Some(at) = at else {
                    return;
                };
                if tokens.is_empty() {
                    return;
                }
                let session = match &self.session {
                    Some(session) => Arc::clone(session),
                    None => reuse(&mut self.session, &session_from_name(path)),
                };
                let model = match &self.model {
                    Some(model) => Arc::clone(model),
                    None => reuse(&mut self.model, "unknown"),
                };
                let project = match &self.project {
                    Some(project) => Arc::clone(project),
                    None => reuse(&mut self.project, ""),
                };
                out.push(UsageRecord {
                    tool: Tool::Codex,
                    at,
                    model,
                    session,
                    project,
                    tokens,
                    cost: None,
                    requests: 1,
                    dedupe: None,
                });
            }
            _ => {}
        }
    }
}

/// Older Codex writes `model` on the turn; newer builds nest it under settings objects
/// such as `collaboration_mode.settings`.
fn find_model(value: &Value, depth: u8) -> Option<&str> {
    let object = value.as_object()?;
    for key in ["model", "model_slug"] {
        if let Some(model) = object
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|model| !model.is_empty())
        {
            return Some(model);
        }
    }
    if depth >= 3 {
        return None;
    }
    object
        .values()
        .filter(|child| child.is_object())
        .find_map(|child| find_model(child, depth + 1))
}

/// `rollout-2026-12-09T22-44-38-<uuid>.jsonl` ends in the session id.
fn session_from_name(path: &Path) -> String {
    let stem = file_stem(path);
    let parts: Vec<&str> = stem.split('-').collect();
    if parts.len() >= 5 {
        parts[parts.len() - 5..].join("-")
    } else {
        stem
    }
}

/// The newest rate-limit snapshot across every session file.
pub fn limits<'a>(states: impl Iterator<Item = &'a CodexParser>, now: i64) -> LimitAccount {
    let newest = states
        .filter_map(|state| state.limits.as_ref())
        .max_by_key(|snapshot| snapshot.at);
    let Some(snapshot) = newest else {
        return LimitAccount::status(
            Tool::Codex,
            LimitState::NotSignedIn,
            "No Codex session has reported plan limits yet. They appear after the next Codex request.",
        );
    };
    parse_limits(snapshot, now)
}

pub fn parse_limits(snapshot: &Snapshot, now: i64) -> LimitAccount {
    let value = &snapshot.value;
    let mut windows = Vec::new();
    for key in ["primary", "secondary"] {
        let Some(window) = value.get(key).filter(|window| window.is_object()) else {
            continue;
        };
        let minutes = num(window, "window_minutes").map(|minutes| minutes as u32);
        let resets_at = window.get("resets_at").and_then(value_ms);
        let mut used = window.get("used_percent").and_then(Value::as_f64);
        let mut detail = None;
        if resets_at.is_some_and(|reset| reset <= now) {
            used = Some(0.0);
            detail = Some("Reset since the last Codex request".to_string());
        }
        windows.push(LimitWindow {
            id: key.to_string(),
            label: window_label(minutes, key),
            used_percent: used,
            resets_at: resets_at.filter(|reset| *reset > now),
            window_minutes: minutes,
            detail,
            ..LimitWindow::default()
        });
    }
    if let Some(credits) = value.get("credits").filter(|credits| {
        credits
            .get("has_credits")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || credits
                .get("unlimited")
                .and_then(Value::as_bool)
                .unwrap_or(false)
    }) {
        let unlimited = credits
            .get("unlimited")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let balance = credits.get("balance").map(|balance| match balance {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        });
        windows.push(LimitWindow {
            id: "credits".into(),
            label: "Credits".into(),
            detail: Some(if unlimited {
                "Unlimited".into()
            } else {
                format!("Balance {}", balance.unwrap_or_else(|| "0".into()))
            }),
            ..LimitWindow::default()
        });
    }
    let stale = now - snapshot.at > STALE_MS;
    LimitAccount {
        tool: Tool::Codex,
        label: Tool::Codex.label().into(),
        plan: text(value, "plan_type").map(super::claude::title_case),
        state: if stale {
            LimitState::Stale
        } else {
            LimitState::Ok
        },
        message: if stale {
            Some("From the last Codex request. Codex reports limits only while it runs.".into())
        } else {
            None
        },
        as_of: Some(snapshot.at),
        windows,
    }
}

fn window_label(minutes: Option<u32>, key: &str) -> String {
    match minutes {
        Some(300) => "5-hour".into(),
        Some(10_080) => "Weekly".into(),
        Some(1_440) => "Daily".into(),
        Some(minutes) if minutes % 1_440 == 0 => format!("{}-day", minutes / 1_440),
        Some(minutes) if minutes % 60 == 0 => format!("{}-hour", minutes / 60),
        Some(minutes) => format!("{minutes}-minute"),
        None if key == "primary" => "Primary".into(),
        None => "Secondary".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const META: &str = r#"{"timestamp":"2026-12-10T06:00:00.000Z","type":"session_meta","payload":{"id":"01a25e7b","cwd":"C:\\Repos\\app"}}"#;
    const TURN: &str = r#"{"timestamp":"2026-12-10T06:00:01.000Z","type":"turn_context","payload":{"model":"gpt-5-codex","cwd":"C:\\Repos\\app"}}"#;
    const COUNT: &str = r#"{"timestamp":"2026-12-10T06:54:05.023Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1000,"cached_input_tokens":800,"output_tokens":50,"reasoning_output_tokens":10,"total_tokens":1050},"last_token_usage":{"input_tokens":1000,"cached_input_tokens":800,"cache_write_input_tokens":0,"output_tokens":50,"reasoning_output_tokens":10,"total_tokens":1050}},"rate_limits":{"primary":{"used_percent":3.0,"window_minutes":300,"resets_at":1796893477},"secondary":{"used_percent":47.0,"window_minutes":10080,"resets_at":1797056341},"credits":{"has_credits":false,"unlimited":false,"balance":"0"},"plan_type":"plus"}}}"#;

    #[test]
    fn token_counts_become_records_and_repeats_are_skipped() {
        let mut parser = CodexParser::default();
        let mut out = Vec::new();
        for line in [META, TURN, COUNT, COUNT] {
            parser.line(
                Path::new("rollout-2026-12-09T22-44-38-01a25e7b.jsonl"),
                line,
                &mut out,
            );
        }
        assert_eq!(out.len(), 1);
        let record = &out[0];
        assert_eq!(record.tokens.input, 200);
        assert_eq!(record.tokens.cache_read, 800);
        assert_eq!(record.tokens.output, 50);
        assert_eq!(record.model.as_ref(), "gpt-5-codex");
        assert_eq!(record.session.as_ref(), "01a25e7b");
        assert_eq!(record.project.as_ref(), "C:\\Repos\\app");
        assert!(parser.limits.is_some());
    }

    #[test]
    fn a_nested_model_is_found() {
        let nested = serde_json::json!({"cwd": "C:\\x", "collaboration_mode": {"settings": {"model": "gpt-5.5"}}});
        assert_eq!(find_model(&nested, 0), Some("gpt-5.5"));
        assert_eq!(
            find_model(&serde_json::json!({"model_provider": "openai"}), 0),
            None
        );
    }

    #[test]
    fn rate_limits_name_their_windows_and_reset() {
        let mut parser = CodexParser::default();
        let mut out = Vec::new();
        parser.line(Path::new("x.jsonl"), COUNT, &mut out);
        let snapshot = parser.limits.clone().unwrap();

        let fresh = parse_limits(&snapshot, snapshot.at + 1000);
        assert_eq!(fresh.state, LimitState::Ok);
        assert_eq!(fresh.plan.as_deref(), Some("Plus"));
        assert_eq!(fresh.windows.len(), 2);
        assert_eq!(fresh.windows[0].label, "5-hour");
        assert_eq!(fresh.windows[0].used_percent, Some(3.0));
        assert_eq!(fresh.windows[1].label, "Weekly");

        let later = parse_limits(&snapshot, snapshot.at + 7 * 3_600_000);
        assert_eq!(later.state, LimitState::Stale);
        assert_eq!(later.windows[0].used_percent, Some(0.0));
        assert_eq!(later.windows[0].resets_at, None);
        assert_eq!(later.windows[1].used_percent, Some(47.0));
    }

    #[test]
    fn the_session_id_comes_from_the_file_name_without_metadata() {
        let name =
            Path::new("rollout-2026-12-09T22-44-38-01a25e7b-724d-7331-93fb-ed7e83b00f89.jsonl");
        assert_eq!(
            session_from_name(name),
            "01a25e7b-724d-7331-93fb-ed7e83b00f89"
        );
    }
}
