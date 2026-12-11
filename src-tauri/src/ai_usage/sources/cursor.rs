//! Cursor keeps usage on its servers, so both the limits and the token counts come from the
//! account dashboard, signed in with the token the Cursor app stores in `state.vscdb`.

use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine;
use serde_json::{Value, json};

use super::{float, num, text};
use crate::ai_usage::cache;
use crate::ai_usage::http::{self, Failure};
use crate::ai_usage::model::{LimitAccount, LimitState, LimitWindow, Tokens, Tool, UsageRecord};
use crate::ai_usage::sqlite;
use crate::ai_usage::time::value_ms;

const SUMMARY_URL: &str = "https://cursor.com/api/usage-summary";
const EVENTS_URL: &str = "https://cursor.com/api/dashboard/get-filtered-usage-events";
const PAGE_SIZE: u64 = 500;
const MAX_PAGES: u64 = 20;
const DAY_MS: i64 = 86_400_000;

pub fn database() -> Option<PathBuf> {
    Some(
        cache::env_path("APPDATA")?
            .join("Cursor")
            .join("User")
            .join("globalStorage")
            .join("state.vscdb"),
    )
}

pub struct Auth {
    cookie: String,
    plan: Option<String>,
}

/// Reads the signed-in session. `Ok(None)` means Cursor is installed but signed out.
pub fn auth() -> Result<Option<Auth>, String> {
    let Some(path) = database().filter(|path| path.is_file()) else {
        return Ok(None);
    };
    let (token, plan) = sqlite::read(&path, |connection| {
        let value = |key: &str| -> rusqlite::Result<Option<String>> {
            match connection.query_row("SELECT value FROM ItemTable WHERE key = ?1", [key], |row| {
                row.get::<_, Option<String>>(0)
            }) {
                Ok(value) => Ok(value),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(error) => Err(error),
            }
        };
        Ok((
            value("cursorAuth/accessToken")?,
            value("cursorAuth/stripeMembershipType")?,
        ))
    })?;
    let Some(token) = token.as_deref().and_then(stored_token) else {
        return Ok(None);
    };
    let user = user_id(&token).map_err(|reason| {
        format!("Cursor's saved sign-in can't be used here ({reason}), so Cursor limits and usage aren't available.")
    })?;
    Ok(Some(Auth {
        cookie: format!("WorkosCursorSessionToken={user}%3A%3A{token}"),
        plan: plan
            .map(|plan| plan.trim().trim_matches('"').to_string())
            .filter(|plan| !plan.is_empty())
            .map(|plan| super::claude::title_case(&plan.replace('_', " "))),
    }))
}

/// The token is stored as plain text, a JSON string, or a JSON object holding it.
fn stored_token(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let token = match serde_json::from_str::<Value>(raw) {
        Ok(Value::String(token)) => token,
        Ok(Value::Object(object)) => ["accessToken", "access_token", "token"]
            .iter()
            .find_map(|key| object.get(*key).and_then(Value::as_str))
            .map(str::to_string)?,
        _ => raw.trim_matches('"').to_string(),
    };
    let token = token.trim().to_string();
    (!token.is_empty()).then_some(token)
}

/// The user id is the part of the token's `sub` claim after the provider, as in `auth0|user_123`.
/// The error names the step that failed and never includes any part of the token.
fn user_id(token: &str) -> Result<String, &'static str> {
    let payload = token.split('.').nth(1).ok_or("it isn't a JWT")?;
    let payload: String = payload
        .chars()
        .filter(|ch| *ch != '=')
        .map(|ch| match ch {
            '+' => '-',
            '/' => '_',
            other => other,
        })
        .collect();
    let lenient = base64::engine::GeneralPurposeConfig::new()
        .with_decode_padding_mode(base64::engine::DecodePaddingMode::RequireNone)
        .with_decode_allow_trailing_bits(true);
    let bytes = base64::engine::GeneralPurpose::new(&base64::alphabet::URL_SAFE, lenient)
        .decode(payload)
        .map_err(|_| "its payload isn't base64")?;
    let claims: Value = serde_json::from_slice(&bytes).map_err(|_| "its payload isn't JSON")?;
    let sub = text(&claims, "sub").ok_or("it has no user id")?;
    let user = sub.rsplit('|').next().unwrap_or(sub).trim();
    if user.is_empty() {
        return Err("it has no user id");
    }
    Ok(user.to_string())
}

pub struct Fetched {
    pub account: LimitAccount,
    pub records: Vec<UsageRecord>,
    pub usage_error: Option<String>,
}

pub async fn fetch(client: &reqwest::Client, auth: Auth, now: i64) -> Fetched {
    let summary = client
        .get(SUMMARY_URL)
        .header("Cookie", &auth.cookie)
        .header("Accept", "application/json")
        .header("Referer", "https://cursor.com/dashboard");
    let mut account = match http::json(summary, "Cursor").await {
        Ok(body) => parse_summary(&body, now),
        Err(failure) => {
            let account = failed(failure);
            return Fetched {
                usage_error: account.message.clone(),
                account,
                records: Vec::new(),
            };
        }
    };
    if account.plan.is_none() {
        account.plan = auth.plan.clone();
    }

    // Enough history for the 30-day and this-month views, and the whole billing cycle.
    let cycle_start = account
        .windows
        .iter()
        .find_map(|window| window.resets_at)
        .map(|end| end - 31 * DAY_MS);
    let since = (now - 32 * DAY_MS).min(cycle_start.unwrap_or(i64::MAX));
    let mut records = Vec::new();
    let mut usage_error = None;
    for page in 1..=MAX_PAGES {
        let request = client
            .post(EVENTS_URL)
            .header("Cookie", &auth.cookie)
            .header("Origin", "https://cursor.com")
            .header("Referer", "https://cursor.com/dashboard")
            .json(&json!({
                "teamId": 0,
                "startDate": since.to_string(),
                "endDate": now.to_string(),
                "page": page,
                "pageSize": PAGE_SIZE,
            }));
        match http::json(request, "Cursor").await {
            Ok(body) => {
                let before = records.len();
                parse_events(&body, &mut records);
                let total = num(&body, "totalUsageEventsCount").unwrap_or(0);
                if records.len() == before || page * PAGE_SIZE >= total {
                    break;
                }
            }
            Err(Failure::Unauthorized) => {
                usage_error = Some("Cursor didn't accept the sign-in for usage events.".into());
                break;
            }
            Err(Failure::Other(message)) => {
                usage_error = Some(message);
                break;
            }
        }
    }
    Fetched {
        account,
        records,
        usage_error,
    }
}

fn failed(failure: Failure) -> LimitAccount {
    match failure {
        Failure::Unauthorized => LimitAccount::status(
            Tool::Cursor,
            LimitState::Expired,
            "Cursor didn't accept the saved sign-in. Open Cursor and sign in again.",
        ),
        Failure::Other(message) => LimitAccount::status(Tool::Cursor, LimitState::Error, message),
    }
}

pub fn parse_summary(body: &Value, now: i64) -> LimitAccount {
    let cycle_end = body.get("billingCycleEnd").and_then(value_ms);
    let mut windows = Vec::new();
    let individual = body.get("individualUsage").unwrap_or(&Value::Null);
    if let Some(plan) = individual.get("plan").filter(|plan| plan.is_object()) {
        let used = float(plan, "used").map(|cents| cents / 100.0);
        let limit = float(plan, "limit").map(|cents| cents / 100.0);
        let used_percent = float(plan, "totalPercentUsed").or_else(|| match (used, limit) {
            (Some(used), Some(limit)) if limit > 0.0 => Some(used / limit * 100.0),
            _ => None,
        });
        let auto = float(plan, "autoPercentUsed");
        let api = float(plan, "apiPercentUsed");
        let detail = match (auto, api) {
            (Some(auto), Some(api)) => Some(format!("Auto {auto:.0}% · API {api:.0}%")),
            _ => None,
        };
        windows.push(LimitWindow {
            id: "plan".into(),
            label: "Included usage".into(),
            used_percent,
            used,
            limit,
            unit: Some("usd".into()),
            resets_at: cycle_end,
            detail,
            ..LimitWindow::default()
        });
    }
    if let Some(on_demand) = individual.get("onDemand").filter(|on_demand| {
        on_demand
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }) {
        let used = float(on_demand, "used").map(|cents| cents / 100.0);
        let limit = float(on_demand, "limit").map(|cents| cents / 100.0);
        windows.push(LimitWindow {
            id: "on_demand".into(),
            label: "On-demand".into(),
            used_percent: match (used, limit) {
                (Some(used), Some(limit)) if limit > 0.0 => Some(used / limit * 100.0),
                _ => None,
            },
            used,
            limit,
            unit: Some("usd".into()),
            resets_at: cycle_end,
            detail: if limit.is_none() {
                Some("No spending limit".into())
            } else {
                None
            },
            ..LimitWindow::default()
        });
    }
    let unlimited = body
        .get("isUnlimited")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    LimitAccount {
        tool: Tool::Cursor,
        label: Tool::Cursor.label().into(),
        plan: text(body, "membershipType")
            .map(|plan| super::claude::title_case(&plan.replace('_', " "))),
        state: LimitState::Ok,
        message: if unlimited {
            Some("This plan has no usage limit.".into())
        } else if windows.is_empty() {
            Some("Cursor didn't report usage limits for this account.".into())
        } else {
            None
        },
        as_of: Some(now),
        windows,
    }
}

pub fn parse_events(body: &Value, out: &mut Vec<UsageRecord>) {
    let Some(events) = body.get("usageEventsDisplay").and_then(Value::as_array) else {
        return;
    };
    let session: Arc<str> = Arc::from("");
    let project: Arc<str> = Arc::from("");
    for event in events {
        let Some(at) = event.get("timestamp").and_then(value_ms) else {
            continue;
        };
        let usage = event.get("tokenUsage").unwrap_or(&Value::Null);
        let tokens = Tokens {
            input: num(usage, "inputTokens").unwrap_or(0),
            output: num(usage, "outputTokens").unwrap_or(0),
            cache_read: num(usage, "cacheReadTokens").unwrap_or(0),
            cache_write: num(usage, "cacheWriteTokens").unwrap_or(0),
            reasoning: 0,
        };
        let cost = float(usage, "totalCents")
            .map(|cents| cents / 100.0)
            .filter(|cost| *cost > 0.0);
        if tokens.is_empty() && cost.is_none() {
            continue;
        }
        out.push(UsageRecord {
            tool: Tool::Cursor,
            at,
            model: Arc::from(text(event, "model").unwrap_or("cursor")),
            session: Arc::clone(&session),
            project: Arc::clone(&project),
            tokens,
            cost,
            requests: 1,
            dedupe: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_id_comes_from_the_sub_claim() {
        let claims = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(br#"{"sub":"auth0|user_01ABC","exp":1}"#);
        assert_eq!(
            user_id(&format!("e30.{claims}.sig")).as_deref(),
            Ok("user_01ABC")
        );
        let padded = base64::engine::general_purpose::URL_SAFE.encode(br#"{"sub":"user_02"}"#);
        assert_eq!(
            user_id(&format!("e30.{padded}.sig")).as_deref(),
            Ok("user_02")
        );
        assert_eq!(user_id("not-a-token"), Err("it isn't a JWT"));
        assert_eq!(user_id("e30.e30.sig"), Err("it has no user id"));
        assert_eq!(stored_token(" \"a.b.c\" ").as_deref(), Some("a.b.c"));
        assert_eq!(
            stored_token(r#"{"accessToken":"a.b.c"}"#).as_deref(),
            Some("a.b.c")
        );
        assert_eq!(stored_token("a.b.c").as_deref(), Some("a.b.c"));
        assert_eq!(stored_token("  "), None);
    }

    #[test]
    fn the_summary_becomes_plan_windows() {
        let account = parse_summary(
            &json!({
                "billingCycleStart": "2026-12-01T00:00:00.000Z",
                "billingCycleEnd": "2027-01-01T00:00:00.000Z",
                "membershipType": "pro",
                "individualUsage": {
                    "plan": { "enabled": true, "used": 1500, "limit": 2000, "remaining": 500, "totalPercentUsed": 75.0 },
                    "onDemand": { "enabled": true, "used": 250, "limit": 1000 }
                }
            }),
            1,
        );
        assert_eq!(account.plan.as_deref(), Some("Pro"));
        assert_eq!(account.windows.len(), 2);
        assert_eq!(account.windows[0].used, Some(15.0));
        assert_eq!(account.windows[0].limit, Some(20.0));
        assert_eq!(account.windows[0].used_percent, Some(75.0));
        assert_eq!(account.windows[1].used_percent, Some(25.0));
    }

    #[test]
    fn usage_events_become_records() {
        let mut out = Vec::new();
        parse_events(
            &json!({ "totalUsageEventsCount": 2, "usageEventsDisplay": [
                { "timestamp": "1796885645023", "model": "claude-4.5-sonnet", "tokenUsage": { "inputTokens": 10, "outputTokens": 20, "cacheReadTokens": 300, "totalCents": 4.2 } },
                { "timestamp": "1796885645023", "model": "auto", "kind": "USAGE_EVENT_KIND_ERRORED_NOT_CHARGED" }
            ]}),
            &mut out,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].tokens.total(), 330);
        assert_eq!(out[0].cost, Some(0.042));
        assert_eq!(out[0].at, 1_796_885_645_023);
    }
}
