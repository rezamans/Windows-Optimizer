fn main() {
    // Generate a small original application icon before Tauri embeds resources.
    let folder = std::path::Path::new("icons");
    std::fs::create_dir_all(folder).expect("icon directory");
    let path = folder.join("icon.ico");
    if !path.exists() {
        // ICO, one 32x32 32-bit DIB with a solid opaque violet/cyan gradient.
        let n = 32usize;
        let pixel_bytes = n * n * 4;
        let mask_bytes = n * 4;
        let image_size = 40 + pixel_bytes + mask_bytes;
        let mut bytes = vec![0,0,1,0,1,0,32,32,0,0,1,0,32,0];
        bytes.extend_from_slice(&(image_size as u32).to_le_bytes());
        bytes.extend_from_slice(&22u32.to_le_bytes());
        for v in [40u32,32,64] { bytes.extend_from_slice(&v.to_le_bytes()); }
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&32u16.to_le_bytes());
        for v in [0u32, pixel_bytes as u32,0,0,0,0] { bytes.extend_from_slice(&v.to_le_bytes()); }
        for y in 0..n { for x in 0..n {
            let border = x < 3 || x >= n-3 || y < 3 || y >= n-3;
            let (r,g,b) = if border { (40,32,75) } else { (139+(x*3) as u8,65+(y*5) as u8,220) };
            bytes.extend_from_slice(&[b,g,r,255]);
        }}
        bytes.resize(bytes.len()+mask_bytes,0);
        std::fs::write(path,bytes).expect("icon");
    }
    tauri_build::build();
}
