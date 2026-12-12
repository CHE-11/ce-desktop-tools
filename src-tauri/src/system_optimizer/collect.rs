//! Collects one diagnostic snapshot.

use super::events;
use super::pool;
use super::{
    CpuInfo, DriveSpace, DriverFile, Finding, LeakSnapshot, MemoryInfo, PagefileInfo, ProcessRow,
    ProcessSnapshot, SoftwareSnapshot, StartupRow, SystemSnapshot, ThirdPartyDriver, WindowsInfo,
    now_unix, source_label,
};

const FS_DRIVERS: &[&str] = &["bfs.sys", "fltmgr.sys", "cldflt.sys", "bindflt.sys", "ntfs.sys"];
const AGENT_NAMES: &[&str] = &[
    "codex", "claude", "opencode", "acpx", "mxc", "orca", "cursor", "agent", "node",
];

pub fn snapshot() -> Result<SystemSnapshot, String> {
    #[cfg(windows)]
    {
        Ok(windows_snapshot())
    }
    #[cfg(not(windows))]
    {
        Err("System Optimizer only works on Windows.".into())
    }
}

#[cfg(windows)]
fn windows_snapshot() -> SystemSnapshot {
    let mut notes = Vec::new();
    let is_admin = crate::storage::is_admin();
    let windows = windows_info();
    let memory = memory_info(&mut notes);
    let cpu = cpu_info(&mut notes);
    let pagefile = pagefile_info(&mut notes);
    let drives = crate::storage::drives::list()
        .into_iter()
        .filter(|drive| !drive.removable)
        .map(|drive| DriveSpace {
            letter: drive.letter,
            label: drive.label,
            total: drive.total,
            free: drive.free,
        })
        .collect::<Vec<_>>();
    let mut processes = list_processes();
    sample_cpu(&mut processes);
    let process_snapshot = summarize_processes(&processes);
    let third_party_drivers = third_party_drivers();
    let driver_paths: Vec<String> = third_party_drivers
        .iter()
        .map(|driver| driver.path.clone())
        .filter(|path| !path.is_empty())
        .collect();
    let leaks = leak_snapshot(&windows, &process_snapshot, &driver_paths, &mut notes);
    let fs_drivers = fs_drivers();
    let (events, hotfixes) = events::collect();
    if !events.error.is_empty() {
        notes.push(events.error.clone());
    }
    let software = software_snapshot(&processes);
    let mut snapshot = SystemSnapshot {
        collected_at: now_unix(),
        is_admin,
        windows,
        memory,
        cpu,
        pagefile,
        drives,
        processes: process_snapshot,
        leaks,
        fs_drivers,
        third_party_drivers,
        events,
        hotfixes,
        software,
        findings: Vec::new(),
        notes,
    };
    snapshot.findings = findings(&snapshot);
    snapshot
}

#[cfg(windows)]
fn windows_info() -> WindowsInfo {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use windows::Win32::System::SystemInformation::GetTickCount64;

    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok();
    let product_name = key
        .as_ref()
        .and_then(|key| key.get_value::<String, _>("ProductName").ok())
        .unwrap_or_else(|| "Windows".into());
    let display_version = key
        .as_ref()
        .and_then(|key| {
            key.get_value::<String, _>("DisplayVersion")
                .or_else(|_| key.get_value::<String, _>("ReleaseId"))
                .ok()
        })
        .unwrap_or_default();
    let current_build = key
        .as_ref()
        .and_then(|key| key.get_value::<String, _>("CurrentBuild").ok())
        .unwrap_or_default();
    let ubr = key
        .as_ref()
        .and_then(|key| key.get_value::<u32, _>("UBR").ok())
        .unwrap_or(0);
    let uptime_seconds = unsafe { GetTickCount64() } / 1000;
    let last_boot_unix = now_unix().saturating_sub(uptime_seconds);
    WindowsInfo {
        product_name,
        display_version,
        current_build,
        ubr,
        last_boot_unix,
        uptime_seconds,
    }
}

#[cfg(windows)]
fn memory_info(notes: &mut Vec<String>) -> MemoryInfo {
    use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let _ = unsafe { GlobalMemoryStatusEx(&mut status) };
    let mut perf = PERFORMANCE_INFORMATION {
        cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32,
        ..Default::default()
    };
    let _ = unsafe { GetPerformanceInfo(&mut perf, perf.cb) };
    let page = perf.PageSize.max(1) as u64;
    let committed = perf.CommitTotal as u64 * page;
    let commit_limit = perf.CommitLimit as u64 * page;
    let commit_percent = if commit_limit == 0 {
        0.0
    } else {
        committed as f64 * 100.0 / commit_limit as f64
    };
    let (pages_in, pages_out) = match pdh_pair(
        r"\Memory\Pages Input/sec",
        r"\Memory\Pages Output/sec",
    ) {
        Ok(values) => values,
        Err(error) => {
            notes.push(error);
            (0.0, 0.0)
        }
    };
    MemoryInfo {
        installed_bytes: status.ullTotalPhys,
        available_bytes: status.ullAvailPhys,
        paged_pool_bytes: perf.KernelPaged as u64 * page,
        nonpaged_pool_bytes: perf.KernelNonpaged as u64 * page,
        committed_bytes: committed,
        commit_limit_bytes: commit_limit,
        commit_percent,
        pages_input_per_sec: pages_in,
        pages_output_per_sec: pages_out,
        handle_count: perf.HandleCount,
        process_count: perf.ProcessCount,
        thread_count: perf.ThreadCount,
    }
}

#[cfg(windows)]
fn cpu_info(notes: &mut Vec<String>) -> CpuInfo {
    let cores = std::thread::available_parallelism()
        .map(|count| count.get() as u32)
        .unwrap_or(1);
    match pdh_once(r"\Processor(_Total)\% Processor Time") {
        Ok(percent) => CpuInfo {
            percent: percent.clamp(0.0, 100.0),
            cores,
        },
        Err(error) => {
            notes.push(error);
            CpuInfo { percent: 0.0, cores }
        }
    }
}

#[cfg(windows)]
fn pagefile_info(notes: &mut Vec<String>) -> PagefileInfo {
    let usage = pdh_once(r"\Paging File(_Total)\% Usage").unwrap_or_else(|error| {
        notes.push(error);
        0.0
    });
    let busy = pdh_once(r"\PhysicalDisk(_Total)\% Disk Time").unwrap_or(0.0);
    let queue = pdh_once(r"\PhysicalDisk(_Total)\Current Disk Queue Length").unwrap_or(0.0);
    PagefileInfo {
        usage_percent: usage,
        disk_busy_percent: busy.clamp(0.0, 100.0),
        disk_queue: queue.max(0.0),
    }
}

#[cfg(windows)]
fn pdh_pair(left: &str, right: &str) -> Result<(f64, f64), String> {
    let values = pdh_read(&[left, right], true)?;
    Ok((
        values.first().copied().unwrap_or(0.0),
        values.get(1).copied().unwrap_or(0.0),
    ))
}

#[cfg(windows)]
fn pdh_once(path: &str) -> Result<f64, String> {
    let rate = path.contains("/sec") || path.contains("% ");
    let values = pdh_read(&[path], rate)?;
    Ok(values.first().copied().unwrap_or(0.0))
}

#[cfg(windows)]
fn pdh_read(paths: &[&str], sample_twice: bool) -> Result<Vec<f64>, String> {
    use windows::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW,
        PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW,
    };
    use windows::core::PCWSTR;

    unsafe {
        let mut query = PDH_HQUERY::default();
        let status = PdhOpenQueryW(PCWSTR::null(), 0, &mut query);
        if status != 0 {
            return Err(format!("Couldn't open performance counters ({status})."));
        }
        let mut counters = Vec::new();
        for path in paths {
            let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
            let mut counter = PDH_HCOUNTER::default();
            let added = PdhAddEnglishCounterW(query, PCWSTR(wide.as_ptr()), 0, &mut counter);
            if added != 0 {
                let _ = PdhCloseQuery(query);
                return Err(format!("Couldn't read {path}."));
            }
            counters.push(counter);
        }
        if PdhCollectQueryData(query) != 0 {
            let _ = PdhCloseQuery(query);
            return Err("Couldn't sample performance counters.".into());
        }
        if sample_twice {
            std::thread::sleep(std::time::Duration::from_millis(400));
            if PdhCollectQueryData(query) != 0 {
                let _ = PdhCloseQuery(query);
                return Err("Couldn't sample performance counters.".into());
            }
        }
        let mut values = Vec::new();
        for counter in counters {
            let mut formatted = PDH_FMT_COUNTERVALUE::default();
            let read = PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &mut formatted);
            let value = if read == 0 {
                formatted.Anonymous.doubleValue
            } else {
                0.0
            };
            values.push(value);
        }
        let _ = PdhCloseQuery(query);
        Ok(values)
    }
}

#[cfg(windows)]
fn list_processes() -> Vec<ProcessRow> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };

    let mut processes = Vec::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return processes;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..PROCESSENTRY32W::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                let details = process_details(pid);
                processes.push(ProcessRow {
                    pid,
                    parent_pid: entry.th32ParentProcessID,
                    name: wide_text(&entry.szExeFile),
                    path: details.path,
                    command_line: details.command_line,
                    handles: details.handles,
                    private_bytes: details.private_bytes,
                    working_set_bytes: details.working_set_bytes,
                    threads: entry.cntThreads,
                    cpu_percent: 0.0,
                });
                entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    processes
}

#[cfg(windows)]
struct ProcessDetails {
    path: String,
    command_line: String,
    handles: u32,
    private_bytes: u64,
    working_set_bytes: u64,
}

#[cfg(windows)]
fn process_details(pid: u32) -> ProcessDetails {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::{
        GetProcessHandleCount, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;

    let empty = ProcessDetails {
        path: String::new(),
        command_line: String::new(),
        handles: 0,
        private_bytes: 0,
        working_set_bytes: 0,
    };
    if pid == 0 {
        return empty;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_INFORMATION, false, pid)
            .or_else(|_| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid));
        let Ok(handle) = handle else {
            return empty;
        };
        let mut buffer = [0u16; 1024];
        let mut size = buffer.len() as u32;
        let path = if QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut size,
        )
        .is_ok()
        {
            String::from_utf16_lossy(&buffer[..size as usize])
        } else {
            String::new()
        };
        let mut handles = 0u32;
        let _ = GetProcessHandleCount(handle, &mut handles);
        let mut counters = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let (private_bytes, working_set_bytes) = if K32GetProcessMemoryInfo(
            handle,
            &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            counters.cb,
        )
        .as_bool()
        {
            (counters.PrivateUsage as u64, counters.WorkingSetSize as u64)
        } else {
            (0, 0)
        };
        let command_line = command_line(handle);
        let _ = CloseHandle(handle);
        ProcessDetails {
            path,
            command_line,
            handles,
            private_bytes,
            working_set_bytes,
        }
    }
}

#[cfg(windows)]
fn command_line(handle: windows::Win32::Foundation::HANDLE) -> String {
    #[repr(C)]
    struct UnicodeString {
        length: u16,
        maximum_length: u16,
        buffer: *const u16,
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(
            process: windows::Win32::Foundation::HANDLE,
            class: i32,
            info: *mut u8,
            length: u32,
            returned: *mut u32,
        ) -> i32;
    }

    const PROCESS_COMMAND_LINE_INFORMATION: i32 = 60;
    let mut needed = 0u32;
    unsafe {
        let _ = NtQueryInformationProcess(
            handle,
            PROCESS_COMMAND_LINE_INFORMATION,
            std::ptr::null_mut(),
            0,
            &mut needed,
        );
        if needed < std::mem::size_of::<UnicodeString>() as u32 {
            return String::new();
        }
        let mut buffer = vec![0u8; needed as usize];
        let status = NtQueryInformationProcess(
            handle,
            PROCESS_COMMAND_LINE_INFORMATION,
            buffer.as_mut_ptr(),
            needed,
            &mut needed,
        );
        if status != 0 {
            return String::new();
        }
        let info = &*(buffer.as_ptr() as *const UnicodeString);
        if info.buffer.is_null() || info.length == 0 {
            return String::new();
        }
        let chars = (info.length / 2) as usize;
        let slice = std::slice::from_raw_parts(info.buffer, chars);
        String::from_utf16_lossy(slice)
    }
}

#[cfg(windows)]
fn sample_cpu(processes: &mut [ProcessRow]) {
    use std::collections::HashMap;
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    fn ticks(time: FILETIME) -> u64 {
        ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
    }

    let mut before = HashMap::new();
    for process in processes.iter() {
        if process.pid == 0 {
            continue;
        }
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process.pid) else {
                continue;
            };
            let mut created = FILETIME::default();
            let mut exited = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            if GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user).is_ok() {
                before.insert(process.pid, ticks(kernel).saturating_add(ticks(user)));
            }
            let _ = CloseHandle(handle);
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(400));
    let cores = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .max(1) as f64;
    let elapsed_ns = 400_000_000f64;
    for process in processes.iter_mut() {
        let Some(prior) = before.get(&process.pid) else {
            continue;
        };
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process.pid) else {
                continue;
            };
            let mut created = FILETIME::default();
            let mut exited = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            if GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user).is_ok() {
                let now = ticks(kernel).saturating_add(ticks(user));
                let cpu_ns = now.saturating_sub(*prior) as f64 * 100.0;
                process.cpu_percent = (cpu_ns / elapsed_ns / cores * 100.0).clamp(0.0, 100.0);
            }
            let _ = CloseHandle(handle);
        }
    }
}

fn summarize_processes(processes: &[ProcessRow]) -> ProcessSnapshot {
    let live_threads = processes.iter().map(|process| process.threads).sum();
    ProcessSnapshot {
        live_processes: processes.len() as u32,
        live_threads,
        top_handles: top_by(processes, 20, |row| row.handles as u64),
        top_memory: top_by(processes, 20, |row| row.private_bytes),
        top_threads: top_by(processes, 20, |row| row.threads as u64),
        top_cpu: top_by(processes, 20, |row| (row.cpu_percent * 100.0) as u64),
    }
}

fn top_by(processes: &[ProcessRow], limit: usize, key: impl Fn(&ProcessRow) -> u64) -> Vec<ProcessRow> {
    let mut rows = processes.to_vec();
    rows.sort_by(|left, right| key(right).cmp(&key(left)).then(left.name.cmp(&right.name)));
    rows.truncate(limit);
    rows
}

fn leak_snapshot(
    windows: &WindowsInfo,
    processes: &ProcessSnapshot,
    driver_paths: &[String],
    notes: &mut Vec<String>,
) -> LeakSnapshot {
    let uptime_days = windows.uptime_seconds as f64 / 86_400.0;
    match pool::read() {
        Ok(tags) => {
            let proc_objects = tags.count("Proc");
            let thread_objects = tags.count("Thre");
            let zombies = (proc_objects - processes.live_processes as i64).max(0);
            LeakSnapshot {
                pool_ok: true,
                pool_error: String::new(),
                proc_objects,
                thread_objects,
                live_processes: processes.live_processes,
                live_threads: processes.live_threads,
                zombies,
                zombies_per_day: if uptime_days >= 0.05 {
                    zombies as f64 / uptime_days
                } else {
                    0.0
                },
                uptime_days,
                lockstep_tags: tags.lockstep(proc_objects, driver_paths),
                largest_tags: tags.largest(15),
            }
        }
        Err(error) => {
            notes.push(error.clone());
            LeakSnapshot {
                pool_ok: false,
                pool_error: error,
                live_processes: processes.live_processes,
                live_threads: processes.live_threads,
                uptime_days,
                ..LeakSnapshot::default()
            }
        }
    }
}

#[cfg(windows)]
fn fs_drivers() -> Vec<DriverFile> {
    let root = std::env::var("windir").unwrap_or_else(|_| r"C:\Windows".into());
    FS_DRIVERS
        .iter()
        .map(|name| {
            let path = std::path::Path::new(&root).join("System32").join("drivers").join(name);
            let meta = std::fs::metadata(&path).ok();
            let version = crate::desktop_app_details::read_file_metadata(&path)
                .version
                .unwrap_or_default();
            DriverFile {
                name: (*name).into(),
                version,
                last_write_unix: meta
                    .as_ref()
                    .and_then(|meta| meta.modified().ok())
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|value| value.as_secs())
                    .unwrap_or(0),
                present: meta.is_some(),
            }
        })
        .collect()
}

#[cfg(windows)]
fn third_party_drivers() -> Vec<ThirdPartyDriver> {
    use windows::Win32::System::ProcessStatus::{
        EnumDeviceDrivers, GetDeviceDriverBaseNameW, GetDeviceDriverFileNameW,
    };

    let mut needed = 0u32;
    unsafe {
        let _ = EnumDeviceDrivers(std::ptr::null_mut(), 0, &mut needed);
    }
    if needed == 0 {
        return Vec::new();
    }
    let count = needed as usize / std::mem::size_of::<*mut core::ffi::c_void>();
    let mut bases = vec![std::ptr::null_mut(); count];
    unsafe {
        if EnumDeviceDrivers(bases.as_mut_ptr(), needed, &mut needed).is_err() {
            return Vec::new();
        }
    }
    let mut drivers = Vec::new();
    for base in bases {
        if base.is_null() {
            continue;
        }
        let mut name = [0u16; 260];
        let mut file = [0u16; 520];
        let name_len = unsafe { GetDeviceDriverBaseNameW(base, &mut name) };
        let file_len = unsafe { GetDeviceDriverFileNameW(base, &mut file) };
        let driver = if name_len > 0 {
            String::from_utf16_lossy(&name[..name_len as usize])
        } else {
            continue;
        };
        let raw = if file_len > 0 {
            String::from_utf16_lossy(&file[..file_len as usize])
        } else {
            String::new()
        };
        let path = normalize_driver_path(&raw);
        let meta = if path.is_empty() {
            crate::desktop_app_details::FileVersionMetadata::default()
        } else {
            crate::desktop_app_details::read_file_metadata(std::path::Path::new(&path))
        };
        let company = meta.company.unwrap_or_else(|| {
            if path.is_empty() {
                "(file not found)".into()
            } else {
                String::new()
            }
        });
        if company.to_ascii_lowercase().contains("microsoft") {
            continue;
        }
        drivers.push(ThirdPartyDriver {
            file: std::path::Path::new(&path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| driver.clone()),
            driver,
            company,
            version: meta.version.unwrap_or_default(),
            path,
        });
    }
    drivers.sort_by(|left, right| {
        left.company
            .to_ascii_lowercase()
            .cmp(&right.company.to_ascii_lowercase())
            .then(left.driver.to_ascii_lowercase().cmp(&right.driver.to_ascii_lowercase()))
    });
    drivers
}

fn normalize_driver_path(raw: &str) -> String {
    let mut path = raw.trim().to_string();
    if let Some(stripped) = path.strip_prefix(r"\??\") {
        path = stripped.to_string();
    }
    let windir = std::env::var("windir").unwrap_or_else(|_| r"C:\Windows".into());
    if let Some(stripped) = path.strip_prefix(r"\SystemRoot\") {
        path = format!(r"{windir}\{stripped}");
    }
    if path.to_ascii_lowercase().starts_with(r"system32\") {
        path = format!(r"{windir}\{path}");
    }
    path
}

fn software_snapshot(processes: &[ProcessRow]) -> SoftwareSnapshot {
    let startup = crate::startup_apps::list()
        .unwrap_or_default()
        .into_iter()
        .filter(|item| item.enabled && !item.is_microsoft)
        .map(|item| StartupRow {
            name: item.name,
            publisher: item.publisher,
            source: source_label(item.source).into(),
            command: item.command,
            trigger: item.trigger,
            enabled: item.enabled,
        })
        .collect();
    let agents = processes
        .iter()
        .filter(|process| is_agent(process))
        .cloned()
        .collect();
    let high_handles = processes
        .iter()
        .filter(|process| process.handles >= 10_000)
        .cloned()
        .collect();
    SoftwareSnapshot {
        startup,
        agents,
        high_handles,
        codex_lines: codex_lines(),
    }
}

fn is_agent(process: &ProcessRow) -> bool {
    let name = process.name.to_ascii_lowercase();
    let command = process.command_line.to_ascii_lowercase();
    AGENT_NAMES.iter().any(|needle| name.contains(needle))
        || command.contains("windows-mxc")
        || command.contains("processcontainer")
}

fn codex_lines() -> Vec<String> {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return Vec::new();
    };
    let path = std::path::Path::new(&home).join(".codex").join("config.toml");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            lower.contains("sandbox") || lower.contains("mxc") || lower.contains("[windows]")
        })
        .map(|line| line.trim_end().to_string())
        .collect()
}

fn findings(snapshot: &SystemSnapshot) -> Vec<Finding> {
    let mut findings = Vec::new();
    if !snapshot.is_admin {
        findings.push(Finding {
            severity: "info".into(),
            title: "Running without administrator rights".into(),
            detail: "Kernel pool tags and some process details are more complete when this app is elevated.".into(),
            next_step: "Restart as administrator, then refresh.".into(),
        });
    }
    if !snapshot.leaks.pool_ok {
        findings.push(Finding {
            severity: "warning".into(),
            title: "Couldn't read process-object leaks".into(),
            detail: snapshot.leaks.pool_error.clone(),
            next_step: "Restart as administrator and open the Leaks tab again.".into(),
        });
    } else if snapshot.leaks.zombies >= 1_000 {
        findings.push(Finding {
            severity: "warning".into(),
            title: "Exited processes are still held by the kernel".into(),
            detail: format!(
                "{} process objects are still outstanding after the program exited. Average since boot: {:.0} per day.",
                snapshot.leaks.zombies, snapshot.leaks.zombies_per_day
            ),
            next_step: "Run the leak test on the Leaks tab, then compare after disabling a suspect driver.".into(),
        });
    }
    if snapshot.memory.commit_percent >= 90.0 {
        findings.push(Finding {
            severity: "warning".into(),
            title: "Commit charge is high".into(),
            detail: format!(
                "Committed memory is {:.0}% of the commit limit.",
                snapshot.memory.commit_percent
            ),
            next_step: "Close unused programs, then check the Speed tab for the largest private-memory processes.".into(),
        });
    }
    if snapshot.memory.installed_bytes > 0
        && snapshot.memory.available_bytes * 10 < snapshot.memory.installed_bytes
    {
        findings.push(Finding {
            severity: "warning".into(),
            title: "Available memory is low".into(),
            detail: "Less than 10% of installed RAM is free.".into(),
            next_step: "Open Processes or the Speed tab and look at the top memory consumers.".into(),
        });
    }
    if snapshot.cpu.percent >= 85.0 {
        findings.push(Finding {
            severity: "warning".into(),
            title: "CPU is busy".into(),
            detail: format!("Processor time is {:.0}%.", snapshot.cpu.percent),
            next_step: "Check the Speed tab for processes using the most CPU.".into(),
        });
    }
    if snapshot.pagefile.disk_queue >= 2.0 || snapshot.pagefile.disk_busy_percent >= 90.0 {
        findings.push(Finding {
            severity: "warning".into(),
            title: "The disk is busy".into(),
            detail: format!(
                "Disk busy {:.0}%, queue {:.1}.",
                snapshot.pagefile.disk_busy_percent, snapshot.pagefile.disk_queue
            ),
            next_step: "Look at Storage Optimizer for large files and at Processes for programs writing a lot.".into(),
        });
    }
    for drive in &snapshot.drives {
        if drive.total > 0 && drive.free * 10 < drive.total {
            findings.push(Finding {
                severity: "warning".into(),
                title: format!("{} is low on free space", drive.letter),
                detail: "Less than 10% of the drive is free.".into(),
                next_step: "Open Storage Optimizer and clear junk or large files.".into(),
            });
        }
    }
    if !snapshot.software.high_handles.is_empty() {
        findings.push(Finding {
            severity: "warning".into(),
            title: "A process is holding a large number of handles".into(),
            detail: format!(
                "{} process(es) have 10,000 or more handles.",
                snapshot.software.high_handles.len()
            ),
            next_step: "Check the Speed tab. A handle leak can slow the whole computer over time.".into(),
        });
    }
    if snapshot.software.startup.len() >= 12 {
        findings.push(Finding {
            severity: "info".into(),
            title: "Many third-party programs start with Windows".into(),
            detail: format!(
                "{} enabled startup items, services, or tasks are not from Microsoft.",
                snapshot.software.startup.len()
            ),
            next_step: "Open Startup Apps and turn off programs you do not need at sign-in.".into(),
        });
    }
    if !snapshot.events.exhaustion.is_empty() {
        findings.push(Finding {
            severity: "warning".into(),
            title: "Windows recorded resource exhaustion".into(),
            detail: format!(
                "{} System event 2004 entries in the last 14 days.",
                snapshot.events.exhaustion.len()
            ),
            next_step: "Open the Events tab and look at memory, handles, and recent drivers.".into(),
        });
    }
    if !snapshot.events.hardware.is_empty() {
        findings.push(Finding {
            severity: "warning".into(),
            title: "Driver or hardware errors are in the System log".into(),
            detail: format!(
                "{} matching warnings or errors in the last 7 days.",
                snapshot.events.hardware.len()
            ),
            next_step: "Open the Events tab and check driver versions.".into(),
        });
    }
    if findings.is_empty() {
        findings.push(Finding {
            severity: "ok".into(),
            title: "No urgent problems stood out".into(),
            detail: "Memory, leaks, disk, and the recent System log look calm on this pass.".into(),
            next_step: "Refresh after a slowdown, or run the leak test if exited processes keep piling up.".into(),
        });
    }
    findings
}

#[cfg(windows)]
fn wide_text(wide: &[u16]) -> String {
    let end = wide.iter().position(|unit| *unit == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}
