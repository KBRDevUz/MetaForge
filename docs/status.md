# Engineering status

This is an initial implementation, not a release-ready claim.

## Implemented in source
- Local filesystem inspection, signature recognition, ExifTool JSON metadata and ffprobe stream reports.
- Desktop navigation, file picker, drag-and-drop, grouped inspection, filtering, copy editor, selective privacy scan, comparison, session history, and settings.
- Background jobs with cancellation and per-file results.
- JSON/CSV/TXT/Markdown file, comparison and privacy reports.
- Allowlisted image text edits/removals on new JPEG, PNG and TIFF copies; reread verification and no-clobber publication.
- Synthetic PNG and WAV fixtures, including real ExifTool and ffprobe integration tests.
- Bounded JPEG/PNG preview panel and metadata-named, SHA-256-verified copies.
- Shared application icon and Windows executable resource build.
- Catalog PE-architecture and checksum checks with synthetic Python tests.
- Native FLAC and DOCX/XLSX/PPTX core property inspection and copy-only edits; independent audio/member hash verification.
- Local theme preferences and opt-in persistent operation history (off by default).
- Native simple MP3 ID3v2.3/v2.4 copy editing, MPEG payload hashes and unrelated-frame verification.
- Bounded waveform/video frame generation and optional 30-second FFplay window.
- Batch filters, pause/resume at file boundaries, and retry failed/unfinished copies.
- Pinned Rust toolchain, locked native CI, real-asset packaging and gated draft release workflows.

## Required verification before release
- Windows x64 and ARM64 compilation; verify Prepare source generated/committed Cargo.lock and formatted source; pass Clippy.
- Real ExifTool tests across all claimed writable formats; validate Windows executable/path behavior.
- Native FLAC roundtrip and full real Office files opened in Office/LibreOffice for compatibility; tests currently include synthetic Office containers, not complete renderable documents. Real MP3/video fixture tests have been written; run them in Rust CI. Verify large files, malformed inputs, encoding and cancellation.
- Manual desktop rendering, keyboard/accessibility, file-picker, and RustyFiles installation smoke tests.
- Review unrelated metadata preservation, filesystem timestamps, and unsupported metadata cases.

## Deliberately not claimed
No in-place overwrites, arbitrary tag editing, native RustyFiles selected-file handoff, guaranteed anonymization, PDF metadata removal, complex ID3/other audio and non-OOXML document editing, in-place metadata renaming, or guaranteed embedded artwork rendering for every format. Metadata naming currently creates non-destructive copies; image preview covers JPEG and PNG. ExifTool and ffprobe are optional local programs and are not bundled. Language is accepted from the host but the initial UI is English. Comparison and privacy exports now cover all four report formats. UI screenshots are not available until a real desktop build is rendered.

## Verification evidence
A direct local FFprobe check of the synthetic PCM WAV fixture returned codec pcm_s16le and sample rate 8000; the PNG fixture passed a local image integrity check. These are independent tool/fixture checks, not a completed Rust integration test. GitHub Actions runs were queued at the time of this update; no green Rust or Windows build is claimed.

The 163-byte silent FLAC fixture added to tests/native_formats.rs was generated locally by FFmpeg and passed the standalone flac -t decoder integrity check. This verifies the input fixture only, not the Rust native editor. Office editing rejects missing/ambiguous core relationships, malformed XML, macros and signatures; package-level metadata such as ZIP headers may change even when member contents match. Native write paths and preferences tests have not yet been executed by Rust CI.

## Current independent checks
The local FFmpeg/ffprobe programs generated a real MP3 and MP4 and produced bounded waveform and frame PNG outputs with the same commands used by the preview implementation. FFplay exited successfully in a dummy SDL audio/video test, not a real Windows UI test. The catalog Python unit test passed locally and its two file hashes matched the repository. No Rust compiler is available locally and terminal access to github.com is unavailable. GitHub CI was still queued during development. No Rust integration test, native executable build, visual QA, release ZIP, or upstream installation has been verified as completed. Draft release creation and submission depend on actual passing gates. See docs/qa-checklist.md.
