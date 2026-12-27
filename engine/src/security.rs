//! How well this PC is protected. Reading needs no rights. Encryption can only be turned off here, never on.
use crate::win::{elevated, elevated_for, powershell};
use serde_json::{json, Value};

// Each part answers on its own, because some editions of Windows lack one of them.
const READ: &str = r"$o=[ordered]@{defender=$null;av=@();firewall=@();wall=@();drives=@();auto=$true;secure=$null;uac=$null}
try{$m=Get-MpComputerStatus;$o.defender=[ordered]@{on=[bool]$m.RealTimeProtectionEnabled;mode=[string]$m.AMRunningMode;tamper=[bool]$m.IsTamperProtected;updated=$(if($m.AntivirusSignatureLastUpdated){$m.AntivirusSignatureLastUpdated.ToString('yyyy-MM-dd HH:mm')}else{''});age=[long]$m.AntivirusSignatureAge;scan=$(if($m.QuickScanEndTime){$m.QuickScanEndTime.ToString('yyyy-MM-dd HH:mm')}else{''})}}catch{}
try{$o.av=@(Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct|ForEach-Object{[ordered]@{name=[string]$_.displayName;on=[bool]($_.productState -band 0x1000);fresh=-not($_.productState -band 0x10)}})}catch{}
try{$o.wall=@(Get-CimInstance -Namespace root/SecurityCenter2 -ClassName FirewallProduct|Where-Object{$_.productState -band 0x1000}|ForEach-Object{[string]$_.displayName})}catch{}
try{$f=New-Object -ComObject HNetCfg.FwPolicy2;$o.firewall=@(foreach($p in @(1,'Work domain'),@(2,'Private networks'),@(4,'Public networks')){[ordered]@{name=$p[1];on=[bool]$f.FirewallEnabled($p[0]);now=[bool]($f.CurrentProfileTypes -band $p[0])}})}catch{}
try{$s=New-Object -ComObject Shell.Application;$o.drives=@(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3'|ForEach-Object{$c=0;try{$c=[int]$s.NameSpace($_.DeviceID+'\').Self.ExtendedProperty('System.Volume.BitLockerProtection')}catch{};[ordered]@{drive=[string]$_.DeviceID;name=[string]$_.VolumeName;code=$c}})}catch{}
try{$o.auto=(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\BitLocker' -ErrorAction Stop).PreventDeviceEncryption -ne 1}catch{}
try{$o.secure=(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State' -ErrorAction Stop).UEFISecureBootEnabled -eq 1}catch{}
try{$o.uac=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System' -ErrorAction Stop).EnableLUA -ne 0}catch{}
ConvertTo-Json -InputObject $o -Depth 4 -Compress";

/// 0 when there is no security chip, otherwise 1 for TPM 1.2 and 2 for TPM 2.0.
fn chip() -> u32 {
    use windows_sys::Win32::System::TpmBaseServices::{Tbsi_GetDeviceInfo, TPM_DEVICE_INFO};
    let mut i = TPM_DEVICE_INFO { structVersion: 1, ..Default::default() };
    // SAFETY: the struct and its true size are passed together.
    if unsafe { Tbsi_GetDeviceInfo(size_of::<TPM_DEVICE_INFO>() as u32, (&raw mut i).cast()) } == 0 { i.tpmVersion } else { 0 }
}
/// What Explorer calls the state of a drive, and whether it can be decrypted now.
fn state(code: i64) -> (&'static str, bool) {
    match code {
        1 => ("Encrypted", true),
        2 => ("Not encrypted", false),
        3 => ("Encrypting now", true),
        4 => ("Being decrypted", false),
        5 => ("Encrypted, protection paused", true),
        6 => ("Encrypted and locked", false),
        7 | 8 => ("Encrypted, waiting for an account", true),
        _ => ("Not reported", false),
    }
}
pub fn read() -> Result<Value, String> {
    let mut v = powershell(READ)?;
    for d in v["drives"].as_array_mut().into_iter().flatten() {
        let (text, on) = state(d["code"].as_i64().unwrap_or(0));
        d["state"] = json!(text);
        d["encrypted"] = json!(on);
    }
    v["tpm"] = json!(chip());
    Ok(v)
}
fn is_drive(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 2 && b[0].is_ascii_uppercase() && b[1] == b':'
}
fn volume(drive: &str) -> String {
    format!("$v=Get-CimInstance -Namespace root/cimv2/Security/MicrosoftVolumeEncryption -ClassName Win32_EncryptableVolume -ErrorAction SilentlyContinue|Where-Object{{$_.DriveLetter -eq '{drive}'}};if(-not $v){{exit 80}};")
}
fn refused(code: u32) -> String {
    match code {
        80 => "Windows does not manage encryption for this drive".into(),
        81 => "Other encrypted drives unlock through this one. Turn encryption off on those drives first".into(),
        _ => "Windows refused this step. A policy of your organization may control it".into(),
    }
}
/// Decrypts a drive. Windows does it in the background and the PC stays usable.
pub fn decrypt(drive: &str) -> Result<(), String> {
    if !is_drive(drive) {
        return Err("Unknown drive".into());
    }
    // 2150694953 is FVE_E_AUTOUNLOCK_ENABLED.
    let step = format!("{}$r=[uint32]($v|Invoke-CimMethod -MethodName Decrypt).ReturnValue;if($r -eq 0){{exit 0}};if($r -eq 2150694953){{exit 81}};exit 82", volume(drive));
    match elevated(&step)? {
        0 => crate::history::add(format!("Turned off encryption of drive {drive}"), vec![]).map(|_| ()),
        c => Err(refused(c)),
    }
}
/// Whether a recovery key exists, and whether Windows recorded sending it to the organization's Entra ID.
pub fn recovery_key(drive: &str) -> Result<(bool, bool), String> {
    if !is_drive(drive) {
        return Err("Unknown drive".into());
    }
    let step = format!("{}$k=@(($v|Invoke-CimMethod -MethodName GetKeyProtectors -Arguments @{{KeyProtectorType=[uint32]3}}).VolumeKeyProtectorID|Where-Object{{$_}}).Count;$e=@(Get-WinEvent -FilterHashtable @{{LogName='Microsoft-Windows-BitLocker/BitLocker Management';Id=845}} -ErrorAction SilentlyContinue|Where-Object{{$_.Message -like '*{drive}*'}}).Count;exit (40+[int]($k -gt 0)+2*[int]($e -gt 0))", volume(drive));
    match elevated(&step)? {
        c @ 40..=43 => Ok(((c - 40) & 1 == 1, (c - 40) & 2 == 2)),
        c => Err(refused(c)),
    }
}
/// Asks Defender to work. None of its settings are changed.
pub fn defender(step: &str) -> Result<(), String> {
    let (command, seconds, done) = match step {
        "update" => ("Update-MpSignature -ErrorAction Stop", 600, "Updated virus definitions"),
        "scan" => ("Start-MpScan -ScanType QuickScan -ErrorAction Stop", 5400, "Ran a quick virus scan"),
        _ => return Err("Unknown step".into()),
    };
    match elevated_for(command, seconds)? {
        0 => crate::history::add(done.into(), vec![]).map(|_| ()),
        _ => Err("Microsoft Defender did not finish this step. Open Windows Security to see why".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_drive_letter_reaches_windows() {
        for d in ["", "c:", "C", "C:\\", "C:'", "CC:", "ض:"] {
            assert!(!is_drive(d) && decrypt(d).is_err() && recovery_key(d).is_err(), "{d}");
        }
        assert!(is_drive("C:") && defender("off").is_err());
        assert!(!volume("C:").contains('"') && state(1).1 && state(8).1 && !state(2).1 && !state(0).1 && !state(6).1);
    }
    #[test]
    #[ignore = "needs real Windows"]
    fn reads_every_part_it_can() {
        let v = read().unwrap();
        println!("security: {v}");
        assert_eq!(v["firewall"].as_array().unwrap().len(), 3);
        assert!(v["drives"].as_array().unwrap().iter().any(|d| d["drive"] == "C:" && d["state"].is_string()) && v["uac"].is_boolean());
        if crate::win::is_admin() {
            println!("recovery key: {:?}", recovery_key("C:"));
            assert!(decrypt("Q:").is_err());
        }
    }
}
