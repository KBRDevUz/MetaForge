//! Conservative native ID3v2.3/v2.4 writer for MPEG Layer III files.
//! Unknown frames remain byte-for-byte intact; complex tags are read-only.
use crate::engine::Change;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub const FIELDS: &[&str] = &[
    "MP3:TIT2", "MP3:TPE1", "MP3:TALB", "MP3:TPE2", "MP3:TCON", "MP3:TRCK", "MP3:TCOP", "MP3:TCOM",
    "MP3:TEXT",
];
pub const PRIVATE: &[&str] = &["MP3:TPE1", "MP3:TPE2", "MP3:TCOM", "MP3:TEXT"];
const LIMIT: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Frame {
    id: String,
    flags: [u8; 2],
    data: Vec<u8>,
}
#[derive(Debug)]
struct Tag {
    version: u8,
    frames: Vec<Frame>,
}

fn synchsafe(bytes: &[u8]) -> Result<usize, String> {
    if bytes.len() != 4 || bytes.iter().any(|b| b & 0x80 != 0) {
        return Err("Invalid ID3 synchsafe size".into());
    }
    Ok(bytes.iter().fold(0, |n, &b| (n << 7) | b as usize))
}
fn encode_size(n: usize) -> [u8; 4] {
    [
        (n >> 21 & 127) as u8,
        (n >> 14 & 127) as u8,
        (n >> 7 & 127) as u8,
        (n & 127) as u8,
    ]
}

// Validate two consecutive MPEG Layer III frame headers, rejecting free-format streams.
fn mpeg_frame_size(h: [u8; 4]) -> Option<u64> {
    if h[0] != 0xff || h[1] & 0xe0 != 0xe0 || (h[1] >> 1) & 3 != 1 {
        return None;
    }
    let version = (h[1] >> 3) & 3;
    if version == 1 {
        return None;
    }
    let bitrate_index = (h[2] >> 4) as usize;
    let rate_index = ((h[2] >> 2) & 3) as usize;
    let rate = *[44100_u64, 48000, 32000].get(rate_index)?
        / match version {
            3 => 1,
            2 => 2,
            _ => 4,
        };
    let table = if version == 3 {
        [
            0_u64, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
        ]
    } else {
        [
            0_u64, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0,
        ]
    };
    let bitrate = table[bitrate_index];
    if bitrate == 0 {
        return None;
    }
    Some((if version == 3 { 144000 } else { 72000 }) * bitrate / rate + ((h[2] >> 1) & 1) as u64)
}
fn validate_audio(file: &mut File, at: u64) -> Result<(), String> {
    file.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
    let mut header = [0; 4];
    file.read_exact(&mut header).map_err(|e| e.to_string())?;
    let size = mpeg_frame_size(header).ok_or("Invalid first MPEG Layer III frame")?;
    file.seek(SeekFrom::Start(at + size))
        .map_err(|e| e.to_string())?;
    file.read_exact(&mut header).map_err(|e| e.to_string())?;
    let second = mpeg_frame_size(header).ok_or("Invalid second MPEG Layer III frame")?;
    if at + size + second > file.metadata().map_err(|e| e.to_string())?.len() {
        return Err("Truncated MPEG audio frames".into());
    }
    file.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
    Ok(())
}
pub fn is_untagged(path: &Path) -> bool {
    File::open(path).is_ok_and(|mut file| validate_audio(&mut file, 0).is_ok())
}

fn read_tag(file: &mut File) -> Result<Tag, String> {
    let mut header = [0; 10];
    file.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[..3] != b"ID3" {
        validate_audio(file, 0)?;
        return Ok(Tag {
            version: 4,
            frames: Vec::new(),
        });
    }
    let version = header[3];
    if !matches!(version, 3 | 4) || header[4] != 0 || header[5] != 0 {
        return Err(
            "Complex/extended ID3 headers or ID3v2.2 are not supported for native editing".into(),
        );
    }
    let size = synchsafe(&header[6..10])?;
    if size > LIMIT {
        return Err("ID3 tag exceeds 16 MiB limit".into());
    }
    let mut data = vec![0; size];
    file.read_exact(&mut data).map_err(|e| e.to_string())?;
    let mut rest = data.as_slice();
    let mut frames = Vec::new();
    while !rest.is_empty() {
        if rest[0] == 0 {
            if rest.iter().any(|&b| b != 0) {
                return Err("Invalid ID3 padding".into());
            }
            break;
        }
        if rest.len() < 10 || frames.len() >= 10000 {
            return Err("Truncated or excessive ID3 frames".into());
        }
        if !rest[..4]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return Err("Invalid ID3 frame identifier".into());
        }
        let n = if version == 4 {
            synchsafe(&rest[4..8])?
        } else {
            u32::from_be_bytes(rest[4..8].try_into().map_err(|_| "Invalid frame size")?) as usize
        };
        if n == 0 || n > rest.len() - 10 {
            return Err("Invalid ID3 frame size".into());
        }
        let frame = Frame {
            id: std::str::from_utf8(&rest[..4])
                .map_err(|_| "Invalid frame ID")?
                .into(),
            flags: [rest[8], rest[9]],
            data: rest[10..10 + n].to_vec(),
        };
        frames.push(frame);
        rest = &rest[10 + n..];
    }
    validate_audio(file, (10 + size) as u64)?;
    Ok(Tag { version, frames })
}

fn decode_text(data: &[u8]) -> Result<String, String> {
    let (&encoding, data) = data.split_first().ok_or("Missing ID3 text encoding")?;
    let text = match encoding {
        0 => data.iter().map(|&b| char::from(b)).collect(),
        3 => String::from_utf8(data.to_vec()).map_err(|_| "Invalid UTF-8 ID3 text")?,
        1 | 2 => {
            let (little, body) = if encoding == 1 {
                if data.starts_with(&[0xff, 0xfe]) {
                    (true, &data[2..])
                } else if data.starts_with(&[0xfe, 0xff]) {
                    (false, &data[2..])
                } else {
                    return Err("ID3 UTF-16 BOM is missing".into());
                }
            } else {
                (false, data)
            };
            if body.len() % 2 != 0 {
                return Err("Invalid ID3 UTF-16 length".into());
            }
            let units = body
                .chunks_exact(2)
                .map(|p| {
                    if little {
                        u16::from_le_bytes([p[0], p[1]])
                    } else {
                        u16::from_be_bytes([p[0], p[1]])
                    }
                })
                .collect::<Vec<_>>();
            String::from_utf16(&units).map_err(|_| "Invalid ID3 UTF-16 text")?
        }
        _ => return Err("Unknown ID3 text encoding".into()),
    };
    Ok(text.trim_end_matches('\0').to_owned())
}

fn encode_text(text: &str, version: u8) -> Vec<u8> {
    if version == 4 {
        let mut data = vec![3];
        data.extend_from_slice(text.as_bytes());
        data
    } else {
        let mut data = vec![1, 0xff, 0xfe];
        for unit in text.encode_utf16() {
            data.extend_from_slice(&unit.to_le_bytes());
        }
        data
    }
}

fn observed(tag: &Tag) -> Result<BTreeMap<String, Value>, String> {
    let mut fields = BTreeMap::new();
    let mut artwork = 0;
    for frame in &tag.frames {
        if frame.id == "APIC" {
            artwork += 1;
        }
        let key = format!("MP3:{}", frame.id);
        if !FIELDS.contains(&key.as_str()) {
            continue;
        }
        if fields.contains_key(&key) || frame.flags != [0, 0] {
            return Err(format!("Ambiguous or flagged text frame: {}", frame.id));
        }
        fields.insert(key, json!(decode_text(&frame.data)?));
    }
    fields.insert("MP3:ArtworkFrameCount".into(), json!(artwork));
    Ok(fields)
}

pub fn inspect(path: &Path) -> Result<BTreeMap<String, Value>, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    observed(&read_tag(&mut file)?)
}

fn reject_legacy_tags(file: &mut File) -> Result<(), String> {
    let pos = file.stream_position().map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    let mut id = [0; 3];
    if len >= 128 {
        file.seek(SeekFrom::End(-128)).map_err(|e| e.to_string())?;
        file.read_exact(&mut id).map_err(|e| e.to_string())?;
        if &id == b"TAG" {
            return Err("ID3v1 trailer present; native editing is disabled".into());
        }
    }
    if len >= 32 {
        let mut ape = [0; 8];
        file.seek(SeekFrom::End(-32)).map_err(|e| e.to_string())?;
        file.read_exact(&mut ape).map_err(|e| e.to_string())?;
        if &ape == b"APETAGEX" {
            return Err("APEv2 trailer present; native editing is disabled".into());
        }
    }
    file.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
    Ok(())
}

fn transfer(
    file: &mut File,
    mut dest: Option<&mut File>,
    cancel: &AtomicBool,
) -> Result<[u8; 32], String> {
    let mut hash = Sha256::new();
    let mut chunk = [0; 65536];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let n = file.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&chunk[..n]);
        if let Some(writer) = dest.as_deref_mut() {
            writer.write_all(&chunk[..n]).map_err(|e| e.to_string())?;
        }
    }
    Ok(hash.finalize().into())
}

fn write_tag(file: &mut File, tag: &Tag) -> Result<(), String> {
    let size: usize = tag.frames.iter().map(|f| 10 + f.data.len()).sum();
    if size > LIMIT {
        return Err("Edited ID3 exceeds size limit".into());
    }
    file.write_all(&[b'I', b'D', b'3', tag.version, 0, 0])
        .map_err(|e| e.to_string())?;
    file.write_all(&encode_size(size))
        .map_err(|e| e.to_string())?;
    for frame in &tag.frames {
        file.write_all(frame.id.as_bytes())
            .map_err(|e| e.to_string())?;
        let size = if tag.version == 4 {
            encode_size(frame.data.len())
        } else {
            (frame.data.len() as u32).to_be_bytes()
        };
        file.write_all(&size).map_err(|e| e.to_string())?;
        file.write_all(&frame.flags).map_err(|e| e.to_string())?;
        file.write_all(&frame.data).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(crate) fn edit(
    input: &Path,
    output: &Path,
    changes: &[Change],
    cancel: &AtomicBool,
) -> Result<BTreeMap<String, Value>, String> {
    if changes.iter().any(|c| !FIELDS.contains(&c.field.as_str())) {
        return Err("Unsupported MP3 field".into());
    }
    let mut source = File::open(input).map_err(|e| e.to_string())?;
    let mut tag = read_tag(&mut source)?;
    let before = observed(&tag)?;
    reject_legacy_tags(&mut source)?;
    // Reject preservation flags: changing a tag with such flags has special semantics.
    if tag.frames.iter().any(|f| f.flags != [0, 0]) {
        return Err("Flagged ID3 frames make this file read-only".into());
    }
    for change in changes {
        let id = change
            .field
            .strip_prefix("MP3:")
            .ok_or("Invalid MP3 field")?;
        tag.frames.retain(|f| f.id != id);
        if let Some(value) = &change.value {
            tag.frames.push(Frame {
                id: id.into(),
                flags: [0, 0],
                data: encode_text(value, tag.version),
            });
        }
    }
    let mut dest = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(output)
        .map_err(|e| e.to_string())?;
    write_tag(&mut dest, &tag)?;
    let expected = transfer(&mut source, Some(&mut dest), cancel)?;
    dest.sync_all().map_err(|e| e.to_string())?;
    drop(dest);
    let mut check = File::open(output).map_err(|e| e.to_string())?;
    let verified = read_tag(&mut check)?;
    if tag.version != verified.version
        || tag.frames != verified.frames
        || transfer(&mut check, None, cancel)? != expected
    {
        return Err("MP3 frame or audio payload verification failed".into());
    }
    let after = observed(&verified)?;
    for change in changes {
        let wanted = change.value.as_ref().map(|v| json!(v));
        if after.get(&change.field) != wanted.as_ref() {
            return Err(format!("Verification failed for {}", change.field));
        }
    }
    for (key, value) in before {
        if !changes.iter().any(|c| c.field == key) && after.get(&key) != Some(&value) {
            return Err(format!("Unrelated MP3 field changed: {key}"));
        }
    }
    Ok(after)
}
