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

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
/// The name ends up inside single quotes, so quotes, line breaks and anything unusual are refused.
pub fn plain(name: &str) -> bool {
    !name.is_empty() && name.len() <= 256 && name.chars().all(|c| c.is_ascii_alphanumeric() || " ._-$()&+@#{}".contains(c))
}
/// Runs Windows' own PowerShell, by full path, after Windows has asked the person.
/// Only modules from Windows' own folder are loaded, so nothing in the person's folders can use the permission.
/// `step` is built only from fixed text, numbers and names that passed `plain`. Returns the Windows error number, 0 when it worked.
pub fn elevated(step: &str) -> Result<u32, String> {
    elevated_for(step, 90)
}
/// The same, for steps that take longer.
pub fn elevated_for(step: &str, seconds: u32) -> Result<u32, String> {
    ask_windows(step, "This makes the one change you just chose, and closes by itself.", seconds)
}
/// The same, for steps that show their own progress and can be stopped by closing the window.
pub fn elevated_shown(step: &str, seconds: u32) -> Result<u32, String> {
    ask_windows(step, "Close this window to stop.", seconds)
}
/// Always in a window: nothing with administrator rights happens out of sight. `about` is fixed text.
fn ask_windows(step: &str, about: &'static str, seconds: u32) -> Result<u32, String> {
    if step.contains(['"', '\n', '\r']) || step.len() > 6000 {
        return Err("This step cannot be passed on safely".into());
    }
    let args = format!("-NoProfile -NonInteractive -Command \"$env:PSModulePath=$PSHOME+'\\Modules';$Host.UI.RawUI.WindowTitle='Windows Optimizer';Write-Host 'Windows Optimizer. {about}';try{{{step};exit 0}}catch{{$e=$_.Exception;while($e.InnerException){{$e=$e.InnerException}};if($e.NativeErrorCode){{exit $e.NativeErrorCode}};exit 1}}\"");
    launch(&windir().join(r"System32\WindowsPowerShell\v1.0\powershell.exe"), &args, true, seconds)?.ok_or("Windows did not report what happened".into())
}
/// Opens one of Windows' own console programs with administrator rights, where the person types.
/// Used for passwords, so that this app never sees one.
pub fn elevated_console(program: &str, args: &str) -> Result<u32, String> {
    console(program, args, true, 600)
}
/// Opens a program the way a double click does, and does not wait for it.
pub fn open_program(file: &std::path::Path, args: &str) -> Result<(), String> {
    launch(file, args, false, 0).map(|_| ())
}
/// Runs one of Windows' own console programs in a window the person can watch and close.
pub fn console(program: &str, args: &str, admin: bool, seconds: u32) -> Result<u32, String> {
    launch(&windir().join("System32").join(program), args, admin, seconds)?.ok_or("Windows did not report what happened".into())
}
/// None means the program was opened and nothing was waited for.
fn launch(file: &std::path::Path, args: &str, admin: bool, seconds: u32) -> Result<Option<u32>, String> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SW_SHOWNORMAL};
    let (verb, dir) = (wide(if admin { "runas" } else { "open" }), file.parent().unwrap_or(file).to_path_buf());
    let (file, args, dir) = (wide(&file.to_string_lossy()), wide(args), wide(&dir.to_string_lossy()));
    // SAFETY: every string ends in zero and outlives the call; the process handle is checked and closed once.
    unsafe {
        let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
        i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOCLOSEPROCESS;
        i.hwnd = GetForegroundWindow();
        i.lpVerb = verb.as_ptr();
        i.lpFile = file.as_ptr();
        i.lpParameters = args.as_ptr();
        i.lpDirectory = dir.as_ptr();
        i.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut i) == 0 {
            return Err(if GetLastError() == ERROR_CANCELLED { "Nothing was changed, because permission was not given".into() } else { "Windows could not open this".into() });
        }
        if i.hProcess.is_null() || seconds == 0 {
            if !i.hProcess.is_null() {
                CloseHandle(i.hProcess);
            }
            return Ok(None);
        }
        let done = WaitForSingleObject(i.hProcess, seconds * 1000) == WAIT_OBJECT_0;
        let mut code = 1;
        let read = GetExitCodeProcess(i.hProcess, &mut code) != 0;
        CloseHandle(i.hProcess);
        if done && read { Ok(Some(code)) } else { Err("This is taking longer than expected. Refresh to see the result".into()) }
    }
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

/// Windows Home has no Local Users and Groups, so the simpler window opens there.
fn manage_users() -> Result<(), String> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let home = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").and_then(|k| k.get_value::<String, _>("EditionID")).is_ok_and(|e| e.starts_with("Core"));
    let sys = windir().join("System32");
    if !home && sys.join("lusrmgr.msc").exists() { open_program(&sys.join("mmc.exe"), "lusrmgr.msc") } else { open_program(&sys.join("netplwiz.exe"), "") }
}
/// Opens the Windows page that makes a change this app leaves to Windows.
pub fn open(page: &str) -> Result<(), String> {
    let arg = match page {
        "updates" => "ms-settings:windowsupdate-optionalupdates".into(),
        "apps" => "ms-settings:appsfeatures".into(),
        "storage" => "ms-settings:storagesense".into(),
        "network" => "ms-settings:network-status".into(),
        "tasks" => return open_program(&windir().join(r"System32\mmc.exe"), "taskschd.msc"),
        "iso" => "https://www.microsoft.com/software-download/windows11".into(),
        "release" => "https://github.com/rezamans/Windows-Optimizer/releases".into(),
        "sysinternals" => "ms-windows-store://pdp/?ProductId=9P7KNL5RWT25".into(),
        "defender" => "windowsdefender:".into(),
        "search" => "ms-settings:cortana-windowssearch".into(),
        "index" => return open_program(&windir().join(r"System32\control.exe"), "srchadmin.dll"),
        "restore" => return open_program(&windir().join(r"System32\rstrui.exe"), ""),
        "drives" => return open_program(&windir().join(r"System32\dfrgui.exe"), ""),
        "users" => return manage_users(),
        "programs" => return open_program(&windir().join(r"System32\control.exe"), "appwiz.cpl"),
        "profiles" => return open_program(&windir().join(r"System32\SystemPropertiesAdvanced.exe"), ""),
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
    fn nothing_can_break_out_of_the_elevated_step() {
        assert!(super::elevated("a\" & calc").is_err() && super::elevated("a\nb").is_err());
    }
    #[test]
    #[ignore = "asks for administrator rights"]
    fn the_elevated_step_loads_only_windows_modules_and_reports_errors() {
        if !super::is_admin() {
            return;
        }
        assert_eq!(super::elevated("if($env:PSModulePath -ne $PSHOME+'\\Modules'){exit 7};if((Get-Command Start-Service).Module.ModuleBase -notlike ($PSHOME+'*')){exit 8}"), Ok(0));
        assert_eq!(super::elevated("exit 5"), Ok(5));
        assert_eq!(super::elevated("Start-Service -Name 'no such service' -ErrorAction Stop"), Ok(1));
    }
    #[test]
    fn an_unclear_policy_locks_the_app() {
        assert!(!super::locked(Ok(0)) && super::locked(Ok(1)));
        assert!(!super::locked(Err(Error::from(ErrorKind::NotFound))));
        assert!(super::locked(Err(Error::from(ErrorKind::InvalidData))));
        assert!(!super::read_only());
    }
}
