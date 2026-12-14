#!/usr/bin/env python3
"""Generate a RustyFiles manifest candidate from actual local release ZIPs.
Pass the exact published asset URLs. Never publishes or edits upstream.
"""
import argparse
import hashlib
import json
from pathlib import Path
import zipfile
from urllib.parse import urlparse

def describe(archive: Path, url: str) -> dict:
    parsed = urlparse(url)
    if parsed.scheme != "https" or parsed.netloc != "github.com":
        raise ValueError("Expected an HTTPS GitHub release URL")
    expected = f"/KBRDevUz/MetaForge/releases/download/"
    if not parsed.path.startswith(expected) or parsed.path.rsplit("/", 1)[-1] != archive.name:
        raise ValueError("Asset URL must match the MetaForge archive name")
    with zipfile.ZipFile(archive) as z:
        if "metaforge.exe" not in z.namelist():
            raise ValueError("metaforge.exe is missing from archive root")
        with z.open("metaforge.exe") as executable:
            if executable.read(2) != b"MZ":
                raise ValueError("Executable does not have a Windows PE signature")
    with archive.open("rb") as stream:
        checksum = hashlib.file_digest(stream, "sha256").hexdigest()
    return {"url": url, "sha256": checksum, "size": archive.stat().st_size}

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--version", required=True)
    parser.add_argument("--x64", type=Path, required=True)
    parser.add_argument("--x64-url", required=True)
    parser.add_argument("--arm64", type=Path, required=True)
    parser.add_argument("--arm64-url", required=True)
    args = parser.parse_args()
    files = {
        "x64": describe(args.x64, args.x64_url),
        "arm64": describe(args.arm64, args.arm64_url),
    }
    entry = {
        "id": "metaforge", "name": "MetaForge", "version": args.version,
        "license": "MIT", "by": "community", "author": "KBRDevUz",
        "source": "https://github.com/KBRDevUz/MetaForge", "files": files,
    }
    print(json.dumps({"addons": [entry]}, indent=2))

if __name__ == "__main__":
    main()
