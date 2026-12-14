# RustyFiles integration

Research: https://github.com/gelenmedya/rustyfiles/blob/main/crates/rf-app/src/addons.rs
Launch behavior: https://github.com/gelenmedya/rustyfiles/blob/main/crates/rf-app/src/addons_page.rs
Catalog: https://github.com/gelenmedya/rustyfiles/blob/main/addons.json
HyperDownload: https://github.com/gelenmedya/hyperdownload

The Windows installer checks SHA-256, extracts the ZIP into a staging directory, requires metaforge.exe at its root and records the version in installed.json. Platform keys are x64 and arm64. Community entries use by: community and author. The generic Open action passes --theme and --lang, not selected files. HyperDownload RPC is host-specific. No host modification or generic RPC is required. Use positional file paths and the desktop picker; drag-and-drop is implemented in the desktop workspace. Language is accepted but English is the only initial UI language. Theme values system/light/dark/black are accepted.

A future upstream proposal may introduce an explicitly permissioned selected-file handoff. Do not submit a catalog entry until real release archives exist; generate SHA-256 and size from actual archives.

## Submission gates

Create the x64 and ARM64 candidate ZIPs only after CI is green and Cargo.lock is committed. Install them via the host's test manifest override before publishing. After verified assets are published, use tools/catalog.py to generate the exact catalog entry; it checks architecture, versioned URL, archive integrity, size and SHA-256. Never use synthetic test headers as release executables. Submit the generated entry to the maintainers in a separate PR; no upstream change has been submitted.
