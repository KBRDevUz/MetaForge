//! On-demand thumbnail decoding with bounded input and dimensions.
use crate::{engine, tools};
use image::{ImageFormat, ImageReader, Limits};
use std::{
    fs::File,
    io::{BufReader, Cursor},
    path::Path,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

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
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let mut reader = ImageReader::with_format(BufReader::new(file), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|e| format!("Preview unavailable: {e}"))?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let original_size = [image.width(), image.height()];
    let thumb = if image.width() <= 480 && image.height() <= 480 {
        image.into_rgba8()
    } else {
        image.thumbnail(480, 480).into_rgba8()
    };
    Ok(Preview {
        width: thumb.width(),
        height: thumb.height(),
        original_size,
        rgba: thumb.into_raw(),
    })
}

pub fn media_demuxers(format: &str) -> Option<&'static str> {
    Some(match format {
        "FLAC" => "flac",
        "MP3" | "MP3 (ID3)" => "mp3",
        "Ogg" => "ogg",
        "Matroska/WebM" => "matroska,webm",
        "ISO media container" => "mov,mp4,m4a,3gp,3g2,mj2",
        "WAV" => "wav",
        "AVI" => "avi",
        _ => return None,
    })
}

/// Decode a single video frame or a waveform from at most ten seconds of local audio.
pub fn media(path: &Path, video: bool, cancel: &AtomicBool) -> Result<Preview, String> {
    let path = engine::source(path)?;
    let format = engine::file_format(&path)?;
    let demuxers = media_demuxers(&format).ok_or("Unsupported media signature")?;
    let exe = tools::locate("ffmpeg").ok_or("Install trusted FFmpeg to generate media previews")?;
    let mut cmd = Command::new(exe);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-max_alloc",
        "134217728",
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        demuxers,
        "-threads",
        "1",
        "-t",
        "10",
        "-i",
    ])
    .arg(&path);
    if video {
        cmd.args([
            "-map",
            "0:v:0",
            "-vf",
            "scale=480:480:force_original_aspect_ratio=decrease",
        ]);
    } else {
        cmd.args([
            "-filter_complex",
            "[0:a:0]aformat=channel_layouts=mono,showwavespic=s=480x180:colors=0x2869b9[out]",
            "-map",
            "[out]",
        ]);
    }
    cmd.args([
        "-frames:v",
        "1",
        "-an",
        "-sn",
        "-dn",
        "-f",
        "image2pipe",
        "-c:v",
        "png",
        "-threads",
        "1",
        "pipe:1",
    ]);
    let bytes = tools::run(cmd, cancel)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(480);
    limits.max_image_height = Some(480);
    limits.max_alloc = Some(4 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|e| format!("Invalid media preview: {e}"))?
        .into_rgba8();
    Ok(Preview {
        width: image.width(),
        height: image.height(),
        original_size: [image.width(), image.height()],
        rgba: image.into_raw(),
    })
}

/// Play a short local clip in FFplay's own window; the job cancellation stops the player.
pub fn play(path: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let path = engine::source(path)?;
    let format = engine::file_format(&path)?;
    let demuxers = media_demuxers(&format).ok_or("Unsupported media signature")?;
    let exe = tools::locate("ffplay").ok_or("Install trusted FFplay to play a local preview")?;
    let mut cmd = Command::new(exe);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-autoexit",
        "-t",
        "30",
        "-volume",
        "40",
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        demuxers,
        "-window_title",
        "MetaForge - local preview",
        "-i",
    ])
    .arg(path);
    tools::run(cmd, cancel).map(|_| ())
}
