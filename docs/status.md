# Engineering status

This is an initial implementation, not a release-ready claim.

## Implemented in source
- Local filesystem inspection, signature recognition, ExifTool JSON metadata and ffprobe stream reports.
- Desktop navigation, file picker, drag-and-drop, grouped inspection, filtering, copy editor, selective privacy scan, comparison, session history, and settings.
- Background jobs with cancellation and per-file results.
- JSON/CSV/TXT/Markdown file reports and JSON comparison/privacy reports.
- Allowlisted text edits/removals on new JPEG, PNG and TIFF copies only; reread verification and no-clobber publication.
- Synthetic PNG and WAV fixtures, including real ExifTool and ffprobe integration tests.
- Bounded JPEG/PNG preview panel and metadata-named, SHA-256-verified copies.
- Shared application icon and Windows executable resource build.
- Catalog PE-architecture and checksum checks with synthetic Python tests.

## Required verification before release
- Windows x64 and ARM64 compilation; retrieve and commit reviewed Cargo.lock; apply rustfmt correction patch and pass Clippy.
- Real ExifTool tests across all claimed writable formats; validate Windows executable/path behavior.
- Real audio/video/document fixtures, large files, malformed inputs, encoding, and cancellation.
- Manual desktop rendering, keyboard/accessibility, file-picker, and RustyFiles installation smoke tests.
- Review unrelated metadata preservation, filesystem timestamps, and unsupported metadata cases.

## Deliberately not claimed
No in-place overwrites, arbitrary tag editing, native RustyFiles selected-file handoff, guaranteed anonymization, PDF metadata removal, audio/document editing, in-place metadata renaming, persistent history/preferences, non-image media preview, or embedded artwork preview. Metadata naming currently creates non-destructive copies; image preview covers JPEG and PNG. ExifTool and ffprobe are optional local programs and are not bundled. Language is accepted from the host but the initial UI is English. Comparison and privacy exports are JSON only. UI screenshots are not available until a real desktop build is rendered.

## Verification evidence
A direct local FFprobe check of the synthetic PCM WAV fixture returned codec pcm_s16le and sample rate 8000; the PNG fixture passed a local image integrity check. These are independent tool/fixture checks, not a completed Rust integration test. GitHub Actions runs were queued at the time of this update; no green Rust or Windows build is claimed.
