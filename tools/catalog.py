#!/usr/bin/env python3
"""Generate a RustyFiles catalog candidate from real, architecture-checked release ZIPs."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import struct
from urllib.parse import urlparse
import zipfile

MACHINES = {"x64": 0x8664, "arm64": 0xAA64}

def check_pe(stream, arch):
    dos = stream.read(64)
    if len(dos) != 64 or dos[:2] != b"MZ":
        raise ValueError("Not a Windows executable")
    offset = struct.unpack_from("<I", dos, 60)[0]
    if offset < 64 or offset > 1024 * 1024:
        raise ValueError("Invalid PE header offset")
    stream.seek(offset)
    header = stream.read(26)
    if len(header) != 26 or header[:4] != b"PE\0\0":
        raise ValueError("Missing PE signature")
    machine = struct.unpack_from("<H", header, 4)[0]
    if machine != MACHINES[arch]:
        raise ValueError(f"PE architecture mismatch: expected {arch}, found 0x{machine:04x}")
    optional_size = struct.unpack_from("<H", header, 20)[0]
    if optional_size < 2 or struct.unpack_from("<H", header, 24)[0] != 0x20B:
        raise ValueError("Expected a 64-bit PE32+ executable")

def describe(archive: Path, url: str, version: str, arch: str) -> dict:
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*)?", version):
        raise ValueError("Invalid release version")
    expected_name = f"metaforge-{version}-{arch}.zip"
    expected_path = f"/KBRDevUz/MetaForge/releases/download/v{version}/{expected_name}"
    parsed = urlparse(url)
    if (archive.name != expected_name or parsed.scheme != "https"
            or parsed.netloc != "github.com" or parsed.path != expected_path
            or parsed.params or parsed.query or parsed.fragment):
        raise ValueError("Archive name and URL must match the exact release version and architecture")
    with zipfile.ZipFile(archive) as z:
        seen = set()
        for member in z.infolist():
            name = member.filename
            path = PurePosixPath(name)
            parts = name.rstrip("/").split("/")
            if (path.is_absolute() or "\\" in name or ":" in name
                    or any(part in ("", ".", "..") for part in parts)
                    or name.rstrip("/").casefold() in seen):
                raise ValueError(f"Unsafe or conflicting archive entry: {name}")
            seen.add(name.rstrip("/").casefold())
            if (member.external_attr >> 16) & 0o170000 == 0o120000:
                raise ValueError("Symbolic links are not allowed in release archives")
        info = z.getinfo("metaforge.exe")
        if info.is_dir():
            raise ValueError("Expected metaforge.exe at the ZIP root")
        with z.open(info) as executable:
            check_pe(executable, arch)
        if z.testzip() is not None:
            raise ValueError("ZIP CRC verification failed")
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
        "x64": describe(args.x64, args.x64_url, args.version, "x64"),
        "arm64": describe(args.arm64, args.arm64_url, args.version, "arm64"),
    }
    entry = {
        "id": "metaforge", "name": "MetaForge", "version": args.version,
        "license": "MIT", "by": "community", "author": "KBRDevUz",
        "source": "https://github.com/KBRDevUz/MetaForge", "files": files,
    }
    print(json.dumps({"addons": [entry]}, indent=2))

if __name__ == "__main__":
    main()
