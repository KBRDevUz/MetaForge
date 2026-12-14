//! Inspection and copy-only verified metadata mutations.
use crate::{flac, mp3, office, tools};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub path: PathBuf,
    pub format: String,
    pub fields: BTreeMap<String, Value>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Change {
    pub field: String,
    pub value: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Difference {
    pub field: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

pub const EDIT_FIELDS: &[&str] = &[
    "XMP-dc:Title",
    "XMP-dc:Description",
    "XMP-dc:Rights",
    "XMP-photoshop:Credit",
    "FLAC:TITLE",
    "FLAC:ARTIST",
    "FLAC:ALBUM",
    "FLAC:GENRE",
    "FLAC:TRACKNUMBER",
    "FLAC:DESCRIPTION",
    "FLAC:COPYRIGHT",
    "FLAC:DATE",
    "FLAC:CONTACT",
    "Office:Title",
    "Office:Subject",
    "Office:Author",
    "Office:Keywords",
    "Office:Description",
    "Office:Category",
    "Office:LastModifiedBy",
    "MP3:TIT2",
    "MP3:TPE1",
    "MP3:TALB",
    "MP3:TPE2",
    "MP3:TCON",
    "MP3:TRCK",
    "MP3:TCOP",
    "MP3:TCOM",
    "MP3:TEXT",
];
pub const PRIVACY_FIELDS: &[&str] = &[
    "GPS:GPSLatitude",
    "GPS:GPSLatitudeRef",
    "GPS:GPSLongitude",
    "GPS:GPSLongitudeRef",
    "GPS:GPSAltitude",
    "GPS:GPSAltitudeRef",
    "GPS:GPSDateStamp",
    "GPS:GPSTimeStamp",
    "XMP-exif:GPSLatitude",
    "XMP-exif:GPSLongitude",
    "XMP-exif:GPSAltitude",
    "IFD0:Artist",
    "IFD0:Make",
    "IFD0:Model",
    "IFD0:Software",
    "ExifIFD:DateTimeOriginal",
    "ExifIFD:CreateDate",
    "ExifIFD:SerialNumber",
    "ExifIFD:LensSerialNumber",
    "XMP-dc:Creator",
    "XMP-xmp:CreatorTool",
    "FLAC:ARTIST",
    "FLAC:CONTACT",
    "FLAC:DATE",
    "Office:Author",
    "Office:LastModifiedBy",
    "Office:Created",
    "Office:Modified",
    "MP3:TPE1",
    "MP3:TPE2",
    "MP3:TCOM",
    "MP3:TEXT",
];

pub fn field_supported(format: &str, field: &str) -> bool {
    match format {
        "JPEG" | "PNG" | "TIFF" => {
            (EDIT_FIELDS.contains(&field) || PRIVACY_FIELDS.contains(&field))
                && !field.starts_with("FLAC:")
                && !field.starts_with("Office:")
                && !field.starts_with("MP3:")
        }
        "FLAC" => flac::FIELDS.contains(&field),
        "MP3" | "MP3 (ID3)" => mp3::FIELDS.contains(&field),
        "DOCX" | "XLSX" | "PPTX" => {
            office::FIELDS.contains(&field) || office::PRIVATE.contains(&field)
        }
        _ => false,
    }
}

pub fn source(path: &Path) -> Result<PathBuf, String> {
    let info = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !info.is_file() || info.file_type().is_symlink() {
        return Err("Select a regular file, not a directory or symbolic link".into());
    }
    fs::canonicalize(path).map_err(|e| e.to_string())
}

pub fn file_format(path: &Path) -> Result<String, String> {
    let mut head = [0_u8; 16];
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let n = file.read(&mut head).map_err(|e| e.to_string())?;
    let b = &head[..n];
    let format = if b.starts_with(&[0xff, 0xd8, 0xff]) {
        "JPEG"
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        "PNG"
    } else if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        "TIFF"
    } else if b.starts_with(b"%PDF-") {
        "PDF"
    } else if b.starts_with(b"fLaC") {
        "FLAC"
    } else if b.starts_with(b"ID3") {
        "MP3 (ID3)"
    } else if b.starts_with(b"PK\x03\x04") {
        "ZIP container"
    } else if b.starts_with(b"OggS") {
        "Ogg"
    } else if b.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        "Matroska/WebM"
    } else if n >= 12 && &b[4..8] == b"ftyp" {
        "ISO media container"
    } else if n >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WAVE" {
        "WAV"
    } else if n >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"AVI " {
        "AVI"
    } else if mp3::is_untagged(path) {
        "MP3"
    } else {
        "Unknown / unrecognized signature"
    };
    Ok(format.into())
}

fn read_exif(
    path: &Path,
    executable: &Path,
    cancel: &AtomicBool,
) -> Result<BTreeMap<String, Value>, String> {
    let mut cmd = tools::exiftool(executable);
    cmd.args(["-j", "-G1", "-s", "-struct", "-api", "LargeFileSupport=1"])
        .arg(path);
    let bytes = tools::run(cmd, cancel)?;
    let records: Vec<BTreeMap<String, Value>> =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid ExifTool output: {e}"))?;
    let mut fields = records
        .into_iter()
        .next()
        .ok_or("ExifTool returned no record")?;
    if let Some(error) = fields.get("ExifTool:Error").or_else(|| fields.get("Error")) {
        return Err(format!("ExifTool: {error}"));
    }
    fields.remove("SourceFile");
    Ok(fields)
}

fn read_streams(path: &Path, executable: &Path, cancel: &AtomicBool) -> Result<Value, String> {
    let mut cmd = Command::new(executable);
    cmd.args([
        "-v",
        "error",
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,mp3,flac,wav,ogg,avi",
        "-show_format",
        "-show_streams",
        "-of",
        "json",
        "-i",
    ])
    .arg(path);
    serde_json::from_slice(&tools::run(cmd, cancel)?).map_err(|e| e.to_string())
}

pub fn inspect(path: &Path, cancel: &AtomicBool) -> Result<Report, String> {
    let path = source(path)?;
    let mut format = file_format(&path)?;
    let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
    let mut fields = BTreeMap::from([
        ("FileSystem:SizeBytes".into(), json!(meta.len())),
        (
            "FileSystem:ReadOnly".into(),
            json!(meta.permissions().readonly()),
        ),
        ("FileSystem:Signature".into(), json!(format)),
    ]);
    if let Ok(time) = meta.modified() {
        if let Ok(epoch) = time.duration_since(std::time::UNIX_EPOCH) {
            fields.insert(
                "FileSystem:ModifiedUnixSeconds".into(),
                json!(epoch.as_secs()),
            );
        }
    }
    let mut warnings = Vec::new();
    if format == "FLAC" {
        match flac::inspect(&path, cancel) {
            Ok(native) => fields.extend(native),
            Err(e) => warnings.push(format!("Native FLAC inspection: {e}")),
        }
    } else if matches!(format.as_str(), "MP3" | "MP3 (ID3)") {
        match mp3::inspect(&path) {
            Ok(native) => fields.extend(native),
            Err(e) => warnings.push(format!("Native MP3 inspection: {e}")),
        }
    } else if format == "ZIP container" {
        if let Some(ext) = office::extension(&path) {
            match office::inspect(&path, &ext, cancel) {
                Ok(native) => {
                    format = ext.to_ascii_uppercase();
                    fields.extend(native);
                }
                Err(e) => warnings.push(format!("Native Office inspection: {e}")),
            }
        }
    }
    match tools::locate("exiftool") {
        Some(exe) => match read_exif(&path, &exe, cancel) {
            Ok(extra) => {
                if let Some(warning) = extra.get("ExifTool:Warning") {
                    warnings.push(format!("ExifTool: {warning}"));
                }
                fields.extend(extra);
            }
            Err(e) => warnings.push(e),
        },
        None => warnings.push("ExifTool is unavailable; external embedded-metadata inspection was skipped. Native FLAC/Office fields may still be available.".into()),
    }
    if matches!(
        format.as_str(),
        "FLAC"
            | "MP3"
            | "MP3 (ID3)"
            | "Ogg"
            | "Matroska/WebM"
            | "ISO media container"
            | "WAV"
            | "AVI"
    ) {
        match tools::locate("ffprobe") {
            Some(exe) => match read_streams(&path, &exe, cancel) {
                Ok(data) => {
                    fields.insert("Media:StreamsAndFormat".into(), data);
                }
                Err(e) => warnings.push(format!("ffprobe: {e}")),
            },
            None => warnings
                .push("ffprobe is unavailable; stream properties were not inspected.".into()),
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    Ok(Report {
        path,
        format,
        fields,
        warnings,
    })
}

pub fn compare(before: &Report, after: &Report) -> Vec<Difference> {
    before
        .fields
        .keys()
        .chain(after.fields.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|field| Difference {
            field: field.clone(),
            before: before.fields.get(field).cloned(),
            after: after.fields.get(field).cloned(),
        })
        .collect()
}

pub fn privacy_candidates(report: &Report) -> Vec<String> {
    PRIVACY_FIELDS
        .iter()
        .filter(|f| report.fields.contains_key(**f) && field_supported(&report.format, f))
        .map(|f| (*f).to_owned())
        .collect()
}

pub fn validate(changes: &[Change]) -> Result<(), String> {
    if changes.is_empty() {
        return Err("Select at least one change".into());
    }
    let mut seen = BTreeSet::new();
    for change in changes {
        let field = change.field.as_str();
        if !seen.insert(field) {
            return Err(format!("Duplicate field: {field}"));
        }
        match &change.value {
            Some(value)
                if EDIT_FIELDS.contains(&field)
                    && !value.trim().is_empty()
                    && value.len() <= 8192
                    && !value.chars().any(|c| c == '\0' || c == '\r') => {}
            None if EDIT_FIELDS.contains(&field) || PRIVACY_FIELDS.contains(&field) => {}
            _ => return Err(format!("Unsupported change or invalid value: {field}")),
        }
    }
    Ok(())
}

pub fn copy_destination(path: &Path) -> Result<PathBuf, String> {
    let stem = path.file_stem().ok_or("Missing file name")?;
    let mut name = stem.to_os_string();
    name.push("-metaforge");
    if let Some(ext) = path.extension() {
        name.push(".");
        name.push(ext);
    }
    Ok(path.with_file_name(name))
}

/// Copies a verified JPEG/PNG/TIFF into a private staging file, applies only approved tags,
/// reopens it, and publishes a new file without replacing any existing path.
pub fn edit_copy(
    input: &Path,
    output: &Path,
    changes: &[Change],
    cancel: &AtomicBool,
) -> Result<Report, String> {
    validate(changes)?;
    let input = source(input)?;
    let format = file_format(&input)?;
    let office_ext = if format == "ZIP container" {
        office::extension(&input)
    } else {
        None
    };
    if matches!(format.as_str(), "FLAC" | "MP3" | "MP3 (ID3)") || office_ext.is_some() {
        return edit_native_copy(
            &input,
            output,
            &format,
            office_ext.as_deref(),
            changes,
            cancel,
        );
    }
    if !matches!(format.as_str(), "JPEG" | "PNG" | "TIFF") {
        return Err("Editing supports JPEG, PNG, TIFF, FLAC, simple MP3 ID3v2.3/v2.4 and verified DOCX/XLSX/PPTX packages. PDF and other formats are read-only.".into());
    }
    if changes
        .iter()
        .any(|change| !field_supported(&format, &change.field))
    {
        return Err("The selected field is not writable for this image format.".into());
    }
    if output
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        != input
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
    {
        return Err("The output must retain the original extension".into());
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|e| e.to_string())?;
    let output = parent.join(output.file_name().ok_or("Invalid output filename")?);
    if fs::symlink_metadata(&output).is_ok() {
        return Err("Output already exists; nothing overwritten".into());
    }
    let executable = tools::locate("exiftool").ok_or("Install ExifTool before editing")?;
    let before_copy = fs::metadata(&input).map_err(|e| e.to_string())?;
    let original = read_exif(&input, &executable, cancel)?;
    if original.contains_key("ExifTool:Warning") {
        return Err(
            "ExifTool reported a warning for the original; editing is disabled to protect it."
                .into(),
        );
    }
    if original.get("File:FileType").and_then(Value::as_str) != Some(format.as_str()) {
        return Err("The signature and ExifTool file type disagree".into());
    }
    let suffix = input
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| format!(".{s}"))
        .unwrap_or_default();
    let mut staging = tempfile::Builder::new()
        .prefix(".metaforge-")
        .suffix(&suffix)
        .tempfile_in(&parent)
        .map_err(|e| e.to_string())?;
    let mut src = File::open(&input).map_err(|e| e.to_string())?;
    let mut chunk = [0_u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let count = src.read(&mut chunk).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        staging
            .write_all(&chunk[..count])
            .map_err(|e| e.to_string())?;
    }
    staging.as_file().sync_all().map_err(|e| e.to_string())?;
    let after_copy = fs::metadata(&input).map_err(|e| e.to_string())?;
    if before_copy.len() != after_copy.len()
        || before_copy.modified().ok() != after_copy.modified().ok()
        || staging
            .as_file()
            .metadata()
            .map_err(|e| e.to_string())?
            .len()
            != before_copy.len()
    {
        return Err(
            "Original changed during the operation. Inspect it again before editing.".into(),
        );
    }
    drop(src);
    let staging = staging.into_temp_path();
    let staging_path: &Path = staging.as_ref();
    let mut cmd = tools::exiftool(&executable);
    cmd.arg("-overwrite_original");
    for change in changes {
        cmd.arg(format!(
            "-{}={}",
            change.field,
            change.value.as_deref().unwrap_or("")
        ));
    }
    cmd.arg(staging_path);
    tools::run(cmd, cancel)?;
    let after = read_exif(staging_path, &executable, cancel)?;
    if after.contains_key("ExifTool:Warning") {
        return Err(
            "ExifTool reported a warning while verifying the copy; it was not published.".into(),
        );
    }
    for change in changes {
        match &change.value {
            Some(wanted)
                if after.get(&change.field).and_then(Value::as_str) == Some(wanted.as_str()) => {}
            None if !after.contains_key(&change.field) => {}
            _ => return Err(format!("Verification failed for {}", change.field)),
        }
    }
    if after.get("File:FileType") != original.get("File:FileType")
        || file_format(staging_path)? != format
    {
        return Err("Output format verification failed".into());
    }
    // Protect unrelated fields in the editable and privacy allowlists.
    for &field in EDIT_FIELDS.iter().chain(PRIVACY_FIELDS.iter()) {
        if !changes.iter().any(|change| change.field == field)
            && original.get(field) != after.get(field)
        {
            return Err(format!(
                "An unrelated protected field changed: {field}. Copy discarded."
            ));
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    fs::OpenOptions::new()
        .write(true)
        .open(staging_path)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    staging
        .persist_noclobber(&output)
        .map_err(|e| e.to_string())?;
    // Publication is the commit point. Finish the report even if cancellation is requested now.
    let mut report = Report {
        path: output,
        format,
        fields: after,
        warnings: Vec::new(),
    };
    if let Ok(m) = fs::metadata(&report.path) {
        report
            .fields
            .insert("FileSystem:SizeBytes".into(), json!(m.len()));
    }
    report.warnings.push("Selected tags verified. Other metadata and hidden information may remain; this is not an anonymization guarantee.".into());
    Ok(report)
}

/// Publish native edits only after format-specific verification succeeds.
fn edit_native_copy(
    input: &Path,
    output: &Path,
    format: &str,
    office_ext: Option<&str>,
    changes: &[Change],
    cancel: &AtomicBool,
) -> Result<Report, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let report_format = office_ext
        .map(str::to_ascii_uppercase)
        .unwrap_or_else(|| format.to_owned());
    if changes
        .iter()
        .any(|change| !field_supported(&report_format, &change.field))
    {
        return Err(format!("Unsupported field for {report_format}"));
    }
    let ext = |path: &Path| {
        path.extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
    };
    if ext(output) != ext(input) {
        return Err("The output must retain the original extension".into());
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|e| e.to_string())?;
    let output = parent.join(output.file_name().ok_or("Invalid output filename")?);
    if fs::symlink_metadata(&output).is_ok() {
        return Err("Output already exists; nothing overwritten".into());
    }
    let before = fs::metadata(input).map_err(|e| e.to_string())?;
    let suffix = ext(input).map(|e| format!(".{e}")).unwrap_or_default();
    let stage = tempfile::Builder::new()
        .prefix(".metaforge-")
        .suffix(&suffix)
        .tempfile_in(&parent)
        .map_err(|e| e.to_string())?
        .into_temp_path();
    let stage_path: &Path = stage.as_ref();
    let mut fields = match office_ext {
        Some(ext) => office::edit(input, stage_path, ext, changes, cancel)?,
        None if matches!(format, "MP3" | "MP3 (ID3)") => {
            mp3::edit(input, stage_path, changes, cancel)?
        }
        None => flac::edit(input, stage_path, changes, cancel)?,
    };
    let after = fs::metadata(input).map_err(|e| e.to_string())?;
    if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
        return Err("Source changed during the operation; copy discarded.".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let size = fs::metadata(stage_path).map_err(|e| e.to_string())?.len();
    stage
        .persist_noclobber(&output)
        .map_err(|e| e.to_string())?;
    fields.insert("FileSystem:SizeBytes".into(), json!(size));
    Ok(Report {
        path: output, format: if report_format == "MP3" { "MP3 (ID3)".into() } else { report_format }, fields,
        warnings: vec!["Requested fields and unchanged native payload verified. Other metadata may remain. Reinspect to refresh external tool fields.".into()],
    })
}

pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    io::Write::write_all(&mut temp, bytes).map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist_noclobber(path).map_err(|e| e.to_string())?;
    Ok(())
}
