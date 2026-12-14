# MetaForge

**Understand Every File. Control Every Detail.**

Local-first standalone metadata toolkit for RustyFiles, licensed under MIT.

## Status
Development foundation; not a public release. Windows builds and metadata operations must pass tests before distribution.

## Host integration
RustyFiles installs standalone ZIP archives verified against SHA-256. On Windows the archive must contain `metaforge.exe` at its root. The host starts community add-ons with `--theme` and `--lang`. Selected-file handoff is not a verified generic host capability; MetaForge will accept file picker, drag-and-drop and positional CLI paths instead.

See [integration research](docs/integration.md).
