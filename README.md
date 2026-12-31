# Windows Optimizer

A small, honest maintenance app for Windows 11 (64-bit). Built with Rust and Tauri 2.

It grows from real needs: we use it, notice what is missing, and the next version adds it.

## What is new

**0.15.0.** Compared with 0.14.0:

- **A shorter menu**: 11 entries in place of 25 pages, with related pages as tabs
- **Fits every screen**, from a small laptop to 4K
- **Sysinternals** for technicians, opened from IT tools
- Folder sizes and Cores are gone, because they were not needed

**0.14.0.** Compared with 0.13.0, it adds:

- **SSD speed**: how an NVMe disk is connected, what it could do, and its real read speed
- **What to do when it is slow**, step by step

**0.13.0.** Compared with 0.12.0, it adds:

- **An Update page in the installer**: one button, no need to uninstall first
- **A warning when memory or the processor is overloaded**, with a list of apps to close or slow down

**0.12.0.** Compared with 0.11.0, it adds:

- **A notice when a new version is out**, on the Overview and the About page
- **Disks and the Windows version** on the Specifications page

**0.11.0.** Compared with 0.10.0, it adds:

- **Slow down or pause an app** without closing it
- **Disk health**, with a warning before a disk fails
- **Scheduled tasks**: see what opens by itself, and switch it off
- **Repair from a Windows ISO** when the internet is slow
- Every step with administrator rights now runs in a window you can see

**0.10.0.** Compared with 0.8.1, it adds:

- **Security**: antivirus, firewall and BitLocker at a glance, with a quick Defender scan
- **Repair**: check and repair Windows files with DISM and SFC, and make restore points
- **Memory**: see what fills the memory and get it back
- **Search index**: see whether Windows Search is on, and turn it on
- A folder scan that no longer slows the PC down

[What changed in each version](CHANGELOG.md)

## What it does

**See this PC**
- **Overview** and a live strip on every page: processor, memory, disks, network and graphics
- **Live map**: every program is a planet around the processor. Size is memory; closer, warmer and quicker is more processor use
- **Processes**: grouped by app, with icons, sorting, filters and a detail panel. End one process or a whole app, or slow it down or pause it instead. Windows, services, security and VPN processes are protected; Windows Explorer can be restarted
- **Performance, Disks, Network**: live charts, how worn each disk is, adapters and addresses
- **Specifications**: what the PC is made of, without serial numbers
- **File or port in use**: the program behind "file is in use" or a busy port
- **Services**: start a stopped service or restart a running one. Windows asks for permission each time; security services are never restarted
- **Installed apps**: uninstall with the app's own uninstaller, or open Programs and Features
- **Users**: add, turn off, turn on or delete an account, set a new password, and back up or remove a profile. Passwords are typed into Windows' own window, never into this app
- **Events**: errors of the last 7 days
- **Sysinternals**: opens Microsoft's own tools for technicians when they are installed. This app does not include or download them

**Take care of it**
- **Optimize**: reversible settings, each with its effect and its cost, measured before and after. If nothing improved, the app says so
- **Cleanup**: your temporary files, browser cache, crash reports and Recycle Bin, only after you confirm
- **Startup apps** and **Scheduled tasks**: switch off what opens by itself
- **Memory**: which apps fill it, which ones keep growing, and closing them the way their own X button does. It can also move out what idle apps are not using, once or by itself when memory is almost full. That part is off until you switch it on, because apps take the memory back when they are used
- **Security**: antivirus, firewall, BitLocker, Secure Boot and TPM at a glance. Run a quick Defender scan, update its definitions, find out whether a recovery key exists, and turn BitLocker off. The app cannot turn BitLocker on
- **Repair**: check and repair Windows files with DISM and SFC, from Windows Update or an ISO, and make a restore point, also right before drivers, settings or an uninstall
- **Search index**: see whether Windows Search runs and knows your folders, and turn it on
- **Drivers**: find devices without a working driver, and install missing or newer drivers from Windows Update
- **History**: what the app did, with undo for settings

Press Ctrl+K to go to any page or running program.

## Install

Already have it? Run the new installer and click **Update**. Your settings stay.

Download `Windows-Optimizer-Setup.exe` from Releases. It installs for your account only and needs no administrator rights. The installer is **not code-signed yet**, so SmartScreen may warn on first run. Compare the file with `SHA256SUMS.txt`:

```powershell
Get-FileHash .\Windows-Optimizer-Setup.exe
```

## For a company

Skip this on your own PC. It is a lock: every page still opens, but nothing can be changed, cleaned or ended. An administrator sets it with:

```powershell
New-Item 'HKLM:\Software\Policies\WindowsOptimizer' -Force
Set-ItemProperty 'HKLM:\Software\Policies\WindowsOptimizer' ReadOnly 1 -Type DWord
```

To unlock the app again, run this as administrator and restart the app:

```powershell
Remove-Item 'HKLM:\Software\Policies\WindowsOptimizer'
```

Sign the installer with your own certificate before a wider rollout, and test it beside your security software first. The installer is per user, so run it as the person who will use it (`/S` installs silently).

## What it never does

- It does not run as administrator. Some steps ask Windows for that right, each time and for that step only: starting or restarting a service, ending an app that was opened as administrator, switching a startup app or a scheduled task for all users, installing drivers, making a restore point, repairing Windows files, running a Defender scan or update, turning BitLocker off or looking for its recovery key, turning on Windows Search, changing accounts or profiles, and backing up someone else's profile. It has no telemetry, account or ads
- It does not change the settings of Defender, the firewall, Windows Update or group policy, and it never stops, disables or removes a service
- It does not clean the registry. Drivers come from Windows Update only; no other driver tool is included or downloaded
- It does not open network paths when looking up a file or an icon
- It does not collect command lines. One is read only when you open that process, and it is not stored
- Cleanup is off if you start it as administrator, and it does not follow links out of the folders it cleans, and it skips the cache of browsers that are open

The app itself contacts one server: once a day it asks GitHub which version is the newest, so it can tell you. That request holds nothing about your PC beyond what any web request shows, such as your IP address. Switch it off on the About page; it is off when the read-only policy is set. The app never downloads or installs a version by itself. "Scan for drivers" asks Windows Update on your PC, and "Search Microsoft catalog" opens your browser.

## Known limits

- File activity counts everything a program reads and writes, including devices. Network use per program and temperatures need administrator rights, so they are not shown
- Without administrator rights, Windows may not reveal every system program that holds a file
- Early version. Try it on a test PC first
- Startup apps installed from the Microsoft Store are changed in Windows itself
- Deleted files, accounts and profiles cannot be restored; undo covers settings only
- The values needed for undo stay in `%LOCALAPPDATA%\Windows Optimizer History` after an uninstall. Delete that folder if you no longer want them

## Develop

| Folder | What it holds |
| --- | --- |
| `engine/` | Everything the app reads or changes, with tests |
| `src-tauri/` | The window and the list of commands the interface may call |
| `ui/` | The interface: HTML, CSS and JavaScript, no build step. Open `ui/index.html` in a browser to see it with sample data |

Needs Rust 1.95 or newer (MSVC) and Node.js.

```powershell
cargo test -p engine --lib -- --include-ignored --test-threads=1
npx @tauri-apps/cli@2 dev
npx @tauri-apps/cli@2 build
```

`cargo run -p engine --example probe` prints everything the engine reads as JSON. It includes program names and paths, so look it over before sharing.

To publish: raise the version in `src-tauri/tauri.conf.json`, then run the **Build** workflow with "release" ticked.
