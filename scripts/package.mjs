// Run from the repository root with Node.js 24.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, copyFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";

const out = resolve(import.meta.dirname, "../dist/release");
const installers = { "windows-x64": "exe", "linux-x64": "deb", "macos-arm64": "pkg", "macos-x64": "pkg" };
const targets = [...Object.keys(installers), "web"];
const licenses = ["LICENSE", "THIRD_PARTY_LICENSES.txt", "assets/LICENSE-LUCIDE.txt",
  "assets/fonts/OFL.txt", "assets/fonts/OFL-Noto.txt"];
const app = "Baud.app/Contents";
const plist = "assets/Info.plist";
const text = path => readFileSync(path, "utf8");
const run = (cmd, args, cwd) => execFileSync(cmd, args, { cwd, stdio: "inherit" });

export function version() {
  const value = text("Cargo.toml").match(/\[workspace\.package\]\s+version = "(\d+\.\d+\.\d+)"/)?.[1];
  assert(value, "Missing workspace version");
  const lock = text("Cargo.lock").replaceAll("\r\n", "\n");
  const notices = text("THIRD_PARTY_LICENSES.txt").split(/\r?\n/);
  for (const name of ["baud", "serial-core", "serial-io"]) {
    assert(lock.includes(`\nname = "${name}"\nversion = "${value}"\n`), "Version mismatch in Cargo.lock");
    assert(notices.includes(`  ${name} ${value}`), "Version mismatch in notices");
  }
  assert.equal(text(plist).match(/CFBundleShortVersionString<\/key>\s*<string>([^<]+)/)?.[1], value);
  return value;
}

export function names(target, value) {
  const prefix = `Baud-${value}-${target}`;
  if (target === "web") return [prefix + ".zip"];
  assert(Object.hasOwn(installers, target), "Unknown target");
  return [prefix + (target === "windows-x64" ? "-portable.zip" : "-portable.tar.gz"),
    prefix + "-setup." + installers[target]];
}

export function contents(target, js) {
  const mac = target.startsWith("macos-");
  const files = {};
  for (const file of licenses) files[(mac ? app + "/Resources/" : "") + basename(file)] = file;
  if (target === "web") {
    Object.assign(files, { "index.html": "web/index.html", "mark.svg": "web/mark.svg", "serial.js": null, "serial_bg.wasm": null });
    for (const [, path] of js.matchAll(/['"]\.\/(snippets\/[^'"]+)['"]/g)) {
      if (/^snippets\/baud-[a-f0-9]+\/web\/platform\.mjs$/.test(path)) files[path] = "web/platform.mjs";
      else if (/^snippets\/serial-io-[a-f0-9]+\/web\/serial\.mjs$/.test(path)) files[path] = "crates/serial-io/web/serial.mjs";
      else throw new Error("Unexpected Web module");
    }
    for (const file of ["web/platform.mjs", "crates/serial-io/web/serial.mjs"]) assert(Object.values(files).includes(file));
  } else if (mac) {
    files[app + "/MacOS/baud"] = null;
    files[app + "/Info.plist"] = plist;
    files[app + "/Resources/serial.icns"] = "assets/serial.icns";
    files[app + "/_CodeSignature/CodeResources"] = null;
  } else files[target === "windows-x64" ? "baud.exe" : "baud"] = null;
  return files;
}

export function verifyBinary(data, target, value) {
  if (target === "windows-x64") {
    const pe = data.readUInt32LE(60);
    assert(data.toString("ascii", 0, 2) === "MZ" && data.readUInt32LE(pe) === 0x4550 && data.readUInt16LE(pe + 4) === 0x8664, "Expected x64 PE");
    assert(["", "\0"].some(pad => data.includes(Buffer.from(`ProductVersion\0${pad}${value}\0`, "utf16le"))), "Wrong product version");
  } else if (target === "linux-x64") {
    assert(data.subarray(0, 6).equals(Buffer.from("\x7fELF\x02\x01")) && data.readUInt16LE(18) === 62, "Expected x64 ELF");
  } else if (target === "web") {
    assert(data.subarray(0, 8).equals(Buffer.from("\0asm\x01\0\0\0")), "Invalid WebAssembly");
  } else {
    assert(data.readUInt32LE(0) === 0xfeedfacf && data.readUInt32LE(4) === (target === "macos-arm64" ? 0x100000c : 0x1000007), "Wrong Mach-O architecture");
  }
}

// Inspect archive members on stdout without extracting executable files into the workspace.
export function verifyArchive(path, target, value) {
  const zip = path.endsWith(".zip") && process.platform !== "win32";
  const read = name => execFileSync(zip ? "unzip" : "tar", [zip ? "-p" : "-xOf", path, name], { maxBuffer: 128 << 20 });
  const members = execFileSync(zip ? "unzip" : "tar", [zip ? "-Z1" : "-tf", path], { encoding: "utf8" }).trimEnd().split(/\r?\n/);
  const js = target === "web" ? read("serial.js").toString() : "";
  const files = contents(target, js);
  if (target !== "web") files["Baud.portable"] = null;
  assert.deepEqual(members.sort(), Object.keys(files).sort());
  for (const [name, source] of Object.entries(files)) {
    const data = read(name);
    assert(data.length, "Empty member: " + name);
    if (source) assert(data.equals(readFileSync(source)), "Outdated " + name);
    else if (name === "Baud.portable") assert.equal(data.toString(), "1\n");
    else if (name === "serial.js") assert(js.includes("serial_bg.wasm"));
    else if (!name.endsWith("CodeResources")) verifyBinary(data, target, value);
  }
  if (path.endsWith(".tar.gz")) {
    const listing = execFileSync("tar", ["-tvf", path], { encoding: "utf8" });
    assert(/^-..x.*[/ ]baud$/m.test(listing), "Missing executable bit");
  }
}

function deb(exe, dir, setup, value) {
  const root = join(dir, "deb");
  for (const path of ["DEBIAN", "usr/bin", "usr/share/doc/baud", "usr/share/applications", "usr/share/pixmaps"]) {
    mkdirSync(join(root, path), { recursive: true });
  }
  writeFileSync(join(root, "DEBIAN/control"), `Package: baud
Version: ${value}
Architecture: amd64
Section: utils
Priority: optional
Maintainer: Baud <zyckx@users.noreply.github.com>
Depends: libc6, libgcc-s1, libudev1, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libfontconfig1, libvulkan1
Recommends: pkexec | policykit-1
Description: Serial terminal and real-time plotter
`);
  writeFileSync(join(root, "usr/share/applications/baud.desktop"), `[Desktop Entry]
Type=Application
Name=Baud
Exec=baud
Icon=baud
Terminal=false
Categories=Development;Utility;
`);
  copyFileSync(exe, join(root, "usr/bin/baud"));
  chmodSync(join(root, "usr/bin/baud"), 0o755);
  copyFileSync("assets/serial.png", join(root, "usr/share/pixmaps/baud.png"));
  for (const f of licenses) copyFileSync(f, join(root, "usr/share/doc/baud", f === "LICENSE" ? "copyright" : basename(f)));
  run("dpkg-deb", ["--root-owner-group", "--build", root, setup]);
  run("dpkg-deb", ["--info", setup]);
}

const macExe = "Applications/" + app + "/MacOS/baud";
const macHelper = "Library/PrivilegedHelperTools/io.github.zyckx.Baud.updater";

export function prepareMacPackage(folder, dir, setup, value) {
  // Keep the signed portable bundle separate from the installer payload.
  const root = join(dir, "pkg"), components = join(dir, "components.plist");
  cpSync(join(folder, "Baud.app"), join(root, "Applications/Baud.app"), { recursive: true });
  mkdirSync(dirname(join(root, macHelper)), { recursive: true });
  copyFileSync(join(root, macExe), join(root, macHelper));
  chmodSync(join(root, macHelper), 0o755);
  writeFileSync(components, `<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><array><dict>
  <key>RootRelativeBundlePath</key><string>Applications/Baud.app</string>
  <key>BundleIsRelocatable</key><false/>
  <key>BundleIsVersionChecked</key><false/>
  <key>BundleHasStrictIdentifier</key><true/>
  <key>BundleOverwriteAction</key><string>upgrade</string>
</dict></array></plist>
`);
  return ["--root", root, "--install-location", "/", "--ownership", "recommended", "--component-plist", components,
    "--identifier", text(plist).match(/CFBundleIdentifier<\/key>\s*<string>([^<]+)/)[1], "--version", value, setup];
}

export function verifyMacPayload(payload, bom) {
  const paths = s => s.replace(/^\.?\//gm, "").split(/\r?\n/);
  const files = paths(payload);
  for (const name of [macExe, macHelper]) assert(files.includes(name), "Missing PKG file: " + name);
  const row = paths(bom).find(line => line.startsWith(macHelper + "\t"));
  const [, mode, uid, gid] = row?.split("\t") ?? [];
  assert((parseInt(mode, 8) & 0o7777) === 0o755 && uid === "0" && gid === "0", "Expected root:wheel 0755 updater");
}

function verifySetup(file, target, value) {
  const data = readFileSync(file);
  if (target === "windows-x64") {
    assert(data.toString("ascii", 0, 2) === "MZ" && data.readUInt32LE(data.readUInt32LE(60)) === 0x4550, "Invalid installer");
    assert(data.includes(Buffer.from("Inno Setup Setup Data")) && data.includes(Buffer.from(value + ".0", "utf16le")),
      "Wrong setup format or version");
  } else if (target === "linux-x64") {
    assert(data.toString("ascii", 0, 21) === "!<arch>\ndebian-binary", "Invalid deb");
    if (process.platform === "linux") {
      for (const [field, expected] of [["Package", "baud"], ["Architecture", "amd64"], ["Version", value]]) {
        assert.equal(execFileSync("dpkg-deb", ["-f", file, field], { encoding: "utf8" }).trim(), expected);
      }
    }
  } else assert.equal(data.toString("ascii", 0, 4), "xar!", "Invalid macOS package");
}

export function build(target, value, destination = out) {
  const release = resolve(process.env.CARGO_TARGET_DIR || "target", "release");
  const dir = mkdtempSync(join(tmpdir(), "baud-package-"));
  try {
    const folder = join(dir, "app");
    const [archive, setup] = names(target, value).map(name => join(dir, name));
    const web = target === "web";
    const files = contents(target, web ? text("dist/web/serial.js") : "");
    for (const [name, source] of Object.entries(files)) {
      if (name.endsWith("CodeResources")) continue;
      const dest = join(folder, name);
      mkdirSync(dirname(dest), { recursive: true });
      copyFileSync(web ? join("dist/web", name) : source ?? join(release, basename(name)), dest);
    }
    if (target === "windows-x64") {
      run("iscc", [`/DVersion=${value}`, `/DSourceDir=${folder}`, `/DOutputDir=${dir}`, resolve("assets/windows.iss")]);
    } else if (target === "linux-x64") {
      deb(join(folder, "baud"), dir, setup, value);
    } else if (!web) {
      const bundle = join(folder, "Baud.app");
      run("codesign", ["-s", "-", "--force", bundle]);
      run("codesign", ["--verify", "--strict", bundle]);
      run("pkgbuild", prepareMacPackage(folder, dir, setup, value));
      const expanded = join(dir, "expanded");
      run("pkgutil", ["--expand", setup, expanded]);
      verifyMacPayload(execFileSync("pkgutil", ["--payload-files", setup], { encoding: "utf8" }),
        execFileSync("lsbom", ["-f", "-p", "fmug", join(expanded, "Bom")], { encoding: "utf8" }));
    }
    if (setup) {
      verifySetup(setup, target, value);
      files["Baud.portable"] = null;
      writeFileSync(join(folder, "Baud.portable"), "1\n");
    }
    const members = Object.keys(files).sort();
    if (process.platform === "win32") run("7z", ["a", "-tzip", "-mx=9", "-bso0", archive, ...members], folder);
    else if (web) run("zip", ["-Xq9", archive, ...members], folder);
    else {
      const owner = process.platform === "darwin" ? ["--uid", "0", "--gid", "0", "--uname", "root", "--gname", "wheel"] :
        ["--owner=0", "--group=0", "--numeric-owner"];
      execFileSync("tar", [...owner, "--format", "ustar", "-czf", archive, ...members],
        { cwd: folder, env: { ...process.env, COPYFILE_DISABLE: "1" } });
    }
    verifyArchive(archive, target, value);
    mkdirSync(destination, { recursive: true });
    for (const file of [archive, setup].filter(Boolean)) {
      copyFileSync(file, join(destination, basename(file)));
      console.log(basename(file));
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function verifyAll(value) {
  const sums = [];
  for (const target of targets) {
    const [archive, setup] = names(target, value).map(name => join(out, name));
    verifyArchive(archive, target, value);
    if (setup) verifySetup(setup, target, value);
    for (const path of [archive, setup].filter(Boolean)) {
      sums.push(`${createHash("sha256").update(readFileSync(path)).digest("hex")}  ${basename(path)}\n`);
    }
  }
  writeFileSync(join(out, "SHA256SUMS.txt"), sums.join(""));
  process.stdout.write(sums.join(""));
}

if (import.meta.main) {
  process.chdir(resolve(import.meta.dirname, ".."));
  const cmd = process.argv[2], v = version();
  if (cmd === "version") console.log(v);
  else if (cmd === "verify") verifyAll(v);
  else if (targets.includes(cmd)) build(cmd, v);
  else throw new Error(["version", ...targets, "verify"].join(" | "));
}
