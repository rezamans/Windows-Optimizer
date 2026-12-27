//! Starting and restarting a Windows service. The app has no rights to do this itself: Windows asks the
//! person each time, and only that one step runs with administrator rights.
use windows_sys::Win32::System::Services::*;
use serde_json::{json, Value};
use crate::win::{elevated, plain, wide};

/// Parts of Windows that guard the PC, whatever they are called in the person's language.
const GUARDS: &[&str] = &["windefend", "wdnissvc", "sense", "mpssvc", "bfe", "wscsvc", "securityhealthservice", "webthreatdefsvc"];
const KINDS: &[&str] = &["defender", "antivirus", "anti-virus", "endpoint", "security", "firewall", "threat"];

struct Handle(SC_HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: only made from a handle that was checked, and closed only here.
        unsafe { CloseServiceHandle(self.0) };
    }
}
struct State {
    now: u32,
    can_stop: bool,
    disabled: bool,
    text: String,
}
/// Asks Windows itself, so nothing depends on what the interface sent.
fn state(name: &str) -> Result<State, String> {
    let gone = || "Windows does not know this service".to_string();
    // SAFETY: handles are checked and closed by `Handle`; buffers are as large as stated and outlive the calls.
    unsafe {
        let m = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if m.is_null() {
            return Err("The list of services could not be opened".into());
        }
        let m = Handle(m);
        let s = OpenServiceW(m.0, wide(name).as_ptr(), SERVICE_QUERY_STATUS | SERVICE_QUERY_CONFIG);
        if s.is_null() {
            return Err(gone());
        }
        let s = Handle(s);
        let mut p: SERVICE_STATUS_PROCESS = std::mem::zeroed();
        let mut need = 0;
        if QueryServiceStatusEx(s.0, SC_STATUS_PROCESS_INFO, (&raw mut p).cast(), size_of::<SERVICE_STATUS_PROCESS>() as u32, &mut need) == 0 {
            return Err(gone());
        }
        // 8 KB is the most Windows ever returns here.
        let mut b = [0u64; 1024];
        if QueryServiceConfigW(s.0, b.as_mut_ptr().cast(), 8192, &mut need) == 0 {
            return Err(gone());
        }
        let c = &*b.as_ptr().cast::<QUERY_SERVICE_CONFIGW>();
        let read = |t: *const u16| if t.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(t, (0..4096).take_while(|&i| *t.add(i) != 0).count())) };
        Ok(State { now: p.dwCurrentState, can_stop: p.dwControlsAccepted & SERVICE_ACCEPT_STOP != 0, disabled: c.dwStartType == SERVICE_DISABLED, text: format!("{} {}", read(c.lpDisplayName), read(c.lpBinaryPathName)) })
    }
}
pub fn guards(name: &str, text: &str) -> bool {
    let (name, text) = (name.to_lowercase(), text.to_lowercase());
    GUARDS.contains(&name.as_str()) || KINDS.iter().any(|k| name.contains(k) || text.contains(k))
}
/// What may be done now: "start", "restart", or the reason why nothing is offered.
fn offer(name: &str, running: bool, can_stop: bool, disabled: bool, text: &str) -> &'static str {
    match (running, disabled) {
        (false, true) => "Turned off",
        (false, false) => "start",
        _ if guards(name, text) => "Security",
        _ if !can_stop => "Windows",
        _ => "restart",
    }
}
/// Adds the possible step to each service of the list.
pub fn with_offers(mut list: Value) -> Value {
    for s in list.as_array_mut().into_iter().flatten() {
        let t = |k: &str| s[k].as_str().unwrap_or_default().to_string();
        let o = offer(&t("name"), s["running"] == true, s["stop"] == true, s["start"] == "Disabled", &format!("{} {}", t("title"), t("path")));
        if let Some(m) = s.as_object_mut() {
            m.insert("offer".into(), json!(o));
            m.remove("path");
            m.remove("stop");
        }
    }
    list
}
fn command(step: &str, name: &str) -> String {
    let run = if step == "start" { "Start-Service" } else { "Restart-Service -Force" };
    format!("{run} -Name '{name}' -ErrorAction Stop")
}
pub fn run(name: &str, step: &str) -> Result<(), String> {
    if !plain(name) {
        return Err("This service has to be managed in Windows Services".into());
    }
    let s = state(name)?;
    let may = offer(name, s.now != SERVICE_STOPPED, s.can_stop, s.disabled, &s.text);
    if !matches!(step, "start" | "restart") || step != may {
        return Err(match may {
            "start" | "restart" => "The state of this service has changed. Refresh the list".into(),
            why => format!("Not available for this service: {why}"),
        });
    }
    let code = elevated(&command(step, name))?;
    if state(name)?.now != SERVICE_RUNNING {
        let why = if code > 1 { std::io::Error::from_raw_os_error(code as i32).to_string() } else { "it stopped again by itself, or Windows refused".into() };
        return Err(format!("The service is not running: {why}"));
    }
    if code != 0 {
        return Err("The service is running, but Windows reported a problem with this step".into());
    }
    crate::history::add(format!("{} service {name}", if step == "start" { "Started" } else { "Restarted" }), vec![]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_name_cannot_carry_a_command() {
        for n in ["a'b", "a\"b", "a;b", "a`b", "a\nb", "a|b", "a\u{2019}b", "", r"a\b", "a%b"] {
            assert!(!plain(n) && run(n, "start").is_err(), "{n}");
        }
        assert!(plain("MSSQL$SQLEXPRESS") && plain("Intel(R) Platform License Manager Service") && plain("postgresql-x64-17"));
        assert!(command("start", "Spooler").contains("Start-Service -Name 'Spooler'"));
    }
    #[test]
    fn guards_and_windows_are_not_restarted() {
        assert_eq!(offer("Spooler", true, true, false, "Print Spooler"), "restart");
        assert_eq!(offer("Spooler", false, false, false, "Print Spooler"), "start");
        assert_eq!(offer("x", false, false, true, ""), "Turned off");
        assert_eq!(offer("RpcSs", true, false, false, "Remote Procedure Call"), "Windows");
        assert_eq!(offer("MpsSvc", true, true, false, "Pare-feu"), "Security");
        assert_eq!(offer("agent", true, true, false, r"C:\Program Files\Some Endpoint\a.exe"), "Security");
        assert!(run("no such service", "start").is_err() && run("Spooler", "delete").is_err());
    }
    #[test]
    #[ignore = "restarts the print service; needs administrator rights"]
    fn restarts_and_starts_a_real_service() {
        if !crate::win::is_admin() {
            return;
        }
        if state("Spooler").unwrap().now != SERVICE_RUNNING {
            run("Spooler", "start").unwrap();
        }
        run("Spooler", "restart").unwrap();
        assert_eq!(state("Spooler").unwrap().now, SERVICE_RUNNING);
        assert!(run("Spooler", "start").unwrap_err().contains("changed"));
        crate::win::system32("sc.exe", &["stop", "Spooler"]).unwrap();
        for _ in 0..40 {
            if state("Spooler").unwrap().now == SERVICE_STOPPED {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        run("Spooler", "start").unwrap();
        assert_eq!(state("Spooler").unwrap().now, SERVICE_RUNNING);
        assert_eq!(offer("WinDefend", true, true, false, ""), "Security");
    }
}
