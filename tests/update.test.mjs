import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { generateKeyPairSync, hash, verify } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { names } from "../scripts/package.mjs";
import { checkEmbedded, notesFor, signManifest, signUpdate } from "../scripts/update.mjs";

const version = "0.3.3";
const log = "## 0.3.3\r\n\r\n**更新** [说明](https://example.com/)\r\n- `BIN` 校验\r\n\r\n| 平台 |\r\n下载\r\n## 0.3.2\n旧版";
const targets = ["windows-x64", "linux-x64", "macos-arm64", "macos-x64"];
const desktop = targets.flatMap(target => names(target, version));

function keys() {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const x = publicKey.export({ format: "jwk" }).x;
  return {
    publicKey,
    BAUD_UPDATE_PUBLIC_KEY: Buffer.from(x, "base64url").toString("hex"),
    BAUD_UPDATE_PRIVATE_KEY: privateKey.export({ format: "der", type: "pkcs8" }).toString("base64"),
  };
}

function fixture(t, lastKey) {
  const root = mkdtempSync(join(tmpdir(), "baud-sign-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const dir = join(root, "release"), env = keys();
  mkdirSync(dir);
  for (const target of targets) {
    const [archive, setup] = names(target, version);
    const exe = target === "windows-x64" ? "baud.exe" : target === "linux-x64" ? "baud" : "Baud.app/Contents/MacOS/baud";
    mkdirSync(dirname(join(root, exe)), { recursive: true });
    const key = target === targets.at(-1) ? lastKey ?? env.BAUD_UPDATE_PUBLIC_KEY : env.BAUD_UPDATE_PUBLIC_KEY;
    writeFileSync(join(root, exe), "executable:" + key);
    const path = join(dir, archive);
    if (archive.endsWith(".zip") && process.platform !== "win32") execFileSync("zip", ["-q", path, exe], { cwd: root });
    else execFileSync("tar", ["-a", "-cf", path, exe], { cwd: root });
    writeFileSync(join(dir, setup), target);
  }
  const [web] = names("web", version);
  writeFileSync(join(dir, web), "web");
  const sums = [...desktop, web].map(name => hash("sha256", readFileSync(join(dir, name))) + "  " + name + "\n");
  writeFileSync(join(dir, "SHA256SUMS.txt"), sums.join(""));
  return { dir, env, web };
}

test("notes are plain text before the download table and scoped to one version", () => {
  assert.equal(notesFor(log, version), "更新 说明\n• BIN 校验");
  assert.equal(notesFor(log, "0.3.2"), "旧版");
  assert.throws(() => notesFor(log, "0.3.1"), /Missing changelog/);
  assert.throws(() => notesFor("## 0.3.3\n| Files |", version), /Empty update/);
});

test("signature covers the exact UTF-8 bytes and all eight desktop artifacts", t => {
  const { dir, env } = fixture(t);
  signUpdate(dir, version, log, env);
  const json = readFileSync(join(dir, "update.json"));
  const sig = readFileSync(join(dir, "update.sig"));
  assert.equal(sig.length, 64);
  assert(verify(null, json, env.publicKey, sig));
  const assets = desktop.map(name => {
    const bytes = readFileSync(join(dir, name));
    return { name, size: bytes.length, sha256: hash("sha256", bytes) };
  });
  assert.deepEqual(JSON.parse(json), { version, notes: "更新 说明\n• BIN 校验", assets });
  assert(!verify(null, Buffer.concat([json, Buffer.from("\n")]), env.publicKey, sig));
  assert(!verify(null, json, keys().publicKey, sig));
  sig[0] ^= 1;
  assert(!verify(null, json, env.publicKey, sig));
});

test("missing, malformed and unrelated signing keys fail without printing key material", () => {
  const env = keys();
  const sign = overrides => signManifest({}, { ...env, ...overrides });
  assert.throws(() => sign({ BAUD_UPDATE_PUBLIC_KEY: "" }), /PUBLIC_KEY/);
  assert.throws(() => sign({ BAUD_UPDATE_PRIVATE_KEY: "" }), /PRIVATE_KEY/);
  assert.throws(() => sign({ BAUD_UPDATE_PRIVATE_KEY: "invalid" }), /must be base64 PKCS8 DER/);
  assert.throws(() => sign({ BAUD_UPDATE_PUBLIC_KEY: keys().BAUD_UPDATE_PUBLIC_KEY }), /does not match/);
});

test("a single desktop with no key or a stale key prevents signing", t => {
  for (const bad of ["", keys().BAUD_UPDATE_PUBLIC_KEY]) {
    const { dir, env } = fixture(t, bad);
    assert.throws(() => signUpdate(dir, version, log, env), /mismatched update key in macos-x64/);
    assert(!existsSync(join(dir, "update.json")));
    assert(!existsSync(join(dir, "update.sig")));
  }
});

test("reject changed assets, extra files, missing packages and invalid checksum lists", t => {
  const { dir, env, web } = fixture(t);
  const sign = () => signUpdate(dir, version, log, env);
  assert.throws(() => checkEmbedded(dir, version, ""), /PUBLIC_KEY/);
  for (const name of [desktop[0], desktop[3], web, "SHA256SUMS.txt"]) {
    const path = join(dir, name), original = readFileSync(path);
    writeFileSync(path, "changed");
    assert.throws(sign, /SHA256SUMS/);
    writeFileSync(path, original);
  }
  const extra = join(dir, "unexpected.txt");
  writeFileSync(extra, "extra");
  assert.throws(sign, /Unexpected or missing/);
  rmSync(extra);
  rmSync(join(dir, desktop[1]));
  assert.throws(sign, /Unexpected or missing/);
  assert(!existsSync(join(dir, "update.sig")));
});
