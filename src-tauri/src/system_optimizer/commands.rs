//! Tauri commands for System Optimizer.

use tauri::{AppHandle, Manager, State};

use super::chat::{ChatReply, ChatRequest, OpenAiModel};
use super::credentials::KeyStatus;
use super::script::ScriptResult;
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

#[tauri::command]
pub async fn system_optimizer_openai_key_status() -> Result<KeyStatus, String> {
    blocking(super::credentials::status).await
}

#[tauri::command]
pub async fn system_optimizer_openai_key_save(key: String) -> Result<KeyStatus, String> {
    blocking(move || super::credentials::save(&key)).await
}

#[tauri::command]
pub async fn system_optimizer_openai_key_clear() -> Result<KeyStatus, String> {
    blocking(super::credentials::clear).await
}

#[tauri::command]
pub async fn system_optimizer_openai_models() -> Result<Vec<OpenAiModel>, String> {
    super::chat::list_models().await
}

#[tauri::command]
pub async fn system_optimizer_chat(request: ChatRequest) -> Result<ChatReply, String> {
    super::chat::complete(request).await
}

#[tauri::command]
pub async fn system_optimizer_chat_run_script(
    app: AppHandle,
    script: String,
) -> Result<ScriptResult, String> {
    blocking(move || {
        let state = app.state::<SystemOptimizer>();
        super::script::run(&state, &script)
    })
    .await
}

#[tauri::command]
pub fn system_optimizer_chat_stop_script(state: State<'_, SystemOptimizer>) {
    super::script::cancel(&state);
}
