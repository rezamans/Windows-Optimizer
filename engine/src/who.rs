//! Which program holds a file (Restart Manager) or a network port (IP Helper). Read-only.
use crate::procs::{self, Brief};
use serde::Serialize;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::System::RestartManager::*;

#[derive(Serialize)]
pub struct Port {
    proto: &'static str,
    addr: String,
    pub port: u16,
    listening: bool,
    /// The other side, for an open connection.
    remote: Option<String>,
    /// Only programs on this PC can reach it.
    local_only: bool,
    #[serde(flatten)]
    pub by: Brief,
}
#[derive(Serialize)]
pub struct Holder {
    #[serde(flatten)]
    pub by: Brief,
}

const LISTEN: u32 = 2;
/// Windows keeps ports in network byte order in the low half of a 32-bit field.
fn port(raw: u32) -> u16 {
    u16::from_be(raw as u16)
}
fn local_only(a: IpAddr) -> bool {
    match a {
        IpAddr::V6(v) => v.to_ipv4_mapped().map_or(v.is_loopback(), |m| m.is_loopback()),
        a => a.is_loopback(),
    }
}

/// Asks for a table until the buffer is large enough, because it can grow between two calls.
/// The buffer is made of u64 so every table inside it is aligned.
fn table(call: impl Fn(*mut core::ffi::c_void, &mut u32) -> u32) -> Result<Vec<u64>, String> {
    let mut size = 32 * 1024u32;
    for _ in 0..6 {
        let mut buf = vec![0u64; size as usize / 8 + 1];
        size = buf.len() as u32 * 8;
        match call(buf.as_mut_ptr().cast(), &mut size) {
            0 => return Ok(buf),
            122 => size += 8 * 1024,
            e => return Err(format!("Windows did not list the ports ({e})")),
        }
    }
    Err("The list of ports kept changing. Try again.".into())
}
/// Rows that follow the 32-bit count at the start of a table, never reading past the buffer.
///
/// # Safety
/// `T` must be the table's plain C struct wrapper and `R` its row type.
unsafe fn rows<T, R: Copy>(buf: &[u64], first: usize) -> Vec<R> {
    let bytes = buf.len() * 8;
    debug_assert!(std::mem::size_of::<T>() >= first);
    // SAFETY: the buffer is at least 32 KB and aligned; the count is limited to what fits.
    unsafe {
        let base = buf.as_ptr().cast::<u8>();
        let n = (base.cast::<u32>().read() as usize).min((bytes - first) / std::mem::size_of::<R>());
        (0..n).map(|i| base.add(first).cast::<R>().add(i).read()).collect()
    }
}

struct Raw(&'static str, IpAddr, u16, Option<(IpAddr, u16)>, bool, u32);

fn sockets() -> Result<Vec<Raw>, String> {
    let v4 = |a: u32| IpAddr::V4(Ipv4Addr::from(a.to_ne_bytes()));
    let v6 = |a: [u8; 16]| IpAddr::V6(Ipv6Addr::from(a));
    let mut out = vec![];
    // SAFETY: each call gets a buffer with its true size, and each table is read as the type that was asked for.
    unsafe {
        let b = table(|p, s| GetExtendedTcpTable(p, s, 0, 2, TCP_TABLE_OWNER_PID_ALL, 0))?;
        for r in rows::<MIB_TCPTABLE_OWNER_PID, MIB_TCPROW_OWNER_PID>(&b, std::mem::offset_of!(MIB_TCPTABLE_OWNER_PID, table)) {
            let l = r.dwState == LISTEN;
            out.push(Raw("TCP", v4(r.dwLocalAddr), port(r.dwLocalPort), (!l).then(|| (v4(r.dwRemoteAddr), port(r.dwRemotePort))), l, r.dwOwningPid));
        }
        let b = table(|p, s| GetExtendedTcpTable(p, s, 0, 23, TCP_TABLE_OWNER_PID_ALL, 0))?;
        for r in rows::<MIB_TCP6TABLE_OWNER_PID, MIB_TCP6ROW_OWNER_PID>(&b, std::mem::offset_of!(MIB_TCP6TABLE_OWNER_PID, table)) {
            let l = r.dwState == LISTEN;
            out.push(Raw("TCP", v6(r.ucLocalAddr), port(r.dwLocalPort), (!l).then(|| (v6(r.ucRemoteAddr), port(r.dwRemotePort))), l, r.dwOwningPid));
        }
        let b = table(|p, s| GetExtendedUdpTable(p, s, 0, 2, UDP_TABLE_OWNER_PID, 0))?;
        for r in rows::<MIB_UDPTABLE_OWNER_PID, MIB_UDPROW_OWNER_PID>(&b, std::mem::offset_of!(MIB_UDPTABLE_OWNER_PID, table)) {
            out.push(Raw("UDP", v4(r.dwLocalAddr), port(r.dwLocalPort), None, true, r.dwOwningPid));
        }
        let b = table(|p, s| GetExtendedUdpTable(p, s, 0, 23, UDP_TABLE_OWNER_PID, 0))?;
        for r in rows::<MIB_UDP6TABLE_OWNER_PID, MIB_UDP6ROW_OWNER_PID>(&b, std::mem::offset_of!(MIB_UDP6TABLE_OWNER_PID, table)) {
            out.push(Raw("UDP", v6(r.ucLocalAddr), port(r.dwLocalPort), None, true, r.dwOwningPid));
        }
    }
    Ok(out)
}

pub fn ports() -> Result<Vec<Port>, String> {
    let raw = sockets()?;
    let names: HashMap<u32, Brief> = procs::briefs()?;
    let mut v: Vec<Port> = raw
        .into_iter()
        .filter(|r| r.5 != 0) // connections that are only closing down have no owner
        .map(|Raw(proto, a, port, remote, listening, pid)| Port {
            proto,
            addr: a.to_string(),
            port,
            listening,
            remote: remote.map(|(a, p)| std::net::SocketAddr::new(a, p).to_string()),
            local_only: local_only(a),
            by: names.get(&pid).cloned().unwrap_or_else(|| Brief::unknown(pid)),
        })
        .collect();
    v.sort_by(|a, b| (!a.listening, a.port, a.proto, &a.addr).cmp(&(!b.listening, b.port, b.proto, &b.addr)));
    v.dedup_by(|a, b| a.listening && b.listening && (a.port, a.proto, a.by.pid, a.local_only) == (b.port, b.proto, b.by.pid, b.local_only));
    Ok(v)
}

/// Only an existing file on a drive letter. Network paths are refused: just opening one can send sign-in details to that server.
fn checked(path: &str) -> Result<String, String> {
    let p = path.trim().trim_matches('"').replace('/', r"\");
    let b = p.as_bytes();
    if p.len() > 32_000 || b.len() < 4 || !b[0].is_ascii_alphabetic() || &b[1..3] != br":\" || p.contains('\0') {
        return Err(r"Enter a full path on this PC, like C:\Folder\file.docx".into());
    }
    match std::fs::metadata(&p) {
        Ok(m) if m.is_file() => Ok(p),
        Ok(_) => Err("That is a folder. Choose a file inside it.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err("There is no file at that path".into()),
        // A file another program holds can refuse even this; Restart Manager may still know.
        Err(_) => Ok(p),
    }
}

struct Session(u32);
impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the handle came from RmStartSession and is closed once.
        unsafe { RmEndSession(self.0) };
    }
}

pub fn holders(path: &str) -> Result<Vec<Holder>, String> {
    let wide: Vec<u16> = checked(path)?.encode_utf16().chain(Some(0)).collect();
    let fail = |e: u32| format!("Windows could not check this file ({e})");
    let mut found = vec![];
    // SAFETY: every pointer refers to a live local with its true length, and the session closes on every path.
    unsafe {
        let mut h = 0u32;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        match RmStartSession(&mut h, 0, key.as_mut_ptr()) {
            0 => {}
            e => return Err(fail(e)),
        }
        let session = Session(h);
        let files = [wide.as_ptr()];
        match RmRegisterResources(session.0, 1, files.as_ptr(), 0, std::ptr::null(), 0, std::ptr::null()) {
            0 => {}
            e => return Err(fail(e)),
        }
        let mut room = 16u32;
        for _ in 0..5 {
            let mut list: Vec<RM_PROCESS_INFO> = vec![std::mem::zeroed(); room as usize];
            let (mut need, mut got, mut why) = (0u32, room, 0u32);
            match RmGetList(session.0, &mut need, &mut got, list.as_mut_ptr(), &mut why) {
                0 => {
                    found = list[..(got as usize).min(list.len())].iter().map(|p| p.Process.dwProcessId).collect();
                    break;
                }
                234 => room = need + 8,
                e => return Err(fail(e)),
            }
        }
    }
    let names = procs::briefs()?;
    Ok(found.into_iter().map(|pid| Holder { by: names.get(&pid).cloned().unwrap_or_else(|| Brief::unknown(pid)) }).collect())
}

/// The standard Windows "open file" window. None when it is closed without a choice.
/// `kinds` is a list of names and patterns, each ending in a zero, with one more zero at the end; empty shows all files.
pub fn pick(kinds: &str) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buf = vec![0u16; 32_768];
    let kinds: Vec<u16> = kinds.encode_utf16().collect();
    if !kinds.is_empty() && !kinds.ends_with(&[0, 0]) {
        return None;
    }
    // SAFETY: the struct is zeroed as the call expects, and the buffer outlives it with its true length.
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
        o.lpstrFile = buf.as_mut_ptr();
        o.nMaxFile = buf.len() as u32;
        if !kinds.is_empty() {
            o.lpstrFilter = kinds.as_ptr();
        }
        o.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT | OFN_NODEREFERENCELINKS;
        if GetOpenFileNameW(&mut o) == 0 {
            return None;
        }
    }
    let n = buf.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buf[..n]))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Needs real Windows (CI runs it); Wine does not list its own ports.
    #[test]
    #[ignore]
    fn finds_who_listens_on_a_port() {
        let a = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let n = a.local_addr().unwrap().port();
        let p = ports().unwrap().into_iter().find(|p| p.port == n && p.listening).unwrap();
        assert_eq!((p.by.pid, p.proto, p.local_only), (std::process::id(), "TCP", true));
        assert_eq!(p.by.lock, Some("This app"));
    }
    #[test]
    fn mapped_loopback_is_local() {
        let l = |s: &str| local_only(s.parse().unwrap());
        assert!(l("127.0.0.1") && l("::1") && l("::ffff:127.0.0.1"));
        assert!(!l("0.0.0.0") && !l("::") && !l("192.168.1.5"));
    }
    #[test]
    fn refuses_network_device_and_relative_paths() {
        for p in [r"\\server\share\a.txt", r"\\?\C:\a.txt", r"//server/x", r"\\.\PhysicalDrive0", "a.txt", "C:a.txt", ""] {
            assert!(checked(p).is_err(), "{p}");
        }
        assert!(checked(r"C:\").is_err());
        assert!(checked(r"C:\no-such-file-here.txt").is_err());
    }
    /// Needs real Windows (CI runs it); Wine has no working Restart Manager.
    #[test]
    #[ignore]
    fn finds_who_holds_a_file() {
        let p = std::env::temp_dir().join(format!("wo-hold-{}.txt", std::process::id()));
        let ping = crate::win::windir().join(r"System32\ping.exe");
        let mut c = std::process::Command::new(ping).args(["-n", "60", "127.0.0.1"]).stdout(std::fs::File::create(&p).unwrap()).spawn().unwrap();
        let has = |pid| holders(&p.to_string_lossy()).unwrap().iter().any(|h| h.by.pid == pid);
        assert!(has(c.id()));
        c.kill().unwrap();
        c.wait().unwrap();
        assert!(!has(c.id()));
        std::fs::remove_file(&p).unwrap();
    }
}
