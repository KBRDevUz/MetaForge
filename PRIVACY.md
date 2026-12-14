# Privacy

MetaForge processes files locally. It does not collect telemetry, require accounts, or upload metadata. Exports may contain private information; review them before sharing. External metadata tools are invoked locally. Metadata removal does not guarantee anonymity.

Appearance preferences are saved locally in the platform configuration directory. Operation history is off by default. If explicitly enabled, up to 200 recent messages (which can contain paths or tool errors) are stored there. Disable the option to clear saved history; the Clear history action clears current and saved messages. If writing fails, the UI reports that previous data may remain. This is logical deletion, not secure erasure from disk or backups.

FLAC comment removal does not remove unrelated metadata blocks or guarantee anonymity. Office core property removal does not remove comments, revisions, embedded files, custom XML, or personal information in the document body. Originals remain unchanged.

MP3 edits preserve unrelated frames and audio bytes; native edits reject unsupported complex tags and known legacy trailers. Optional media preview uses local FFmpeg/FFplay with restricted input formats and file-only input protocols. No playback begins unless selected by the user. Other hidden or unrelated metadata may remain.
