# Release QA — required, not pre-checked

A release is **not** ready just because the source or a ZIP exists.

## Automated gates
- [ ] Cargo.lock is committed and all jobs build with --locked.
- [ ] Rustfmt and Clippy complete successfully.
- [ ] Linux integration tests run with actual ExifTool and FFmpeg.
- [ ] Native Windows x64 and ARM64 tests and builds succeed.
- [ ] ZIP checksum, PE architecture and archive entry validation pass.
- [ ] Release assets come from the same tested commit.

## Windows desktop and file-safety smoke tests
For each supported Windows architecture, record the OS, exact commit and test results.
- [ ] Launch via double-click and RustyFiles Settings > Add-ons > Open.
- [ ] Launch with --theme light/dark/black/system and --lang en and with Unicode/space-containing CLI file paths.
- [ ] Drag and drop, picker, selected-file inspector, missing/unsupported states, search, tab navigation and keyboard accessibility.
- [ ] At 100%, 125%, 150% DPI and narrow window sizes: check layout, contrast, scroll and clipping.
- [ ] Open real JPEG/PNG/TIFF files, edit an allowlisted field, compare before/after, and verify original hashes. Check privacy removal with a real GPS sample.
- [ ] Open actual FLAC and MP3 files; modify and remove tags; independently decode copies; compare unchanged audio payloads.
- [ ] Open real DOCX/XLSX/PPTX files in Office or LibreOffice before and after editing; ensure content, images, worksheets, slides and unrelated properties survive.
- [ ] Check waveform, video frame, artwork where available, FFplay clip, cancel, and window close during processing.
- [ ] Batch mixed supported/unsupported files, existing destination conflicts, Unicode names, cancellation, and failure recovery.
- [ ] Export all available report formats; verify no overwriting and spreadsheet formula protection.
- [ ] Confirm local history is off by default, persists only after opt-in and can be cleared.
- [ ] Test without optional tools: clear messages and native-format features still work.
- [ ] Capture real screenshots of the running desktop app; do not use generated mockups.

## RustyFiles integration
- [ ] With a separate test configuration, point RUSTYFILES_ADDONS_MANIFEST at the generated local candidate manifest.
- [ ] Install using the host's SHA-256 check; confirm root metaforge.exe and installed.json.
- [ ] Open from the add-on settings, inspect a file, and exit normally.
- [ ] Verify removing MetaForge through the host does not change source files.
- [ ] Verify update behavior in a separate disposable test environment when a second real build is available.
- [ ] Check that no unsupported selected-file RPC or context menu is advertised.
- [ ] Generate and review the final catalog entry from real published archives before proposing an upstream PR.

## Evidence
Record screenshots, CI run URLs and the exact asset hashes in the release review. Any unchecked or failed item blocks publication. The initial build remains a development candidate until these checks are complete.
