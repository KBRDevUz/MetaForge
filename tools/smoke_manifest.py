#!/usr/bin/env python3
"""Build a disposable local RustyFiles manifest from real packaged ZIPs."""
import argparse
import json
from pathlib import Path
from catalog import describe

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--version", required=True)
    parser.add_argument("--x64", required=True, type=Path)
    parser.add_argument("--arm64", required=True, type=Path)
    args = parser.parse_args()
    assets = {}
    for arch, path in [("x64", args.x64), ("arm64", args.arm64)]:
        path = path.resolve(strict=True)
        # The catalog validator checks names, ZIP entries and PE architecture.
        expected = f"https://github.com/KBRDevUz/MetaForge/releases/download/v{args.version}/{path.name}"
        asset = describe(path, expected, args.version, arch)
        asset["url"] = str(path)
        assets[arch] = asset
    print(json.dumps({"addons": [{
        "id": "metaforge", "name": "MetaForge", "version": args.version,
        "license": "MIT", "by": "community", "author": "KBRDevUz",
        "source": "https://github.com/KBRDevUz/MetaForge", "files": assets
    }]}, indent=2))

if __name__ == "__main__":
    main()
