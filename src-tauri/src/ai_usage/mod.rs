//! AI Usage reads token usage from local AI coding tool logs and plan limits from each
//! provider. Only counts, model names, timestamps, session ids and project folders are kept.
//! Sign-in tokens are read when a request is sent and never leave this module.

mod aggregate;
mod cache;
mod http;
mod model;
mod pricing;
mod scanner;
mod sources;
mod sqlite;
mod time;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use model::{
    AiUsageSnapshot, LimitAccount, LimitState, SourceState, Tool, ToolStatus, UsageRecord,
};
use scanner::Scanner;
use sources::{claude, codex, copilot, cursor, gemini, grok, opencode};

const DEFAULT_REFRESH_MINUTES: u32 = 5;
const LIMITS_EVENT: &str = "ai-usage-limits";

/// Tools whose limits need a network request.
const REMOTE_TOOLS: [Tool; 4] = [Tool::Claude, Tool::Cursor, Tool::Gemini, Tool::Copilot];

/// The `aiUsage` section of the settings file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiUsageFile {
    /// Ask providers for plan limits and Cursor usage. Off keeps the module fully offline.
    #[serde(default = "live_limits_default")]
    pub live_limits: bool,
    /// Minutes between limit checks, 1 to 60.
    #[serde(default = "refresh_minutes_default")]
    pub refresh_minutes: u32,
    /// Tool ids left out of the module. Unknown ids are kept for a later build.
    #[serde(default)]
    pub hidden_tools: Vec<String>,
}

fn live_limits_default() -> bool {
    true
}

fn refresh_minutes_default() -> u32 {
    DEFAULT_REFRESH_MINUTES
}

impl Default for AiUsageFile {
    fn default() -> Self {
        Self {
            live_limits: true,
            refresh_minutes: DEFAULT_REFRESH_MINUTES,
            hidden_tools: Vec::new(),
        }
    }
}

impl AiUsageFile {
    pub fn normalize(&mut self) {
        if !(1..=60).contains(&self.refresh_minutes) {
            self.refresh_minutes = DEFAULT_REFRESH_MINUTES;
        }
        let mut seen = HashSet::new();
        self.hidden_tools = self
            .hidden_tools
            .iter()
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty() && seen.insert(id.clone()))
            .collect();
    }

    fn hidden(&self) -> HashSet<Tool> {
        self.hidden_tools
            .iter()
            .filter_map(|id| Tool::from_id(id))
            .collect()
    }
}

#[derive(Default)]
struct Remote {
    accounts: Vec<LimitAccount>,
    cursor_records: Vec<UsageRecord>,
    cursor_status: Option<ToolStatus>,
    fetched_at: Option<i64>,
}

#[derive(Default)]
struct Inner {
    scanner: Mutex<Scanner>,
    remote: Mutex<Remote>,
    refreshing: AtomicBool,
}

#[derive(Clone, Default)]
pub struct AiUsage {
    inner: Arc<Inner>,
}

impl AiUsage {
    fn snapshot(
        &self,
        settings: &AiUsageFile,
        range: &str,
        offset_minutes: i32,
    ) -> AiUsageSnapshot {
        let hidden = settings.hidden();
        let now = time::now_ms();
        let range = aggregate::Range::parse(range);
        let mut scanner = lock(&self.inner.scanner);
        scanner.refresh(&hidden);
        let remote = lock(&self.inner.remote);

        let mut statuses: Vec<(Tool, ToolStatus)> = scanner.statuses().to_vec();
        if !hidden.contains(&Tool::Cursor) {
            statuses.push((Tool::Cursor, cursor_status(settings, &remote)));
        }
        statuses.sort_by_key(|(tool, _)| Tool::ALL.iter().position(|item| item == tool));

        let cursor_records: &[UsageRecord] =
            if settings.live_limits && !hidden.contains(&Tool::Cursor) {
                &remote.cursor_records
            } else {
                &[]
            };
        let built = aggregate::build(
            scanner.records().chain(cursor_records.iter()),
            &statuses,
            range,
            offset_minutes,
            now,
        );

        let mut limits = Vec::new();
        for tool in Tool::ALL {
            if hidden.contains(&tool) {
                continue;
            }
            let account = match tool {
                Tool::Codex => codex::limits(scanner.codex_states(), now),
                Tool::Opencode => LimitAccount::status(
                    tool,
                    LimitState::Unavailable,
                    "OpenCode bills through the provider you choose, so it has no plan limits of its own.",
                ),
                Tool::Grok => LimitAccount::status(
                    tool,
                    LimitState::Unavailable,
                    "Grok Build doesn't record plan limits on this computer.",
                ),
                _ if !settings.live_limits => LimitAccount::status(
                    tool,
                    LimitState::Off,
                    "Live limits are off. Turn them on in this module's settings to ask the provider.",
                ),
                _ => remote
                    .accounts
                    .iter()
                    .find(|account| account.tool == tool)
                    .cloned()
                    .unwrap_or_else(|| {
                        LimitAccount::status(tool, LimitState::Checking, "Checking plan limits…")
                    }),
            };
            limits.push(account);
        }

        AiUsageSnapshot {
            generated_at: now,
            range: range.id().to_string(),
            totals: built.totals,
            daily: built.daily,
            daily_models: built.daily_models,
            tools: built.tools,
            models: built.models,
            projects: built.projects,
            sessions: built.sessions,
            limits,
            limits_fetched_at: remote.fetched_at,
            live_limits: settings.live_limits,
            refreshing: self.inner.refreshing.load(Ordering::Relaxed),
        }
    }

    fn limits_stale(&self, settings: &AiUsageFile) -> bool {
        if !settings.live_limits {
            return false;
        }
        let hidden = settings.hidden();
        let remote = lock(&self.inner.remote);
        let Some(fetched) = remote.fetched_at else {
            return true;
        };
        let missing = REMOTE_TOOLS.iter().any(|tool| {
            !hidden.contains(tool) && !remote.accounts.iter().any(|account| account.tool == *tool)
        });
        missing || time::now_ms() - fetched >= settings.refresh_minutes as i64 * 60_000
    }

    /// Asks every visible provider for limits at once. A second call while one runs does nothing.
    async fn refresh_limits(&self, app: &AppHandle, hidden: HashSet<Tool>) {
        if self.inner.refreshing.swap(true, Ordering::AcqRel) {
            return;
        }
        let _ = app.emit(LIMITS_EVENT, ());
        let fetched = fetch_remote(&hidden).await;
        {
            let mut remote = lock(&self.inner.remote);
            *remote = fetched;
        }
        self.inner.refreshing.store(false, Ordering::Release);
        let _ = app.emit(LIMITS_EVENT, ());
    }
}

fn cursor_status(settings: &AiUsageFile, remote: &Remote) -> ToolStatus {
    let data_path = cursor::database().map(|path| path.display().to_string());
    if !settings.live_limits {
        return ToolStatus::new(
            SourceState::NoData,
            Some(
                "Cursor keeps usage in your Cursor account. Turn on live limits to load it.".into(),
            ),
            data_path,
        );
    }
    remote.cursor_status.clone().unwrap_or_else(|| {
        ToolStatus::new(
            SourceState::NoData,
            Some("Loading usage from your Cursor account…".into()),
            data_path,
        )
    })
}

async fn fetch_remote(hidden: &HashSet<Tool>) -> Remote {
    let now = time::now_ms();
    let client = match http::client() {
        Ok(client) => client,
        Err(message) => {
            return Remote {
                accounts: REMOTE_TOOLS
                    .iter()
                    .map(|tool| LimitAccount::status(*tool, LimitState::Error, message.clone()))
                    .collect(),
                cursor_records: Vec::new(),
                cursor_status: Some(ToolStatus::new(SourceState::Error, Some(message), None)),
                fetched_at: Some(now),
            };
        }
    };

    let mut tasks = Vec::new();
    for tool in [Tool::Claude, Tool::Gemini, Tool::Copilot] {
        if hidden.contains(&tool) {
            continue;
        }
        let client = client.clone();
        let task = tauri::async_runtime::spawn(async move {
            match tool {
                Tool::Claude => claude::limits(&client).await,
                Tool::Gemini => gemini::limits(&client).await,
                _ => copilot::limits(&client).await,
            }
        });
        tasks.push((tool, task));
    }

    let cursor_task = (!hidden.contains(&Tool::Cursor)).then(|| {
        let client = client.clone();
        tauri::async_runtime::spawn(async move { fetch_cursor(&client, now).await })
    });

    // Every visible tool gets an account, even a failed one, so a failure isn't retried on every poll.
    let stopped = "The limits check stopped unexpectedly.";
    let mut accounts = Vec::new();
    for (tool, task) in tasks {
        accounts.push(
            task.await
                .unwrap_or_else(|_| LimitAccount::status(tool, LimitState::Error, stopped)),
        );
    }
    let (mut cursor_records, mut cursor_status) = (Vec::new(), None);
    if let Some(task) = cursor_task {
        match task.await {
            Ok((account, records, status)) => {
                accounts.push(account);
                cursor_records = records;
                cursor_status = Some(status);
            }
            Err(_) => {
                accounts.push(LimitAccount::status(
                    Tool::Cursor,
                    LimitState::Error,
                    stopped,
                ));
                cursor_status = Some(ToolStatus::new(
                    SourceState::Error,
                    Some(stopped.into()),
                    None,
                ));
            }
        }
    }
    Remote {
        accounts,
        cursor_records,
        cursor_status,
        fetched_at: Some(now),
    }
}

async fn fetch_cursor(
    client: &reqwest::Client,
    now: i64,
) -> (LimitAccount, Vec<UsageRecord>, ToolStatus) {
    let data_path = cursor::database().map(|path| path.display().to_string());
    let auth = tauri::async_runtime::spawn_blocking(cursor::auth)
        .await
        .unwrap_or_else(|error| Err(error.to_string()));
    let auth = match auth {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            let installed = cursor::database().is_some_and(|path| path.is_file());
            let message = if installed {
                "Cursor is signed out. Sign in to Cursor to see its usage and limits."
            } else {
                "Cursor isn't installed on this computer."
            };
            let state = if installed {
                SourceState::NoData
            } else {
                SourceState::NotInstalled
            };
            return (
                LimitAccount::status(Tool::Cursor, LimitState::NotSignedIn, message),
                Vec::new(),
                ToolStatus::new(state, Some(message.into()), data_path),
            );
        }
        Err(message) => {
            return (
                LimitAccount::status(Tool::Cursor, LimitState::Error, message.clone()),
                Vec::new(),
                ToolStatus::new(SourceState::Error, Some(message), data_path),
            );
        }
    };
    let fetched = cursor::fetch(client, auth, now).await;
    let status = match (&fetched.usage_error, fetched.records.is_empty()) {
        (Some(message), true) => {
            ToolStatus::new(SourceState::Error, Some(message.clone()), data_path)
        }
        (Some(message), false) => {
            ToolStatus::new(SourceState::Ok, Some(message.clone()), data_path)
        }
        (None, true) => ToolStatus::new(
            SourceState::NoData,
            Some("Your Cursor account has no usage in the last month.".into()),
            data_path,
        ),
        (None, false) => ToolStatus::new(SourceState::Ok, None, data_path),
    };
    (fetched.account, fetched.records, status)
}

fn tool_folder(tool: Tool) -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = match tool {
        Tool::Claude => claude::roots()
            .into_iter()
            .flat_map(|root| [root.join("projects"), root])
            .collect(),
        Tool::Codex => vec![codex::root().join("sessions"), codex::root()],
        Tool::Cursor => cursor::database()
            .and_then(|path| path.parent().map(PathBuf::from))
            .into_iter()
            .collect(),
        Tool::Gemini => vec![gemini::root().join("tmp"), gemini::root()],
        Tool::Opencode => vec![opencode::root()],
        Tool::Copilot => vec![
            copilot::cli_root().join("session-state"),
            copilot::cli_root(),
        ],
        Tool::Grok => vec![grok::root().join("sessions"), grok::root()],
    };
    candidates.into_iter().find(|path| path.is_dir())
}

#[tauri::command]
pub async fn ai_usage_snapshot(
    app: AppHandle,
    usage: State<'_, AiUsage>,
    range: String,
    utc_offset_minutes: i32,
) -> Result<AiUsageSnapshot, String> {
    let usage = usage.inner().clone();
    let settings = {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || crate::app_settings::load_ai_usage(&app))
            .await
            .map_err(|error| error.to_string())??
    };
    let offset = utc_offset_minutes.clamp(-14 * 60, 14 * 60);
    let snapshot = {
        let usage = usage.clone();
        let settings = settings.clone();
        tauri::async_runtime::spawn_blocking(move || usage.snapshot(&settings, &range, offset))
            .await
            .map_err(|error| error.to_string())?
    };
    if usage.limits_stale(&settings) && !usage.inner.refreshing.load(Ordering::Relaxed) {
        let hidden = settings.hidden();
        tauri::async_runtime::spawn(async move {
            usage.refresh_limits(&app, hidden).await;
        });
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn ai_usage_refresh_limits(
    app: AppHandle,
    usage: State<'_, AiUsage>,
) -> Result<(), String> {
    let usage = usage.inner().clone();
    let settings = {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || crate::app_settings::load_ai_usage(&app))
            .await
            .map_err(|error| error.to_string())??
    };
    if !settings.live_limits {
        return Err("Live limits are off. Turn them on in this module's settings first.".into());
    }
    usage.refresh_limits(&app, settings.hidden()).await;
    Ok(())
}

#[tauri::command]
pub fn ai_usage_settings(app: AppHandle) -> Result<AiUsageFile, String> {
    crate::app_settings::load_ai_usage(&app)
}

#[tauri::command]
pub async fn ai_usage_settings_save(
    app: AppHandle,
    settings: AiUsageFile,
) -> Result<AiUsageFile, String> {
    tauri::async_runtime::spawn_blocking(move || crate::app_settings::save_ai_usage(&app, settings))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn ai_usage_open_folder(tool: String) -> Result<(), String> {
    let tool = Tool::from_id(&tool).ok_or_else(|| format!("Unknown AI tool: {tool}"))?;
    let folder = tool_folder(tool)
        .ok_or_else(|| format!("{} has no data folder on this computer.", tool.label()))?;
    std::process::Command::new("explorer")
        .arg(&folder)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Couldn't open File Explorer: {error}"))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_section_loads_with_defaults_and_bad_values_are_replaced() {
        let empty: AiUsageFile = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, AiUsageFile::default());

        let mut odd: AiUsageFile =
            serde_json::from_str(r#"{"liveLimits":false,"refreshMinutes":0,"hiddenTools":[" grok ","grok","","future-tool"],"retired":1}"#)
                .unwrap();
        odd.normalize();
        assert!(!odd.live_limits);
        assert_eq!(odd.refresh_minutes, DEFAULT_REFRESH_MINUTES);
        assert_eq!(
            odd.hidden_tools,
            vec!["grok".to_string(), "future-tool".to_string()]
        );
        assert_eq!(odd.hidden(), HashSet::from([Tool::Grok]));

        let mut current = odd.clone();
        current.normalize();
        assert_eq!(current, odd);
    }
}
