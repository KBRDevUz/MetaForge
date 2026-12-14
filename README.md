<p align="center"><img src="assets/logo.svg" width="96" alt="MetaForge logo"></p>

# MetaForge

**Understand Every File. Control Every Detail.**

MetaForge is an independent local-first metadata desktop toolkit intended for RustyFiles Community Add-ons. No accounts, telemetry or automatic uploads.

> Development build. Source implementation is available; successful Windows builds, metadata roundtrips and desktop QA must be verified before public release.

## Features in the current source
- Inspector: filesystem properties, file signatures, grouped embedded metadata from ExifTool, media stream information from ffprobe, and on-demand JPEG/PNG thumbnails, FFmpeg waveform and video frame previews.
- Editor: allowlisted XMP fields on JPEG/PNG/TIFF, native FLAC Vorbis Comments, simple MP3 ID3v2.3/v2.4 text frames, and core properties on verified DOCX/XLSX/PPTX copies.
- Privacy cleaner: find selected observed location, identity, device and timestamp fields and remove supported tags from new copies.
- Batch: inspect, retry inspections, apply a common copy edit, export file reports, or create SHA-256-verified copies named from observed metadata. Filter by filename/format, pause between files, and retry failed or unfinished copy operations.
- Compare: before/after values, including fields not observed in one report.
- Export: JSON, CSV, TXT and Markdown file reports; JSON/CSV/TXT/Markdown comparison and privacy reports.
- Optional local history (off by default), persistent appearance, progress, cancellation, light/dark/black appearance, file picker and drag-and-drop.

## Format and safety notes
ExifTool and ffprobe are optional external local tools; their actual coverage depends on the installed version and input. Without them, basic filesystem inspection remains available. Unknown/missing metadata is not fabricated. Current editing is intentionally copy-only and restricted by signature and an allowlist. FLAC editing preserves non-comment blocks and the audio payload; Office editing verifies other ZIP members by SHA-256. Signed/macro-enabled Office packages are rejected. Complex ID3 tags, other audio editing, PDF editing, full anonymization and in-place renaming are not supported. MP3 editing preserves audio bytes and unrelated frames, and rejects extended/flagged tags and known legacy ID3v1/APEv2 trailers. Media preview uses optional FFmpeg and short playback uses optional FFplay. Native FLAC, simple MP3 and Office inspection does not require ExifTool. JPEG/PNG previews have compressed-file and decoder limits. Metadata-based naming creates new copies, not destructive renames. See [engineering status](docs/status.md).

## Build from source
Install the pinned Rust 1.100.1 toolchain (edition 2024), a native C/C++ toolchain and, on Windows, Visual Studio Build Tools with the Desktop development with C++ workload. Install a trusted ExifTool and optionally ffprobe, ffmpeg and ffplay separately, add their folders to PATH or place the binaries and their required runtime files in a `tools` directory next to the MetaForge executable.

```sh
cargo run --release
cargo test --all-targets
cargo clippy --all-targets
cargo fmt --all -- --check
```

On Linux install the system X11/Wayland, GL and xkbcommon development libraries as listed in CI. With the required ExifTool installed, set `METAFORGE_REQUIRE_EXIFTOOL=1` to require the real metadata roundtrip test. Current supported source targets are Windows x64 and intended ARM64; actual compatibility is subject to CI and manual smoke tests.

## Usage
Open files through the picker, drag them into the window, or pass paths as positional arguments. In Editor or Privacy cleaner, review the proposed destination and changes, then explicitly confirm. Output files use the suffix `-metaforge`; existing outputs and originals are never replaced. Use Compare to inspect an original and its edited copy. Export reports only when you are comfortable with the embedded personal information they may contain.

## RustyFiles integration
The host installs SHA-256 verified release ZIPs with `metaforge.exe` at the archive root. Its generic Open action passes `--theme` and `--lang`; selected-file handoff is not a verified generic capability. The initial UI is English. See [integration research](docs/integration.md).

No official catalog entry or binary release is published yet. CI requires a committed Cargo.lock and tests Linux plus native Windows x64 and ARM64. The Prepare source workflow formats and resolves dependencies and pushes the generated source/lock changes only if main has not advanced. Package automatically builds candidates from a successful CI main commit; a manual run can create a draft release after the same gates. Complete the [release QA checklist](docs/qa-checklist.md) before publishing the draft. Generate a manifest candidate from actual published assets with `tools/catalog.py` only after release verification.

## Architecture
- `src/engine.rs`: metadata models, file inspection, copy-only mutation and comparison.
- `src/tools.rs`: bounded local subprocess execution.
- `src/export.rs`: report formats and spreadsheet-formula safety.
- `src/main.rs`: egui desktop workspace and background job coordination.
- `src/preview.rs`: bounded local JPEG/PNG thumbnail decoding.
- `src/naming.rs`: sanitized metadata filenames and verified copy publication.
- `src/icon.rs` and `build.rs`: application brand icon and Windows resource embedding.
- `src/flac.rs`: native Vorbis Comment parsing and verified audio preservation.
- `src/office.rs`: namespace-aware core XML editing and verified package members.
- `src/preferences.rs`: local appearance and explicit opt-in history persistence.
- `src/mp3.rs`: bounded native ID3 parsing and copy-only editing with unchanged MPEG payload verification.
- `tests/engine.rs`: synthetic fixture tests and real ExifTool roundtrip.
- `tests/native_formats.rs`: real silent FLAC and synthetic Office transaction tests (not full document rendering tests).
- `tests/media.rs`: FFmpeg-generated real MP3/video fixtures and roundtrip tests.

## Privacy, security and contributing
See [PRIVACY.md](PRIVACY.md), [SECURITY.md](SECURITY.md), [CONTRIBUTING.md](CONTRIBUTING.md), and [CHANGELOG.md](CHANGELOG.md). Licensed under [MIT](LICENSE).
