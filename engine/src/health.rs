//! What each disk says about its own condition. Reads only, without administrator rights.
use serde::Serialize;
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use windows_sys::Win32::System::{
    Ioctl::{IOCTL_STORAGE_PREDICT_FAILURE, IOCTL_STORAGE_QUERY_PROPERTY},
    IO::DeviceIoControl,
};

#[derive(Serialize, Default, Debug)]
pub struct Health {
    /// The number of the disk in Windows.
    id: String,
    /// "good", "watch", "bad", or "unknown" when the disk reports nothing.
    level: &'static str,
    notes: Vec<String>,
    /// How much of its rated life is used, in percent.
    used: Option<u32>,
    celsius: Option<i32>,
    hours: Option<u64>,
    written_tb: Option<f64>,
}
fn ask(f: &std::fs::File, code: u32, input: &[u32], out: &mut [u32]) -> Option<usize> {
    let mut n = 0;
    // SAFETY: both buffers are passed with their true size and outlive the call.
    let ok = unsafe { DeviceIoControl(f.as_raw_handle(), code, input.as_ptr().cast(), size_of_val(input) as u32, out.as_mut_ptr().cast(), size_of_val(out) as u32, &mut n, std::ptr::null_mut()) };
    (ok != 0).then_some(n as usize)
}
fn bytes(b: &[u32]) -> Vec<u8> {
    b.iter().flat_map(|x| x.to_le_bytes()).collect()
}
/// The health log that every NVMe drive keeps.
fn nvme(f: &std::fs::File) -> Option<Vec<u8>> {
    // The device, then its adapter: which one answers depends on the driver.
    [50, 49].iter().find_map(|property| {
        // Property, standard query, then: NVMe, log page, health, nothing, offset, length.
        let mut b = [0u32; 140];
        b[..8].copy_from_slice(&[*property, 0, 3, 2, 2, 0, 40, 512]);
        let input = b;
        let n = ask(f, IOCTL_STORAGE_QUERY_PROPERTY, &input, &mut b)?;
        let b = bytes(&b);
        let (at, len) = (8 + u32::from_le_bytes(b[24..28].try_into().ok()?) as usize, u32::from_le_bytes(b[28..32].try_into().ok()?) as usize);
        (len >= 512 && at + 512 <= n.min(b.len())).then(|| b[at..at + 512].to_vec())
    })
}
fn big(b: &[u8]) -> u64 {
    u64::from_le_bytes(b[..8].try_into().unwrap_or_default())
}
fn from_nvme(l: &[u8]) -> Health {
    let mut h = Health { level: "good", ..Default::default() };
    let (alarm, kelvin, spare, least, used, errors) = (l[0], u16::from_le_bytes([l[1], l[2]]) as i32, l[3], l[4], l[5] as u32, big(&l[160..]));
    h.used = Some(used);
    h.celsius = Some(kelvin - 273).filter(|c| (1..150).contains(c));
    h.hours = Some(big(&l[128..]));
    // One unit is 1000 blocks of 512 bytes.
    h.written_tb = Some(big(&l[48..]) as f64 * 512_000.0 / 1e12);
    if used >= 80 {
        h.level = "watch";
        h.notes.push(format!("{used}% of its rated life is used"));
    }
    if errors > 0 {
        h.level = "watch";
        h.notes.push(format!("It recorded {errors} error{} while reading or writing data", if errors > 1 { "s" } else { "" }));
    }
    if alarm & 2 != 0 {
        h.level = "watch";
        h.notes.push("It is too hot or too cold".into());
    }
    if alarm & 1 != 0 || (least > 0 && spare < least) {
        h.level = "bad";
        h.notes.push(format!("Its spare space is almost used up: {spare}% is left"));
    }
    if alarm & 4 != 0 {
        h.level = "bad";
        h.notes.push("It reports that it is no longer reliable".into());
    }
    if alarm & 8 != 0 {
        h.level = "bad";
        h.notes.push("It no longer accepts new data".into());
    }
    if alarm & 16 != 0 {
        h.level = "bad";
        h.notes.push("The part that protects data during a power cut has failed".into());
    }
    h
}
/// SATA drives: their own forecast, then a table of 12 bytes for each reading.
fn from_sata(failing: bool, table: &[u8]) -> Health {
    let mut h = Health::default();
    let raw = |id: u8| table.get(2..362).into_iter().flat_map(|t| t.as_chunks::<12>().0).find(|c| c[0] == id).map(|c| u32::from_le_bytes([c[5], c[6], c[7], c[8]]));
    h.hours = raw(9).filter(|x| *x < 200_000).map(u64::from);
    h.celsius = raw(194).map(|x| (x & 0xFF) as i32).filter(|c| (1..100).contains(c));
    let (moved, waiting, lost) = (raw(5), raw(197), raw(198));
    if h.hours.is_some() || moved.is_some() || waiting.is_some() {
        h.level = "good";
    }
    for (n, text) in [(moved, "damaged places were replaced with spare ones"), (waiting, "places are hard to read and wait for a check"), (lost, "places cannot be read any more")] {
        if let Some(n) = n.filter(|n| *n > 0) {
            h.level = "watch";
            h.notes.push(format!("{n} {text}"));
        }
    }
    if failing {
        h.level = "bad";
        h.notes.insert(0, "The disk itself expects to fail soon".into());
    }
    h
}
fn one(id: u32) -> Option<Health> {
    // Opened without the right to read or write, which is enough for these questions.
    let f = std::fs::OpenOptions::new().read(true).access_mode(0).share_mode(7).open(format!(r"\\.\PhysicalDrive{id}")).ok()?;
    let mut h = nvme(&f).map(|l| from_nvme(&l)).unwrap_or_else(|| {
        let mut b = [0u32; 129];
        match ask(&f, IOCTL_STORAGE_PREDICT_FAILURE, &[], &mut b) {
            Some(n) if n >= 4 => from_sata(b[0] != 0, &bytes(&b[1..])),
            _ => Health::default(),
        }
    });
    if h.level.is_empty() {
        h.level = "unknown";
    }
    h.id = id.to_string();
    Some(h)
}
pub fn read() -> Vec<Health> {
    (0..32).filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_worn_drive_is_noticed_and_a_new_one_is_left_alone() {
        let mut l = vec![0u8; 512];
        (l[1], l[2], l[3], l[4], l[5]) = (0x3B, 0x01, 100, 10, 3);
        l[128..130].copy_from_slice(&1200u16.to_le_bytes());
        l[48..52].copy_from_slice(&20_000_000u32.to_le_bytes());
        let h = from_nvme(&l);
        assert_eq!((h.level, h.celsius, h.hours, h.used, h.written_tb.unwrap().round()), ("good", Some(42), Some(1200), Some(3), 10.0));
        l[5] = 92;
        assert_eq!(from_nvme(&l).level, "watch");
        l[3] = 4;
        assert_eq!(from_nvme(&l).level, "bad");
        l[0] = 8;
        assert!(from_nvme(&l).notes.iter().any(|n| n.contains("no longer accepts")));
    }
    #[test]
    fn a_sata_table_is_read_and_an_empty_one_is_not_called_good() {
        let mut t = vec![0u8; 512];
        for (i, (id, raw)) in [(9u8, 30_000u32), (194, 0x0020_0024), (5, 0), (197, 8)].into_iter().enumerate() {
            t[2 + i * 12] = id;
            t[7 + i * 12..11 + i * 12].copy_from_slice(&raw.to_le_bytes());
        }
        let h = from_sata(false, &t);
        assert_eq!((h.level, h.hours, h.celsius, h.notes.len()), ("watch", Some(30_000), Some(36), 1));
        assert_eq!(from_sata(true, &[0; 512]).level, "bad");
        assert_eq!(from_sata(false, &[0; 512]).level, "");
        println!("disks here: {:?}", read());
    }
}
