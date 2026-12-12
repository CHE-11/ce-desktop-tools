//! Tauri commands for System Optimizer.

use tauri::{AppHandle, State};

use super::{LeakTestStatus, SystemOptimizer, SystemSnapshot};

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn system_optimizer_snapshot() -> Result<SystemSnapshot, String> {
    blocking(super::snapshot).await
}

#[tauri::command]
pub fn system_optimizer_leak_test_start(
    app: AppHandle,
    state: State<'_, SystemOptimizer>,
    count: u32,
    settle_seconds: u32,
) -> Result<LeakTestStatus, String> {
    super::leak_test::start(&app, &state, count, settle_seconds)
}

#[tauri::command]
pub fn system_optimizer_leak_test_cancel(state: State<'_, SystemOptimizer>) -> LeakTestStatus {
    super::leak_test::cancel(&state)
}

#[tauri::command]
pub fn system_optimizer_leak_test_status(state: State<'_, SystemOptimizer>) -> LeakTestStatus {
    super::leak_test::status(&state)
}
