//! Playback and recording devices, and the per-app sessions on each playback device.
//!
//! Volumes live in Windows. This module only reads and writes the current endpoint
//! and session levels.

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundMixerState {
    pub devices: Vec<SoundDevice>,
    pub sessions: Vec<SoundSession>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundDevice {
    pub id: String,
    pub name: String,
    pub flow: String,
    pub peak: Option<f32>,
    pub volume: u8,
    pub muted: bool,
    #[serde(rename = "default")]
    pub is_default: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundSession {
    pub id: String,
    pub device_id: String,
    pub device_name: String,
    pub name: String,
    pub path: String,
    pub pid: u32,
    pub volume: u8,
    pub muted: bool,
    pub peak: u8,
    pub active: bool,
}

pub fn state() -> Result<SoundMixerState, String> {
    #[cfg(windows)]
    {
        Ok(crate::processes::with_com(collect)??)
    }
    #[cfg(not(windows))]
    {
        Err("Sound Mixer only works on Windows.".into())
    }
}

pub fn set_volume(
    kind: &str,
    device_id: &str,
    session_id: &str,
    volume: u32,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let level = scalar(volume);
        Ok(crate::processes::with_com(|| {
            apply_volume(kind, device_id, session_id, level)
        })??)
    }
    #[cfg(not(windows))]
    {
        let _ = (kind, device_id, session_id, volume);
        Err("Sound Mixer only works on Windows.".into())
    }
}

pub fn set_mute(kind: &str, device_id: &str, session_id: &str, muted: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        Ok(crate::processes::with_com(|| {
            apply_mute(kind, device_id, session_id, muted)
        })??)
    }
    #[cfg(not(windows))]
    {
        let _ = (kind, device_id, session_id, muted);
        Err("Sound Mixer only works on Windows.".into())
    }
}

pub fn set_default(device_id: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let device_id = device_id.to_string();
        Ok(crate::processes::with_com(|| apply_default(&device_id))??)
    }
    #[cfg(not(windows))]
    {
        let _ = device_id;
        Err("Sound Mixer only works on Windows.".into())
    }
}

fn percent(level: f32) -> u8 {
    if !level.is_finite() {
        return 0;
    }
    (level.clamp(0.0, 1.0) * 100.0).round() as u8
}

fn scalar(volume: u32) -> f32 {
    (volume.min(100) as f32) / 100.0
}

/// Prefer a real display name. Otherwise use the executable file name.
fn session_label(display: &str, path: &str, pid: u32, system: bool) -> String {
    let display = display.trim();
    if !display.is_empty() && !display.starts_with('@') {
        return display.to_string();
    }
    if system {
        return "System sounds".into();
    }
    let file = std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .trim();
    if !file.is_empty() {
        return file.to_string();
    }
    if pid != 0 {
        return format!("PID {pid}");
    }
    "Unknown app".into()
}

#[cfg(windows)]
fn collect() -> Result<SoundMixerState, String> {
    let enumerator = enumerator()?;
    let default_render = default_id(&enumerator, windows::Win32::Media::Audio::eRender);
    let default_capture = default_id(&enumerator, windows::Win32::Media::Audio::eCapture);
    let mut devices = read_flow(
        &enumerator,
        windows::Win32::Media::Audio::eRender,
        "render",
        default_render.as_deref(),
    )?;
    devices.extend(read_flow(
        &enumerator,
        windows::Win32::Media::Audio::eCapture,
        "capture",
        default_capture.as_deref(),
    )?);
    let mut sessions = Vec::new();
    for device in devices.iter().filter(|device| device.flow == "render") {
        if let Ok(found) = read_sessions(&enumerator, &device.id, &device.name) {
            sessions.extend(found);
        }
    }
    devices.sort_by(|left, right| {
        flow_order(&left.flow)
            .cmp(&flow_order(&right.flow))
            .then_with(|| right.is_default.cmp(&left.is_default))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
    sessions.sort_by(|left, right| {
        left.device_name
            .to_lowercase()
            .cmp(&right.device_name.to_lowercase())
            .then_with(|| left.device_id.cmp(&right.device_id))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(SoundMixerState { devices, sessions })
}

#[cfg(windows)]
fn flow_order(flow: &str) -> u8 {
    if flow == "render" { 0 } else { 1 }
}

#[cfg(windows)]
fn apply_volume(kind: &str, device_id: &str, session_id: &str, level: f32) -> Result<(), String> {
    match kind {
        "device" => {
            let volume = endpoint_volume(device_id)?;
            unsafe { volume.SetMasterVolumeLevelScalar(level, std::ptr::null()) }
                .map_err(|error| format!("Couldn't change that device's volume: {error}"))
        }
        "session" => {
            let volume = session_volume(device_id, session_id)?;
            unsafe { volume.SetMasterVolume(level, std::ptr::null()) }
                .map_err(|error| format!("Couldn't change that app's volume: {error}"))
        }
        _ => Err("Unknown volume target.".into()),
    }
}

#[cfg(windows)]
fn apply_mute(kind: &str, device_id: &str, session_id: &str, muted: bool) -> Result<(), String> {
    match kind {
        "device" => {
            let volume = endpoint_volume(device_id)?;
            unsafe { volume.SetMute(muted, std::ptr::null()) }
                .map_err(|error| format!("Couldn't mute that device: {error}"))
        }
        "session" => {
            let volume = session_volume(device_id, session_id)?;
            unsafe { volume.SetMute(muted, std::ptr::null()) }
                .map_err(|error| format!("Couldn't mute that app: {error}"))
        }
        _ => Err("Unknown mute target.".into()),
    }
}

#[cfg(windows)]
fn apply_default(device_id: &str) -> Result<(), String> {
    use windows::Win32::Media::Audio::{eCommunications, eConsole, eMultimedia};
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::core::PCWSTR;

    let trimmed = device_id.trim();
    if trimmed.is_empty() {
        return Err("Choose a device first.".into());
    }
    let config: IPolicyConfig =
        unsafe { CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) }
            .map_err(|error| format!("Couldn't change the default device: {error}"))?;
    let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
    let id = PCWSTR(wide.as_ptr());
    for role in [eConsole, eMultimedia, eCommunications] {
        let result = unsafe { config.set_default_endpoint(id, role) };
        if result.is_err() {
            return Err(format!("Couldn't change the default device: {result}"));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn enumerator() -> Result<windows::Win32::Media::Audio::IMMDeviceEnumerator, String> {
    use windows::Win32::Media::Audio::MMDeviceEnumerator;
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
        .map_err(|error| format!("Couldn't open Windows audio: {error}"))
}

#[cfg(windows)]
fn default_id(
    enumerator: &windows::Win32::Media::Audio::IMMDeviceEnumerator,
    flow: windows::Win32::Media::Audio::EDataFlow,
) -> Option<String> {
    use windows::Win32::Media::Audio::eConsole;

    let device = unsafe { enumerator.GetDefaultAudioEndpoint(flow, eConsole) }.ok()?;
    endpoint_id(&device).ok()
}

#[cfg(windows)]
fn read_flow(
    enumerator: &windows::Win32::Media::Audio::IMMDeviceEnumerator,
    flow: windows::Win32::Media::Audio::EDataFlow,
    flow_name: &str,
    default_id: Option<&str>,
) -> Result<Vec<SoundDevice>, String> {
    use windows::Win32::Media::Audio::DEVICE_STATE_ACTIVE;
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::System::Com::CLSCTX_ALL;

    let collection = unsafe { enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }
        .map_err(|error| format!("Couldn't list sound devices: {error}"))?;
    let count = unsafe { collection.GetCount() }
        .map_err(|error| format!("Couldn't list sound devices: {error}"))?;
    let mut devices = Vec::new();
    for index in 0..count {
        let Ok(device) = (unsafe { collection.Item(index) }) else {
            continue;
        };
        let Ok(id) = endpoint_id(&device) else {
            continue;
        };
        let Ok(volume) = activate_volume(&device) else {
            continue;
        };
        let level = unsafe { volume.GetMasterVolumeLevelScalar() }.unwrap_or(0.0);
        let muted = mute_flag(unsafe { volume.GetMute() });
        devices.push(SoundDevice {
            peak: if flow_name == "capture" {
                unsafe { device.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None) }
                    .and_then(|meter| unsafe { meter.GetPeakValue() })
                    .ok()
            } else {
                None
            },
            name: endpoint_name(&device).unwrap_or_else(|| id.clone()),
            is_default: default_id.is_some_and(|chosen| chosen == id),
            id,
            flow: flow_name.to_string(),
            volume: percent(level),
            muted,
        });
    }
    Ok(devices)
}

#[cfg(windows)]
fn read_sessions(
    enumerator: &windows::Win32::Media::Audio::IMMDeviceEnumerator,
    device_id: &str,
    device_name: &str,
) -> Result<Vec<SoundSession>, String> {
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        AudioSessionStateActive, AudioSessionStateExpired, IAudioSessionControl2,
        IAudioSessionManager2, ISimpleAudioVolume,
    };
    use windows::core::Interface;

    let device = open_device(enumerator, device_id)?;
    let manager: IAudioSessionManager2 =
        unsafe { device.Activate(windows::Win32::System::Com::CLSCTX_ALL, None) }
            .map_err(|error| format!("Couldn't list app sounds: {error}"))?;
    let list = unsafe { manager.GetSessionEnumerator() }
        .map_err(|error| format!("Couldn't list app sounds: {error}"))?;
    let count = unsafe { list.GetCount() }.unwrap_or(0);
    let mut sessions = Vec::new();
    for index in 0..count {
        let Ok(control) = (unsafe { list.GetSession(index) }) else {
            continue;
        };
        let state = unsafe { control.GetState() }.unwrap_or(AudioSessionStateExpired);
        if state == AudioSessionStateExpired {
            continue;
        }
        let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let Ok(simple) = control.cast::<ISimpleAudioVolume>() else {
            continue;
        };
        let (pid, system) = process_of(&control2);
        let display = resolve_text(&take_pwstr(unsafe { control.GetDisplayName() }.ok()));
        let path = if system {
            String::new()
        } else {
            process_path(pid)
        };
        let id = take_pwstr(unsafe { control2.GetSessionInstanceIdentifier() }.ok());
        let id = if id.is_empty() {
            format!("{device_id}:{index}")
        } else {
            id
        };
        let peak = control
            .cast::<IAudioMeterInformation>()
            .ok()
            .and_then(|meter| unsafe { meter.GetPeakValue() }.ok())
            .map(percent)
            .unwrap_or(0);
        sessions.push(SoundSession {
            id,
            device_id: device_id.to_string(),
            device_name: device_name.to_string(),
            name: session_label(&display, &path, pid, system),
            path,
            pid,
            volume: percent(unsafe { simple.GetMasterVolume() }.unwrap_or(0.0)),
            muted: mute_flag(unsafe { simple.GetMute() }),
            peak,
            active: state == AudioSessionStateActive,
        });
    }
    Ok(sessions)
}

#[cfg(windows)]
fn process_of(control: &windows::Win32::Media::Audio::IAudioSessionControl2) -> (u32, bool) {
    match unsafe { control.GetProcessId() } {
        Ok(0) => (0, true),
        Ok(pid) => (pid, false),
        Err(error) => {
            // AUDCLNT_S_NO_SINGLE_PROCESS: the System Sounds session.
            let system = error.code().0 as u32 == 0x0889_000D;
            (0, system)
        }
    }
}

#[cfg(windows)]
fn endpoint_volume(
    device_id: &str,
) -> Result<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume, String> {
    let enumerator = enumerator()?;
    let device = open_device(&enumerator, device_id)?;
    activate_volume(&device).map_err(|error| format!("Couldn't open that device: {error}"))
}

#[cfg(windows)]
fn activate_volume(
    device: &windows::Win32::Media::Audio::IMMDevice,
) -> windows::core::Result<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume> {
    use windows::Win32::System::Com::CLSCTX_ALL;

    unsafe { device.Activate(CLSCTX_ALL, None) }
}

#[cfg(windows)]
fn session_volume(
    device_id: &str,
    session_id: &str,
) -> Result<windows::Win32::Media::Audio::ISimpleAudioVolume, String> {
    use windows::Win32::Media::Audio::{
        IAudioSessionControl2, IAudioSessionManager2, ISimpleAudioVolume,
    };
    use windows::Win32::System::Com::CLSCTX_ALL;
    use windows::core::Interface;

    let enumerator = enumerator()?;
    let device = open_device(&enumerator, device_id)?;
    let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|error| format!("Couldn't open that app's sound: {error}"))?;
    let list = unsafe { manager.GetSessionEnumerator() }
        .map_err(|error| format!("Couldn't open that app's sound: {error}"))?;
    let count = unsafe { list.GetCount() }.unwrap_or(0);
    for index in 0..count {
        let Ok(control) = (unsafe { list.GetSession(index) }) else {
            continue;
        };
        let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let id = take_pwstr(unsafe { control2.GetSessionInstanceIdentifier() }.ok());
        let id = if id.is_empty() {
            format!("{device_id}:{index}")
        } else {
            id
        };
        if id == session_id {
            return control
                .cast::<ISimpleAudioVolume>()
                .map_err(|error| format!("Couldn't open that app's sound: {error}"));
        }
    }
    Err("That app is no longer playing sound.".into())
}

#[cfg(windows)]
fn open_device(
    enumerator: &windows::Win32::Media::Audio::IMMDeviceEnumerator,
    device_id: &str,
) -> Result<windows::Win32::Media::Audio::IMMDevice, String> {
    use windows::core::PCWSTR;

    let trimmed = device_id.trim();
    if trimmed.is_empty() {
        return Err("Choose a device first.".into());
    }
    let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr())) }
        .map_err(|_| "That device is no longer available.".to_string())
}

#[cfg(windows)]
fn endpoint_id(device: &windows::Win32::Media::Audio::IMMDevice) -> Result<String, String> {
    let id =
        unsafe { device.GetId() }.map_err(|error| format!("Couldn't read a device id: {error}"))?;
    let text = take_pwstr(Some(id));
    if text.is_empty() {
        Err("Windows returned a device with no id.".into())
    } else {
        Ok(text)
    }
}

#[cfg(windows)]
fn endpoint_name(device: &windows::Win32::Media::Audio::IMMDevice) -> Option<String> {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::STGM_READ;
    use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

    const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };

    let store: IPropertyStore = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    let mut value = unsafe { store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME) }.ok()?;
    let text = prop_string(&value);
    unsafe {
        let _ = PropVariantClear(&mut value);
    }
    text
}

#[cfg(windows)]
fn prop_string(
    value: &windows::Win32::System::Com::StructuredStorage::PROPVARIANT,
) -> Option<String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;

    let wide = unsafe { PropVariantToStringAlloc(value) }.ok()?;
    let text = unsafe { wide.to_string() }.ok()?;
    unsafe { CoTaskMemFree(Some(wide.as_ptr().cast())) };
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

#[cfg(windows)]
fn resolve_text(text: &str) -> String {
    let text = text.trim();
    if !text.starts_with('@') {
        return text.to_string();
    }
    use windows::Win32::UI::Shell::SHLoadIndirectString;
    use windows::core::PCWSTR;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buffer = vec![0u16; 512];
    if unsafe { SHLoadIndirectString(PCWSTR(wide.as_ptr()), &mut buffer, None) }.is_err() {
        return String::new();
    }
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end]).trim().to_string()
}

#[cfg(windows)]
fn process_path(pid: u32) -> String {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;

    if pid == 0 {
        return String::new();
    }
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let queried = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        if queried.is_err() {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..length as usize])
    }
}

#[cfg(windows)]
fn take_pwstr(value: Option<windows::core::PWSTR>) -> String {
    use windows::Win32::System::Com::CoTaskMemFree;

    let Some(value) = value else {
        return String::new();
    };
    if value.is_null() {
        return String::new();
    }
    let text = unsafe { value.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(value.as_ptr().cast())) };
    text
}

#[cfg(windows)]
fn mute_flag(value: windows::core::Result<windows::core::BOOL>) -> bool {
    value.ok().is_some_and(|muted| muted.as_bool())
}

/// Undocumented policy client Windows itself uses to change the default endpoint.
/// `SetDefaultEndpoint` is the 11th method on this interface.
#[cfg(windows)]
#[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: windows::core::IUnknown {
    unsafe fn get_mix_format(&self) -> windows::core::HRESULT;
    unsafe fn get_device_format(&self) -> windows::core::HRESULT;
    unsafe fn reset_device_format(&self) -> windows::core::HRESULT;
    unsafe fn set_device_format(&self) -> windows::core::HRESULT;
    unsafe fn get_processing_period(&self) -> windows::core::HRESULT;
    unsafe fn set_processing_period(&self) -> windows::core::HRESULT;
    unsafe fn get_share_mode(&self) -> windows::core::HRESULT;
    unsafe fn set_share_mode(&self) -> windows::core::HRESULT;
    unsafe fn get_property_value(&self) -> windows::core::HRESULT;
    unsafe fn set_property_value(&self) -> windows::core::HRESULT;
    unsafe fn set_default_endpoint(
        &self,
        device_id: windows::core::PCWSTR,
        role: windows::Win32::Media::Audio::ERole,
    ) -> windows::core::HRESULT;
}

#[cfg(windows)]
const POLICY_CONFIG_CLIENT: windows::core::GUID =
    windows::core::GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_percent_clamps() {
        assert_eq!(percent(0.0), 0);
        assert_eq!(percent(1.0), 100);
        assert_eq!(percent(0.504), 50);
        assert_eq!(percent(0.505), 51);
        assert_eq!(percent(2.0), 100);
        assert_eq!(percent(f32::NAN), 0);
        assert_eq!(scalar(0), 0.0);
        assert_eq!(scalar(100), 1.0);
        assert_eq!(scalar(250), 1.0);
    }

    #[test]
    fn session_names_prefer_a_real_display_name() {
        assert_eq!(
            session_label("Spotify", r"C:\Apps\Spotify.exe", 10, false),
            "Spotify"
        );
        assert_eq!(
            session_label(
                "",
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                4,
                false
            ),
            "chrome.exe"
        );
        assert_eq!(
            session_label("@%SystemRoot%\\System32\\AudioSrv.Dll,-202", "", 0, true),
            "System sounds"
        );
        assert_eq!(session_label("", "", 440, false), "PID 440");
        assert_eq!(session_label("  ", "", 0, false), "Unknown app");
    }

    /// Talks to the real Windows audio engine. Writing the current level back must not change it.
    #[test]
    #[cfg(windows)]
    fn windows_mixer_reads_and_writes_current_levels() {
        let loaded = state().expect("read sound mixer");
        let Some(device) = loaded.devices.iter().find(|device| device.is_default) else {
            return;
        };
        let id = device.id.clone();
        set_volume("device", &id, "", u32::from(device.volume)).expect("device volume");
        set_mute("device", &id, "", device.muted).expect("device mute");
        set_default(&id).expect("default device");
        if let Some(session) = loaded.sessions.first() {
            set_volume(
                "session",
                &session.device_id,
                &session.id,
                u32::from(session.volume),
            )
            .expect("app volume");
            set_mute("session", &session.device_id, &session.id, session.muted).expect("app mute");
        }
        let again = state().expect("reread");
        assert!(
            again
                .devices
                .iter()
                .any(|device| device.is_default && device.id == id),
            "default device changed"
        );
    }
}
