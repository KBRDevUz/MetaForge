#[cfg(windows)]
#[path = "src/icon.rs"]
mod icon;

#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let n = icon::SIZE as usize;
    let pixels = icon::rgba();
    // A standard ICO with a 32-bit DIB and a 1-bit transparency mask.
    let mask_stride = n.div_ceil(32) * 4;
    let payload = 40 + n * n * 4 + mask_stride * n;
    let mut bytes = vec![0, 0, 1, 0, 1, 0, n as u8, n as u8, 0, 0, 1, 0, 32, 0];
    bytes.extend_from_slice(&(payload as u32).to_le_bytes());
    bytes.extend_from_slice(&22_u32.to_le_bytes());
    bytes.extend_from_slice(&40_u32.to_le_bytes());
    bytes.extend_from_slice(&(n as u32).to_le_bytes());
    bytes.extend_from_slice(&((n * 2) as u32).to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&32_u16.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&((n * n * 4) as u32).to_le_bytes());
    bytes.extend_from_slice(&[0; 16]);
    for y in (0..n).rev() {
        for x in 0..n {
            let i = (y * n + x) * 4;
            bytes.extend_from_slice(&[pixels[i + 2], pixels[i + 1], pixels[i], pixels[i + 3]]);
        }
    }
    for y in (0..n).rev() {
        let mut row = vec![0_u8; mask_stride];
        for x in 0..n {
            if pixels[(y * n + x) * 4 + 3] == 0 {
                row[x / 8] |= 1 << (7 - x % 8);
            }
        }
        bytes.extend_from_slice(&row);
    }
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo OUT_DIR"))
        .join("metaforge.ico");
    std::fs::write(&path, bytes).expect("write MetaForge icon");
    winresource::WindowsResource::new()
        .set_icon(path.to_str().expect("Unicode icon path"))
        .set("ProductName", "MetaForge")
        .set("FileDescription", "MetaForge metadata toolkit")
        .set("OriginalFilename", "metaforge.exe")
        .compile()
        .expect("compile Windows application resources");
}

#[cfg(not(windows))]
fn main() {}
