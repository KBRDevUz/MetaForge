//! Native Office Open XML core properties, no execution or extraction of document content.
use crate::engine::Change;
use roxmltree::{Document, ParsingOptions};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, OpenOptions},
    io::{Read, Write},
    ops::Range,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const CORE: &str = "docProps/core.xml";
const TYPES: &str = "[Content_Types].xml";
const RELS: &str = "_rels/.rels";
const CP: &str = "http://schemas.openxmlformats.org/package/2006/metadata/core-properties";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const DCT: &str = "http://purl.org/dc/terms/";
const CT: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CORE_REL: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const XML_LIMIT: u64 = 2 * 1024 * 1024;
const TOTAL_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

pub const FIELDS: &[&str] = &[
    "Office:Title",
    "Office:Subject",
    "Office:Author",
    "Office:Keywords",
    "Office:Description",
    "Office:Category",
    "Office:LastModifiedBy",
];
pub const PRIVATE: &[&str] = &[
    "Office:Author",
    "Office:LastModifiedBy",
    "Office:Created",
    "Office:Modified",
];

fn spec(field: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match field {
        "Office:Title" => (DC, "title", "dc"),
        "Office:Subject" => (DC, "subject", "dc"),
        "Office:Author" => (DC, "creator", "dc"),
        "Office:Keywords" => (CP, "keywords", "cp"),
        "Office:Description" => (DC, "description", "dc"),
        "Office:Category" => (CP, "category", "cp"),
        "Office:LastModifiedBy" => (CP, "lastModifiedBy", "cp"),
        "Office:Created" => (DCT, "created", "dcterms"),
        "Office:Modified" => (DCT, "modified", "dcterms"),
        _ => return None,
    })
}

fn parse(xml: &str) -> Result<Document<'_>, String> {
    if xml.contains("<!DOCTYPE") {
        return Err("DTD is not supported".into());
    }
    Document::parse_with_options(
        xml,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 50000,
            ..Default::default()
        },
    )
    .map_err(|e| format!("Invalid Office XML: {e}"))
}

fn xml_entry(archive: &mut ZipArchive<File>, name: &str) -> Result<String, String> {
    let entry = archive.by_name(name).map_err(|e| format!("{name}: {e}"))?;
    if entry.size() > XML_LIMIT {
        return Err(format!("{name} exceeds XML limit"));
    }
    let mut bytes = Vec::new();
    entry
        .take(XML_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > XML_LIMIT {
        return Err("Office XML exceeds limit".into());
    }
    String::from_utf8(bytes).map_err(|_| "Only UTF-8 Office XML is supported".into())
}

fn open_package(path: &Path) -> Result<ZipArchive<File>, String> {
    ZipArchive::new(File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

pub fn extension(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    matches!(ext.as_str(), "docx" | "xlsx" | "pptx").then_some(ext)
}

fn validate_package(
    archive: &mut ZipArchive<File>,
    ext: &str,
    editing: bool,
    cancel: &AtomicBool,
) -> Result<(), String> {
    if archive.len() > 20000 {
        return Err("Too many Office package entries".into());
    }
    let mut seen = BTreeSet::new();
    let mut total = 0_u64;
    for index in 0..archive.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?;
        let lower = name.to_ascii_lowercase();
        if name.is_empty()
            || name.starts_with('/')
            || name.contains(['\\', ':', '\0'])
            || name
                .trim_end_matches('/')
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == "..")
            || !seen.insert(lower.clone())
            || entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000)
        {
            return Err(format!("Unsafe or duplicate package entry: {name}"));
        }
        if editing
            && (lower.starts_with("_xmlsignatures/")
                || lower.contains("vbaproject")
                || lower.contains("origin.sigs")
                || lower.contains("signature"))
        {
            return Err("Signed or macro-enabled packages are not writable".into());
        }
        total = total
            .checked_add(entry.size())
            .ok_or("Package size overflow")?;
        if total > TOTAL_LIMIT {
            return Err("Office uncompressed size exceeds 2 GiB".into());
        }
    }
    let (main, media) = match ext {
        "docx" => (
            "word/document.xml",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
        ),
        "xlsx" => (
            "xl/workbook.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
        ),
        "pptx" => (
            "ppt/presentation.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
        ),
        _ => return Err("Unsupported Office file extension".into()),
    };
    if archive.by_name(main).is_err() {
        return Err("Missing expected Office main part".into());
    }
    let types = xml_entry(archive, TYPES)?;
    let doc = parse(&types)?;
    if !doc.root_element().has_tag_name((CT, "Types")) {
        return Err("Invalid content types root".into());
    }
    let main_name = format!("/{main}");
    let found_main = doc.root_element().children().any(|n| {
        n.has_tag_name((CT, "Override"))
            && n.attribute("PartName") == Some(main_name.as_str())
            && n.attribute("ContentType") == Some(media)
    });
    let found_core = doc.root_element().children().any(|n| {
        n.has_tag_name((CT, "Override"))
            && n.attribute("PartName") == Some("/docProps/core.xml")
            && n.attribute("ContentType")
                == Some("application/vnd.openxmlformats-package.core-properties+xml")
    });
    if !found_main || !found_core {
        return Err(
            "Office package content types do not match its extension or core properties".into(),
        );
    }
    if editing && types.to_ascii_lowercase().contains("digital-signature") {
        return Err("Signed packages are not writable".into());
    }
    let rels = xml_entry(archive, RELS)?;
    let doc = parse(&rels)?;
    if !doc.root_element().has_tag_name((REL, "Relationships")) {
        return Err("Invalid package relationships".into());
    }
    let core_count = doc
        .root_element()
        .children()
        .filter(|n| {
            n.has_tag_name((REL, "Relationship"))
                && n.attribute("Type") == Some(CORE_REL)
                && matches!(
                    n.attribute("Target"),
                    Some("docProps/core.xml" | "/docProps/core.xml")
                )
                && !n
                    .attribute("TargetMode")
                    .is_some_and(|v| v.eq_ignore_ascii_case("External"))
        })
        .count();
    if core_count != 1 {
        return Err("Missing or ambiguous Office core-properties relationship".into());
    }
    Ok(())
}

fn properties(xml: &str) -> Result<BTreeMap<String, Value>, String> {
    let doc = parse(xml)?;
    let root = doc.root_element();
    if !root.has_tag_name((CP, "coreProperties")) {
        return Err("Invalid core-properties root".into());
    }
    let mut result = BTreeMap::new();
    for field in FIELDS.iter().chain(PRIVATE.iter()) {
        let (ns, name, _) = spec(field).ok_or("Unknown property")?;
        let mut nodes = root.children().filter(|node| node.has_tag_name((ns, name)));
        if let Some(node) = nodes.next() {
            if nodes.next().is_some() || node.children().any(|n| !n.is_text()) {
                return Err(format!("Ambiguous or complex Office property: {field}"));
            }
            let text: String = node
                .children()
                .filter_map(|n| n.text())
                .collect::<Vec<_>>()
                .join("");
            result.insert((*field).to_owned(), json!(text));
        }
    }
    Ok(result)
}

fn escape_xml(value: &str) -> Result<String, String> {
    let mut text = String::new();
    for ch in value.chars() {
        match ch {
            '&' => text.push_str("&amp;"),
            '<' => text.push_str("&lt;"),
            '>' => text.push_str("&gt;"),
            '\t' | '\n' => text.push(ch),
            c if c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}') => {
                return Err("Invalid XML character".into());
            }
            _ => text.push(ch),
        }
    }
    Ok(text)
}

fn patch(xml: &str, changes: &[Change]) -> Result<String, String> {
    properties(xml)?;
    let doc = parse(xml)?;
    let root = doc.root_element();
    let mut replacements: Vec<(Range<usize>, String)> = Vec::new();
    let mut added = String::new();
    for change in changes {
        let (ns, name, prefix) = spec(&change.field).ok_or("Unsupported Office property")?;
        if change.value.is_some() && !FIELDS.contains(&change.field.as_str()) {
            return Err("Office timestamps can only be removed".into());
        }
        let existing = root.children().find(|node| node.has_tag_name((ns, name)));
        let replacement = match &change.value {
            None => String::new(),
            Some(value) => {
                if existing.is_some_and(|node| node.attributes().len() != 0) {
                    return Err("Refusing to rewrite a property with extra attributes".into());
                }
                format!(
                    "<{prefix}:{name} xmlns:{prefix}=\"{ns}\">{}</{prefix}:{name}>",
                    escape_xml(value)?
                )
            }
        };
        if let Some(node) = existing {
            replacements.push((node.range(), replacement));
        } else if change.value.is_some() {
            added.push_str(&replacement);
        }
    }
    if !added.is_empty() {
        let range = root.range();
        let close = xml[range.clone()]
            .rfind("</")
            .ok_or("Adding properties to a self-closing root is unsupported")?
            + range.start;
        replacements.push((close..close, added));
    }
    replacements.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut result = xml.to_owned();
    for (range, value) in replacements {
        result.replace_range(range, &value);
    }
    if result.len() as u64 > XML_LIMIT {
        return Err("Modified XML exceeds limit".into());
    }
    let before = properties(xml)?;
    let after = properties(&result)?;
    for change in changes {
        let wanted = change.value.as_ref().map(|v| json!(v));
        if after.get(&change.field) != wanted.as_ref() {
            return Err(format!(
                "Office property verification failed: {}",
                change.field
            ));
        }
    }
    for (key, value) in before {
        if !changes.iter().any(|c| c.field == key) && after.get(&key) != Some(&value) {
            return Err(format!("Unrelated Office property changed: {key}"));
        }
    }
    Ok(result)
}

fn fingerprint(
    archive: &mut ZipArchive<File>,
    cancel: &AtomicBool,
) -> Result<BTreeMap<String, (u64, [u8; 32])>, String> {
    let mut result = BTreeMap::new();
    let mut total = 0_u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        if name == CORE {
            continue;
        }
        let expected = entry.size();
        let mut count = 0_u64;
        let mut digest = Sha256::new();
        let mut buf = [0; 65536];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            let n = entry.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            count += n as u64;
            total += n as u64;
            if count > expected || total > TOTAL_LIMIT {
                return Err("Office decompression limit exceeded".into());
            }
            digest.update(&buf[..n]);
        }
        if count != expected {
            return Err(format!("Office member size mismatch: {name}"));
        }
        result.insert(name, (count, digest.finalize().into()));
    }
    Ok(result)
}

pub fn inspect(
    path: &Path,
    ext: &str,
    cancel: &AtomicBool,
) -> Result<BTreeMap<String, Value>, String> {
    let mut archive = open_package(path)?;
    validate_package(&mut archive, ext, false, cancel)?;
    properties(&xml_entry(&mut archive, CORE)?)
}

pub(crate) fn edit(
    input: &Path,
    output: &Path,
    ext: &str,
    changes: &[Change],
    cancel: &AtomicBool,
) -> Result<BTreeMap<String, Value>, String> {
    let mut source = open_package(input)?;
    validate_package(&mut source, ext, true, cancel)?;
    let xml = xml_entry(&mut source, CORE)?;
    let modified = patch(&xml, changes)?;
    let expected = fingerprint(&mut source, cancel)?;
    let dest = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(output)
        .map_err(|e| e.to_string())?;
    let mut zip = ZipWriter::new(dest);
    for i in 0..source.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let entry = source.by_index(i).map_err(|e| e.to_string())?;
        if entry.name().map_err(|e| e.to_string())? == CORE {
            let options =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            zip.start_file(CORE, options).map_err(|e| e.to_string())?;
            zip.write_all(modified.as_bytes())
                .map_err(|e| e.to_string())?;
        } else {
            zip.raw_copy_file(entry).map_err(|e| e.to_string())?;
        }
    }
    zip.finish()
        .map_err(|e| e.to_string())?
        .sync_all()
        .map_err(|e| e.to_string())?;
    let mut verify = open_package(output)?;
    validate_package(&mut verify, ext, true, cancel)?;
    if xml_entry(&mut verify, CORE)? != modified || fingerprint(&mut verify, cancel)? != expected {
        return Err("Office package verification failed; copy discarded".into());
    }
    properties(&modified)
}
