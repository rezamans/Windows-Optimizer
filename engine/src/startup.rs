//! Apps that open at sign-in. Uses the same on/off record as Task Manager; entries are never deleted.
use serde::Serialize;
use std::path::PathBuf;
use winreg::enums::*;
use winreg::{RegKey, RegValue, HKEY};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

#[derive(Serialize, Debug)]
pub struct Item {
    pub id: String,
    name: String,
    /// What it runs.
    cmd: String,
    /// Memory in use right now, if it is running.
    mb: Option<f64>,
    pub on: bool,
    lock: Option<&'static str>,
    /// Opens for everyone on this PC, so Windows asks for permission before a change.
    all: bool,
}

fn approved(hive: HKEY, sub: &str, name: &str) -> bool {
    let v = RegKey::predef(hive).open_subkey(format!(r"{APPROVED}\{sub}")).and_then(|k| k.get_raw_value(name));
    v.map_or(true, |v| v.bytes.first().is_none_or(|b| b & 1 == 0))
}
/// The program path inside a startup command line.
fn exe_of(cmd: &str) -> String {
    let c = cmd.trim();
    let p = if let Some(r) = c.strip_prefix('"') {
        r.split('"').next().unwrap_or(r)
    } else {
        match c.to_ascii_lowercase().find(".exe") {
            Some(i) => &c[..i + 4],
            None => c,
        }
    };
    p.to_string()
}

pub fn list() -> Result<Vec<Item>, String> {
    let mem = crate::procs::memory_by_path()?;
    let mut out = vec![];
    let mut add = |hive, sub: &str, name: String, cmd: String, prefix: &str| {
        let used = mem.get(&exe_of(&cmd).to_lowercase()).copied();
        let guard = crate::services::guards(&name, &cmd);
        out.push(Item { id: format!("{prefix}|{name}"), on: approved(hive, sub, &name), name, cmd, mb: used, lock: guard.then_some("Security"), all: hive == HKEY_LOCAL_MACHINE });
    };
    for (hive, path, sub, prefix) in [(HKEY_CURRENT_USER, RUN, "Run", "run"), (HKEY_LOCAL_MACHINE, RUN, "Run", "all"), (HKEY_LOCAL_MACHINE, RUN32, "Run32", "all32")] {
        if let Ok(k) = RegKey::predef(hive).open_subkey(path) {
            for (name, _) in k.enum_values().flatten() {
                if let (false, Ok(cmd)) = (name.is_empty(), k.get_value::<String, _>(&name)) {
                    add(hive, sub, name, cmd, prefix);
                }
            }
        }
    }
    for (hive, var, prefix) in [(HKEY_CURRENT_USER, "APPDATA", "folder"), (HKEY_LOCAL_MACHINE, "ProgramData", "allfolder")] {
        let Some(base) = std::env::var_os(var) else { continue };
        let dir = PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.eq_ignore_ascii_case("desktop.ini") {
                add(hive, "StartupFolder", name, e.path().to_string_lossy().into_owned(), prefix);
            }
        }
    }
    Ok(out)
}

/// Every program name inside a command line, because some apps open through a small starter.
fn programs(cmd: &str) -> Vec<String> {
    cmd.to_lowercase().split(['\\', '/', '"', ' ', '=']).filter_map(|t| t.strip_suffix(".exe")).filter(|t| !t.is_empty()).map(str::to_string).collect()
}
/// Programs that open at sign-in, in small letters and without ".exe".
pub fn opened() -> Vec<String> {
    list().unwrap_or_default().iter().filter(|i| i.on).flat_map(|i| programs(&i.cmd)).collect()
}

fn for_everyone(sub: &str, name: &str, bytes: &[u8]) -> String {
    let b = bytes.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
    format!(r"[Microsoft.Win32.Registry]::SetValue('HKEY_LOCAL_MACHINE\{APPROVED}\{sub}','{name}',[byte[]]({b}),[Microsoft.Win32.RegistryValueKind]::Binary)")
}
pub fn set(id: &str, on: bool) -> Result<(), String> {
    let item = list()?.into_iter().find(|i| i.id == id).ok_or("This startup app is no longer there")?;
    if let Some(l) = item.lock {
        return Err(format!("Protected: {l}"));
    }
    let sub = match id.split('|').next() {
        Some("run" | "all") => "Run",
        Some("all32") => "Run32",
        Some("folder" | "allfolder") => "StartupFolder",
        _ => return Err("Unknown kind of startup app".into()),
    };
    let mut bytes = vec![0u8; 12];
    bytes[0] = 2;
    if !on {
        bytes[0] = 3;
        // Windows keeps the switch-off time as a FILETIME.
        let ft = (crate::win::unix().as_secs() + 11_644_473_600) * 10_000_000;
        bytes[4..].copy_from_slice(&ft.to_le_bytes());
    }
    if item.all {
        if !crate::win::plain(&item.name) {
            return Err("This one has to be changed in Task Manager".into());
        }
        crate::win::elevated(&for_everyone(sub, &item.name, &bytes))?;
        if approved(HKEY_LOCAL_MACHINE, sub, &item.name) != on {
            return Err("Windows did not save this change".into());
        }
        return crate::history::add(format!("{} {} at sign-in, for all users", item.name, if on { "will open" } else { "will not open" }), vec![]).map(|_| ());
    }
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(format!(r"{APPROVED}\{sub}")).map_err(|e| e.to_string())?;
    k.set_raw_value(&item.name, &RegValue { vtype: REG_BINARY, bytes: bytes.into() }).map_err(|e| e.to_string())?;
    crate::history::add(format!("{} {} at sign-in", item.name, if on { "will open" } else { "will not open" }), vec![])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_app_behind_a_starter() {
        assert_eq!(super::programs(r#""C:\A b\Update.exe" --processStart "Slack.exe" --x"#), ["update", "slack"]);
        assert!(super::programs(r"C:\a\run.cmd").is_empty());
    }
    #[test]
    fn reads_the_program_path() {
        assert_eq!(exe_of(r#""C:\A b\c.exe" --x"#), r"C:\A b\c.exe");
        assert_eq!(exe_of(r"C:\A b\c.EXE /tray"), r"C:\A b\c.EXE");
    }
    #[test]
    fn switches_off_and_on() {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN).unwrap();
        k.set_value("wo-test", &r"C:\none\wo.exe").unwrap();
        let on = || list().unwrap().into_iter().find(|i| i.id == "run|wo-test").unwrap().on;
        assert!(on());
        set("run|wo-test", false).unwrap();
        assert!(!on());
        set("run|wo-test", true).unwrap();
        assert!(on());
        k.delete_value("wo-test").unwrap();
        let _ = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(format!(r"{APPROVED}\Run"), KEY_WRITE).unwrap().delete_value("wo-test");
        assert!(set("run|wo-test", false).is_err());
    }
    #[test]
    #[ignore = "writes a test entry for all users; needs administrator rights"]
    fn switches_an_entry_for_all_users() {
        if !crate::win::is_admin() {
            return;
        }
        let (k, _) = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(RUN).unwrap();
        k.set_value("wo-test-all", &r"C:\none\wo.exe").unwrap();
        let on = || list().unwrap().into_iter().find(|i| i.id == "all|wo-test-all").unwrap().on;
        for want in [false, true] {
            set("all|wo-test-all", want).unwrap();
            assert_eq!(on(), want);
        }
        k.delete_value("wo-test-all").unwrap();
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(format!(r"{APPROVED}\Run"), KEY_WRITE).unwrap().delete_value("wo-test-all").unwrap();
    }
}
