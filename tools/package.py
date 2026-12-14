#!/usr/bin/env python3
"""Build a stable ZIP layout from an actual Windows release executable."""
import argparse
import hashlib
from pathlib import Path
import zipfile
from catalog import check_pe

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--arch", required=True, choices=["x64", "arm64"])
    parser.add_argument("--version", required=True)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    with args.exe.open("rb") as exe:
        check_pe(exe, args.arch)
    root = Path(__file__).resolve().parents[1]
    args.output.mkdir(parents=True, exist_ok=True)
    name = f"metaforge-{args.version}-{args.arch}.zip"
    target = args.output / name
    files = {"metaforge.exe": args.exe, "LICENSE": root / "LICENSE",
             "README.md": root / "README.md", "PRIVACY.md": root / "PRIVACY.md"}
    with zipfile.ZipFile(target, "x", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for name_in_zip, path in sorted(files.items()):
            info = zipfile.ZipInfo(name_in_zip, date_time=(2020, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = (0o100644 << 16)
            with path.open("rb") as src, z.open(info, "w", force_zip64=True) as dst:
                while chunk := src.read(65536):
                    dst.write(chunk)
    with target.open("rb") as stream:
        checksum = hashlib.file_digest(stream, "sha256").hexdigest()
    (args.output / f"{name}.sha256").write_text(f"{checksum}  {name}\n", encoding="ascii")
    print(target)

if __name__ == "__main__":
    main()
