// Run inside Xvfb. util-linux script bridges its PTY master to our stdin/stdout pipes.
import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

const xdo = (...args) => execFileSync("xdotool", args.map(String), { timeout: 15000, encoding: "utf8" }).trim();
const clipboard = () => execFileSync("xclip", ["-selection", "clipboard", "-o"], { timeout: 5000, encoding: "utf8" });
const home = mkdtempSync(join(tmpdir(), "baud-window-"));
const profile = join(home, ".serial-gpui");
mkdirSync(profile);
writeFileSync(join(profile, "commands.json"), JSON.stringify([
  { name: "Version", text: "AT+GMR", format: "Utf8", ending: "CrLf" },
  { name: "Binary", text: "AA 55 01 00 FE", format: "Hex", ending: "None" },
]));

const pty = spawn("script", ["-qfc", "stty raw -echo && tty && exec sleep 120", "/dev/null"]);
let app;
try {
  const [name] = await once(pty.stdout, "data", { signal: AbortSignal.timeout(5000) });
  const path = name.toString().trim();
  assert.match(path, /^\/dev\/pts\/\d+$/);
  let received = Buffer.alloc(0);
  pty.stdout.on("data", chunk => { received = Buffer.concat([received, chunk]); });
  async function expectBytes(expected) {
    const bytes = Buffer.from(expected);
    const deadline = Date.now() + 5000;
    while (received.length < bytes.length && Date.now() < deadline) await wait(20);
    assert.deepEqual(received, bytes);
    received = Buffer.alloc(0);
  }

  app = spawn("target/release/baud", [], { env: { ...process.env, HOME: home }, stdio: "inherit" });
  const win = xdo("search", "--sync", "--onlyvisible", "--pid", app.pid, "--name", "^Baud$").split("\n")[0];
  xdo("windowfocus", "--sync", win);
  await wait(1000);
  const geometry = Object.fromEntries(xdo("getwindowgeometry", "--shell", win).split("\n").map(s => s.split("=")));
  const width = Number(geometry.WIDTH), height = Number(geometry.HEIGHT);
  async function click(x, y) {
    xdo("mousemove", "--window", win, x, y, "click", 1);
    await wait(250);
  }
  async function key(stroke) {
    xdo("key", stroke);
    await wait(200);
  }

  await key("ctrl+o");
  await key("ctrl+a");
  xdo("type", "--delay", 60, path);
  await key("Return");
  await wait(500);
  // Presets follow the title bar, scope, tab bar and list inset.
  const row = Math.round(height * 0.056);
  const first = 48 + Math.round((height - 48 - 31) * 0.345) + 1 + 52 + 6 + Math.floor(row / 2);
  await click(width - 27, first);
  await expectBytes("AT+GMR\r\n");
  pty.stdin.write("温度 \x1b[31m23.5\x1b[0m\r\nOK\r\n");
  await wait(400);
  await click(width - 27, first + row);
  await expectBytes([0xaa, 0x55, 1, 0, 0xfe]);
  await key("ctrl+shift+c");
  const log = clipboard();
  assert.ok(log.includes("\tTX\tAT+GMR\n") && log.includes("\tRX\t温度 23.5\n") && log.includes("\tRX\tOK\n"), log);
  assert.ok(!log.includes("AT+SENSOR?"));
  console.log("PASS native UTF-8, binary transfer and log export");

  await click(138, 74);
  await key("ctrl+shift+c");
  const rx = clipboard().trimEnd().split("\n");
  assert.ok(rx.length === 2 && rx.every(line => line.includes("\tRX\t")));
  for (const [start, end] of [[[215, 125], [405, 155]], [[405, 155], [215, 125]]]) {
    xdo("mousemove", "--window", win, ...start, "mousedown", 1);
    await wait(100);
    xdo("mousemove", "--window", win, ...end);
    await wait(100);
    xdo("mouseup", 1);
    await key("ctrl+c");
    assert.equal(clipboard(), "温度 23.5\nOK");
  }
  await key("Escape");
  await click(56, 74);
  await key("ctrl+f");
  xdo("type", "--delay", 50, "OK");
  await key("Return");
  await key("ctrl+shift+c");
  assert.match(clipboard().trimEnd(), /^[^\n]*\tRX\tOK$/);
  await key("Escape");
  console.log("PASS direction filter, ANSI text selection in both directions and search");

  for (const [y, text, expected] of [[first, "ATI", "ATI\r\n"], [first + row, "41 54 49", "ATI"]]) {
    await click(width - 150, y);
    await click(260, height - 147);
    await key("ctrl+a");
    xdo("type", "--delay", 50, text);
    if (y === first) {
      await key("ctrl+shift+m");
      await key("ctrl+shift+m");
    }
    await key("ctrl+Return");
    await expectBytes(expected);
  }
  await key("ctrl+shift+d");
  await key("ctrl+Return");
  await wait(500);
  assert.equal(received.length, 0, "wrote to the PTY after disconnect");
  assert.equal(app.exitCode, null);
  assert.equal(app.signalCode, null);
  console.log("PASS text and HEX keyboard sends, fold, restore and disconnect");
} catch (error) {
  mkdirSync("output", { recursive: true });
  spawnSync("import", ["-window", "root", "output/linux-failure.png"], { timeout: 10000 });
  throw error;
} finally {
  app?.kill();
  pty.kill();
  rmSync(home, { recursive: true, force: true });
}
