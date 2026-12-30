// Run from the repository root with Node.js 24, after package.mjs verify.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createPrivateKey, createPublicKey, hash, sign } from "node:crypto";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { contents, names, version } from "./package.mjs";

const desktop = ["windows-x64", "linux-x64", "macos-arm64", "macos-x64"];

export function notesFor(changelog, value) {
  const lines = changelog.split(/\r?\n/);
  const start = lines.findIndex(line => line.trim() === "## " + value);
  assert(start >= 0, "Missing changelog version");
  const body = [];
  for (const line of lines.slice(start + 1)) {
    if (/^\s*(?:## |\|)/.test(line)) break;
    body.push(line.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").replace(/\*\*|`/g, "").replace(/^- /, "• "));
  }
  const text = body.join("\n").trim();
  assert(text, "Empty update notes");
  return [...text].length > 480 ? [...text].slice(0, 479).join("").trimEnd() + "…" : text;
}

function publicBytes(value) {
  assert(/^[0-9a-f]{64}$/i.test(value), "BAUD_UPDATE_PUBLIC_KEY must be 32 bytes in hex");
  return Buffer.from(value, "hex");
}

// Inspect the actual executables downloaded from the successful main build.
export function checkEmbedded(dir, value, publicHex) {
  const key = publicBytes(publicHex);
  for (const target of desktop) {
    const [archive] = names(target, value);
    const exe = Object.keys(contents(target)).find(name => /(^|\/)baud(?:\.exe)?$/.test(name));
    const zip = archive.endsWith(".zip") && process.platform !== "win32";
    const data = execFileSync(zip ? "unzip" : "tar", [zip ? "-p" : "-xOf", join(dir, archive), exe], {
      maxBuffer: 128 << 20,
      env: { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot },
    });
    assert(data.includes(publicHex) || data.includes(key.toString("hex")) || data.includes(key),
      "Missing or mismatched update key in " + target);
  }
}

export function signManifest(manifest, env) {
  const expected = publicBytes(env.BAUD_UPDATE_PUBLIC_KEY);
  const encoded = env.BAUD_UPDATE_PRIVATE_KEY;
  assert(encoded, "Missing BAUD_UPDATE_PRIVATE_KEY");
  let key;
  try {
    const der = Buffer.from(encoded, "base64");
    if (der.toString("base64") !== encoded) throw new Error();
    key = createPrivateKey({ key: der, format: "der", type: "pkcs8" });
  } catch {
    throw new Error("BAUD_UPDATE_PRIVATE_KEY must be base64 PKCS8 DER");
  }
  assert(key.asymmetricKeyType === "ed25519", "Expected an Ed25519 signing key");
  const { x } = createPublicKey(key).export({ format: "jwk" });
  assert(Buffer.from(x, "base64url").equals(expected), "Signing key does not match BAUD_UPDATE_PUBLIC_KEY");
  const json = Buffer.from(JSON.stringify(manifest), "utf8");
  return { json, signature: sign(null, json, key) };
}

export function signUpdate(dir, value, changelog, env) {
  const notes = notesFor(changelog, value);
  const files = desktop.flatMap(target => names(target, value));
  const all = [...files, ...names("web", value)];
  const expected = new Set([...all, "SHA256SUMS.txt"]);
  const entries = readdirSync(dir, { withFileTypes: true });
  assert(entries.length === expected.size && entries.every(f => f.isFile() && expected.has(f.name)),
    "Unexpected or missing release files");
  const assets = all.map(name => {
    const data = readFileSync(join(dir, name));
    assert(data.length, "Empty release asset");
    return { name, size: data.length, sha256: hash("sha256", data) };
  });
  const sums = assets.map(a => a.sha256 + "  " + a.name + "\n").join("");
  assert(readFileSync(join(dir, "SHA256SUMS.txt"), "utf8") === sums, "SHA256SUMS.txt mismatch");
  checkEmbedded(dir, value, env.BAUD_UPDATE_PUBLIC_KEY);
  const manifest = { version: value, notes, assets: assets.filter(a => files.includes(a.name)) };
  const { json, signature } = signManifest(manifest, env);
  writeFileSync(join(dir, "update.json"), json, { flag: "wx" });
  writeFileSync(join(dir, "update.sig"), signature, { flag: "wx" });
  return { json, signature };
}

if (import.meta.main) {
  const dir = "dist/release";
  const cmd = process.argv[2];
  if (cmd === "check") checkEmbedded(dir, version(), process.env.BAUD_UPDATE_PUBLIC_KEY);
  else if (cmd === "sign") signUpdate(dir, version(), readFileSync("CHANGELOG.md", "utf8"), process.env);
  else throw new Error("check | sign");
}
