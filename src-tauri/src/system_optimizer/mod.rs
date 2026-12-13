//! Read-only system diagnostics: leaks, memory, drivers, events, and startup load.

mod chat;
mod collect;
pub mod commands;
mod credentials;
mod events;
mod leak_test;
mod pool;
mod script;

use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use serde::Serialize;

pub struct SystemOptimizer {
    leak: Mutex<LeakJob>,
    pub(crate) script_running: AtomicBool,
    pub(crate) script_cancel: AtomicBool,
    pub(crate) script_pid: Mutex<Option<u32>>,
}

impl Default for SystemOptimizer {
    fn default() -> Self {
        Self {
            leak: Mutex::new(LeakJob::default()),
            script_running: AtomicBool::new(false),
            script_cancel: AtomicBool::new(false),
            script_pid: Mutex::new(None),
        }
    }
}

struct LeakJob {
    running: AtomicBool,
    cancel: AtomicBool,
    status: Mutex<LeakTestStatus>,
}

impl Default for LeakJob {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            status: Mutex::new(LeakTestStatus::idle()),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemSnapshot {
    pub collected_at: u64,
    pub is_admin: bool,
    pub windows: WindowsInfo,
    pub memory: MemoryInfo,
    pub cpu: CpuInfo,
    pub pagefile: PagefileInfo,
    pub drives: Vec<DriveSpace>,
    pub processes: ProcessSnapshot,
    pub leaks: LeakSnapshot,
    pub fs_drivers: Vec<DriverFile>,
    pub third_party_drivers: Vec<ThirdPartyDriver>,
    pub events: EventSnapshot,
    pub hotfixes: Vec<Hotfix>,
    pub software: SoftwareSnapshot,
    pub findings: Vec<Finding>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsInfo {
    pub product_name: String,
    pub display_version: String,
    pub current_build: String,
    pub ubr: u32,
    pub last_boot_unix: u64,
    pub uptime_seconds: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInfo {
    pub installed_bytes: u64,
    pub available_bytes: u64,
    pub paged_pool_bytes: u64,
    pub nonpaged_pool_bytes: u64,
    pub committed_bytes: u64,
    pub commit_limit_bytes: u64,
    pub commit_percent: f64,
    pub pages_input_per_sec: f64,
    pub pages_output_per_sec: f64,
    pub handle_count: u32,
    pub process_count: u32,
    pub thread_count: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuInfo {
    pub percent: f64,
    pub cores: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagefileInfo {
    pub usage_percent: f64,
    pub disk_busy_percent: f64,
    pub disk_queue: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveSpace {
    pub letter: String,
    pub label: String,
    pub total: u64,
    pub free: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessSnapshot {
    pub live_processes: u32,
    pub live_threads: u32,
    pub top_handles: Vec<ProcessRow>,
    pub top_memory: Vec<ProcessRow>,
    pub top_threads: Vec<ProcessRow>,
    pub top_cpu: Vec<ProcessRow>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessRow {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub path: String,
    pub command_line: String,
    pub handles: u32,
    pub private_bytes: u64,
    pub working_set_bytes: u64,
    pub threads: u32,
    pub cpu_percent: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeakSnapshot {
    pub pool_ok: bool,
    pub pool_error: String,
    pub proc_objects: i64,
    pub thread_objects: i64,
    pub live_processes: u32,
    pub live_threads: u32,
    pub zombies: i64,
    pub zombies_per_day: f64,
    pub uptime_days: f64,
    pub lockstep_tags: Vec<LockstepTag>,
    pub largest_tags: Vec<PoolTagRow>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PoolTagRow {
    pub tag: String,
    pub nonpaged_bytes: u64,
    pub nonpaged_count: i64,
    pub paged_bytes: u64,
    pub paged_count: i64,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LockstepTag {
    pub tag: String,
    pub pool: String,
    pub count: i64,
    pub bytes: u64,
    pub ratio: f64,
    pub found_in: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverFile {
    pub name: String,
    pub version: String,
    pub last_write_unix: u64,
    pub present: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThirdPartyDriver {
    pub driver: String,
    pub company: String,
    pub version: String,
    pub path: String,
    pub file: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventSnapshot {
    pub error: String,
    pub exhaustion: Vec<EventRow>,
    pub hardware: Vec<EventRow>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventRow {
    pub time_unix: u64,
    pub id: u32,
    pub provider: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hotfix {
    pub id: String,
    pub installed_on: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoftwareSnapshot {
    pub startup: Vec<StartupRow>,
    pub agents: Vec<ProcessRow>,
    pub high_handles: Vec<ProcessRow>,
    pub codex_lines: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupRow {
    pub name: String,
    pub publisher: String,
    pub source: String,
    pub command: String,
    pub trigger: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub next_step: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeakTestStatus {
    pub running: bool,
    pub cancelled: bool,
    pub phase: String,
    pub launched: u32,
    pub count: u32,
    pub settle_seconds: u32,
    pub before: i64,
    pub after: i64,
    pub increase: i64,
    pub elapsed_seconds: f64,
    pub result: String,
    pub message: String,
    pub error: String,
}

impl LeakTestStatus {
    fn idle() -> Self {
        Self {
            running: false,
            cancelled: false,
            phase: "idle".into(),
            launched: 0,
            count: 1000,
            settle_seconds: 30,
            before: 0,
            after: 0,
            increase: 0,
            elapsed_seconds: 0.0,
            result: String::new(),
            message: String::new(),
            error: String::new(),
        }
    }
}

pub fn snapshot() -> Result<SystemSnapshot, String> {
    collect::snapshot()
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0)
}

fn source_label(source: crate::startup_apps::Source) -> &'static str {
    match source {
        crate::startup_apps::Source::Run => "Registry Run",
        crate::startup_apps::Source::RunOnce => "Run once",
        crate::startup_apps::Source::StartupFolder => "Startup folder",
        crate::startup_apps::Source::ScheduledTask => "Scheduled task",
        crate::startup_apps::Source::Service => "Service",
        crate::startup_apps::Source::Winlogon => "Winlogon",
        crate::startup_apps::Source::ActiveSetup => "Active Setup",
    }
}
