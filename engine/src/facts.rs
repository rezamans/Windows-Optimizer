//! What this PC is made of and what is installed on it. Everything here is only read.
//! Serial numbers are left out on purpose, so a screenshot is safe to share.
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use winreg::{enums::*, RegKey, HKEY};

const HARDWARE: &str = r"function G($c){@(Get-CimInstance $c -ErrorAction SilentlyContinue)}
$p=@();function A($g,$n,$v){if($v -ne $null -and ([string]$v).Trim()){$script:p+=[pscustomobject]@{group=$g;name=$n;value=([string]$v).Trim()}}}
$s=G Win32_ComputerSystem|select -First 1;A 'System' 'Maker' $s.Manufacturer;A 'System' 'Model' $s.Model
$o=G Win32_OperatingSystem|select -First 1;A 'System' 'Windows' (((@($o.Caption,(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').DisplayVersion)|Where-Object{$_}) -join ', ')+', build '+$o.BuildNumber);if($o.LastBootUpTime){A 'System' 'Started' $o.LastBootUpTime.ToString('yyyy-MM-dd HH:mm')}
$b=G Win32_BaseBoard|select -First 1;A 'Board' 'Board' ($b.Manufacturer+' '+$b.Product)
$f=G Win32_BIOS|select -First 1;A 'Board' 'Firmware' $f.SMBIOSBIOSVersion;if($f.ReleaseDate){A 'Board' 'Firmware date' $f.ReleaseDate.ToString('yyyy-MM-dd')}
foreach($c in G Win32_Processor){A 'Processor' 'Model' $c.Name;A 'Processor' 'Cores' ([string]$c.NumberOfCores+' cores, '+$c.NumberOfLogicalProcessors+' logical processors');A 'Processor' 'Base speed' ([string]$c.MaxClockSpeed+' MHz');if($c.L3CacheSize){A 'Processor' 'L3 cache' ([string][math]::Round($c.L3CacheSize/1024)+' MB')}}
$k=@{20='DDR';21='DDR2';24='DDR3';26='DDR4';30='LPDDR4';34='DDR5';35='LPDDR5'}
foreach($m in G Win32_PhysicalMemory){$t=$k[[int]$m.SMBIOSMemoryType];A 'Memory' ([string]$m.DeviceLocator) (([string][math]::Round($m.Capacity/1GB)+' GB '+$t+' '+$m.ConfiguredClockSpeed+' MHz, '+([string]$m.Manufacturer).Trim()+' '+([string]$m.PartNumber).Trim()))}
foreach($d in @(Get-PhysicalDisk -ErrorAction SilentlyContinue|Sort-Object {[int]$_.DeviceId})){$t=@([string]$d.MediaType,[string]$d.BusType)|Where-Object{$_ -and $_ -ne 'Unspecified' -and $_ -ne 'Unknown'};A 'Storage' ('Disk '+$d.DeviceId) ((@(([string]$d.FriendlyName).Trim(),([string][math]::Round($d.Size/1GB)+' GB'))+$t) -join ', ')}
foreach($v in G Win32_VideoController){A 'Graphics' $v.Name ('Driver '+$v.DriverVersion);if($v.CurrentHorizontalResolution){A 'Graphics' 'Screen' ([string]$v.CurrentHorizontalResolution+' x '+$v.CurrentVerticalResolution+' at '+$v.CurrentRefreshRate+' Hz')}}
foreach($a in G Win32_SoundDevice){A 'Sound' $a.Name ([string]$a.Manufacturer)}
foreach($a in G Win32_Battery){A 'Battery' $a.Name ([string]$a.EstimatedChargeRemaining+'% charged')}
ConvertTo-Json -InputObject @($p) -Compress";

const DISKS: &str = r"$d=@(try{Get-PhysicalDisk|Sort-Object{[int]$_.DeviceId}|ForEach-Object{[pscustomobject]@{id=[string]$_.DeviceId;name=[string]$_.FriendlyName;kind=[string]$_.MediaType;bus=[string]$_.BusType;health=[string]$_.HealthStatus;firmware=([string]$_.FirmwareVersion).Trim();size=[double]$_.Size}}}catch{Get-CimInstance Win32_DiskDrive|ForEach-Object{[pscustomobject]@{id=[string]$_.Index;name=[string]$_.Model;kind='';bus=[string]$_.InterfaceType;health='';size=[double]$_.Size}}})
$v=@(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3 or DriveType=2'|Where-Object{$_.Size}|ForEach-Object{[pscustomobject]@{drive=[string]$_.DeviceID;label=[string]$_.VolumeName;fs=[string]$_.FileSystem;size=[double]$_.Size;free=[double]$_.FreeSpace}})
ConvertTo-Json -InputObject ([pscustomobject]@{disks=$d;volumes=$v}) -Compress -Depth 4";

const SERVICES: &str = r"$d=@(Get-CimInstance Win32_Service|ForEach-Object{[pscustomobject]@{name=[string]$_.Name;title=[string]$_.DisplayName;running=($_.State -eq 'Running');start=[string]$_.StartMode;pid=[int]$_.ProcessId;about=[string]$_.Description;stop=[bool]$_.AcceptStop;path=[string]$_.PathName}});ConvertTo-Json -InputObject $d -Compress";

const NETWORK: &str = r"$c=@{};Get-CimInstance Win32_NetworkAdapterConfiguration|ForEach-Object{$c[[int]$_.Index]=$_}
$d=@(Get-CimInstance Win32_NetworkAdapter|Where-Object{$_.NetConnectionID}|ForEach-Object{$x=$c[[int]$_.Index];[pscustomobject]@{name=[string]$_.NetConnectionID;device=[string]$_.Name;up=($_.NetConnectionStatus -eq 2);speed=$(if($_.NetConnectionStatus -eq 2 -and $_.Speed -and $_.Speed -lt 1e15){[double]$_.Speed}else{0});ip=@($x.IPAddress|Where-Object{$_});gateway=@($x.DefaultIPGateway|Where-Object{$_});dns=@($x.DNSServerSearchOrder|Where-Object{$_});dhcp=[bool]$x.DHCPEnabled}});ConvertTo-Json -InputObject $d -Compress -Depth 4";

const USERS: &str = r"$me=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value;$a=@();try{$a=@(Get-LocalGroupMember -SID 'S-1-5-32-544'|ForEach-Object{[string]$_.SID})}catch{}
if(-not $a.Count){try{$a=@(([ADSI]('WinNT://./'+(Get-LocalGroup -SID 'S-1-5-32-544').Name+',group')).Invoke('Members')|ForEach-Object{(New-Object Security.Principal.SecurityIdentifier(([ADSI]$_).InvokeGet('objectSid'),0)).Value})}catch{}}
$l=@([Microsoft.Win32.Registry]::Users.GetSubKeyNames())
$d=@(Get-LocalUser|ForEach-Object{$s=[string]$_.SID;[pscustomobject]@{sid=$s;name=[string]$_.Name;full=[string]$_.FullName;about=[string]$_.Description;on=[bool]$_.Enabled;admin=($a -contains $s);me=($me -eq $s);signed=($l -contains $s);online=([string]$_.PrincipalSource -eq 'MicrosoftAccount');last=$(if($_.LastLogon){$_.LastLogon.ToString('yyyy-MM-dd HH:mm')}else{''})}});ConvertTo-Json -InputObject $d -Compress";

/// A profile is in use while its registry file is open. The Loaded mark of Windows can stay on for old profiles.
const PROFILES: &str = r"$l=@([Microsoft.Win32.Registry]::Users.GetSubKeyNames());$me=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$d=@(Get-CimInstance Win32_UserProfile|Where-Object{-not $_.Special}|ForEach-Object{$s=[string]$_.SID;$n='';try{$n=(New-Object Security.Principal.SecurityIdentifier($s)).Translate([Security.Principal.NTAccount]).Value}catch{};[pscustomobject]@{sid=$s;name=[string]$n;account=[bool]$n;path=[string]$_.LocalPath;loaded=($l -contains $s);me=($s -eq $me);last=$(if($_.LastUseTime){$_.LastUseTime.ToString('yyyy-MM-dd')}else{''})}});ConvertTo-Json -InputObject $d -Compress";

const EVENTS: &str = r"$d=@(Get-WinEvent -FilterHashtable @{LogName='System','Application';Level=1,2;StartTime=(Get-Date).AddDays(-7)} -MaxEvents 200 -ErrorAction SilentlyContinue|ForEach-Object{$m=[string]$_.Message;[pscustomobject]@{when=$_.TimeCreated.ToString('yyyy-MM-dd HH:mm');log=[string]$_.LogName;source=[string]$_.ProviderName;id=[int]$_.Id;critical=($_.Level -eq 1);text=$m.Substring(0,[math]::Min(600,$m.Length))}});ConvertTo-Json -InputObject $d -Compress";

#[derive(Serialize)]
pub struct App {
    /// Which registry list it is in, and its name there.
    id: String,
    name: String,
    version: String,
    maker: String,
    /// As "2026-01-31", or empty.
    date: String,
    mb: f64,
    /// False when it has to be removed in Programs and Features.
    remove: bool,
}
const LISTS: [(&str, HKEY, u32); 3] = [("pc", HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), ("pc32", HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY), ("me", HKEY_CURRENT_USER, 0)];
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
/// The program and the arguments that remove an app. Only a program file on this PC is accepted, never a script.
fn remover(key: &str, line: &str, msi: bool) -> Option<(PathBuf, String)> {
    let sys = crate::win::windir().join("System32");
    let code = |s: &str| {
        let i = s.find('{')?;
        let g = s.get(i..i + 38)?;
        (g.ends_with('}') && g[1..37].bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')).then(|| g.to_string())
    };
    if msi || line.to_ascii_lowercase().contains("msiexec") {
        return code(key).or_else(|| code(line)).map(|g| (sys.join("msiexec.exe"), format!("/x{g}")));
    }
    let line = line.trim();
    let (file, args) = if let Some(r) = line.strip_prefix('"') {
        r.split_once('"')?
    } else {
        let end = line.to_ascii_lowercase().find(".exe")? + 4;
        (line.get(..end)?, line.get(end..)?)
    };
    if !args.is_empty() && !args.starts_with(' ') {
        return None;
    }
    let path = if file.eq_ignore_ascii_case("rundll32.exe") { sys.join("rundll32.exe") } else { PathBuf::from(file) };
    let ok = crate::win::on_this_pc(&path.to_string_lossy()) && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) && path.is_file();
    ok.then(|| (path, args.trim().to_string()))
}
/// Opens the app's own uninstaller, which asks its own questions.
pub fn uninstall(id: &str) -> Result<(), String> {
    let (list, key) = id.split_once('|').ok_or("Unknown app")?;
    let (_, hive, view) = LISTS.iter().find(|l| l.0 == list).ok_or("Unknown app")?;
    if key.is_empty() || key.contains(['\\', '/']) {
        return Err("Unknown app".into());
    }
    let k = RegKey::predef(*hive).open_subkey_with_flags(format!(r"{UNINSTALL}\{key}"), KEY_READ | view).map_err(|_| "This app is no longer installed")?;
    let s = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
    let (file, args) = remover(key, &s("UninstallString"), k.get_value::<u32, _>("WindowsInstaller").unwrap_or(0) == 1).ok_or("This app has to be removed in Programs and Features")?;
    crate::win::open_program(&file, &args)?;
    crate::history::add(format!("Opened the uninstaller of {}", s("DisplayName")), vec![]).map(|_| ())
}
/// Driver tools of other makers that are already on this PC. This app never downloads them.
const TOOLS: [&str; 2] = ["Driver Booster", "Auslogics Driver Updater"];
fn tools() -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = vec![];
    for (_, hive, view) in LISTS {
        let Ok(k) = RegKey::predef(hive).open_subkey_with_flags(UNINSTALL, KEY_READ | view) else { continue };
        for a in k.enum_keys().flatten().filter_map(|n| k.open_subkey_with_flags(n, KEY_READ | view).ok()) {
            let s = |n: &str| a.get_value::<String, _>(n).unwrap_or_default();
            let Some(name) = TOOLS.iter().find(|t| s("DisplayName").starts_with(*t)) else { continue };
            let icon = s("DisplayIcon");
            let file = icon.trim_matches('"').split(',').next().unwrap_or_default().trim_matches('"');
            let p = PathBuf::from(file);
            if crate::win::on_this_pc(file) && file.to_ascii_lowercase().ends_with(".exe") && p.is_file() && !v.iter().any(|x| x.0 == *name) {
                v.push((name.to_string(), p));
            }
        }
    }
    v
}
pub fn open_tool(name: &str) -> Result<(), String> {
    let t = tools().into_iter().find(|t| t.0 == name).ok_or("This tool is not on this PC")?;
    crate::win::open_program(&t.1, "")
}
fn apps() -> Vec<App> {
    let mut v = vec![];
    for (list, hive, view) in LISTS {
        let Ok(k) = RegKey::predef(hive).open_subkey_with_flags(UNINSTALL, KEY_READ | view) else { continue };
        for (key, a) in k.enum_keys().flatten().filter_map(|n| Some((n.clone(), k.open_subkey_with_flags(n, KEY_READ | view).ok()?))) {
            let s = |n: &str| a.get_value::<String, _>(n).unwrap_or_default().trim().to_string();
            let name = s("DisplayName");
            // Parts of Windows and updates of other apps are hidden, as in Windows Settings.
            if name.is_empty() || a.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 || !s("ParentKeyName").is_empty() {
                continue;
            }
            let n = |n: &str| a.get_value::<u32, _>(n).unwrap_or(0);
            let remove = n("NoRemove") != 1 && remover(&key, &s("UninstallString"), n("WindowsInstaller") == 1).is_some();
            v.push(App { id: format!("{list}|{key}"), remove, name, version: s("DisplayVersion"), maker: s("Publisher"), date: date(&s("InstallDate")), mb: a.get_value::<u32, _>("EstimatedSize").unwrap_or(0) as f64 / 1024.0 });
        }
    }
    v.sort_by_key(|a| (a.name.to_lowercase(), a.version.clone()));
    v.dedup_by(|a, b| a.name == b.name && a.version == b.version);
    v
}
fn date(s: &str) -> String {
    // Some installers write something else here, so an impossible date is left out.
    let n = |r: std::ops::Range<usize>| s.get(r).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let real = s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()) && (1..=12).contains(&n(4..6)) && (1..=31).contains(&n(6..8));
    if real { format!("{}-{}-{}", &s[..4], &s[4..6], &s[6..]) } else { String::new() }
}
/// The interface can only choose from these names.
pub fn get(what: &str) -> Result<Value, String> {
    let ps = crate::win::powershell;
    match what {
        "hardware" => ps(HARDWARE),
        "disks" => ps(DISKS),
        "services" => ps(SERVICES).map(crate::services::with_offers),
        "network" => ps(NETWORK),
        "tools" => Ok(serde_json::json!(tools().into_iter().map(|t| t.0).collect::<Vec<_>>())),
        "sysinternals" => Ok(serde_json::json!(crate::sysinternals::here())),
        "problems" => crate::drivers::problems(),
        "health" => Ok(serde_json::json!(crate::health::read())),
        "links" => Ok(serde_json::json!(crate::speed::links())),
        "tasks" => crate::tasks::list(),
        "windows" => crate::repair::this_windows(),
        "security" => crate::security::read(),
        "search" => crate::search::read(),
        "users" => ps(USERS).map(crate::users::with_steps),
        "profiles" => ps(PROFILES).map(crate::users::with_removable),
        "events" => ps(EVENTS),
        "apps" => serde_json::to_value(apps()).map_err(|e| e.to_string()),
        _ => Err("Unknown page".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_program_on_this_pc_can_remove_an_app() {
        let sys = crate::win::windir().join("System32");
        let cmd = sys.join("cmd.exe").to_string_lossy().into_owned();
        let g = "{90160000-008C-0000-1000-0000000FF1CE}";
        assert_eq!(remover(g, "MsiExec.exe /I{00000000-0000-0000-0000-000000000000}", true), Some((sys.join("msiexec.exe"), format!("/x{g}"))));
        assert_eq!(remover("a", &format!("MsiExec.exe /X{g} & calc"), false), Some((sys.join("msiexec.exe"), format!("/x{g}"))));
        assert_eq!(remover("a", &format!("\"{cmd}\" /remove \"x y\""), false), Some((PathBuf::from(&cmd), "/remove \"x y\"".into())));
        assert_eq!(remover("a", &format!("{cmd} --x"), false), Some((PathBuf::from(&cmd), "--x".into())));
        for bad in ["", r"\\server\a\un.exe /x", r"C:\none\un.exe", "un.exe /x", r#""C:\a.cmd""#, "msiexec /x{nope}"] {
            assert!(remover("a", bad, false).is_none(), "{bad}");
        }
        assert!(uninstall("pc|no such app").is_err() && uninstall(r"pc|..\Run").is_err() && uninstall("x|a").is_err());
    }
    #[test]
    fn only_known_pages_answer() {
        assert!(get("hardware; calc").is_err());
        assert!(get("apps").unwrap().is_array());
        assert_eq!((date("20260131"), date("1/31/26"), date("20254721")), ("2026-01-31".into(), String::new(), String::new()));
    }
    #[test]
    #[ignore = "needs PowerShell on real Windows"]
    fn reads_this_pc() {
        let list = |w: &str| get(w).unwrap_or_else(|e| panic!("{w}: {e}")).as_array().unwrap_or_else(|| panic!("{w} is not a list")).clone();
        let specs = list("hardware");
        let of = |g: &str, n: &str| specs.iter().find(|x| x["group"] == g && (n.is_empty() || x["name"] == n)).and_then(|x| x["value"].as_str()).unwrap_or_default().to_string();
        println!("windows: {}, storage: {}", of("System", "Windows"), of("Storage", ""));
        assert!(of("System", "Windows").ends_with(&format!("H{}, build {}", &of("System", "Windows").split("H").last().unwrap_or_default()[..1], crate::win::build_number())) && of("Storage", "").contains(" GB"));
        assert!(list("hardware").iter().any(|x| x["group"] == "Processor"));
        assert!(list("services").iter().any(|x| x["running"] == true && x["offer"] == "restart" && x["path"].is_null()));
        assert!(!list("network").is_empty() && !list("users").is_empty());
        list("events");
        assert!(list("users").iter().any(|u| u["me"] == true && u["steps"].as_array().is_some_and(|s| s.is_empty())));
        assert!(list("profiles").iter().any(|p| p["me"] == true && p["remove"] == false));
        let d = get("disks").unwrap();
        assert!(d["disks"].is_array() && d["volumes"].as_array().unwrap().iter().any(|v| v["size"].as_f64() > v["free"].as_f64()));
    }
}
