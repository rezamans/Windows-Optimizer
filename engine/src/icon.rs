//! The icon a program carries in its own file, as 64 x 64 RGBA. The file is only read, never run.
use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, PrivateExtractIconsW, DI_NORMAL, HICON};

const SIDE: i32 = 64;
const BYTES: usize = (SIDE * SIDE * 4) as usize;

/// Draws the icon on a plain background, because old icons have no transparency of their own.
fn on(icon: HICON, shade: u8) -> Option<Vec<u8>> {
    // SAFETY: every handle is checked, used only here and released once; `bits` holds BYTES bytes until its bitmap is deleted.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: SIDE, biHeight: -SIDE, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let mut out = None;
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            std::ptr::write_bytes(bits.cast::<u8>(), shade, BYTES);
            if DrawIconEx(dc, 0, 0, icon, SIDE, SIDE, 0, std::ptr::null_mut(), DI_NORMAL) != 0 {
                out = Some(std::slice::from_raw_parts(bits.cast::<u8>(), BYTES).to_vec());
            }
            SelectObject(dc, old);
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        out
    }
}
/// What differs between black and white behind the icon is its transparency.
fn blend(black: &[u8], white: &[u8]) -> Vec<u8> {
    black
        .as_chunks::<4>().0.iter()
        .zip(white.as_chunks::<4>().0.iter())
        .flat_map(|(b, w)| {
            let a = 255 - w[1].saturating_sub(b[1]);
            let c = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a as u32).min(255) as u8 };
            [c(b[2]), c(b[1]), c(b[0]), a]
        })
        .collect()
}
fn read(path: &str) -> Option<Vec<u8>> {
    // Only files on a drive of this PC, so an icon can never cause a network sign-in.
    if !crate::win::on_this_pc(path) {
        return None;
    }
    let mut name = [0u16; 260];
    path.encode_utf16().zip(&mut name).for_each(|(c, n)| *n = c);
    let mut icon: HICON = std::ptr::null_mut();
    // SAFETY: `name` ends in zero, and room for exactly one icon is offered.
    let n = unsafe { PrivateExtractIconsW(name.as_ptr(), 0, SIDE, SIDE, &mut icon, std::ptr::null_mut(), 1, 0) };
    if n != 1 || icon.is_null() {
        return None;
    }
    let both = on(icon, 0).zip(on(icon, 255));
    // SAFETY: the icon was made above and is not used again.
    unsafe { DestroyIcon(icon) };
    both.map(|(b, w)| blend(&b, &w)).filter(|p| p.as_chunks::<4>().0.iter().any(|p| p[3] != 0))
}
/// The interface names a running program, never a path. Empty when the program has no icon.
pub fn of(app: &str) -> Result<Vec<u8>, String> {
    Ok(crate::procs::files_of(app)?.iter().find_map(|p| read(p)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparency_is_recovered() {
        assert_eq!(blend(&[0, 0, 0, 0], &[255, 255, 255, 0]), [0, 0, 0, 0]);
        assert_eq!(blend(&[10, 20, 30, 9], &[10, 20, 30, 9]), [30, 20, 10, 255]);
        assert_eq!(blend(&[0, 0, 100, 0], &[155, 155, 255, 0]), [255, 0, 0, 100]);
    }
    #[test]
    fn only_files_on_this_pc_are_opened() {
        for p in [r"\\server\share\a.exe", r"\\?\C:\a.exe", "a.exe", "", r"C:a.exe"] {
            assert!(read(p).is_none());
        }
        assert!(of("no such program").unwrap().is_empty());
    }
    #[test]
    #[ignore = "needs the real Windows Explorer"]
    fn reads_a_real_icon() {
        let i = read(&crate::win::windir().join("explorer.exe").to_string_lossy()).unwrap();
        assert_eq!(i.len(), BYTES);
        assert!(i.as_chunks::<4>().0.iter().any(|p| p[3] == 255) && i.as_chunks::<4>().0.iter().any(|p| p[3] == 0));
    }
}
