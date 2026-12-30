import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { contents, names, prepareMacPackage, verifyBinary, verifyMacPayload, version } from "../scripts/package.mjs";

test("each desktop has separate setup and portable files, Web has one archive", () => {
  const v = version();
  const platforms = ["windows-x64", "linux-x64", "macos-arm64", "macos-x64"];
  const files = [...platforms, "web"].flatMap(target => names(target, v));
  assert.equal(new Set(files).size, 9);
  for (const target of platforms) {
    const [archive, setup] = names(target, v);
    assert.match(archive, /-portable\.(zip|tar\.gz)$/);
    assert.match(setup, /-setup\.(exe|deb|pkg)$/);
    assert(!Object.hasOwn(contents(target), "Baud.portable"));
  }
  assert.deepEqual(names("web", v), [`Baud-${v}-web.zip`]);
  assert.throws(() => names("unknown", v));
});

test("Web includes only valid module paths imported by this loader", () => {
  const js = "import './snippets/baud-ab12/web/platform.mjs';import './snippets/serial-io-9c1d/web/serial.mjs';";
  const files = contents("web", js);
  assert.equal(files["snippets/baud-ab12/web/platform.mjs"], "web/platform.mjs");
  assert.equal(files["snippets/serial-io-9c1d/web/serial.mjs"], "crates/serial-io/web/serial.mjs");
  assert.throws(() => contents("web", js + "import './snippets/../private';"));
  assert.throws(() => contents("web", ""));
});

test("macOS PKG stages a fixed updater and replaceable app without changing the portable tree", t => {
  const dir = mkdtempSync(join(tmpdir(), "baud-pkg-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const portable = join(dir, "app"), exe = "Baud.app/Contents/MacOS/baud";
  const helper = "Library/PrivilegedHelperTools/io.github.zyckx.Baud.updater";
  const bytes = Buffer.from("signed executable");
  mkdirSync(dirname(join(portable, exe)), { recursive: true });
  writeFileSync(join(portable, exe), bytes);
  const args = prepareMacPackage(portable, dir, "test.pkg", "1.0.0");
  const arg = name => args[args.indexOf(name) + 1];
  const root = arg("--root"), settings = readFileSync(arg("--component-plist"), "utf8");
  assert.equal(arg("--install-location"), "/");
  assert.equal(arg("--ownership"), "recommended");
  for (const path of ["Applications/" + exe, helper]) assert.deepEqual(readFileSync(join(root, path)), bytes);
  if (process.platform !== "win32") assert.equal(statSync(join(root, helper)).mode & 0o7777, 0o755);
  assert.deepEqual(readdirSync(portable), ["Baud.app"]);
  assert(!Object.hasOwn(contents("macos-arm64"), helper));
  assert(settings.includes("<key>RootRelativeBundlePath</key><string>Applications/Baud.app</string>"));
  assert(settings.includes("<key>BundleIsRelocatable</key><false/>"));
  assert(settings.includes("<key>BundleIsVersionChecked</key><false/>"));
  assert(settings.includes("<key>BundleOverwriteAction</key><string>upgrade</string>"));

  const files = "./Applications/" + exe + "\n./" + helper + "\n";
  const bom = "./" + helper + "\t100755\t0\t0\n";
  verifyMacPayload(files, bom);
  assert.throws(() => verifyMacPayload(files.replace("Applications/", ""), bom), /Missing PKG/);
  assert.throws(() => verifyMacPayload(files.replace(helper, helper + ".old"), bom), /Missing PKG/);
  assert.throws(() => verifyMacPayload(files, bom.replace("100755", "100775")), /root:wheel/);
  assert.throws(() => verifyMacPayload(files, bom.replace("\t0\t0", "\t501\t20")), /root:wheel/);
});

test("validate binary architectures and Windows product version", () => {
  const v = version();
  const pe = Buffer.concat([Buffer.from("MZ"), Buffer.alloc(58), Buffer.from("40000000504500006486", "hex"),
    Buffer.from("ProductVersion\0" + v + "\0", "utf16le")]);
  verifyBinary(pe, "windows-x64", v);
  assert.throws(() => verifyBinary(pe, "windows-x64", "0.0.0"), /product version/);
  const arm = Buffer.from("cffaedfe0c000001", "hex");
  verifyBinary(arm, "macos-arm64", v);
  assert.throws(() => verifyBinary(arm, "macos-x64", v), /Mach-O/);
  const elf = Buffer.from("7f454c4602010000000000000000000000003e00", "hex");
  verifyBinary(elf, "linux-x64", v);
  verifyBinary(Buffer.from("0061736d01000000", "hex"), "web", v);
});
