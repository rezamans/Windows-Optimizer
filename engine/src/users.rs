//! Accounts and profiles on this PC. Every change asks Windows for permission, is checked again against a fresh
//! list, and names the account by its SID. Passwords are typed into Windows' own window, never into this app.
use crate::win::{elevated, elevated_console, plain};
use serde_json::{json, Value};

fn text(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}
fn yes(v: &Value, k: &str) -> bool {
    v[k] == true
}
/// "S-1-5-21-…-1001" and nothing else, because it becomes part of a command.
fn is_sid(s: &str) -> bool {
    s.len() < 190 && s.strip_prefix("S-1-").is_some_and(|r| r.split('-').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
}
/// Accounts made by Windows itself have a last number below 1000.
fn made_by_windows(sid: &str) -> bool {
    sid.rsplit('-').next().and_then(|n| n.parse::<u64>().ok()).is_none_or(|n| n < 1000)
}
fn steps(u: &Value, admins: usize) -> Vec<&'static str> {
    let (sid, on) = (text(u, "sid"), yes(u, "on"));
    let mut v = vec![];
    // Nobody can lock themselves out here, and one working administrator always stays.
    if yes(u, "me") || !is_sid(&sid) {
        return v;
    }
    let last = yes(u, "admin") && on && admins <= 1;
    let own = made_by_windows(&sid);
    if !own && !yes(u, "online") && plain(&text(u, "name")) {
        v.push("password");
    }
    if on && !last {
        v.push("off");
    }
    if !on && !own {
        v.push("on");
    }
    if !own && !last && !yes(u, "signed") {
        v.push("delete");
    }
    v
}
pub fn with_steps(mut list: Value) -> Value {
    let Some(a) = list.as_array_mut() else { return list };
    let admins = a.iter().filter(|u| yes(u, "admin") && yes(u, "on")).count();
    for u in a {
        let s = steps(u, admins);
        u["steps"] = json!(s);
    }
    list
}
fn removable(p: &Value) -> bool {
    let sid = text(p, "sid");
    is_sid(&sid) && (sid.starts_with("S-1-5-21-") || sid.starts_with("S-1-12-1-")) && !yes(p, "loaded") && !yes(p, "me")
}
pub fn with_removable(mut list: Value) -> Value {
    for p in list.as_array_mut().into_iter().flatten() {
        let r = removable(p);
        p["remove"] = json!(r);
    }
    list
}
fn find(what: &str, sid: &str) -> Result<Value, String> {
    let l = crate::facts::get(what)?;
    l.as_array().and_then(|a| a.iter().find(|x| x["sid"] == sid)).cloned().ok_or("It is no longer there. Refresh the list".into())
}
/// A profile that is on this PC now.
pub fn profile(sid: &str) -> Result<Value, String> {
    if !is_sid(sid) {
        return Err("Unknown profile".into());
    }
    find("profiles", sid)
}
fn worked(code: u32) -> Result<(), String> {
    match code {
        0 => Ok(()),
        1 => Err("Windows refused this change".into()),
        n => Err(std::io::Error::from_raw_os_error(n as i32).to_string()),
    }
}
fn note(what: String) -> Result<(), String> {
    crate::history::add(what, vec![]).map(|_| ())
}
pub fn run(sid: &str, step: &str) -> Result<(), String> {
    if !is_sid(sid) {
        return Err("Unknown account".into());
    }
    let u = find("users", sid)?;
    let name = text(&u, "name");
    if !u["steps"].as_array().is_some_and(|a| a.iter().any(|s| s == step)) {
        return Err("This is not possible for this account now. Refresh the list".into());
    }
    match step {
        "off" => {
            worked(elevated(&format!("Disable-LocalUser -SID '{sid}' -ErrorAction Stop"))?)?;
            note(format!("Turned off the account {name}"))
        }
        "on" => {
            worked(elevated(&format!("Enable-LocalUser -SID '{sid}' -ErrorAction Stop"))?)?;
            note(format!("Turned on the account {name}"))
        }
        "delete" => {
            worked(elevated(&format!("Remove-LocalUser -SID '{sid}' -ErrorAction Stop"))?)?;
            note(format!("Deleted the account {name}"))
        }
        "password" => match elevated_console("net.exe", &format!("user \"{name}\" *"))? {
            0 => note(format!("Set a new password for {name}")),
            _ => Err("The password was not changed. The two entries must match, and it must meet the rules of this PC".into()),
        },
        _ => Err("Unknown step".into()),
    }
}
/// What Windows allows in an account name, and what is safe inside quotes.
fn good_name(n: &str) -> bool {
    plain(n) && n.len() <= 20 && n.trim() == n && !n.ends_with('.') && !n.contains(['+', '@', '%']) && n.chars().any(|c| c.is_ascii_alphanumeric())
}
/// A standard account. Windows asks for its password and makes the profile when it first signs in.
pub fn add(name: &str) -> Result<(), String> {
    if !good_name(name) {
        return Err("Use up to 20 letters, digits, spaces, dots, dashes or underscores".into());
    }
    let there = |l: &Value| l.as_array().is_some_and(|a| a.iter().any(|u| text(u, "name").eq_ignore_ascii_case(name)));
    if there(&crate::facts::get("users")?) {
        return Err("An account with this name already exists".into());
    }
    match elevated_console("net.exe", &format!("user \"{name}\" * /add"))? {
        0 => note(format!("Added the account {name}")),
        _ => Err("The account was not added. The two passwords must match and meet the rules of this PC".into()),
    }
}
fn remove_command(sid: &str) -> String {
    // The same step as Delete in the Windows profile list. Checked once more, in case the person signed in meanwhile.
    format!("$p=Get-CimInstance Win32_UserProfile|Where-Object{{$_.SID -eq '{sid}'}};if(-not $p){{exit 2}};if($p.Special -or [Microsoft.Win32.Registry]::Users.GetSubKeyNames() -contains '{sid}'){{exit 32}};$p|Remove-CimInstance -ErrorAction Stop")
}
/// Removes a profile with all its files. There is no way back.
pub fn remove_profile(sid: &str) -> Result<(), String> {
    if !is_sid(sid) {
        return Err("Unknown profile".into());
    }
    let p = find("profiles", sid)?;
    if !removable(&p) {
        return Err("This profile is in use, so it cannot be removed".into());
    }
    worked(elevated(&remove_command(sid))?)?;
    if find("profiles", sid).is_ok() {
        return Err("Windows did not remove this profile".into());
    }
    note(format!("Removed the profile {}", text(&p, "path")))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn user(rid: u32, on: bool, admin: bool, me: bool) -> Value {
        json!({ "sid": format!("S-1-5-21-1-2-3-{rid}"), "name": "a", "on": on, "admin": admin, "me": me, "online": false, "signed": false })
    }
    #[test]
    fn nobody_is_locked_out() {
        assert!(steps(&user(1001, true, true, true), 2).is_empty());
        assert_eq!(steps(&user(1002, true, true, false), 1), ["password"]);
        assert_eq!(steps(&user(1002, true, true, false), 2), ["password", "off", "delete"]);
        assert_eq!(steps(&user(1003, false, false, false), 1), ["password", "on", "delete"]);
        assert!(steps(&user(500, false, true, false), 1).is_empty());
        let mut u = user(1004, true, false, false);
        u["signed"] = json!(true);
        u["online"] = json!(true);
        assert_eq!(steps(&u, 1), ["off"]);
    }
    #[test]
    fn names_and_sids_cannot_carry_a_command() {
        assert!(is_sid("S-1-5-21-1-2-3-1001"));
        for s in ["", "S-1-", "S-1-5-21-1'", "S-1-5--1", "s-1-5-21-1", "S-1-5-21-1 -or 1"] {
            assert!(!is_sid(s) && run(s, "delete").is_err() && remove_profile(s).is_err(), "{s}");
        }
        assert!(good_name("front desk.2") && good_name("a_b-c"));
        for n in ["", " a", "a\" /delete", "a/b", "a|b", "a%b", "...", "a.", "abcdefghijklmnopqrstu"] {
            assert!(!good_name(n) && add(n).is_err(), "{n}");
        }
    }
    #[test]
    fn a_profile_in_use_stays() {
        let p = |sid: &str, loaded, me| json!({ "sid": sid, "loaded": loaded, "me": me });
        assert!(removable(&p("S-1-5-21-1-2-3-1001", false, false)));
        assert!(!removable(&p("S-1-5-21-1-2-3-1001", true, false)) && !removable(&p("S-1-5-21-1-2-3-1001", false, true)) && !removable(&p("S-1-5-18", false, false)));
    }
    #[test]
    #[ignore = "makes and deletes a real account and profile; needs administrator rights"]
    fn a_real_account_is_turned_off_and_on_and_removed_with_its_profile() {
        use windows_sys::Win32::UI::Shell::CreateProfile;
        if !crate::win::is_admin() {
            return;
        }
        let name = "wo-test-user";
        crate::win::system32("net.exe", &["user", name, "Tmp-9x!Kq27-zz", "/add"]).unwrap();
        let of = || crate::facts::get("users").unwrap().as_array().unwrap().iter().find(|u| u["name"] == name).cloned();
        let u = of().unwrap();
        let sid = text(&u, "sid");
        assert!(yes(&u, "on") && !yes(&u, "admin"), "{u}");
        assert!(run(&sid, "on").is_err());
        run(&sid, "off").unwrap();
        assert!(!yes(&of().unwrap(), "on"));
        run(&sid, "on").unwrap();
        assert!(yes(&of().unwrap(), "on"));
        let (s, n, mut b) = (crate::win::wide(&sid), crate::win::wide(name), [0u16; 260]);
        // SAFETY: both strings end in zero and the buffer is passed with its true length.
        assert_eq!(unsafe { CreateProfile(s.as_ptr(), n.as_ptr(), b.as_mut_ptr(), 260) }, 0);
        let path = text(&find("profiles", &sid).unwrap(), "path");
        assert!(std::path::Path::new(&path).exists());
        std::fs::write(std::path::Path::new(&path).join("note.txt"), "keep me").unwrap();
        let to = std::env::temp_dir().join("wo-profile-backup");
        std::fs::create_dir_all(&to).unwrap();
        let d = json!(crate::backup::run(&sid, &to.to_string_lossy()).unwrap());
        assert_eq!((std::fs::read_to_string(std::path::Path::new(&text(&d, "path")).join("note.txt")).unwrap().as_str(), &d["failed"]), ("keep me", &json!(0)), "{d}");
        println!("backup: {d}");
        run(&sid, "delete").unwrap();
        assert!(of().is_none());
        let p = find("profiles", &sid).unwrap();
        assert!(!yes(&p, "account") && yes(&p, "remove"), "{p}");
        remove_profile(&sid).unwrap();
        assert!(!std::path::Path::new(&path).exists() && find("profiles", &sid).is_err());
        let me = crate::facts::get("users").unwrap().as_array().unwrap().iter().find(|u| yes(u, "me")).cloned().unwrap();
        assert!(run(&text(&me, "sid"), "off").is_err());
    }
}
