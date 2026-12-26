//! Installed drivers, and what Windows Update offers for this hardware. Installing is left to Windows.
use serde_json::Value;

const LIST: &str = r"$d=@(Get-CimInstance Win32_PnPSignedDriver | Where-Object { $_.DeviceName -and $_.DriverVersion } | ForEach-Object { [pscustomobject]@{ cls=[string]$_.DeviceClass; dev=[string]$_.DeviceName; ver=[string]$_.DriverVersion; date=$(if($_.DriverDate){$_.DriverDate.ToString('yyyy-MM-dd')}else{''}); src=[string]$_.DriverProviderName; hw=[string]$_.HardWareID } }); ConvertTo-Json -InputObject $d -Compress";
const OFFERED: &str = r#"$s=(New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher(); $r=$s.Search("IsInstalled=0 and Type='Driver' and IsHidden=0"); $d=@($r.Updates | ForEach-Object { [pscustomobject]@{ title=[string]$_.Title; hw=[string]$_.DriverHardwareID; dev=[string]$_.DriverModel; date=$(if($_.DriverVerDate){$_.DriverVerDate.ToString('yyyy-MM-dd')}else{''}) } }); ConvertTo-Json -InputObject $d -Compress"#;

pub fn installed() -> Result<Value, String> {
    match crate::win::powershell(LIST)? {
        Value::Array(a) if a.is_empty() => Err("Windows returned no drivers".into()),
        v => Ok(v),
    }
}
pub fn offered() -> Result<Value, String> {
    crate::win::powershell(OFFERED).map_err(|e| format!("Windows Update could not be checked: {e}"))
}

#[cfg(test)]
mod tests {
    /// Needs real Windows (CI runs it); Wine has no PowerShell.
    #[test]
    #[ignore]
    fn lists_installed_drivers() {
        let v = super::installed().unwrap();
        assert!(v.as_array().unwrap().iter().all(|d| d["dev"].is_string() && d["ver"].is_string()));
    }
}
