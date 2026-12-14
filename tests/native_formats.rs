use metaforge::engine::{self, Change};
use serde_json::json;
use std::{
    fs,
    fs::File,
    io::{Read, Write},
    path::Path,
    sync::atomic::AtomicBool,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

// Real, 0.1-second silent mono FLAC generated with FFmpeg, validated by flac -t.
const FLAC: &[u8] = &[
    102, 76, 97, 67, 0, 0, 0, 34, 2, 64, 2, 64, 0, 0, 11, 0, 0, 12, 1, 244, 0, 240, 0, 0, 3, 32,
    106, 208, 15, 71, 216, 173, 79, 18, 0, 91, 34, 178, 202, 164, 143, 120, 132, 0, 0, 94, 12, 0,
    0, 0, 76, 97, 118, 102, 54, 49, 46, 55, 46, 49, 48, 51, 4, 0, 0, 0, 14, 0, 0, 0, 116, 105, 116,
    108, 101, 61, 79, 114, 105, 103, 105, 110, 97, 108, 14, 0, 0, 0, 97, 114, 116, 105, 115, 116,
    61, 80, 114, 105, 118, 97, 116, 101, 10, 0, 0, 0, 97, 108, 98, 117, 109, 61, 75, 101, 101, 112,
    20, 0, 0, 0, 101, 110, 99, 111, 100, 101, 114, 61, 76, 97, 118, 102, 54, 49, 46, 55, 46, 49,
    48, 51, 255, 248, 36, 8, 0, 202, 0, 0, 0, 206, 118, 255, 248, 100, 8, 1, 223, 229, 0, 0, 0,
    207, 10,
];

fn audio_payload(bytes: &[u8]) -> &[u8] {
    let mut i = 4;
    loop {
        let end = bytes[i] & 128 != 0;
        let len =
            (bytes[i + 1] as usize) * 65536 + (bytes[i + 2] as usize) * 256 + bytes[i + 3] as usize;
        i += 4 + len;
        if end {
            return &bytes[i..];
        }
    }
}

#[test]
fn flac_native_edit_and_clean_without_reencoding() {
    let root = tempfile::tempdir().unwrap();
    let original = root.path().join("sound.flac");
    let copy = root.path().join("sound-clean.flac");
    fs::write(&original, FLAC).unwrap();
    let cancel = AtomicBool::new(false);
    let before = engine::inspect(&original, &cancel).unwrap();
    assert_eq!(before.fields.get("FLAC:ARTIST"), Some(&json!("Private")));
    let report = engine::edit_copy(
        &original,
        &copy,
        &[
            Change {
                field: "FLAC:TITLE".into(),
                value: Some("New song".into()),
            },
            Change {
                field: "FLAC:ARTIST".into(),
                value: None,
            },
        ],
        &cancel,
    )
    .unwrap();
    assert_eq!(report.fields.get("FLAC:TITLE"), Some(&json!("New song")));
    assert!(!report.fields.contains_key("FLAC:ARTIST"));
    assert_eq!(report.fields.get("FLAC:ALBUM"), Some(&json!("Keep")));
    assert_eq!(fs::read(&original).unwrap(), FLAC);
    assert_eq!(
        audio_payload(&fs::read(&copy).unwrap()),
        audio_payload(FLAC)
    );
    assert_eq!(
        engine::inspect(&copy, &cancel)
            .unwrap()
            .fields
            .get("FLAC:TITLE"),
        Some(&json!("New song"))
    );
    assert!(
        engine::edit_copy(
            &original,
            &copy,
            &[Change {
                field: "FLAC:TITLE".into(),
                value: Some("Other".into())
            }],
            &cancel
        )
        .is_err()
    );
}

const CORE: &str = r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Original</dc:title><dc:creator>Private</dc:creator><dc:description>Preserve</dc:description></cp:coreProperties>"#;
const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

fn package(path: &Path, ext: &str, core: &str, signed: bool) -> &'static str {
    let (main, kind) = match ext {
        "docx" => ("word/document.xml", "wordprocessingml.document"),
        "xlsx" => ("xl/workbook.xml", "spreadsheetml.sheet"),
        "pptx" => ("ppt/presentation.xml", "presentationml.presentation"),
        _ => panic!("fixture type"),
    };
    let types = format!(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/{main}" ContentType="application/vnd.openxmlformats-officedocument.{kind}.main+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#
    );
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, bytes) in [
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", RELS.as_bytes()),
        ("docProps/core.xml", core.as_bytes()),
        (main, b"<synthetic-content/>".as_slice()),
        ("docProps/custom.xml", b"<keep/>".as_slice()),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    if signed {
        zip.start_file("_xmlsignatures/sig1.xml", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"<signature/>").unwrap();
    }
    zip.finish().unwrap();
    main
}

fn read_part(path: &Path, name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(File::open(path).unwrap()).unwrap();
    let mut member = archive.by_name(name).unwrap();
    let mut bytes = Vec::new();
    member.read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn office_native_edit_preserves_other_members() {
    let root = tempfile::tempdir().unwrap();
    let cancel = AtomicBool::new(false);
    for ext in ["docx", "xlsx", "pptx"] {
        let source = root.path().join(format!("original.{ext}"));
        let target = root.path().join(format!("clean.{ext}"));
        let main = package(&source, ext, CORE, false);
        let before = fs::read(&source).unwrap();
        let report = engine::edit_copy(
            &source,
            &target,
            &[
                Change {
                    field: "Office:Title".into(),
                    value: Some("A & B <2026>".into()),
                },
                Change {
                    field: "Office:Author".into(),
                    value: None,
                },
                Change {
                    field: "Office:Keywords".into(),
                    value: Some("Added tag".into()),
                },
            ],
            &cancel,
        )
        .unwrap();
        assert_eq!(
            report.fields.get("Office:Title"),
            Some(&json!("A & B <2026>"))
        );
        assert!(!report.fields.contains_key("Office:Author"));
        assert_eq!(
            report.fields.get("Office:Description"),
            Some(&json!("Preserve"))
        );
        assert_eq!(
            report.fields.get("Office:Keywords"),
            Some(&json!("Added tag"))
        );
        assert_eq!(fs::read(&source).unwrap(), before);
        assert_eq!(read_part(&source, main), read_part(&target, main));
        assert_eq!(
            read_part(&source, "docProps/custom.xml"),
            read_part(&target, "docProps/custom.xml")
        );
        let reopened = engine::inspect(&target, &cancel).unwrap();
        assert_eq!(reopened.format, ext.to_ascii_uppercase());
        assert_eq!(
            reopened.fields.get("Office:Title"),
            report.fields.get("Office:Title")
        );
    }
}

#[test]
fn signed_or_malformed_office_packages_are_not_published() {
    let root = tempfile::tempdir().unwrap();
    let src = root.path().join("signed.docx");
    let out = root.path().join("copy.docx");
    let cancel = AtomicBool::new(false);
    let changes = [Change {
        field: "Office:Title".into(),
        value: Some("New".into()),
    }];
    package(&src, "docx", CORE, true);
    assert!(engine::edit_copy(&src, &out, &changes, &cancel).is_err());
    assert!(!out.exists());
    package(&src, "docx", "<invalid>", false);
    assert!(engine::edit_copy(&src, &out, &changes, &cancel).is_err());
    assert!(!out.exists());
}
