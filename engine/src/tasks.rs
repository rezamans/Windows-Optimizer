//! What Task Scheduler opens by itself. Windows' own tasks are left out, and nothing here can change them.
use crate::win::{elevated, powershell, system32};
use serde_json::{json, Value};

// Type 0 is an action that opens a program.
const READ: &str = r"$s=New-Object -ComObject Schedule.Service;$s.Connect();$o=[Collections.Generic.List[object]]::new()
function Walk($f){if($f.Path -like '\Microsoft\*' -or $f.Path -eq '\Microsoft'){return}
foreach($t in $f.GetTasks(1)){try{$d=$t.Definition;$x=@($d.Actions|Where-Object{$_.Type -eq 0})[0];$o.Add([ordered]@{path=[string]$t.Path;name=[string]$t.Name;on=[bool]$t.Enabled;running=($t.State -eq 4);maker=[string]$d.RegistrationInfo.Author;about=[string]$d.RegistrationInfo.Description;admin=($d.Principal.RunLevel -eq 1);user=[string]$d.Principal.UserId;file=[string]$x.Path;args=[string]$x.Arguments;last=$(if($t.LastRunTime.Year -gt 2000){$t.LastRunTime.ToString('yyyy-MM-dd HH:mm')}else{''});next=$(if($t.NextRunTime.Year -gt 2000){$t.NextRunTime.ToString('yyyy-MM-dd HH:mm')}else{''});result=[long]$t.LastTaskResult;when=@($d.Triggers|ForEach-Object{[int]$_.Type});often=[bool]@($d.Triggers|Where-Object{$_.Repetition.Interval}).Count})}catch{}}
foreach($c in $f.GetFolders(0)){Walk $c}}
Walk $s.GetFolder('\');ConvertTo-Json -InputObject @($o) -Depth 4 -Compress";

fn when(kinds: &Value, often: bool) -> String {
    let mut v: Vec<&str> = kinds.as_array().into_iter().flatten().filter_map(|k| k.as_i64()).map(|k| match k {
        1 => "Once",
        2 => "Every day",
        3 => "Every week",
        4 | 5 => "Every month",
        6 => "When the PC is idle",
        8 => "When Windows starts",
        9 => "At sign-in",
        11 => "When the PC is locked or unlocked",
        _ => "On an event",
    }).collect();
    v.dedup();
    if v.is_empty() {
        return "Only when a program asks".into();
    }
    format!("{}{}", v.join(", "), if often { ", and repeats" } else { "" })
}
/// Why a task cannot be switched here.
fn lock(t: &Value) -> Option<&'static str> {
    let s = |k: &str| t[k].as_str().unwrap_or_default().to_lowercase();
    let text = format!("{} {} {}", s("path"), s("file"), s("maker"));
    if s("path").starts_with(r"\microsoft\") {
        return Some("Windows");
    }
    if crate::services::guards(&s("name"), &text) {
        return Some("Security");
    }
    if crate::procs::VPN.iter().any(|k| text.contains(k)) {
        return Some("VPN");
    }
    (!safe(t["path"].as_str().unwrap_or_default())).then_some("Not supported")
}
/// PowerShell takes curly quotes for straight ones, so none of them may be in a name.
fn safe(path: &str) -> bool {
    path.starts_with('\\') && path.len() < 400 && !path.contains(['\'', '"', '‘', '’', '‚', '‛', '“', '”', '„', '`', '$']) && !path.chars().any(char::is_control)
}
pub fn list() -> Result<Value, String> {
    let mut v = powershell(READ)?;
    for t in v.as_array_mut().into_iter().flatten() {
        let l = lock(t);
        t["lock"] = json!(l);
        t["when"] = json!(when(&t["when"], t["often"] == true));
        // 0x41300 to 0x4130F are states, such as "has not run yet", and not errors.
        let r = t["result"].as_i64().unwrap_or(0);
        t["failed"] = json!(r != 0 && !(0x41300..=0x4130F).contains(&r));
    }
    Ok(v)
}
fn command(path: &str, on: bool) -> String {
    format!("$s=New-Object -ComObject Schedule.Service;$s.Connect();$t=$s.GetFolder('\\').GetTask('{}');$t.Enabled=${on};if($t.Enabled -ne ${on}){{exit 1}}", path.trim_start_matches('\\'))
}
/// First with the person's own rights. Windows is asked for more only when that is refused.
pub fn set(path: &str, on: bool) -> Result<(), String> {
    let find = || list().map(|l| l.as_array().and_then(|a| a.iter().find(|t| t["path"] == path)).cloned());
    let t = find()?.ok_or("This task is no longer there. Refresh the list")?;
    if let Some(l) = t["lock"].as_str() {
        return Err(format!("Protected: {l}"));
    }
    if t["on"] != on {
        let _ = system32("schtasks.exe", &["/Change", "/TN", path, if on { "/ENABLE" } else { "/DISABLE" }]);
        if !find()?.is_some_and(|t| t["on"] == on) && elevated(&command(path, on))? != 0 {
            return Err("Windows refused this change".into());
        }
    }
    crate::history::add(format!("Turned {} the task {}", if on { "on" } else { "off" }, t["name"].as_str().unwrap_or_default()), vec![]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_name_cannot_carry_a_command_and_windows_tasks_stay() {
        assert!(safe(r"\Maker\Update it (daily) 2") && safe(r"\بروزرسانی"));
        for p in ["", "x", r"\a'b", r"\a’b", "\\a\nb", r"\a$(x)", "\\a\"b"] {
            assert!(!safe(p), "{p}");
        }
        assert_eq!(lock(&json!({ "path": r"\Microsoft\Windows\x" })), Some("Windows"));
        assert_eq!(lock(&json!({ "path": r"\x", "file": r"C:\OpenVPN\a.exe" })), Some("VPN"));
        assert_eq!(lock(&json!({ "path": r"\Maker update", "name": "Maker update", "file": r"C:\Maker\u.exe" })), None);
        assert_eq!(when(&json!([9, 2, 2]), true), "At sign-in, Every day, and repeats");
        assert!(!command(r"\a", true).contains('"'));
    }
    #[test]
    #[ignore = "makes and removes a real task"]
    fn a_real_task_is_turned_off_and_on() {
        let path = r"\wo test task (1)";
        system32("schtasks.exe", &["/Create", "/F", "/TN", path, "/TR", "cmd.exe /c exit", "/SC", "DAILY", "/ST", "03:00"]).unwrap();
        let of = || list().unwrap().as_array().unwrap().iter().find(|t| t["path"] == path).cloned().unwrap();
        let t = of();
        println!("{} tasks, one is {t}", list().unwrap().as_array().unwrap().len());
        assert!(t["on"] == true && t["lock"].is_null() && t["when"] == "Every day" && t["failed"] == false);
        set(path, false).unwrap();
        assert!(of()["on"] == false);
        set(path, true).unwrap();
        assert!(of()["on"] == true);
        if crate::win::is_admin() {
            assert_eq!(elevated(&command(path, false)).unwrap(), 0);
            assert!(of()["on"] == false);
        }
        assert!(list().unwrap().as_array().unwrap().iter().all(|t| !t["path"].as_str().unwrap().starts_with(r"\Microsoft\")));
        system32("schtasks.exe", &["/Delete", "/F", "/TN", path]).unwrap();
        assert!(set(path, true).is_err());
    }
}
