//! Copy-only naming from observed metadata. Existing files are never replaced.
use crate::engine::{self, Report};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub const NAME_FIELDS: &[&str] = &[
    "XMP-dc:Title",
    "XMP-dc:Description",
    "MP3:TIT2",
    "FLAC:TITLE",
    "Office:Title",
    "ID3v2_3:Title",
    "ID3v2_4:Title",
    "Vorbis:Title",
    "PDF:Title",
    "QuickTime:Title",
    "IFD0:ImageDescription",
];

pub fn destination(report: &Report, field: &str) -> Result<PathBuf, String> {
    if !NAME_FIELDS.contains(&field) {
        return Err("Unsupported naming field.".into());
    }
    let value = report
        .fields
        .get(field)
        .and_then(|v| v.as_str())
        .ok_or("The selected text field was not observed.")?;
    let stem: String = value
        .chars()
        .take(80)
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = stem.trim_matches([' ', '_', '-']);
    if stem.is_empty() {
        return Err("The metadata does not contain a usable filename.".into());
    }
    // Fixed prefix prevents DOS device names even when metadata is CON, NUL, etc.
    let mut name = format!("mf-{stem}");
    if let Some(ext) = report.path.extension() {
        let ext = ext
            .to_str()
            .ok_or("Unsupported filename extension encoding.")?;
        if ext.is_empty() || ext.len() > 16 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("Unsupported filename extension.".into());
        }
        name.push('.');
        name.push_str(ext);
    }
    let output = report.path.with_file_name(name);
    if output == report.path || fs::symlink_metadata(&output).is_ok() {
        return Err("Destination already exists; the source will not be overwritten.".into());
    }
    Ok(output)
}

fn read_hash(file: &mut File, cancel: &AtomicBool) -> Result<[u8; 32], String> {
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 65536];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Ok(digest.finalize().into())
}

/// Publish an exact, SHA-256 verified content copy beside its source.
pub fn copy(input: &Path, output: &Path, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let input = engine::source(input)?;
    let parent = fs::canonicalize(output.parent().ok_or("Missing destination folder.")?)
        .map_err(|e| e.to_string())?;
    if input.parent() != Some(parent.as_path()) {
        return Err("The destination must be beside the original.".into());
    }
    let output = parent.join(output.file_name().ok_or("Invalid destination filename.")?);
    if output == input || fs::symlink_metadata(&output).is_ok() {
        return Err("Destination already exists.".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let mut source = File::open(&input).map_err(|e| e.to_string())?;
    let before = source.metadata().map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 65536];
    let mut count = 0_u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let n = source.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        temp.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        digest.update(&buffer[..n]);
        count += n as u64;
    }
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    let after = fs::metadata(&input).map_err(|e| e.to_string())?;
    if count != before.len()
        || before.len() != after.len()
        || before.modified().ok() != after.modified().ok()
    {
        return Err("Source changed during copy.".into());
    }
    let expected: [u8; 32] = digest.finalize().into();
    let mut check = File::open(temp.path()).map_err(|e| e.to_string())?;
    if read_hash(&mut check, cancel)? != expected {
        return Err("Copy checksum verification failed.".into());
    }
    drop(check);
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    temp.persist_noclobber(&output).map_err(|e| e.to_string())?;
    Ok(output)
}
