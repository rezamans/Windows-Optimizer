# What changed in each version

Windows Optimizer grows step by step. We use it, notice what is missing or annoying, and the next version adds or fixes it. Each version below says what was not there before.

## 0.15.0 - being tested

**New**
- **Sysinternals** in IT tools: opens Microsoft's Process Explorer, Autoruns, Process Monitor, TCPView, RAMMap and AD Explorer when they are on the PC, and leads to Microsoft Store when they are not. This app holds no copy of them

**Better**
- **A shorter menu**: 25 pages became 11 entries, and related pages are tabs of one page. Ctrl K still finds every page
- **Fits every screen**: from a small laptop with large text to 4K and ultrawide. The window never opens larger than the screen, narrow windows get a slim menu, and Ctrl with + or - changes the text size

**Removed**
- **Folder sizes**: Windows' own storage page does this, one click away on Storage
- **Cores**: the Performance page now says when some cores are close to full

## 0.14.0 - being tested

**New**
- **Is the SSD as fast as it can be?** The Disks page shows how each NVMe disk is connected, such as PCIe 3.0 x4, next to what the disk and its slot can do. Before, the app showed only how busy a disk was
- **Measure speed**: reads files that are already there for five seconds and shows the real read speed. Nothing is written, so it does not wear the disk
- **What to do about it**: when a disk is slower than it could be, the page says why and lists the steps in order, from the charger and the BIOS to the slot and the firmware. When the slot is the limit and nothing is wrong, it says that too

## 0.13.0 - 2026-12-29

**New**
- **An Update page in the installer.** When an older version is there, it shows the version you have, the new one, and one Update button. Before, it suggested uninstalling the old version first. Settings and history stay, and a shortcut you deleted does not come back
- **It tells you when the PC is overloaded**: memory above 85% for a minute, or the processor above 90% for two. With the app minimized, Windows shows the notification. It lists the apps that can help: tick the ones to close, or slow them down. Nothing closes without your click, and Windows, services, security and VPN programs are never on the list. It works while the app is open or minimized, and can be switched off on the Memory page

**Better**
- The notice about a new version leads straight to the update

## 0.12.0 - 2026-12-27

**New**
- **A notice when a new version is out**, on the Overview and the About page. The app asks GitHub once a day and opens the download page when you press the button. It never downloads or installs anything by itself, and the check can be switched off on the About page

**Fixed**
- The Specifications page left out the disks, and showed the build of Windows but not its version, such as 26H2

## 0.11.0 - 2026-12-27

**New**
- **Slow down an app** without closing it, on the Processes page: save power, or pause it completely. Before, the only choice was to end it. Whatever is paused continues when Windows Optimizer closes
- **Disk health**: how worn a disk is, its temperature, its hours and its errors, with a warning on the Overview before it fails
- **Scheduled tasks** page: what opens by itself at a set time, when it last ran and whether that failed, with a switch for each. Tasks of Windows itself, security and VPN programs cannot be switched
- **Repair from a Windows ISO** when the internet is slow. The page says which ISO fits this PC, and the app refuses one that does not

**Better**
- Every step with administrator rights now runs in a window you can see. In 0.10.0 most of them ran out of sight
- Making a restore point no longer changes a Windows setting for a moment. Windows makes at most one a day, and the app now says so when there already is one

**Fixed**
- In 0.10.0, if the app was stopped while it made a restore point, the daily limit of Windows for restore points could stay switched off

**Known problem in 0.10.0**
- Microsoft Defender can stop 0.10.0 as `Trojan:Win32/Bearfoos.B!ml` when it makes a restore point or installs drivers. The file was the one we built from this source, and we believe the detection is wrong. We do not know yet whether 0.11.0 is free of it. If Defender stops the app, leave it stopped and tell us

**Not tried on a real PC yet**
- Repairing from a real Windows ISO, and disk health on SATA and NVMe drives. Try the repair on a test PC first

## 0.10.0 - 2026-12-27

Everything new since 0.8.1. Version 0.9.0 was a test version and is part of this one.

**New**
- **Security** page: antivirus, firewall, BitLocker, Secure Boot and TPM at a glance. Before, the app showed nothing about security
- Run a quick Defender scan and update its virus definitions
- See whether a BitLocker recovery key exists, and turn BitLocker off. The app cannot turn it on
- **Repair** page: check and repair Windows files with DISM and SFC
- **Restore points**: make one yourself, or let the app make one before it installs drivers, applies settings or opens an uninstaller
- **Search index** page: see whether Windows Search runs and knows your folders, and turn it on
- **Memory** page: which apps fill the memory, which ones keep growing, and what closing them gives back. Before, the app only showed that memory was full
- Close an app the way its own X button does, so it can still offer to save your work
- Free what idle apps hold without closing them, once or by itself when memory is almost full. The automatic part is off until you switch it on

**Better**
- **Folder sizes** scans in the background with low priority, so the PC stays quick meanwhile
- **Overview** points out security problems and a search index that is off

**Fixed**
- In read-only mode, the switches of Startup apps and Cleanup looked usable although they were locked
- Profiles of deleted accounts could be shown as "In use"
- The guide to read-only mode now also says how to unlock the app

**Not tried on a real PC yet**
- Turning BitLocker off, making a restore point and repairing a damaged file. Try these on a test PC first

## 0.8.1 - 2026-12-26

**New**
- **About** page

## 0.8.0

**New**
- **Folder sizes** page: what fills a drive or a folder, as a map and a list, with the largest files

## 0.7.0

**New**
- Uninstall an app from **Installed apps**, or open Programs and Features
- **Users**: add, turn off, turn on or delete an account, and set a new password. Before, this was only a list
- Back up a profile to a folder you choose, or remove it
- **Drivers**: find devices without a working driver and install drivers from Windows Update

**Removed**
- The Slow moments page

## 0.6.0 and 0.6.1

**New**
- End all processes of an app at once
- Return a setting on the **Optimize** page to the Windows default
- Switch off startup apps that open for all users

**Better**
- **Optimize** says what is applied and what is left

## 0.5.0 and 0.5.1

**New**
- Start and restart services. Windows asks for permission each time, and the app itself keeps no such rights
- Restart Windows Explorer

**Better**
- Network speed in Mbps, with the highest reading

## 0.4.0 to 0.4.2

**New**
- A new design, a new **Live map**, and pages for hardware, disks, network, services, apps, users and events

**Fixed**
- Sizes use the same unit as Windows everywhere
- The history that undo needs survives a reinstall

## 0.3.0

**New**
- **Live map**, a lookup for a file or port in use, and a read-only mode for companies

## 0.2.1 - 2026-12-25

**New**
- The oldest version still published: live readings, reversible settings, cleanup, startup apps, drivers and processes
