use metaforge::{
    engine::{self, Change},
    export::{self, Format},
    tools,
};
use serde_json::json;
use std::{fs, sync::atomic::AtomicBool};

const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 2, 0,
    0, 0, 253, 212, 154, 115, 0, 0, 0, 22, 73, 68, 65, 84, 120, 156, 99, 52, 74, 153, 198, 192,
    192, 192, 196, 192, 192, 192, 192, 192, 0, 0, 13, 214, 1, 48, 164, 241, 60, 117, 0, 0, 0, 0,
    73, 69, 78, 68, 174, 66, 96, 130,
];

#[test]
fn actual_file_signature_and_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("image.png");
    fs::write(&file, PNG).unwrap();
    let report = engine::inspect(&file, &AtomicBool::new(false)).unwrap();
    assert_eq!(report.format, "PNG");
    assert_eq!(
        report.fields.get("FileSystem:SizeBytes"),
        Some(&json!(PNG.len()))
    );
}

#[test]
fn unsupported_changes_and_duplicate_fields_are_rejected() {
    let unsupported = Change {
        field: "File:FileName".into(),
        value: Some("other.png".into()),
    };
    assert!(engine::validate(&[unsupported]).is_err());
    let change = Change {
        field: "XMP-dc:Title".into(),
        value: Some("Hello".into()),
    };
    assert!(engine::validate(&[change.clone(), change]).is_err());
    let empty = Change {
        field: "XMP-dc:Title".into(),
        value: Some(String::new()),
    };
    assert!(engine::validate(&[empty]).is_err());
}

#[test]
fn no_clobber_and_cancelled_copy_leave_original_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("test.png");
    let output = dir.path().join("test-metaforge.png");
    fs::write(&input, PNG).unwrap();
    fs::write(&output, b"existing").unwrap();
    let change = Change {
        field: "XMP-dc:Title".into(),
        value: Some("Title".into()),
    };
    assert!(
        engine::edit_copy(&input, &output, &[change.clone()], &AtomicBool::new(false)).is_err()
    );
    assert_eq!(fs::read(&output).unwrap(), b"existing");
    assert_eq!(fs::read(&input).unwrap(), PNG);
    fs::remove_file(&output).unwrap();
    assert!(engine::edit_copy(&input, &output, &[change], &AtomicBool::new(true)).is_err());
    assert!(!output.exists());
    assert_eq!(fs::read(&input).unwrap(), PNG);
}

#[test]
fn export_and_comparison_are_structured() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("test.png");
    fs::write(&input, PNG).unwrap();
    let a = engine::inspect(&input, &AtomicBool::new(false)).unwrap();
    let mut b = a.clone();
    b.fields.insert("XMP-dc:Title".into(), json!("Changed"));
    let difference = engine::compare(&a, &b)
        .into_iter()
        .find(|d| d.field == "XMP-dc:Title")
        .unwrap();
    assert_eq!(difference.before, None);
    assert_eq!(difference.after, Some(json!("Changed")));
    for format in [Format::Json, Format::Csv, Format::Text, Format::Markdown] {
        let bytes = export::encode(&[a.clone(), b.clone()], format).unwrap();
        assert!(!bytes.is_empty());
    }
    let output = dir.path().join("report.json");
    engine::write_new(&output, &export::encode(&[a], Format::Json).unwrap()).unwrap();
    let original = fs::read(&output).unwrap();
    assert!(engine::write_new(&output, b"overwrite").is_err());
    assert_eq!(fs::read(output).unwrap(), original);
}

#[test]
fn malformed_input_is_not_edited() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("fake.png");
    fs::write(&input, b"not an image").unwrap();
    let output = dir.path().join("copy.png");
    let change = Change {
        field: "XMP-dc:Title".into(),
        value: Some("Title".into()),
    };
    assert!(engine::edit_copy(&input, &output, &[change], &AtomicBool::new(false)).is_err());
    assert!(!output.exists());
}

#[test]
fn exiftool_roundtrip_preserves_original_and_verifies_privacy() {
    let Some(tool) = tools::locate("exiftool") else {
        assert!(
            std::env::var_os("METAFORGE_REQUIRE_EXIFTOOL").is_none(),
            "ExifTool is required in this test environment"
        );
        eprintln!("ExifTool unavailable: integration roundtrip not exercised");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("synthetic.png");
    fs::write(&input, PNG).unwrap();
    let cancel = AtomicBool::new(false);
    let mut cmd = tools::exiftool(&tool);
    cmd.args([
        "-overwrite_original",
        "-XMP-dc:Creator=Private Person",
        "-XMP-dc:Description=Preserve me",
    ])
    .arg(&input);
    tools::run(cmd, &cancel).unwrap();
    let original_bytes = fs::read(&input).unwrap();
    let before = engine::inspect(&input, &cancel).unwrap();
    assert!(engine::privacy_candidates(&before).contains(&"XMP-dc:Creator".to_owned()));
    let edited = dir.path().join("edited.png");
    let report = engine::edit_copy(
        &input,
        &edited,
        &[Change {
            field: "XMP-dc:Title".into(),
            value: Some("New title".into()),
        }],
        &cancel,
    )
    .unwrap();
    assert_eq!(report.fields.get("XMP-dc:Title"), Some(&json!("New title")));
    assert_eq!(
        report.fields.get("XMP-dc:Description"),
        Some(&json!("Preserve me"))
    );
    assert_eq!(fs::read(&input).unwrap(), original_bytes);
    let cleaned = dir.path().join("cleaned.png");
    let report = engine::edit_copy(
        &edited,
        &cleaned,
        &[Change {
            field: "XMP-dc:Creator".into(),
            value: None,
        }],
        &cancel,
    )
    .unwrap();
    assert!(!report.fields.contains_key("XMP-dc:Creator"));
    let reopened = engine::inspect(&cleaned, &cancel).unwrap();
    assert!(!reopened.fields.contains_key("XMP-dc:Creator"));
    assert_eq!(
        reopened.fields.get("XMP-dc:Title"),
        Some(&json!("New title"))
    );
    assert_eq!(
        reopened.fields.get("XMP-dc:Description"),
        Some(&json!("Preserve me"))
    );
    assert_eq!(fs::read(input).unwrap(), original_bytes);
}

#[test]
fn wav_stream_metadata_from_ffprobe() {
    if tools::locate("ffprobe").is_none() {
        assert!(
            std::env::var_os("METAFORGE_REQUIRE_FFPROBE").is_none(),
            "ffprobe is required"
        );
        eprintln!("ffprobe unavailable: media integration not exercised");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("audio.wav");
    // PCM mono, 16-bit, 8 kHz, 800 silent samples.
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&1636_u32.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&8000_u32.to_le_bytes());
    wav.extend_from_slice(&16000_u32.to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&1600_u32.to_le_bytes());
    wav.resize(1644, 0);
    fs::write(&input, wav).unwrap();
    let report = engine::inspect(&input, &AtomicBool::new(false)).unwrap();
    assert_eq!(report.format, "WAV");
    let media = report
        .fields
        .get("Media:StreamsAndFormat")
        .expect("ffprobe stream report");
    assert_eq!(
        media.pointer("/streams/0/codec_name"),
        Some(&json!("pcm_s16le"))
    );
    assert_eq!(
        media.pointer("/streams/0/sample_rate"),
        Some(&json!("8000"))
    );
}

#[test]
fn bounded_preview_of_png_fixture() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("image.png");
    fs::write(&path, PNG).unwrap();
    let cancel = AtomicBool::new(false);
    let preview = metaforge::preview::load(&path, &cancel).unwrap();
    assert_eq!(preview.original_size, [2, 2]);
    assert_eq!([preview.width, preview.height], [2, 2]);
    assert_eq!(preview.rgba.len(), 16);
    assert!(metaforge::preview::load(&path, &AtomicBool::new(true)).is_err());
    fs::write(&path, b"broken png").unwrap();
    assert!(metaforge::preview::load(&path, &cancel).is_err());
}

#[test]
fn metadata_naming_sanitizes_paths_and_verifies_copies() {
    use metaforge::naming;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("image.png");
    fs::write(&source, PNG).unwrap();
    let cancel = AtomicBool::new(false);
    let mut report = engine::inspect(&source, &cancel).unwrap();
    report
        .fields
        .insert("XMP-dc:Title".into(), json!("../CON: a/b\\c"));
    let target = naming::destination(&report, "XMP-dc:Title").unwrap();
    assert_eq!(
        target.parent().unwrap(),
        fs::canonicalize(source.parent().unwrap())
            .unwrap()
            .as_path()
    );
    let name = target.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("mf-"));
    assert!(!name.contains(['/', '\\', ':']));
    naming::copy(&source, &target, &cancel).unwrap();
    assert_eq!(fs::read(&target).unwrap(), PNG);
    assert_eq!(fs::read(&source).unwrap(), PNG);
    assert!(naming::copy(&source, &target, &cancel).is_err());
    assert!(naming::destination(&report, "XMP-dc:Title").is_err());
    report
        .fields
        .insert("XMP-dc:Title".into(), json!("new title"));
    let next = naming::destination(&report, "XMP-dc:Title").unwrap();
    assert!(naming::copy(&source, &next, &AtomicBool::new(true)).is_err());
    assert!(!next.exists());
}

#[test]
fn privacy_and_comparison_exports_cover_all_formats() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("synthetic.png");
    fs::write(&path, PNG).unwrap();
    let mut before = engine::inspect(&path, &AtomicBool::new(false)).unwrap();
    before
        .fields
        .insert("XMP-dc:Creator".into(), json!("Private author"));
    let mut after = before.clone();
    after.path = dir.path().join("cleaned.png");
    after.fields.remove("XMP-dc:Creator");
    let differences = engine::compare(&before, &after);
    for format in [Format::Json, Format::Csv, Format::Text, Format::Markdown] {
        let compare =
            export::encode_comparison(&before.path, &after.path, &differences, format).unwrap();
        let privacy = export::encode_privacy(&before, format).unwrap();
        assert!(
            String::from_utf8(compare)
                .unwrap()
                .contains("XMP-dc:Creator")
        );
        assert!(
            String::from_utf8(privacy)
                .unwrap()
                .contains("Private author")
        );
    }
    let json_bytes = export::encode_privacy(&after, Format::Json).unwrap();
    let scan: serde_json::Value = serde_json::from_slice(&json_bytes).unwrap();
    assert_eq!(scan["complete_anonymization"], json!(false));
    assert!(
        scan["observed_sensitive_fields"]
            .get("XMP-dc:Creator")
            .is_none()
    );
}
