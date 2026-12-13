//! OpenAI API key stored in Windows Credential Manager. The key is never returned to the UI.

const TARGET: &str = "ce-desktop-tools/system-optimizer/openai";

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyStatus {
    pub saved: bool,
}

pub fn status() -> Result<KeyStatus, String> {
    Ok(KeyStatus {
        saved: read()?.is_some(),
    })
}

pub fn save(key: &str) -> Result<KeyStatus, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("Enter an OpenAI API key.".into());
    }
    if key.len() > 512 || key.chars().any(|ch| ch.is_control()) {
        return Err("That API key is not valid.".into());
    }
    write(key)?;
    status()
}

pub fn clear() -> Result<KeyStatus, String> {
    delete()?;
    status()
}

pub fn read() -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        read_windows()
    }
    #[cfg(not(windows))]
    {
        Err("Credential Manager is only available on Windows.".into())
    }
}

fn write(key: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        write_windows(key)
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        Err("Credential Manager is only available on Windows.".into())
    }
}

fn delete() -> Result<(), String> {
    #[cfg(windows)]
    {
        delete_windows()
    }
    #[cfg(not(windows))]
    {
        Err("Credential Manager is only available on Windows.".into())
    }
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

#[cfg(windows)]
fn write_windows(key: &str) -> Result<(), String> {
    use windows::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW,
    };
    use windows::core::PWSTR;

    let mut target = wide(TARGET);
    let mut user = wide("openai");
    let mut blob = key.as_bytes().to_vec();
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_mut_ptr()),
        Comment: PWSTR::null(),
        ..Default::default()
    };
    unsafe { CredWriteW(&credential, 0) }.map_err(|error| format!("Couldn't save the API key: {error}"))?;
    Ok(())
}

#[cfg(windows)]
fn read_windows() -> Result<Option<String>, String> {
    use windows::Win32::Foundation::ERROR_NOT_FOUND;
    use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW};
    use windows::core::PCWSTR;

    let target = wide(TARGET);
    let mut raw = std::ptr::null_mut();
    let result = unsafe { CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut raw) };
    if let Err(error) = result {
        if error.code() == ERROR_NOT_FOUND.to_hresult() {
            return Ok(None);
        }
        return Err(format!("Couldn't read the saved API key: {error}"));
    }
    if raw.is_null() {
        return Ok(None);
    }
    let credential = unsafe { &*raw.cast::<CREDENTIALW>() };
    let bytes = if credential.CredentialBlob.is_null() || credential.CredentialBlobSize == 0 {
        Vec::new()
    } else {
        unsafe {
            std::slice::from_raw_parts(credential.CredentialBlob, credential.CredentialBlobSize as usize).to_vec()
        }
    };
    unsafe { CredFree(raw.cast()) };
    let text = String::from_utf8(bytes).map_err(|_| "The saved API key could not be read.".to_string())?;
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

#[cfg(windows)]
fn delete_windows() -> Result<(), String> {
    use windows::Win32::Foundation::ERROR_NOT_FOUND;
    use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};
    use windows::core::PCWSTR;

    let target = wide(TARGET);
    match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Ok(()) => Ok(()),
        Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        Err(error) => Err(format!("Couldn't remove the API key: {error}")),
    }
}
