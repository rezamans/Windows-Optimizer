//! How fast an NVMe disk is connected, and how fast a disk really reads.
//! Without administrator rights. The test only reads files that are already there; nothing is written.
use serde::Serialize;
use std::os::windows::{
    ffi::OsStrExt,
    fs::{FileExt, MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_IDW, CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_Locate_DevNodeW,
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
};
use windows_sys::Win32::Foundation::DEVPROPKEY;
use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, FILE_FLAG_NO_BUFFERING};
use windows_sys::Win32::System::Ioctl::{IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::IO::DeviceIoControl;

const DISK: GUID = GUID::from_u128(0x53f56307_b6bf_11d0_94f2_00a0c91efb8b);
const INSTANCE: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x78c34fc8_104a_4aca_9ea4_524d52996e57), pid: 256 };
/// Numbers of a PCI device: 3 is its class, 4 its subclass, 9 and 10 the link now, 11 and 12 the most it can do.
const fn pci(pid: u32) -> DEVPROPKEY {
    DEVPROPKEY { fmtid: GUID::from_u128(0x3ab22e31_8264_4b4e_9af5_a8d2d8e33e62), pid }
}

/// A PCI Express connection: generation and number of lanes.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    gen: u32,
    lanes: u32,
    /// What it can carry, in MB each second, before the few percent that the protocol itself takes.
    mb_s: u32,
}
fn lane(gen: Option<u32>, lanes: Option<u32>) -> Option<Lane> {
    let (gen, lanes) = (gen?, lanes?);
    let one = *[250.0, 500.0, 984.6, 1969.2, 3938.5, 7563.0].get(gen.checked_sub(1)? as usize)?;
    (1..=32).contains(&lanes).then(|| Lane { gen, lanes, mb_s: (one * lanes as f64).round() as u32 })
}
#[derive(Serialize, Debug, PartialEq)]
pub struct Link {
    /// The number of the disk in Windows.
    id: String,
    now: Lane,
    /// The most the disk can do, and the most its slot can do, when Windows knows.
    disk: Option<Lane>,
    slot: Option<Lane>,
    /// "full"; "slot" when the slot is the limit, so nothing is wrong; "slow" when both could do more.
    state: &'static str,
}
fn judge(id: u32, now: Lane, disk: Option<Lane>, slot: Option<Lane>) -> Link {
    let below = |most: Option<Lane>| most.is_some_and(|m| now.gen < m.gen || now.lanes < m.lanes);
    // The best both ends have in common.
    let both = disk.zip(slot).and_then(|(d, s)| lane(Some(d.gen.min(s.gen)), Some(d.lanes.min(s.lanes))));
    let state = if !below(disk) {
        "full"
    } else if both.is_some() && !below(both) {
        "slot"
    } else {
        "slow"
    };
    Link { id: id.to_string(), now, disk, slot, state }
}

fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or_default())
}
fn number(node: u32, key: DEVPROPKEY) -> Option<u32> {
    let (mut kind, mut v, mut n) = (0, 0u32, 4u32);
    // SAFETY: the buffer is four bytes and says so; one byte answers leave the rest zero.
    let ok = unsafe { CM_Get_DevNode_PropertyW(node, &key, &mut kind, (&raw mut v).cast(), &mut n, 0) } == CR_SUCCESS;
    ok.then_some(v)
}
fn parent(node: u32) -> Option<u32> {
    let mut p = 0;
    // SAFETY: only writes the number.
    (unsafe { CM_Get_Parent(&mut p, node, 0) } == CR_SUCCESS).then_some(p)
}
fn id_of(node: u32) -> String {
    let mut b = [0u16; 256];
    // SAFETY: the buffer is passed with its true length.
    unsafe { CM_Get_Device_IDW(node, b.as_mut_ptr(), b.len() as u32, 0) };
    text(&b)
}
/// The physical disk behind a disk or a drive letter. Asking needs no right to read or write.
fn disk_number(path: &str) -> Option<u32> {
    let f = std::fs::OpenOptions::new().read(true).access_mode(0).share_mode(7).open(path).ok()?;
    let (mut d, mut n) = (STORAGE_DEVICE_NUMBER::default(), 0);
    // SAFETY: the answer has the size that is passed.
    let ok = unsafe { DeviceIoControl(f.as_raw_handle(), IOCTL_STORAGE_GET_DEVICE_NUMBER, std::ptr::null(), 0, (&raw mut d).cast(), size_of_val(&d) as u32, &mut n, std::ptr::null_mut()) };
    // 7 is a disk.
    (ok != 0 && d.DeviceType == 7).then_some(d.DeviceNumber)
}
fn disks() -> Vec<String> {
    let mut n = 0;
    // SAFETY: the list is read into a buffer of the length Windows asked for.
    let b = unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut n, &DISK, std::ptr::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        let mut b = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(&DISK, std::ptr::null(), b.as_mut_ptr(), n, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        b
    };
    b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}
fn link(path: &str) -> Option<Link> {
    let id = disk_number(path)?;
    let p: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let (mut b, mut kind, mut n, mut node) = ([0u16; 256], 0, 512u32, 0);
    // SAFETY: strings end in zero and the buffer is passed with its size in bytes.
    unsafe {
        if CM_Get_Device_Interface_PropertyW(p.as_ptr(), &INSTANCE, &mut kind, b.as_mut_ptr().cast(), &mut n, 0) != CR_SUCCESS || CM_Locate_DevNodeW(&mut node, b.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
            return None;
        }
    }
    for _ in 0..4 {
        node = parent(node)?;
        let name = id_of(node).to_uppercase();
        // Behind USB, the link belongs to the USB controller and says nothing about the disk.
        if name.starts_with("USB") {
            return None;
        }
        // Class 1, subclass 8: an NVMe controller. For any other controller the link is not the disk's own.
        if name.starts_with(r"PCI\") && number(node, pci(3)) == Some(1) && number(node, pci(4)) == Some(8) {
            let slot = parent(node).filter(|p| id_of(*p).to_uppercase().starts_with(r"PCI\")).and_then(|p| lane(number(p, pci(11)), number(p, pci(12))));
            return Some(judge(id, lane(number(node, pci(9)), number(node, pci(10)))?, lane(number(node, pci(11)), number(node, pci(12))), slot));
        }
    }
    None
}
pub fn links() -> Vec<Link> {
    disks().iter().filter_map(|p| link(p)).collect()
}

#[derive(Serialize, Debug)]
pub struct Reading {
    mb_s: f64,
    read_mb: f64,
    seconds: f64,
    /// The drive letters on this disk, such as C:.
    drives: Vec<String>,
    /// Many laptops slow the disk down on battery.
    battery: bool,
}
const MB: u64 = 1 << 20;
/// Offline, sparse, link, compressed, encrypted, or kept in the cloud: these do not show the speed of the disk,
/// and opening a cloud file would download it.
const UNFIT: u32 = 0x1000 | 0x200 | 0x400 | 0x800 | 0x4000 | 0x40000 | 0x400000;
fn whole(p: &Path, size: u64) -> bool {
    let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let mut high = 0;
    // SAFETY: the path ends in zero.
    let low = unsafe { GetCompressedFileSizeW(w.as_ptr(), &mut high) };
    ((high as u64) << 32 | low as u64) >= size / 10 * 9
}
/// Large files on these drives, programs first. Stops as soon as there is enough to read, or after a few seconds.
fn large(roots: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    let start = Instant::now();
    let (mut found, mut sum) = (vec![], 0);
    let mut dirs: std::collections::VecDeque<PathBuf> = roots.iter().flat_map(|r| ["Program Files", "Windows", "Program Files (x86)"].map(|d| r.join(d))).chain(roots.iter().cloned()).collect();
    while let Some(d) = dirs.pop_front() {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if sum >= 4096 * MB || start.elapsed() > Duration::from_secs(6) {
                return found;
            }
            // On Windows this comes with the listing, so no file is opened.
            let Ok(m) = f.metadata() else { continue };
            if m.file_attributes() & UNFIT != 0 {
                continue;
            }
            if m.is_dir() {
                dirs.push_back(f.path());
            } else if m.len() >= 32 * MB && !found.iter().any(|(p, _)| *p == f.path()) && whole(&f.path(), m.len()) && open(&f.path()).is_some() {
                sum += m.len();
                found.push((f.path(), m.len()));
            }
        }
    }
    found
}
/// Past the memory of Windows, so the disk itself has to answer.
fn open(p: &Path) -> Option<std::fs::File> {
    std::fs::OpenOptions::new().read(true).share_mode(7).custom_flags(FILE_FLAG_NO_BUFFERING).open(p).ok()
}
static ONE: Mutex<()> = Mutex::new(());
/// Reads for a few seconds with eight requests at a time, close to how makers measure.
pub fn measure(id: u32) -> Result<Reading, String> {
    let _one = ONE.try_lock().map_err(|_| "Another disk is being measured. Wait a moment")?;
    let roots: Vec<PathBuf> = ('A'..='Z').filter(|l| disk_number(&format!(r"\\.\{l}:")) == Some(id)).map(|l| PathBuf::from(format!(r"{l}:\"))).collect();
    if roots.is_empty() {
        return Err("This disk has no drive letter, so there is nothing to read".into());
    }
    let files = large(&roots);
    let parts: Vec<(usize, u64)> = files.iter().enumerate().flat_map(|(i, f)| (0..f.1 / MB).map(move |n| (i, n * MB))).collect();
    if parts.len() < 256 {
        return Err("There are not enough large files on this disk to measure it. It needs about 256 MB of them".into());
    }
    let (next, read, failed) = (AtomicUsize::new(0), AtomicU64::new(0), AtomicU64::new(0));
    let start = Instant::now();
    let (warm, end) = (Duration::from_millis(500), Duration::from_millis(5500));
    let at_warm = AtomicU64::new(0);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                // Such reads need memory that starts at a multiple of the sector size.
                let mut room = vec![0u8; MB as usize + 4096];
                let from = room.as_ptr().align_offset(4096);
                let b = &mut room[from..from + MB as usize];
                let mut now: Option<(usize, std::fs::File)> = None;
                while start.elapsed() < end {
                    let (i, at) = parts[next.fetch_add(1, Relaxed) % parts.len()];
                    if now.as_ref().is_none_or(|n| n.0 != i) {
                        now = open(&files[i].0).map(|f| (i, f));
                    }
                    match now.as_ref().and_then(|n| n.1.seek_read(b, at).ok()) {
                        Some(n) => read.fetch_add(n as u64, Relaxed),
                        None => {
                            if failed.fetch_add(1, Relaxed) > 5000 {
                                return;
                            }
                            0
                        }
                    };
                }
            });
        }
        std::thread::sleep(warm);
        at_warm.store(read.load(Relaxed), Relaxed);
    });
    let (total, seconds) = (read.load(Relaxed), start.elapsed().as_secs_f64() - warm.as_secs_f64());
    if total < 16 * MB || seconds < 1.0 {
        return Err("The files on this disk could not be read".into());
    }
    let mut p = SYSTEM_POWER_STATUS::default();
    // SAFETY: only writes the struct.
    let battery = unsafe { GetSystemPowerStatus(&mut p) } != 0 && p.ACLineStatus == 0;
    // Disk makers count a megabyte as 1,000,000 bytes.
    Ok(Reading { mb_s: total.saturating_sub(at_warm.load(Relaxed)) as f64 / 1e6 / seconds, read_mb: total as f64 / 1e6, seconds, drives: roots.iter().map(|r| r.to_string_lossy()[..2].to_string()).collect(), battery })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(gen: u32, lanes: u32) -> Option<Lane> {
        lane(Some(gen), Some(lanes))
    }
    #[test]
    fn tells_a_slow_link_from_a_slot_that_cannot_do_more() {
        for (now, disk, slot, want) in [
            (l(4, 4), l(4, 4), l(4, 4), "full"),
            (l(3, 4), l(4, 4), l(3, 4), "slot"),
            (l(3, 4), l(4, 4), l(4, 4), "slow"),
            (l(4, 2), l(4, 4), l(4, 4), "slow"),
            (l(4, 2), l(4, 4), l(5, 2), "slot"),
            (l(1, 4), l(4, 4), l(3, 4), "slow"),
            (l(3, 2), l(4, 4), None, "slow"),
            (l(3, 4), None, None, "full"),
        ] {
            assert_eq!(judge(0, now.unwrap(), disk, slot).state, want, "{now:?} {disk:?} {slot:?}");
        }
        assert_eq!(l(4, 4).unwrap().mb_s, 7877);
        assert!(l(0, 4).is_none() && l(9, 4).is_none() && l(4, 0).is_none() && l(4, 99).is_none());
    }
    /// Reads for a few seconds; needs a real disk. CI runs it.
    #[test]
    #[ignore]
    fn measures_the_disk_of_windows() {
        println!("links here: {:?}, disks {:?}", links(), disks());
        let id = disk_number(r"\\.\C:").unwrap();
        let r = measure(id).unwrap();
        println!("disk {id}: {r:?}");
        assert!(r.mb_s > 5.0 && r.mb_s < 60_000.0 && r.seconds > 4.0);
        assert!(measure(9999).is_err());
    }
}
