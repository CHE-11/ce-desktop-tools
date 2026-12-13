//! OpenAI chat that can propose PowerShell. Scripts are never executed here.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::credentials;

const MAX_MESSAGES: usize = 40;
const MAX_OUTPUT: usize = 32 * 1024;
const MAX_TEXT: usize = 16 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurn {
    pub role: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub tool_call_id: Option<String>,
    #[serde(default)]
    pub tool_calls: Option<Vec<ChatToolCall>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatRequest {
    pub messages: Vec<ChatTurn>,
    #[serde(default)]
    pub snapshot_summary: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenAiModel {
    pub id: String,
    pub owned_by: String,
    pub created: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingScript {
    pub id: String,
    pub reason: String,
    pub script: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatReply {
    pub text: String,
    pub pending: Option<PendingScript>,
    pub assistant: ChatTurn,
}

pub async fn list_models() -> Result<Vec<OpenAiModel>, String> {
    let key = credentials::read()?.ok_or_else(|| "Save an OpenAI API key before loading models.".to_string())?;
    let client = http_client(30)?;
    let (status, payload) = read_response(
        client
            .get("https://api.openai.com/v1/models")
            .bearer_auth(key)
            .send()
            .await,
    )
    .await?;
    if status == 401 || status == 403 {
        return Err("OpenAI rejected the saved API key.".into());
    }
    if !(200..300).contains(&status) {
        return Err(api_error(status, &payload));
    }
    let value: Value =
        serde_json::from_str(&payload).map_err(|_| "OpenAI sent a reply this version can't read.".to_string())?;
    let mut models = Vec::new();
    if let Some(rows) = value.get("data").and_then(Value::as_array) {
        for row in rows {
            let id = row.get("id").and_then(Value::as_str).unwrap_or("").trim();
            if id.is_empty() || !is_text_model(id) || shut_down(row) {
                continue;
            }
            models.push(OpenAiModel {
                id: id.to_string(),
                owned_by: row
                    .get("owned_by")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                created: row.get("created").and_then(Value::as_u64).unwrap_or(0),
            });
        }
    }
    models.sort_by(|left, right| right.created.cmp(&left.created).then_with(|| left.id.cmp(&right.id)));
    models.dedup_by(|left, right| left.id == right.id);
    models.truncate(5);
    if models.is_empty() {
        return Err("OpenAI returned no text models for this key.".into());
    }
    Ok(models)
}

pub async fn complete(request: ChatRequest) -> Result<ChatReply, String> {
    let key = credentials::read()?.ok_or_else(|| "Save an OpenAI API key before chatting.".to_string())?;
    let model = selected_model(request.model.as_deref())?;
    let body = request_body(&request, &model);
    let client = http_client(90)?;
    let (status, payload) = read_response(
        client
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(key)
            .json(&body)
            .send()
            .await,
    )
    .await?;
    if status == 401 || status == 403 {
        return Err("OpenAI rejected the saved API key.".into());
    }
    if !(200..300).contains(&status) {
        return Err(api_error(status, &payload));
    }
    let value: Value =
        serde_json::from_str(&payload).map_err(|_| "OpenAI sent a reply this version can't read.".to_string())?;
    parse_reply(&value)
}

fn request_body(request: &ChatRequest, model: &str) -> Value {
    let mut messages = vec![json!({
        "role": "system",
        "content": system_prompt(request.snapshot_summary.as_deref()),
    })];
    let start = request.messages.len().saturating_sub(MAX_MESSAGES);
    for turn in &request.messages[start..] {
        messages.push(turn_json(turn));
    }
    json!({
        "model": model,
        "messages": messages,
        "tools": [{
            "type": "function",
            "function": {
                "name": "propose_powershell",
                "description": "Propose a PowerShell script for the user to review. The script does not run until the user approves it.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "reason": { "type": "string", "description": "What the script does and why it helps." },
                        "script": { "type": "string", "description": "The full PowerShell script to show the user." }
                    },
                    "required": ["reason", "script"]
                }
            }
        }],
        "tool_choice": "auto"
    })
}

fn system_prompt(summary: Option<&str>) -> String {
    let mut prompt = String::from(
        "You help diagnose this Windows computer: speed, leaks, startup load, and unhelpful software. \
         When a command would help, call propose_powershell with a readable script and explain what it does. \
         The user reviews and may edit the script before it runs. Do not assume a script ran until a tool result says so. \
         Prefer inspection first. A script the user explicitly runs may change the system, including stopping a process or disabling startup. \
         Keep answers practical and specific to the results you receive.",
    );
    if let Some(summary) = summary.map(str::trim).filter(|text| !text.is_empty()) {
        prompt.push_str("\n\nCurrent System Optimizer snapshot:\n");
        prompt.push_str(&clip(summary, MAX_TEXT));
    }
    prompt
}

fn turn_json(turn: &ChatTurn) -> Value {
    let role = match turn.role.as_str() {
        "assistant" | "tool" | "user" => turn.role.as_str(),
        _ => "user",
    };
    let mut value = json!({
        "role": role,
        "content": clip(&turn.content, MAX_OUTPUT),
    });
    if role == "tool" {
        if let Some(id) = &turn.tool_call_id {
            value["tool_call_id"] = json!(id);
        }
    }
    if role == "assistant" {
        if let Some(calls) = &turn.tool_calls {
            if !calls.is_empty() {
                value["tool_calls"] = json!(calls.iter().map(|call| json!({
                    "id": call.id,
                    "type": "function",
                    "function": {
                        "name": call.name,
                        "arguments": call.arguments,
                    }
                })).collect::<Vec<_>>());
            }
        }
    }
    value
}

fn parse_reply(value: &Value) -> Result<ChatReply, String> {
    let message = value
        .pointer("/choices/0/message")
        .ok_or_else(|| "OpenAI returned no message.".to_string())?;
    let text = message
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut tool_calls = Vec::new();
    let mut pending = None;
    if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
        for call in calls {
            let id = call.get("id").and_then(Value::as_str).unwrap_or("call").to_string();
            let name = call
                .pointer("/function/name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let arguments = call
                .pointer("/function/arguments")
                .and_then(Value::as_str)
                .unwrap_or("{}")
                .to_string();
            if name == "propose_powershell" && pending.is_none() {
                let parsed: Value = serde_json::from_str(&arguments).unwrap_or(Value::Null);
                let reason = parsed
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("Review this script before running it.")
                    .to_string();
                let script = parsed
                    .get("script")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if !script.trim().is_empty() {
                    pending = Some(PendingScript {
                        id: id.clone(),
                        reason: clip(&reason, MAX_TEXT),
                        script: clip(&script, MAX_OUTPUT),
                    });
                }
            }
            tool_calls.push(ChatToolCall { id, name, arguments });
        }
    }
    Ok(ChatReply {
        text: clip(&text, MAX_TEXT),
        pending,
        assistant: ChatTurn {
            role: "assistant".into(),
            content: text,
            tool_call_id: None,
            tool_calls: if tool_calls.is_empty() { None } else { Some(tool_calls) },
        },
    })
}

fn http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(concat!("ce-desktop-tools/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("Couldn't start a network request: {error}"))
}

async fn read_response(
    response: Result<reqwest::Response, reqwest::Error>,
) -> Result<(u16, String), String> {
    let response = response.map_err(|error| {
        if error.is_timeout() {
            "OpenAI timed out.".to_string()
        } else {
            format!("Couldn't reach OpenAI: {}", error.without_url())
        }
    })?;
    let status = response.status().as_u16();
    let payload = response
        .text()
        .await
        .map_err(|_| "OpenAI sent a reply this version can't read.".to_string())?;
    Ok((status, payload))
}

fn selected_model(model: Option<&str>) -> Result<String, String> {
    let model = model.map(str::trim).unwrap_or("");
    if model.is_empty() {
        return Err("Choose an OpenAI model before chatting.".into());
    }
    if model.len() > 128
        || !model
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':' | '/'))
    {
        return Err("That model name is not valid.".into());
    }
    Ok(model.to_string())
}

fn is_text_model(id: &str) -> bool {
    let name = id.to_ascii_lowercase();
    if name.starts_with("ft:") {
        return false;
    }
    const SKIP: [&str; 24] = [
        "embedding",
        "whisper",
        "tts",
        "dall-e",
        "dalle",
        "moderation",
        "transcribe",
        "realtime",
        "audio",
        "image",
        "vision",
        "speech",
        "voice",
        "video",
        "sora",
        "babbage",
        "davinci",
        "curie",
        "ada",
        "search",
        "instruct",
        "codex",
        "computer-use",
        "live",
    ];
    if SKIP.iter().any(|part| name.contains(part)) {
        return false;
    }
    name.starts_with("gpt-")
        || name.starts_with("chatgpt")
        || name
            .strip_prefix('o')
            .and_then(|rest| rest.chars().next())
            .is_some_and(|ch| ch.is_ascii_digit())
}

fn shut_down(row: &Value) -> bool {
    let Some(date) = row.get("shutdown_date").and_then(Value::as_str) else {
        return false;
    };
    let Ok(day) = chrono_day(date) else {
        return false;
    };
    let today = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_secs() / 86_400)
        .unwrap_or(0);
    day <= today
}

fn chrono_day(date: &str) -> Result<u64, ()> {
    let mut parts = date.split('-');
    let year: i32 = parts.next().ok_or(())?.parse().map_err(|_| ())?;
    let month: u32 = parts.next().ok_or(())?.parse().map_err(|_| ())?;
    let day: u32 = parts.next().ok_or(())?.parse().map_err(|_| ())?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(());
    }
    // Days since Unix epoch, sufficient for comparing shutdown dates.
    let mut days = 0i64;
    for y in 1970..year {
        days += if is_leap(y) { 366 } else { 365 };
    }
    const MONTHS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    for m in 1..month {
        days += MONTHS[(m - 1) as usize] as i64;
        if m == 2 && is_leap(year) {
            days += 1;
        }
    }
    days += i64::from(day.saturating_sub(1));
    u64::try_from(days).map_err(|_| ())
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn api_error(status: u16, payload: &str) -> String {
    let detail = serde_json::from_str::<Value>(payload)
        .ok()
        .and_then(|value| {
            value
                .pointer("/error/message")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| format!("OpenAI answered {status}."));
    clip(&detail, 500)
}

#[cfg(test)]
mod tests {
    use super::is_text_model;

    #[test]
    fn keeps_text_models_and_drops_other_kinds() {
        assert!(is_text_model("gpt-4.1"));
        assert!(is_text_model("gpt-4o"));
        assert!(is_text_model("o3"));
        assert!(is_text_model("chatgpt-4o-latest"));
        assert!(!is_text_model("gpt-4o-mini-tts"));
        assert!(!is_text_model("gpt-4o-audio-preview"));
        assert!(!is_text_model("gpt-4-vision-preview"));
        assert!(!is_text_model("gpt-image-1"));
        assert!(!is_text_model("whisper-1"));
        assert!(!is_text_model("text-embedding-3-large"));
        assert!(!is_text_model("omni-moderation-latest"));
        assert!(!is_text_model("ft:gpt-4.1"));
    }
}

pub fn clip(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

