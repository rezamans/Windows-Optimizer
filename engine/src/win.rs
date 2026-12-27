//! Small Windows helpers: version check, fixed system programs, message box.
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

const NO_WINDOW: u32 = 0x0800_0000;

/// Asked from Windows itself, because environment variables can be changed by whoever starts the app.
pub fn windir() -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    let mut b = [0u16; 260];
    // SAFETY: the buffer and its true length are passed together.
    let n = unsafe { GetSystemWindowsDirectoryW(b.as_mut_ptr(), b.len() as u32) } as usize;
    if n == 0 || n >= b.len() {
        return PathBuf::from(r"C:\Windows");
    }
    PathBuf::from(std::ffi::OsString::from_wide(&b[..n]))
}

/// A plain path on a drive letter. Never a server, a device or something relative.
pub fn on_this_pc(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() > 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\" && path.encode_utf16().count() < 260
}

/// True when the app was started as administrator.
pub fn is_admin() -> bool {
    // SAFETY: takes no arguments and only reads this process's token.
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

/// An administrator can make the app read-only for everyone on a PC:
/// `HKLM\\Software\\Policies\\WindowsOptimizer`, DWORD `ReadOnly` = 1.
/// A value that is there but cannot be understood also counts as read-only.
pub fn read_only() -> bool {
    use winreg::{enums::*, RegKey};
    let k = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(r"Software\Policies\WindowsOptimizer", KEY_READ | KEY_WOW64_64KEY);
    match k {
        Ok(k) => locked(k.get_value::<u32, _>("ReadOnly")),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}
fn locked(v: std::io::Result<u32>) -> bool {
    match v {
        Ok(n) => n != 0,
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Local time as "2026-01-31 09:05".
pub fn local_time() -> String {
    // SAFETY: the call only fills the zeroed struct it is given.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}

/// Time since 1970.
pub fn unix() -> std::time::Duration {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default()
}

pub fn build_number() -> u32 {
    sysinfo::System::kernel_version().ok().and_then(|v| v.rsplit('.').next().and_then(|b| b.parse().ok())).unwrap_or(0)
}

pub fn is_windows_11() -> bool {
    build_number() >= 22000
}

pub fn message(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    // SAFETY: both strings are null-terminated and outlive the call.
    unsafe { MessageBoxW(std::ptr::null_mut(), w(text).as_ptr(), w("Windows Optimizer").as_ptr(), MB_OK | MB_ICONINFORMATION) };
}

/// Runs a program from System32 by full path, so a same-named file elsewhere is never picked up.
pub fn system32(program: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new(windir().join("System32").join(program))
        .args(args)
        .creation_flags(NO_WINDOW)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let err = String::from_utf8_lossy(&out.stderr);
    Err(match err.lines().find(|l| !l.trim().is_empty()) {
        Some(l) => l.trim().to_string(),
        None => format!("{program} failed ({})", out.status),
    })
}

/// Only constant scripts are ever passed here; nothing from the interface reaches PowerShell.
pub fn powershell(script: &'static str) -> Result<serde_json::Value, String> {
    let full = format!("$ErrorActionPreference='Stop';[Console]::OutputEncoding=[Text.Encoding]::UTF8;{script}");
    let out = system32(r"WindowsPowerShell\v1.0\powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", &full])?;
    let text = String::from_utf8_lossy(&out);
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(serde_json::json!([]));
    }
    serde_json::from_str(text).map_err(|e| format!("Unexpected answer from Windows: {e}"))
}

/// Opens the Windows page that makes a change this app leaves to Windows.
pub fn open(page: &str) -> Result<(), String> {
    let arg = match page {
        "updates" => "ms-settings:windowsupdate-optionalupdates".into(),
        "apps" => "ms-settings:appsfeatures".into(),
        "storage" => "ms-settings:storagesense".into(),
        "network" => "ms-settings:network-status".into(),
        "users" => "ms-settings:otherusers".into(),
        "services" | "events" => windir().join("System32").join(if page == "services" { "services.msc" } else { "eventvwr.msc" }).into_os_string(),
        _ => return Err("Unknown page".into()),
    };
    let arg: std::ffi::OsString = arg;
    Command::new(windir().join("explorer.exe")).arg(arg).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use std::io::{Error, ErrorKind};
    #[test]
    fn an_unclear_policy_locks_the_app() {
        assert!(!super::locked(Ok(0)) && super::locked(Ok(1)));
        assert!(!super::locked(Err(Error::from(ErrorKind::NotFound))));
        assert!(super::locked(Err(Error::from(ErrorKind::InvalidData))));
        assert!(!super::read_only());
    }
}
