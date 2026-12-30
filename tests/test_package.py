"""Run from the repository root with python -m unittest discover -s tests."""

import contextlib
import io
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from scripts import package


class ReleaseTests(unittest.TestCase):
    def test_web_imports_use_generated_hashes_and_exclude_stale_files(self):
        imports = [
            "snippets/baud-12abcd34/web/platform.mjs",
            "snippets/serial-io-0987cdef/web/serial.mjs",
        ]
        js = "\n".join(f"import x from './{p}';" for p in imports).encode()
        self.assertEqual(set(package.snippets(js)), set(imports))
        with self.assertRaises(ValueError):
            package.snippets(js + b"import './snippets/../private';")

    def test_release_set_without_host_toolchains(self):
        # Minimal headers exercise archive validation, not compiler output or signing.
        version = package.version()
        with tempfile.TemporaryDirectory() as tmp, patch.object(package, "OUT", Path(tmp)):
            for target in package.TARGETS:
                path = package.archive_path(target, version)
                files = {k: p.read_bytes() for k, p in package.LICENSES.items()}
                if target == "web":
                    files["serial_bg.wasm"] = b"\0asm\x01\0\0\0"
                    files["serial.js"] = (
                        b"import './snippets/baud-0123/web/platform.mjs';"
                        b"import './snippets/serial-io-4567/web/serial.mjs';"
                        b"new URL('serial_bg.wasm', import.meta.url);"
                    )
                    for name in ("index.html", "mark.svg"):
                        files[name] = (package.ROOT / "web" / name).read_bytes()
                    for name, src in package.snippets(files["serial.js"]).items():
                        files[name] = src.read_bytes()
                elif target == "windows-x64":
                    files["baud.exe"] = (
                        b"MZ" + bytes(58) + b"\x40\0\0\0PE\0\0\x64\x86"
                        + f"ProductVersion\0{version}\0".encode("utf-16le")
                    )
                elif target == "linux-x64":
                    files["baud"] = b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\0"
                else:
                    cpu = 12 if target == "macos-arm64" else 7
                    files[f"{package.APP}/MacOS/baud"] = b"\xcf\xfa\xed\xfe" + bytes([cpu, 0, 0, 1])
                    files[f"{package.APP}/Info.plist"] = package.PLIST.read_bytes()
                    files[f"{package.APP}/Resources/serial.icns"] = package.ICON.read_bytes()
                    files[f"{package.APP}/_CodeSignature/CodeResources"] = b"fixture"
                if path.suffix == ".zip":
                    with package.zipfile.ZipFile(path, "w") as z:
                        for name, data in files.items():
                            z.writestr(name, data)
                else:
                    with tarfile.open(path, "w:gz") as t:
                        for name, data in files.items():
                            item = tarfile.TarInfo(name)
                            item.mode = 0o755 if name.endswith("baud") else 0o644
                            item.size = len(data)
                            t.addfile(item, io.BytesIO(data))

            with contextlib.redirect_stdout(io.StringIO()):
                package.verify_all(version)
            sums = (Path(tmp) / "SHA256SUMS.txt").read_text().splitlines()
            self.assertEqual(len(sums), 5)
            arm = package.archive_path("macos-arm64", version)
            with self.assertRaisesRegex(ValueError, "Mach-O"):
                package.verify(arm, "macos-x64", version)
            windows = package.archive_path("windows-x64", version)
            with self.assertRaisesRegex(ValueError, "product version"):
                package.verify(windows, "windows-x64", "0.0.0")
            with package.zipfile.ZipFile(windows, "a") as z:
                z.writestr("unexpected", "extra")
            with self.assertRaisesRegex(ValueError, "unexpected"):
                package.verify(windows, "windows-x64", version)
