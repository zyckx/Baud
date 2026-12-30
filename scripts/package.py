"""Build or verify Baud release archives with Python 3.11+."""

import argparse
import hashlib
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile


ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "dist/release"
TARGETS = ("windows-x64", "linux-x64", "macos-arm64", "macos-x64", "web")
LICENSES = {p.name: p for p in (
    ROOT / "LICENSE", ROOT / "THIRD_PARTY_LICENSES.txt", ROOT / "assets/LICENSE-LUCIDE.txt",
    ROOT / "assets/fonts/OFL.txt", ROOT / "assets/fonts/OFL-Noto.txt",
)}
APP = "Baud.app/Contents"
PLIST = ROOT / "assets/Info.plist"
ICON = ROOT / "assets/serial.icns"
WEB = ROOT / "dist/web"
WEB_FILES = {"index.html", "mark.svg", "serial.js", "serial_bg.wasm"}


def require(valid, message):
    if not valid:
        raise ValueError(message)


def version():
    manifest = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    value = manifest["workspace"]["package"]["version"]
    packages = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))["package"]
    notices = LICENSES["THIRD_PARTY_LICENSES.txt"].read_text(encoding="utf-8").splitlines()
    for name in ("baud", "serial-core", "serial-io"):
        versions = [p["version"] for p in packages if p["name"] == name and "source" not in p]
        require(versions == [value], f"Cargo.lock does not match {name} {value}")
        require(f"  {name} {value}" in notices, f"Missing notice for {name} {value}")
    info = plistlib.loads(PLIST.read_bytes())
    require(info["CFBundleShortVersionString"] == value, f"Update {PLIST} to {value}")
    return value


def archive_path(target, value):
    ext = "zip" if target in ("windows-x64", "web") else "tar.gz"
    return OUT / f"Baud-{value}-{target}.{ext}"


def snippets(js):
    paths = set(re.findall(r"""['"]\./(snippets/[^'"]+)['"]""", js.decode("utf-8")))
    expected = {"baud": "platform.mjs", "serial-io": "serial.mjs"}
    found = {}
    for path in paths:
        match = re.fullmatch(r"snippets/(baud|serial-io)-[0-9a-f]+/web/(\w+\.mjs)", path)
        require(match and expected[match[1]] == match[2], f"Unexpected module {path}")
        folder = ROOT if match[1] == "baud" else ROOT / "crates/serial-io"
        found[path] = folder / "web" / match[2]
    require({p.name for p in found.values()} == set(expected.values()), "Missing Web Serial module")
    return found


def verify(path, target, value):
    if target in ("windows-x64", "web"):
        with zipfile.ZipFile(path) as z:
            files = {name: z.read(name) for name in z.namelist()}
            require(len(files) == len(z.namelist()), f"Duplicate entries in {path}")
    else:
        files = {}
        with tarfile.open(path, "r|gz") as archive:
            for entry in archive:
                require(entry.isfile() and entry.name not in files, f"Invalid entry {entry.name}")
                if entry.name.endswith("/baud") or entry.name == "baud":
                    require(entry.mode & 0o111, f"Not executable: {entry.name}")
                files[entry.name] = archive.extractfile(entry).read()

    exact = dict(LICENSES)
    if target == "web":
        contents = WEB_FILES
        exact.update(snippets(files["serial.js"]))
        exact.update({name: ROOT / "web" / name for name in ("index.html", "mark.svg")})
        require(b"serial_bg.wasm" in files["serial.js"], "Missing WebAssembly loader")
        require(files["serial_bg.wasm"].startswith(b"\0asm\x01\0\0\0"), "Invalid WebAssembly")
    elif target == "windows-x64":
        contents = {"baud.exe"}
        exe = files["baud.exe"]
        offset = int.from_bytes(exe[60:64], "little")
        require(exe.startswith(b"MZ") and exe[offset:offset+6] == b"PE\0\0\x64\x86", "Expected x64 PE")
        key = "ProductVersion\0".encode("utf-16le")
        require(any(key + pad + (value + "\0").encode("utf-16le") in exe for pad in (b"", b"\0\0")),
                f"Expected Windows product version {value}")
    elif target == "linux-x64":
        contents = {"baud"}
        elf = files["baud"]
        require(elf.startswith(b"\x7fELF\x02\x01") and elf[18:20] == b"\x3e\0", "Expected x64 ELF")
    else:
        binary = f"{APP}/MacOS/baud"
        contents = {binary, f"{APP}/_CodeSignature/CodeResources"}
        exact.update({f"{APP}/Info.plist": PLIST, f"{APP}/Resources/serial.icns": ICON})
        cpu = 0x0100000C if target == "macos-arm64" else 0x01000007
        require(files[binary].startswith(b"\xcf\xfa\xed\xfe" + cpu.to_bytes(4, "little")),
                f"Expected {target} Mach-O")
    expected = contents | exact.keys()
    require(files.keys() == expected, f"Unexpected or missing files in {path}: {files.keys() ^ expected}")
    for name, source in exact.items():
        require(files[name] == source.read_bytes(), f"Out of date {name} in {path}")
    require(all(files.values()), f"Empty files in {path}")


def package(target, value):
    release = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "release"
    path = archive_path(target, value)
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=OUT) as temp:
        draft = Path(temp) / path.name
        files = dict(LICENSES)
        if target == "web":
            modules = snippets((WEB / "serial.js").read_bytes())
            files = {name: WEB / name for name in WEB_FILES | modules.keys() | LICENSES.keys()}
        elif target == "windows-x64":
            files["baud.exe"] = release / "baud.exe"
        elif target == "linux-x64":
            files["baud"] = release / "baud"
        else:
            bundle = Path(temp) / APP
            (bundle / "MacOS").mkdir(parents=True)
            (bundle / "Resources").mkdir()
            shutil.copy2(release / "baud", bundle / "MacOS/baud")
            shutil.copy2(PLIST, bundle / "Info.plist")
            shutil.copy2(ICON, bundle / "Resources/serial.icns")
            subprocess.run(["codesign", "-s", "-", "--force", bundle.parent], check=True)
            subprocess.run(["codesign", "--verify", "--strict", bundle.parent], check=True)
            for name in ("MacOS/baud", "Info.plist", "Resources/serial.icns", "_CodeSignature/CodeResources"):
                files[f"{APP}/{name}"] = bundle / name

        if path.suffix == ".zip":
            with zipfile.ZipFile(draft, "w", zipfile.ZIP_DEFLATED) as z:
                for name, source in sorted(files.items()):
                    z.write(source, name)
        else:
            with tarfile.open(draft, "w:gz") as archive:
                for name, source in sorted(files.items()):
                    archive.add(source, name, recursive=False)
        verify(draft, target, value)
        draft.replace(path)
    print(path.name)


def verify_all(value):
    checksums = []
    for target in TARGETS:
        path = archive_path(target, value)
        verify(path, target, value)
        with path.open("rb") as stream:
            checksums.append(f"{hashlib.file_digest(stream, 'sha256').hexdigest()}  {path.name}\n")
    (OUT / "SHA256SUMS.txt").write_text("".join(checksums), encoding="ascii", newline="\n")
    print("".join(checksums), end="")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("version", "verify", *TARGETS))
    args = parser.parse_args()
    current = version()
    if args.command == "version":
        print(current)
    elif args.command == "verify":
        verify_all(current)
    else:
        package(args.command, current)
