//! OpenCode keeps messages in `opencode.db`. Older installs wrote one JSON file per
//! message under `storage/message/<session>/`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use super::{float, num, text};
use crate::ai_usage::cache::{self, env_path, home};
use crate::ai_usage::model::{Tokens, Tool, UsageRecord};
use crate::ai_usage::sqlite;
use crate::ai_usage::time::value_ms;

pub fn root() -> PathBuf {
    env_path("XDG_DATA_HOME")
        .unwrap_or_else(|| home().join(".local").join("share"))
        .join("opencode")
}

pub fn database() -> PathBuf {
    root().join("opencode.db")
}

pub fn legacy_files() -> Vec<PathBuf> {
    cache::find_files(&root().join("storage").join("message"), &|path| {
        cache::has_extension(path, "json")
    })
}

/// Reads every assistant message with token counts from the database.
pub fn read_database(path: &Path) -> Result<Vec<UsageRecord>, String> {
    sqlite::read(path, |connection| {
        let mut folders: HashMap<String, String> = HashMap::new();
        for table in ["session", "session_v2"] {
            if !sqlite::table_exists(connection, table) {
                continue;
            }
            let mut statement =
                connection.prepare(&format!("SELECT id, directory FROM {table}"))?;
            let rows = statement.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
            })?;
            for (id, directory) in rows.flatten() {
                if let Some(directory) = directory {
                    folders.insert(id, directory);
                }
            }
        }

        let mut out = Vec::new();
        for table in ["message", "session_message"] {
            if !sqlite::table_exists(connection, table) {
                continue;
            }
            let mut statement =
                connection.prepare(&format!("SELECT id, session_id, data FROM {table}"))?;
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })?;
            for (id, session, data) in rows.flatten() {
                let Some(data) = data.filter(|data| data.contains("\"tokens\"")) else {
                    continue;
                };
                let Ok(value) = serde_json::from_str::<Value>(&data) else {
                    continue;
                };
                let folder = folders.get(&session).map(String::as_str);
                if let Some(record) = message_record(&value, &id, &session, folder) {
                    out.push(record);
                }
            }
        }
        Ok(out)
    })
}

pub fn parse_legacy(path: &Path, bytes: &[u8]) -> Vec<UsageRecord> {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let id = text(&value, "id")
        .map(str::to_string)
        .unwrap_or_else(|| super::file_stem(path));
    let session = text(&value, "sessionID")
        .map(str::to_string)
        .or_else(|| {
            path.parent()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .map(str::to_string)
        })
        .unwrap_or_default();
    message_record(&value, &id, &session, None)
        .into_iter()
        .collect()
}

/// One assistant message, in either the v1 (`modelID`) or v2 (`model.id`) shape.
pub fn message_record(
    value: &Value,
    id: &str,
    session: &str,
    folder: Option<&str>,
) -> Option<UsageRecord> {
    if text(value, "role").is_some_and(|role| role != "assistant") {
        return None;
    }
    let tokens = value.get("tokens").filter(|tokens| tokens.is_object())?;
    let cache = tokens.get("cache").unwrap_or(&Value::Null);
    let reasoning = num(tokens, "reasoning").unwrap_or(0);
    let tokens = Tokens {
        input: num(tokens, "input").unwrap_or(0),
        output: num(tokens, "output").unwrap_or(0) + reasoning,
        cache_read: num(cache, "read").unwrap_or(0),
        cache_write: num(cache, "write").unwrap_or(0),
        reasoning,
    };
    if tokens.is_empty() {
        return None;
    }
    let time = value.get("time").unwrap_or(&Value::Null);
    let at = time.get("created").and_then(value_ms)?;
    let model = text(value, "modelID")
        .or_else(|| {
            value
                .get("model")
                .and_then(|model| text(model, "id").or_else(|| text(model, "modelID")))
        })
        .unwrap_or("unknown");
    let project = value
        .get("path")
        .and_then(|path| text(path, "root").or_else(|| text(path, "cwd")))
        .or(folder)
        .unwrap_or("");
    Some(UsageRecord {
        tool: Tool::Opencode,
        at,
        model: Arc::from(model),
        session: Arc::from(session),
        project: Arc::from(project),
        tokens,
        cost: float(value, "cost").filter(|cost| *cost > 0.0),
        requests: 1,
        dedupe: Some(cache::hash_key(&["opencode", id])),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn v1_assistant_messages_are_read() {
        let value = json!({
            "role": "assistant",
            "path": { "cwd": "C:\\Repos\\app\\src", "root": "C:\\Repos\\app" },
            "cost": 0.0123,
            "tokens": { "input": 100, "output": 20, "reasoning": 5, "cache": { "read": 300, "write": 10 } },
            "modelID": "claude-sonnet-4-5",
            "providerID": "anthropic",
            "time": { "created": 1796885645023i64 }
        });
        let record = message_record(&value, "m1", "s1", None).unwrap();
        assert_eq!(record.tokens.output, 25);
        assert_eq!(record.tokens.total(), 435);
        assert_eq!(record.project.as_ref(), "C:\\Repos\\app");
        assert_eq!(record.cost, Some(0.0123));
        assert_eq!(record.at, 1_796_885_645_023);
    }

    #[test]
    fn v2_messages_use_the_session_folder() {
        let value = json!({
            "time": { "created": 1796885645023i64 },
            "model": { "id": "gpt-5", "providerID": "openai" },
            "cost": 0,
            "tokens": { "input": 10, "output": 2, "reasoning": 0, "cache": { "read": 0, "write": 0 } }
        });
        let record = message_record(&value, "m2", "s2", Some("C:\\Repos\\other")).unwrap();
        assert_eq!(record.model.as_ref(), "gpt-5");
        assert_eq!(record.project.as_ref(), "C:\\Repos\\other");
        assert_eq!(record.cost, None);
    }

    #[test]
    fn user_messages_are_skipped() {
        let value = json!({ "role": "user", "time": { "created": 1 }, "tokens": { "input": 1 } });
        assert!(message_record(&value, "u", "s", None).is_none());
    }
}
