//! Whether Windows Search runs, and whether it knows the files in the person's own folders.
use crate::win::{elevated, powershell};
use serde_json::Value;

const READ: &str = r"$s=Get-CimInstance Win32_Service -Filter 'Name=''WSearch''';$all=$false;try{$all=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows Search\Gather\Windows\SystemIndex' -ErrorAction Stop).EnableFindMyFiles -eq 1}catch{}
$l=@(@('Desktop',[Environment]::GetFolderPath('Desktop')),@('Documents',[Environment]::GetFolderPath('MyDocuments')),@('Pictures',[Environment]::GetFolderPath('MyPictures')));try{$l+=,@('Downloads',(New-Object -ComObject Shell.Application).NameSpace('shell:Downloads').Self.Path)}catch{}
$c=$null;if($s.State -eq 'Running'){try{$c=New-Object -ComObject ADODB.Connection;$c.ConnectionTimeout=5;$c.CommandTimeout=10;$c.Open('Provider=Search.CollatorDSO;Extended Properties=''Application=Windows'';')}catch{$c=$null}}
$q=[string][char]39
$f=@(foreach($x in $l){if(-not $x[1]){continue};$k='unknown';if(-not(Get-ChildItem -LiteralPath $x[1] -File -Recurse -Depth 2 -ErrorAction SilentlyContinue|Select-Object -First 1)){$k='empty'}elseif($c){try{$r=$c.Execute('SELECT TOP 1 System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='+$q+'file:'+$x[1].Replace($q,$q+$q)+$q);$k=$(if($r.EOF){'no'}else{'yes'});$r.Close()}catch{}};[ordered]@{name=$x[0];path=[string]$x[1];found=$k}})
if($c){$c.Close()};ConvertTo-Json -InputObject ([ordered]@{there=[bool]$s;running=($s.State -eq 'Running');start=[string]$s.StartMode;all=$all;folders=$f}) -Depth 4 -Compress";

pub fn read() -> Result<Value, String> {
    powershell(READ)
}
/// Starts Windows Search now and with every start of Windows.
pub fn turn_on() -> Result<(), String> {
    match elevated("Set-Service -Name 'WSearch' -StartupType Automatic -ErrorAction Stop;Start-Service -Name 'WSearch' -ErrorAction Stop;if((Get-Service 'WSearch').Status -ne 'Running'){exit 1}")? {
        0 => crate::history::add("Turned on Windows Search".into(), vec![]).map(|_| ()),
        _ => Err("Windows Search did not start. A policy of your organization may control it".into()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "needs real Windows"]
    fn reads_the_search_service() {
        let v = super::read().unwrap();
        println!("search: {v}");
        assert!(v["there"].is_boolean() && v["folders"].is_array());
        if crate::win::is_admin() && v["there"] == true {
            super::turn_on().unwrap();
            let docs = v["folders"].as_array().unwrap().iter().find(|f| f["name"] == "Documents").unwrap()["path"].as_str().unwrap().to_string();
            // A quote in the name must not end the question early.
            let file = std::path::Path::new(&docs).join("it's a test.txt");
            std::fs::write(&file, "x").unwrap();
            std::thread::sleep(std::time::Duration::from_secs(20));
            let v = super::read().unwrap();
            println!("search with a file: {v}");
            std::fs::remove_file(file).unwrap();
            let found = &v["folders"].as_array().unwrap().iter().find(|f| f["name"] == "Documents").unwrap()["found"];
            assert!(v["running"] == true && v["start"] == "Auto" && (found == "yes" || found == "no"), "{found}");
        }
    }
}
