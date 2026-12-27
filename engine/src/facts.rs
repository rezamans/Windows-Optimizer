//! What this PC is made of and what is installed on it. Everything here is only read.
//! Serial numbers are left out on purpose, so a screenshot is safe to share.
use serde::Serialize;
use serde_json::Value;
use winreg::{enums::*, RegKey, HKEY};

const HARDWARE: &str = r"function G($c){@(Get-CimInstance $c -ErrorAction SilentlyContinue)}
$p=@();function A($g,$n,$v){if($v -ne $null -and ([string]$v).Trim()){$script:p+=[pscustomobject]@{group=$g;name=$n;value=([string]$v).Trim()}}}
$s=G Win32_ComputerSystem|select -First 1;A 'System' 'Maker' $s.Manufacturer;A 'System' 'Model' $s.Model
$o=G Win32_OperatingSystem|select -First 1;A 'System' 'Windows' ($o.Caption+', build '+$o.BuildNumber);if($o.LastBootUpTime){A 'System' 'Started' $o.LastBootUpTime.ToString('yyyy-MM-dd HH:mm')}
$b=G Win32_BaseBoard|select -First 1;A 'Board' 'Board' ($b.Manufacturer+' '+$b.Product)
$f=G Win32_BIOS|select -First 1;A 'Board' 'Firmware' $f.SMBIOSBIOSVersion;if($f.ReleaseDate){A 'Board' 'Firmware date' $f.ReleaseDate.ToString('yyyy-MM-dd')}
foreach($c in G Win32_Processor){A 'Processor' 'Model' $c.Name;A 'Processor' 'Cores' ([string]$c.NumberOfCores+' cores, '+$c.NumberOfLogicalProcessors+' logical processors');A 'Processor' 'Base speed' ([string]$c.MaxClockSpeed+' MHz');if($c.L3CacheSize){A 'Processor' 'L3 cache' ([string][math]::Round($c.L3CacheSize/1024)+' MB')}}
$k=@{20='DDR';21='DDR2';24='DDR3';26='DDR4';30='LPDDR4';34='DDR5';35='LPDDR5'}
foreach($m in G Win32_PhysicalMemory){$t=$k[[int]$m.SMBIOSMemoryType];A 'Memory' ([string]$m.DeviceLocator) (([string][math]::Round($m.Capacity/1GB)+' GB '+$t+' '+$m.ConfiguredClockSpeed+' MHz, '+([string]$m.Manufacturer).Trim()+' '+([string]$m.PartNumber).Trim()))}
foreach($v in G Win32_VideoController){A 'Graphics' $v.Name ('Driver '+$v.DriverVersion);if($v.CurrentHorizontalResolution){A 'Graphics' 'Screen' ([string]$v.CurrentHorizontalResolution+' x '+$v.CurrentVerticalResolution+' at '+$v.CurrentRefreshRate+' Hz')}}
foreach($a in G Win32_SoundDevice){A 'Sound' $a.Name ([string]$a.Manufacturer)}
foreach($a in G Win32_Battery){A 'Battery' $a.Name ([string]$a.EstimatedChargeRemaining+'% charged')}
ConvertTo-Json -InputObject @($p) -Compress";

const DISKS: &str = r"$d=@(try{Get-PhysicalDisk|Sort-Object{[int]$_.DeviceId}|ForEach-Object{[pscustomobject]@{id=[string]$_.DeviceId;name=[string]$_.FriendlyName;kind=[string]$_.MediaType;bus=[string]$_.BusType;health=[string]$_.HealthStatus;size=[double]$_.Size}}}catch{Get-CimInstance Win32_DiskDrive|ForEach-Object{[pscustomobject]@{id=[string]$_.Index;name=[string]$_.Model;kind='';bus=[string]$_.InterfaceType;health='';size=[double]$_.Size}}})
$v=@(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3 or DriveType=2'|Where-Object{$_.Size}|ForEach-Object{[pscustomobject]@{drive=[string]$_.DeviceID;label=[string]$_.VolumeName;fs=[string]$_.FileSystem;size=[double]$_.Size;free=[double]$_.FreeSpace}})
ConvertTo-Json -InputObject ([pscustomobject]@{disks=$d;volumes=$v}) -Compress -Depth 4";

const SERVICES: &str = r"$d=@(Get-CimInstance Win32_Service|ForEach-Object{[pscustomobject]@{name=[string]$_.Name;title=[string]$_.DisplayName;running=($_.State -eq 'Running');start=[string]$_.StartMode;pid=[int]$_.ProcessId;about=[string]$_.Description;stop=[bool]$_.AcceptStop;path=[string]$_.PathName}});ConvertTo-Json -InputObject $d -Compress";

const NETWORK: &str = r"$c=@{};Get-CimInstance Win32_NetworkAdapterConfiguration|ForEach-Object{$c[[int]$_.Index]=$_}
$d=@(Get-CimInstance Win32_NetworkAdapter|Where-Object{$_.NetConnectionID}|ForEach-Object{$x=$c[[int]$_.Index];[pscustomobject]@{name=[string]$_.NetConnectionID;device=[string]$_.Name;up=($_.NetConnectionStatus -eq 2);speed=$(if($_.NetConnectionStatus -eq 2 -and $_.Speed -and $_.Speed -lt 1e15){[double]$_.Speed}else{0});ip=@($x.IPAddress|Where-Object{$_});gateway=@($x.DefaultIPGateway|Where-Object{$_});dns=@($x.DNSServerSearchOrder|Where-Object{$_});dhcp=[bool]$x.DHCPEnabled}});ConvertTo-Json -InputObject $d -Compress -Depth 4";

const USERS: &str = r"$me=[Security.Principal.WindowsIdentity]::GetCurrent().Name;$a=@();try{$g=Get-LocalGroup -SID 'S-1-5-32-544';$a=@(Get-LocalGroupMember -Group $g|ForEach-Object{[string]$_.SID})}catch{}
$d=@(Get-LocalUser|ForEach-Object{[pscustomobject]@{name=[string]$_.Name;full=[string]$_.FullName;about=[string]$_.Description;on=[bool]$_.Enabled;admin=($a -contains [string]$_.SID);me=($me -eq ($env:COMPUTERNAME+'\'+$_.Name));last=$(if($_.LastLogon){$_.LastLogon.ToString('yyyy-MM-dd HH:mm')}else{''})}});ConvertTo-Json -InputObject $d -Compress";

const EVENTS: &str = r"$d=@(Get-WinEvent -FilterHashtable @{LogName='System','Application';Level=1,2;StartTime=(Get-Date).AddDays(-7)} -MaxEvents 200 -ErrorAction SilentlyContinue|ForEach-Object{$m=[string]$_.Message;[pscustomobject]@{when=$_.TimeCreated.ToString('yyyy-MM-dd HH:mm');log=[string]$_.LogName;source=[string]$_.ProviderName;id=[int]$_.Id;critical=($_.Level -eq 1);text=$m.Substring(0,[math]::Min(600,$m.Length))}});ConvertTo-Json -InputObject $d -Compress";

#[derive(Serialize)]
pub struct App {
    name: String,
    version: String,
    maker: String,
    /// As "2026-01-31", or empty.
    date: String,
    mb: f64,
}
fn apps() -> Vec<App> {
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    let at: [(HKEY, u32); 3] = [(HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY), (HKEY_CURRENT_USER, 0)];
    let mut v = vec![];
    for (hive, view) in at {
        let Ok(k) = RegKey::predef(hive).open_subkey_with_flags(KEY, KEY_READ | view) else { continue };
        for a in k.enum_keys().flatten().filter_map(|n| k.open_subkey_with_flags(n, KEY_READ | view).ok()) {
            let s = |n: &str| a.get_value::<String, _>(n).unwrap_or_default().trim().to_string();
            let name = s("DisplayName");
            // Parts of Windows and updates of other apps are hidden, as in Windows Settings.
            if name.is_empty() || a.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 || !s("ParentKeyName").is_empty() {
                continue;
            }
            v.push(App { name, version: s("DisplayVersion"), maker: s("Publisher"), date: date(&s("InstallDate")), mb: a.get_value::<u32, _>("EstimatedSize").unwrap_or(0) as f64 / 1024.0 });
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
        "users" => ps(USERS),
        "events" => ps(EVENTS),
        "apps" => serde_json::to_value(apps()).map_err(|e| e.to_string()),
        _ => Err("Unknown page".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(list("hardware").iter().any(|x| x["group"] == "Processor"));
        assert!(list("services").iter().any(|x| x["running"] == true && x["offer"] == "restart" && x["path"].is_null()));
        assert!(!list("network").is_empty() && !list("users").is_empty());
        list("events");
        let d = get("disks").unwrap();
        assert!(d["disks"].is_array() && d["volumes"].as_array().unwrap().iter().any(|v| v["size"].as_f64() > v["free"].as_f64()));
    }
}
