use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tool {
    Claude,
    Codex,
    Cursor,
    Gemini,
    Opencode,
    Copilot,
    Grok,
}

impl Tool {
    pub const ALL: [Tool; 7] = [
        Tool::Claude,
        Tool::Codex,
        Tool::Cursor,
        Tool::Gemini,
        Tool::Opencode,
        Tool::Copilot,
        Tool::Grok,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Tool::Claude => "claude",
            Tool::Codex => "codex",
            Tool::Cursor => "cursor",
            Tool::Gemini => "gemini",
            Tool::Opencode => "opencode",
            Tool::Copilot => "copilot",
            Tool::Grok => "grok",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::Claude => "Claude Code",
            Tool::Codex => "Codex",
            Tool::Cursor => "Cursor",
            Tool::Gemini => "Gemini CLI",
            Tool::Opencode => "OpenCode",
            Tool::Copilot => "GitHub Copilot",
            Tool::Grok => "Grok Build",
        }
    }

    pub fn from_id(id: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|tool| tool.id() == id.trim())
    }
}

/// Token counts for one request. `output` already includes `reasoning`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub reasoning: u64,
}

impl Tokens {
    pub fn total(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    pub fn add(&mut self, other: &Tokens) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
        self.reasoning += other.reasoning;
    }
}

#[derive(Clone, Debug)]
pub struct UsageRecord {
    pub tool: Tool,
    /// Unix milliseconds.
    pub at: i64,
    pub model: Arc<str>,
    pub session: Arc<str>,
    /// Project folder path, or empty when the tool does not record one.
    pub project: Arc<str>,
    pub tokens: Tokens,
    /// Cost in USD reported by the tool itself.
    pub cost: Option<f64>,
    pub requests: u32,
    /// Hash of a provider message id, so a request copied into a second log counts once.
    pub dedupe: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenCounts {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub reasoning: u64,
    pub total: u64,
}

impl From<Tokens> for TokenCounts {
    fn from(tokens: Tokens) -> Self {
        Self {
            input: tokens.input,
            output: tokens.output,
            cache_read: tokens.cache_read,
            cache_write: tokens.cache_write,
            reasoning: tokens.reasoning,
            total: tokens.total(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceState {
    Ok,
    NoData,
    NotInstalled,
    Error,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub state: SourceState,
    pub message: Option<String>,
    pub data_path: Option<String>,
    pub files: u32,
}

impl ToolStatus {
    pub fn new(state: SourceState, message: Option<String>, data_path: Option<String>) -> Self {
        Self {
            state,
            message,
            data_path,
            files: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageTotals {
    pub tokens: TokenCounts,
    pub cost: f64,
    pub unpriced_tokens: u64,
    pub sessions: u32,
    pub requests: u64,
    pub active_tools: u32,
    pub last_hour_tokens: u64,
    /// Tokens per minute over the last hour.
    pub burn_rate: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyBucket {
    /// Local date, `YYYY-MM-DD`.
    pub day: String,
    pub tokens: u64,
    pub cost: f64,
    pub by_tool: std::collections::BTreeMap<Tool, u64>,
    pub by_tool_cost: std::collections::BTreeMap<Tool, f64>,
    pub by_model: std::collections::BTreeMap<String, u64>,
    pub by_model_cost: std::collections::BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolUsage {
    pub tool: Tool,
    pub label: String,
    pub tokens: TokenCounts,
    pub cost: f64,
    pub unpriced_tokens: u64,
    pub sessions: u32,
    pub requests: u64,
    pub last_active: Option<i64>,
    pub status: ToolStatus,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsage {
    pub model: String,
    pub tools: Vec<Tool>,
    pub tokens: TokenCounts,
    pub cost: f64,
    pub priced: bool,
    pub requests: u64,
    pub last_active: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUsage {
    pub project: String,
    pub path: String,
    pub tools: Vec<Tool>,
    pub tokens: TokenCounts,
    pub cost: f64,
    pub sessions: u32,
    pub requests: u64,
    pub last_active: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUsage {
    pub id: String,
    pub tool: Tool,
    pub project: String,
    pub path: String,
    pub model: String,
    pub tokens: TokenCounts,
    pub cost: f64,
    pub priced: bool,
    pub requests: u64,
    pub started_at: i64,
    pub last_active: i64,
    pub running: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitState {
    Ok,
    NotSignedIn,
    Expired,
    Stale,
    Error,
    Unavailable,
    Off,
    Checking,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitWindow {
    pub id: String,
    pub label: String,
    pub used_percent: Option<f64>,
    pub used: Option<f64>,
    pub limit: Option<f64>,
    /// `requests`, `usd`, or empty for a plain percentage.
    pub unit: Option<String>,
    /// Unix milliseconds.
    pub resets_at: Option<i64>,
    pub window_minutes: Option<u32>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitAccount {
    pub tool: Tool,
    pub label: String,
    pub plan: Option<String>,
    pub state: LimitState,
    pub message: Option<String>,
    /// When these numbers were measured, in Unix milliseconds.
    pub as_of: Option<i64>,
    pub windows: Vec<LimitWindow>,
}

impl LimitAccount {
    pub fn status(tool: Tool, state: LimitState, message: impl Into<String>) -> Self {
        Self {
            tool,
            label: tool.label().to_string(),
            plan: None,
            state,
            message: Some(message.into()),
            as_of: None,
            windows: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiUsageSnapshot {
    pub generated_at: i64,
    pub range: String,
    pub totals: UsageTotals,
    pub daily: Vec<DailyBucket>,
    /// The models the daily buckets name. Everything else is grouped as `Other`.
    pub daily_models: Vec<String>,
    pub tools: Vec<ToolUsage>,
    pub models: Vec<ModelUsage>,
    pub projects: Vec<ProjectUsage>,
    pub sessions: Vec<SessionUsage>,
    pub limits: Vec<LimitAccount>,
    pub limits_fetched_at: Option<i64>,
    pub live_limits: bool,
    pub refreshing: bool,
}
