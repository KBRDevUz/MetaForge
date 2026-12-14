"""Synthetic catalog tests: fixtures contain PE headers, not runnable binaries."""
import hashlib
from pathlib import Path
import struct
import tempfile
import unittest
import zipfile

from tools.catalog import describe

def fake_header(machine):
    data = bytearray(90)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 60, 64)
    data[64:68] = b"PE\0\0"
    struct.pack_into("<H", data, 68, machine)
    struct.pack_into("<H", data, 84, 2)
    struct.pack_into("<H", data, 88, 0x20B)
    return data

class CatalogTests(unittest.TestCase):
    def test_architecture_and_checksum(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "metaforge-0.1.0-x64.zip"
            url = "https://github.com/KBRDevUz/MetaForge/releases/download/v0.1.0/" + path.name
            with zipfile.ZipFile(path, "w") as z:
                z.writestr("metaforge.exe", fake_header(0x8664))
            info = describe(path, url, "0.1.0", "x64")
            self.assertEqual(info["sha256"], hashlib.sha256(path.read_bytes()).hexdigest())
            self.assertEqual(info["size"], path.stat().st_size)
            with self.assertRaises(ValueError):
                describe(path, url + "?wrong=1", "0.1.0", "x64")
            with zipfile.ZipFile(path, "w") as z:
                z.writestr("metaforge.exe", fake_header(0xAA64))
            with self.assertRaisesRegex(ValueError, "architecture mismatch"):
                describe(path, url, "0.1.0", "x64")
            with zipfile.ZipFile(path, "w") as z:
                z.writestr("metaforge.exe", fake_header(0x8664))
                z.writestr("../escape", b"bad")
            with self.assertRaisesRegex(ValueError, "Unsafe"):
                describe(path, url, "0.1.0", "x64")

if __name__ == "__main__":
    unittest.main()
