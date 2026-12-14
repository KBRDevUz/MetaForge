//! Native FLAC Vorbis Comment inspection and copy-only editing.
//! Audio frames and all non-comment metadata blocks are preserved byte-for-byte.
use crate::engine::Change;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub const FIELDS: &[&str] = &[
    "FLAC:TITLE",
    "FLAC:ARTIST",
    "FLAC:ALBUM",
    "FLAC:GENRE",
    "FLAC:TRACKNUMBER",
    "FLAC:DESCRIPTION",
    "FLAC:COPYRIGHT",
    "FLAC:DATE",
    "FLAC:CONTACT",
];
pub const PRIVATE: &[&str] = &["FLAC:ARTIST", "FLAC:CONTACT", "FLAC:DATE"];
const LIMIT: usize = 32 * 1024 * 1024;
const COMMENT: u8 = 4;

#[derive(Debug, PartialEq, Eq)]
struct Block {
    kind: u8,
    data: Vec<u8>,
}

#[derive(Debug)]
struct Comments {
    vendor: Vec<u8>,
    items: Vec<String>,
}

fn take<'a>(src: &mut &'a [u8], len: usize) -> Result<&'a [u8], String> {
    if len > src.len() {
        return Err("Truncated Vorbis Comment block".into());
    }
    let (value, rest) = src.split_at(len);
    *src = rest;
    Ok(value)
}

fn take_u32(src: &mut &[u8]) -> Result<usize, String> {
    let bytes: [u8; 4] = take(src, 4)?.try_into().map_err(|_| "Invalid length")?;
    Ok(u32::from_le_bytes(bytes) as usize)
}

fn parse_comments(data: &[u8]) -> Result<Comments, String> {
    let mut src = data;
    let length = take_u32(&mut src)?;
    let vendor = take(&mut src, length)?.to_vec();
    std::str::from_utf8(&vendor).map_err(|_| "Invalid UTF-8 vendor")?;
    let count = take_u32(&mut src)?;
    if count > 100_000 || count > src.len() / 4 {
        return Err("Too many FLAC comments".into());
    }
    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        let length = take_u32(&mut src)?;
        let item =
            std::str::from_utf8(take(&mut src, length)?).map_err(|_| "Invalid UTF-8 comment")?;
        let (key, _) = item
            .split_once('=')
            .ok_or("Missing FLAC comment separator")?;
        if key.is_empty() || !key.bytes().all(|b| (0x20..=0x7d).contains(&b) && b != b'=') {
            return Err("Invalid FLAC comment field name".into());
        }
        items.push(item.to_owned());
    }
    if !src.is_empty() {
        return Err("Unexpected bytes after FLAC comments".into());
    }
    Ok(Comments { vendor, items })
}

fn pack(comments: &Comments) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    data.extend_from_slice(&(comments.vendor.len() as u32).to_le_bytes());
    data.extend_from_slice(&comments.vendor);
    data.extend_from_slice(&(comments.items.len() as u32).to_le_bytes());
    for item in &comments.items {
        data.extend_from_slice(&(item.len() as u32).to_le_bytes());
        data.extend_from_slice(item.as_bytes());
    }
    if data.len() > 0xff_ffff {
        return Err("FLAC comment block too large".into());
    }
    Ok(data)
}

fn read_blocks(file: &mut File, cancel: &AtomicBool) -> Result<Vec<Block>, String> {
    let mut magic = [0_u8; 4];
    file.read_exact(&mut magic).map_err(|e| e.to_string())?;
    if &magic != b"fLaC" {
        return Err("Invalid native FLAC signature".into());
    }
    let mut blocks = Vec::new();
    let mut total = 0_usize;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        if blocks.len() >= 4096 {
            return Err("Too many FLAC metadata blocks".into());
        }
        let mut header = [0_u8; 4];
        file.read_exact(&mut header).map_err(|e| e.to_string())?;
        let kind = header[0] & 0x7f;
        let length =
            ((header[1] as usize) << 16) | ((header[2] as usize) << 8) | header[3] as usize;
        total += length;
        if total > LIMIT || kind > 6 {
            return Err("Unsupported or oversized FLAC metadata".into());
        }
        if blocks.is_empty() && (kind != 0 || length != 34) {
            return Err("Invalid FLAC STREAMINFO".into());
        }
        if !blocks.is_empty() && kind == 0 {
            return Err("Duplicate FLAC STREAMINFO".into());
        }
        if kind == COMMENT && blocks.iter().any(|b: &Block| b.kind == COMMENT) {
            return Err("Multiple Vorbis Comment blocks are not supported".into());
        }
        let mut data = vec![0; length];
        file.read_exact(&mut data).map_err(|e| e.to_string())?;
        if kind == COMMENT {
            parse_comments(&data)?;
        }
        blocks.push(Block { kind, data });
        if header[0] & 0x80 != 0 {
            break;
        }
    }
    // Do not accept tag-only files. A real FLAC frame begins with a sync code.
    let position = file.stream_position().map_err(|e| e.to_string())?;
    let mut sync = [0; 2];
    file.read_exact(&mut sync).map_err(|e| e.to_string())?;
    if sync[0] != 0xff || sync[1] & 0xfe != 0xf8 {
        return Err("Missing FLAC audio frame sync".into());
    }
    file.seek(SeekFrom::Start(position))
        .map_err(|e| e.to_string())?;
    Ok(blocks)
}

fn fields(blocks: &[Block]) -> Result<BTreeMap<String, Value>, String> {
    let mut tags = BTreeMap::<String, Vec<String>>::new();
    if let Some(block) = blocks.iter().find(|b| b.kind == COMMENT) {
        for item in parse_comments(&block.data)?.items {
            let (key, value) = item.split_once('=').ok_or("Invalid FLAC comment")?;
            tags.entry(format!("FLAC:{}", key.to_ascii_uppercase()))
                .or_default()
                .push(value.into());
        }
    }
    Ok(tags
        .into_iter()
        .map(|(key, mut values)| {
            let value = if values.len() == 1 {
                json!(values.remove(0))
            } else {
                json!(values)
            };
            (key, value)
        })
        .collect())
}

pub fn inspect(path: &Path, cancel: &AtomicBool) -> Result<BTreeMap<String, Value>, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    fields(&read_blocks(&mut file, cancel)?)
}

fn hash_remaining(file: &mut File, cancel: &AtomicBool) -> Result<[u8; 32], String> {
    let mut hash = Sha256::new();
    let mut chunk = [0_u8; 65536];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let n = file.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&chunk[..n]);
    }
    Ok(hash.finalize().into())
}

pub(crate) fn edit(
    input: &Path,
    output: &Path,
    changes: &[Change],
    cancel: &AtomicBool,
) -> Result<BTreeMap<String, Value>, String> {
    if changes.iter().any(|c| !FIELDS.contains(&c.field.as_str())) {
        return Err("Unsupported FLAC field".into());
    }
    let mut source = File::open(input).map_err(|e| e.to_string())?;
    let mut blocks = read_blocks(&mut source, cancel)?;
    let before = fields(&blocks)?;
    let mut comments = match blocks.iter().find(|b| b.kind == COMMENT) {
        Some(block) => parse_comments(&block.data)?,
        None => Comments {
            vendor: b"MetaForge".to_vec(),
            items: Vec::new(),
        },
    };
    for change in changes {
        let key = change
            .field
            .strip_prefix("FLAC:")
            .ok_or("Invalid FLAC field")?;
        comments.items.retain(|s| {
            !s.split_once('=')
                .is_some_and(|(k, _)| k.eq_ignore_ascii_case(key))
        });
        if let Some(value) = &change.value {
            comments.items.push(format!("{key}={value}"));
        }
    }
    let data = pack(&comments)?;
    if let Some(block) = blocks.iter_mut().find(|b| b.kind == COMMENT) {
        block.data = data;
    } else {
        blocks.push(Block {
            kind: COMMENT,
            data,
        });
    }
    let mut dest = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(output)
        .map_err(|e| e.to_string())?;
    dest.write_all(b"fLaC").map_err(|e| e.to_string())?;
    for (i, block) in blocks.iter().enumerate() {
        let n = block.data.len();
        let flag = if i + 1 == blocks.len() { 0x80 } else { 0 };
        dest.write_all(&[flag | block.kind, (n >> 16) as u8, (n >> 8) as u8, n as u8])
            .map_err(|e| e.to_string())?;
        dest.write_all(&block.data).map_err(|e| e.to_string())?;
    }
    let mut hash = Sha256::new();
    let mut chunk = [0_u8; 65536];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let n = source.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        dest.write_all(&chunk[..n]).map_err(|e| e.to_string())?;
        hash.update(&chunk[..n]);
    }
    dest.sync_all().map_err(|e| e.to_string())?;
    drop(dest);
    let mut check = File::open(output).map_err(|e| e.to_string())?;
    let verified = read_blocks(&mut check, cancel)?;
    let expected: [u8; 32] = hash.finalize().into();
    if verified != blocks || hash_remaining(&mut check, cancel)? != expected {
        return Err("FLAC block or audio payload verification failed".into());
    }
    let after = fields(&verified)?;
    for change in changes {
        let wanted = change.value.as_ref().map(|v| json!(v));
        if after.get(&change.field) != wanted.as_ref() {
            return Err(format!("Verification failed for {}", change.field));
        }
    }
    for (key, value) in &before {
        if !changes.iter().any(|c| c.field == *key) && after.get(key) != Some(value) {
            return Err(format!("Unrelated FLAC tag changed: {key}"));
        }
    }
    Ok(after)
}
