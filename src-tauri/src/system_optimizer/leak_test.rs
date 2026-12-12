//! Optional process-object leak test. Launches short-lived `cmd.exe /c exit` processes.

use std::sync::atomic::Ordering;
use std::time::Instant;

use tauri::{AppHandle, Emitter};

use super::pool;
use super::{LeakTestStatus, SystemOptimizer};

const MIN_COUNT: u32 = 50;
const MAX_COUNT: u32 = 5_000;
const MIN_SETTLE: u32 = 5;
const MAX_SETTLE: u32 = 120;

pub fn start(
    app: &AppHandle,
    state: &SystemOptimizer,
    count: u32,
    settle_seconds: u32,
) -> Result<LeakTestStatus, String> {
    let count = count.clamp(MIN_COUNT, MAX_COUNT);
    let settle_seconds = settle_seconds.clamp(MIN_SETTLE, MAX_SETTLE);
    let job = state
        .leak
        .lock()
        .map_err(|_| "The leak test is busy.".to_string())?;
    if job.running.load(Ordering::SeqCst) {
        return Err("A leak test is already running.".into());
    }
    job.cancel.store(false, Ordering::SeqCst);
    job.running.store(true, Ordering::SeqCst);
    let status = LeakTestStatus {
        running: true,
        cancelled: false,
        phase: "starting".into(),
        launched: 0,
        count,
        settle_seconds,
        before: 0,
        after: 0,
        increase: 0,
        elapsed_seconds: 0.0,
        result: String::new(),
        message: "Reading process objects before the test...".into(),
        error: String::new(),
    };
    *job.status
        .lock()
        .map_err(|_| "The leak test is busy.".to_string())? = status.clone();
    drop(job);

    let app = app.clone();
    std::thread::spawn(move || run(app, count, settle_seconds));
    Ok(status)
}

pub fn cancel(state: &SystemOptimizer) -> LeakTestStatus {
    if let Ok(job) = state.leak.lock() {
        job.cancel.store(true, Ordering::SeqCst);
    }
    status(state)
}

pub fn status(state: &SystemOptimizer) -> LeakTestStatus {
    state
        .leak
        .lock()
        .ok()
        .and_then(|job| job.status.lock().ok().map(|status| status.clone()))
        .unwrap_or_else(LeakTestStatus::idle)
}

fn run(app: AppHandle, count: u32, settle_seconds: u32) {
    let started = Instant::now();
    let before = match pool::read() {
        Ok(tags) => tags.count("Proc"),
        Err(error) => {
            finish(
                &app,
                LeakTestStatus {
                    running: false,
                    cancelled: false,
                    phase: "error".into(),
                    launched: 0,
                    count,
                    settle_seconds,
                    before: 0,
                    after: 0,
                    increase: 0,
                    elapsed_seconds: started.elapsed().as_secs_f64(),
                    result: String::new(),
                    message: String::new(),
                    error,
                },
            );
            return;
        }
    };
    publish(
        &app,
        LeakTestStatus {
            running: true,
            cancelled: false,
            phase: "launching".into(),
            launched: 0,
            count,
            settle_seconds,
            before,
            after: 0,
            increase: 0,
            elapsed_seconds: started.elapsed().as_secs_f64(),
            result: String::new(),
            message: format!("Launching {count} short-lived cmd.exe processes..."),
            error: String::new(),
        },
    );

    let mut launched = 0u32;
    for index in 0..count {
        if cancelled(&app) {
            finish_cancelled(&app, count, settle_seconds, before, launched, started);
            return;
        }
        if launch_cmd() {
            launched = index + 1;
        }
        if index == 0 || launched % 25 == 0 || launched == count {
            publish(
                &app,
                LeakTestStatus {
                    running: true,
                    cancelled: false,
                    phase: "launching".into(),
                    launched,
                    count,
                    settle_seconds,
                    before,
                    after: 0,
                    increase: 0,
                    elapsed_seconds: started.elapsed().as_secs_f64(),
                    result: String::new(),
                    message: format!("Launched {launched} of {count}."),
                    error: String::new(),
                },
            );
        }
    }

    publish(
        &app,
        LeakTestStatus {
            running: true,
            cancelled: false,
            phase: "settling".into(),
            launched,
            count,
            settle_seconds,
            before,
            after: 0,
            increase: 0,
            elapsed_seconds: started.elapsed().as_secs_f64(),
            result: String::new(),
            message: format!("Waiting {settle_seconds} seconds so Windows can clean up..."),
            error: String::new(),
        },
    );
    for _ in 0..settle_seconds {
        if cancelled(&app) {
            finish_cancelled(&app, count, settle_seconds, before, launched, started);
            return;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }

    match pool::read() {
        Ok(tags) => {
            let after = tags.count("Proc");
            let increase = after - before;
            let (result, message) = verdict(increase, count);
            finish(
                &app,
                LeakTestStatus {
                    running: false,
                    cancelled: false,
                    phase: "done".into(),
                    launched,
                    count,
                    settle_seconds,
                    before,
                    after,
                    increase,
                    elapsed_seconds: started.elapsed().as_secs_f64(),
                    result,
                    message,
                    error: String::new(),
                },
            );
        }
        Err(error) => finish(
            &app,
            LeakTestStatus {
                running: false,
                cancelled: false,
                phase: "error".into(),
                launched,
                count,
                settle_seconds,
                before,
                after: 0,
                increase: 0,
                elapsed_seconds: started.elapsed().as_secs_f64(),
                result: String::new(),
                message: String::new(),
                error,
            },
        ),
    }
}

fn verdict(increase: i64, count: u32) -> (String, String) {
    let launched = count as f64;
    if increase as f64 >= 0.8 * launched {
        (
            "leaking".into(),
            "Almost every process that exited stayed behind as a zombie.".into(),
        )
    } else if increase as f64 <= 0.1 * launched {
        (
            "ok".into(),
            "Exited processes are being freed normally.".into(),
        )
    } else {
        (
            "unclear".into(),
            "Other programs may be starting or stopping processes. Close them and run the test again.".into(),
        )
    }
}

fn launch_cmd() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let cmd = std::env::var("SystemRoot")
            .map(|root| format!(r"{root}\System32\cmd.exe"))
            .unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into());
        let Ok(mut child) = Command::new(cmd)
            .args(["/c", "exit"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        else {
            return false;
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn cancelled(app: &AppHandle) -> bool {
    app.try_state::<SystemOptimizer>()
        .map(|state| {
            state
                .leak
                .lock()
                .map(|job| job.cancel.load(Ordering::SeqCst))
                .unwrap_or(false)
        })
        .unwrap_or(false)
}

fn finish_cancelled(
    app: &AppHandle,
    count: u32,
    settle_seconds: u32,
    before: i64,
    launched: u32,
    started: Instant,
) {
    finish(
        app,
        LeakTestStatus {
            running: false,
            cancelled: true,
            phase: "cancelled".into(),
            launched,
            count,
            settle_seconds,
            before,
            after: 0,
            increase: 0,
            elapsed_seconds: started.elapsed().as_secs_f64(),
            result: String::new(),
            message: "The leak test was stopped.".into(),
            error: String::new(),
        },
    );
}

fn publish(app: &AppHandle, status: LeakTestStatus) {
    store(app, &status);
    let _ = app.emit("system-optimizer-leak-progress", status);
}

fn finish(app: &AppHandle, status: LeakTestStatus) {
    if let Some(state) = app.try_state::<SystemOptimizer>() {
        if let Ok(job) = state.leak.lock() {
            job.running.store(false, Ordering::SeqCst);
        }
    }
    publish(app, status);
}

fn store(app: &AppHandle, status: &LeakTestStatus) {
    if let Some(state) = app.try_state::<SystemOptimizer>() {
        if let Ok(job) = state.leak.lock() {
            if let Ok(mut current) = job.status.lock() {
                *current = status.clone();
            }
        }
    }
}

use tauri::Manager;
