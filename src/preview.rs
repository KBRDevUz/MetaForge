//! On-demand thumbnail decoding with bounded input and dimensions.
use crate::engine;
use image::{ImageFormat, ImageReader, Limits};
use std::{fs::File, io::BufReader, path::Path, sync::atomic::{AtomicBool, Ordering}};

pub struct Preview {
    pub width: u32,
    pub height: u32,
    pub original_size: [u32; 2],
    pub rgba: Vec<u8>,
}

pub fn load(path: &Path, cancel: &AtomicBool) -> Result<Preview, String> {
    let path = engine::source(path)?;
    let format = match engine::file_format(&path)?.as_str() {
        "JPEG" => ImageFormat::Jpeg,
        "PNG" => ImageFormat::Png,
        _ => return Err("Preview is available for JPEG and PNG only.".into()),
    };
    let file = File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > 64 * 1024 * 1024 {
        return Err("Preview skipped: compressed file exceeds 64 MiB.".into());
    }
    if cancel.load(Ordering::Relaxed) { return Err("Cancelled".into()); }
    let mut reader = ImageReader::with_format(BufReader::new(file), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| format!("Preview unavailable: {e}"))?;
    if cancel.load(Ordering::Relaxed) { return Err("Cancelled".into()); }
    let original_size = [image.width(), image.height()];
    let thumb = if image.width() <= 480 && image.height() <= 480 {
        image.into_rgba8()
    } else {
        image.thumbnail(480, 480).into_rgba8()
    };
    Ok(Preview { width: thumb.width(), height: thumb.height(), original_size, rgba: thumb.into_raw() })
}
