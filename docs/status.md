# Engineering status

This is an initial implementation, not a release-ready claim.

## Implemented in source
- Local filesystem inspection, signature recognition, ExifTool JSON metadata and ffprobe stream reports.
- Desktop navigation, file picker, drag-and-drop, grouped inspection, filtering, copy editor, selective privacy scan, comparison, session history, and settings.
- Background jobs with cancellation and per-file results.
- JSON/CSV/TXT/Markdown file reports and JSON comparison/privacy reports.
- Allowlisted text edits/removals on new JPEG, PNG and TIFF copies only; reread verification and no-clobber publication.
- Synthetic PNG tests including optional real ExifTool roundtrip.

## Required verification before release
- Windows x64 and ARM64 compilation; lock dependencies; actual Rust formatting and Clippy.
- Real ExifTool tests across all claimed writable formats; validate Windows executable/path behavior.
- Real audio/video/document fixtures, large files, malformed inputs, encoding, and cancellation.
- Manual desktop rendering, keyboard/accessibility, file-picker, and RustyFiles installation smoke tests.
- Review unrelated metadata preservation, filesystem timestamps, and unsupported metadata cases.

## Deliberately not claimed
No in-place overwrites, arbitrary tag editing, native RustyFiles selected-file handoff, guaranteed anonymization, PDF metadata removal, audio/document editing, batch metadata renaming, persistent history/preferences, image/media preview, or embedded artwork preview. ExifTool and ffprobe are optional local programs and are not bundled. Language is accepted from the host but the initial UI is English. Comparison and privacy exports are JSON only. UI screenshots are not available until a real desktop build is rendered.
