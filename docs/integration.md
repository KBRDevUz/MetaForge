# RustyFiles integration

Research: https://github.com/gelenmedya/rustyfiles/blob/main/crates/rf-app/src/addons.rs
Launch behavior: https://github.com/gelenmedya/rustyfiles/blob/main/crates/rf-app/src/addons_page.rs
Catalog: https://github.com/gelenmedya/rustyfiles/blob/main/addons.json
HyperDownload: https://github.com/gelenmedya/hyperdownload

The Windows installer checks SHA-256, extracts the ZIP into a staging directory, requires metaforge.exe at its root and records the version in installed.json. Platform keys are x64 and arm64. Community entries use by: community and author. The generic Open action passes --theme and --lang, not selected files. HyperDownload RPC is host-specific. No host modification or generic RPC is required. Use positional file paths and the desktop picker; drag-and-drop is implemented in the desktop workspace. Language is accepted but English is the only initial UI language. Theme values system/light/dark/black are accepted.

A future upstream proposal may introduce an explicitly permissioned selected-file handoff. Do not submit a catalog entry until real release archives exist; generate SHA-256 and size from actual archives.

## Submission gates

Create the x64 and ARM64 candidate ZIPs only after CI is green and Cargo.lock is committed. Install them via the host's test manifest override before publishing. After verified assets are published, use tools/catalog.py to generate the exact catalog entry; it checks architecture, versioned URL, archive integrity, size and SHA-256. Never use synthetic test headers as release executables. Submit the generated entry to the maintainers in a separate PR; no upstream change has been submitted.


## Local installation smoke test (Windows)

After CI and both package jobs complete successfully, download and extract the two workflow artifacts so the versioned ZIPs are accessible. From the MetaForge source directory, run:

```powershell
python tools/smoke_manifest.py --version 0.1.0 --x64 "dist/metaforge-0.1.0-x64.zip" --arm64 "dist/metaforge-0.1.0-arm64.zip" | Set-Content -Encoding utf8 "dist/local-addons.json"
$env:RUSTYFILES_ADDONS_MANIFEST = (Resolve-Path "dist/local-addons.json").Path
# Start an isolated RustyFiles test installation from this PowerShell environment.
```

Use a disposable portable installation or separate host data directory. Open Settings > Add-ons, install MetaForge, verify installed.json and use Open. Verify drag/drop and explicit command-line paths. Do not modify a user's primary RustyFiles configuration or falsely claim a selected-file integration API.

## Upstream submission proposal

After real Windows QA is complete, publish the draft release and download both actual public release assets. Use tools/catalog.py with the published asset URLs to produce the community entry. Add only that entry to the upstream addons.json in a dedicated fork/PR.

Suggested PR title: Add MetaForge as a community metadata add-on

Suggested body:
- MetaForge is a standalone MIT-licensed application; it does not inject code into RustyFiles.
- The archive contains metaforge.exe at the root, one build per x64/arm64 architecture.
- The generic Open arguments (--theme and --lang) are accepted.
- Metadata processing is local. No automatic network access, uploads or mandatory accounts.
- The catalog's sizes and checksums must be generated from the real released ZIPs.
- Attach the actual CI run, smoke-test evidence and screenshots.
- Selected-file handoff is not claimed. A future optional host-managed file-path handoff would require a separately reviewed, explicit integration contract.

No PR has been opened and no entry has been submitted with invented checksums.
