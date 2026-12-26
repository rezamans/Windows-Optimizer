//! Small Windows helpers: version check, fixed system programs, message box.
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

const NO_WINDOW: u32 = 0x0800_0000;

pub fn windir() -> PathBuf {
    std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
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

pub fn open_optional_updates() -> Result<(), String> {
    Command::new(windir().join("explorer.exe")).arg("ms-settings:windowsupdate-optionalupdates").spawn().map(|_| ()).map_err(|e| e.to_string())
}
