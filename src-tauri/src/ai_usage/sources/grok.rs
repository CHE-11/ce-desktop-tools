//! Grok Build keeps session logs under `sessions/` and app diagnostics in
//! `logs/unified.jsonl`. Any line carrying a usage object is counted.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use super::{file_stem, first_text, generic_tokens, reuse};
use crate::ai_usage::cache::{self, LineParser, env_path, home};
use crate::ai_usage::model::{Tool, UsageRecord};
use crate::ai_usage::time::value_ms;

pub fn root() -> PathBuf {
    env_path("GROK_HOME").unwrap_or_else(|| home().join(".grok"))
}

pub fn files() -> (Vec<PathBuf>, PathBuf) {
    let root = root();
    let mut found = cache::find_files(&root.join("sessions"), &|path| {
        cache::has_extension(path, "jsonl")
    });
    let unified = root.join("logs").join("unified.jsonl");
    if unified.is_file() {
        found.push(unified);
    }
    (found, root.join("sessions"))
}

#[derive(Default, Clone)]
pub struct GrokParser {
    session: Option<Arc<str>>,
    project: Option<Arc<str>>,
    model: Option<Arc<str>>,
}

const USAGE_KEYS: [&str; 6] = [
    "usage",
    "token_usage",
    "tokenUsage",
    "tokens",
    "message",
    "response",
];

impl LineParser for GrokParser {
    fn line(&mut self, path: &Path, line: &str, out: &mut Vec<UsageRecord>) {
        if !line.contains("tokens") && !line.contains("Tokens") {
            return;
        }
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let containers = [
            Some(&entry),
            entry.get("ctx"),
            entry.get("data"),
            entry.get("payload"),
        ];
        for container in containers.into_iter().flatten() {
            if let Some(cwd) = first_text(container, &["cwd", "workspace", "project_dir"]) {
                reuse(&mut self.project, cwd);
            }
            if let Some(id) = first_text(
                container,
                &[
                    "session_id",
                    "sessionId",
                    "conversation_id",
                    "conversationId",
                ],
            ) {
                reuse(&mut self.session, id);
            }
            if let Some(model) = first_text(container, &["model", "model_id", "modelId"]) {
                reuse(&mut self.model, model);
            }
        }
        let usage = containers.into_iter().flatten().find_map(|container| {
            generic_tokens(container).or_else(|| {
                USAGE_KEYS.iter().find_map(|key| {
                    let inner = container.get(*key)?;
                    generic_tokens(inner).or_else(|| inner.get("usage").and_then(generic_tokens))
                })
            })
        });
        let Some(tokens) = usage.filter(|tokens| !tokens.is_empty()) else {
            return;
        };
        let at = ["timestamp", "ts", "created_at", "createdAt", "time"]
            .iter()
            .find_map(|key| entry.get(*key).and_then(value_ms));
        let Some(at) = at else {
            return;
        };
        let session = match &self.session {
            Some(session) => Arc::clone(session),
            None => reuse(&mut self.session, &file_stem(path)),
        };
        out.push(UsageRecord {
            tool: Tool::Grok,
            at,
            model: match &self.model {
                Some(model) => Arc::clone(model),
                None => reuse(&mut self.model, "grok"),
            },
            session,
            project: match &self.project {
                Some(project) => Arc::clone(project),
                None => reuse(&mut self.project, ""),
            },
            tokens,
            cost: None,
            requests: 1,
            dedupe: first_text(&entry, &["id", "request_id", "requestId"])
                .map(|id| cache::hash_key(&["grok", id])),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(lines: &[&str]) -> Vec<UsageRecord> {
        let mut parser = GrokParser::default();
        let mut out = Vec::new();
        for line in lines {
            parser.line(Path::new("C:/u/.grok/sessions/abc.jsonl"), line, &mut out);
        }
        out
    }

    #[test]
    fn usage_objects_are_found_at_any_common_level() {
        let records = parse(&[
            r#"{"ts":"2026-12-10T01:00:00Z","session_id":"g1","cwd":"C:\\Repos\\app","model":"grok-code-fast-1","usage":{"prompt_tokens":1000,"completion_tokens":40,"prompt_tokens_details":{"cached_tokens":900}}}"#,
            r#"{"timestamp":"2026-12-10T01:01:00Z","message":{"usage":{"input_tokens":10,"output_tokens":5}}}"#,
        ]);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].tokens.input, 100);
        assert_eq!(records[0].tokens.cache_read, 900);
        assert_eq!(records[0].model.as_ref(), "grok-code-fast-1");
        assert_eq!(records[1].session.as_ref(), "g1");
        assert_eq!(records[1].tokens.total(), 15);
    }

    #[test]
    fn diagnostics_without_usage_are_ignored() {
        let records = parse(&[
            r#"{"ts":"2026-12-10T01:00:00Z","src":"cli","pid":1,"lvl":"info","msg":"startup timing","ctx":{"name":"x","elapsed_ms":4}}"#,
            r#"{"ts":"2026-12-10T01:00:00Z","msg":"model catalog","ctx":{"had_real_catalog":true,"model_count":12}}"#,
        ]);
        assert!(records.is_empty());
    }
}
