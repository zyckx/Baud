import assert from "node:assert/strict";
import { chromium } from "playwright-core";

// GPUI renders into a single canvas. Fix the CSS viewport for pointer input.
const browser = await chromium.launch({ channel: "chrome", headless: true });
const page = await browser.newPage({ viewport: { width: 1280, height: 820 } });
const errors = [];
page.on("pageerror", e => errors.push(e.message));
page.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
page.setDefaultTimeout(15_000);

async function click(x, y) {
  await page.mouse.click(x, y);
  await page.waitForTimeout(150);
}

async function readLog() {
  const pending = page.waitForEvent("download");
  await click(1196, 103);
  const stream = await (await pending).createReadStream();
  stream.setEncoding("utf8");
  let text = "";
  for await (const chunk of stream) text += chunk;
  return text.trim().split("\n");
}

await page.addInitScript(() => {
  const probe = window.probe = { choices: 0, opens: [], sent: [], times: [], closed: 0 };
  const port = {
    getInfo: () => ({ usbVendorId: 0xcafe, usbProductId: 0x5050 }),
    async open(options) {
      probe.opens.push(options);
      this.readable = new ReadableStream({ start(controller) { probe.rx = controller; } });
      this.writable = new WritableStream({
        write(bytes) {
          probe.sent.push([...bytes]);
          probe.times.push(performance.now());
          probe.rx.enqueue(bytes);
        }
      });
    },
    async close() {
      probe.released = !this.readable.locked && !this.writable.locked;
      probe.closed++;
    }
  };
  Object.defineProperty(navigator, "serial", {
    value: {
      async requestPort() {
        probe.active = navigator.userActivation.isActive;
        if (!probe.choices++) throw new DOMException("cancel", "NotFoundError");
        return port;
      }
    }
  });
});

try {
  await page.goto("http://127.0.0.1:8080/");
  await page.waitForSelector("canvas");
  await page.waitForTimeout(1000);
  await click(138, 461);
  await page.waitForFunction(() => probe.choices === 1);
  assert.equal(await page.evaluate(() => probe.opens.length), 0);
  await click(138, 461);
  await page.waitForFunction(() => probe.opens.length === 1);
  assert.ok(await page.evaluate(() => probe.active));
  assert.equal(await page.evaluate(() => probe.opens[0].baudRate), 115200);

  await click(491, 634); // HEX editor
  await click(450, 688);
  await page.keyboard.insertText("AA F");
  await page.keyboard.press("Control+Enter");
  await page.waitForTimeout(250);
  assert.equal(await page.evaluate(() => probe.sent.length), 0);

  await page.keyboard.press("Control+a");
  await page.keyboard.type("AA 55 01 00 FE");
  await click(424, 768); // interval
  await page.keyboard.press("Control+a");
  await page.keyboard.type("150");
  await click(328, 769);
  await click(1192, 772);
  await page.waitForFunction(() => probe.sent.length >= 8);
  await click(1198, 769);
  await page.waitForTimeout(250);
  const times = await page.evaluate(() => probe.times);
  assert.deepEqual(await page.evaluate(() => probe.sent.at(-1)), [170, 85, 1, 0, 254]);
  await page.waitForTimeout(500);
  assert.equal(await page.evaluate(() => probe.sent.length), times.length);

  await click(136, 465); // close and reopen
  await page.waitForFunction(() => probe.closed === 1);
  await click(138, 463);
  await page.waitForFunction(() => probe.opens.length === 2);
  await page.evaluate(() => probe.rx.enqueue(new TextEncoder().encode("next-session\r\n")));
  await click(1058, 105); // HEX monitor
  const history = await readLog();
  assert.equal(history.length, 2 * times.length + 1);
  assert.ok(history.at(-1).endsWith("6E 65 78 74 2D 73 65 73 73 69 6F 6E 0D 0A"));

  await click(1231, 106); // clear
  await click(1003, 104); // text monitor
  await page.evaluate(() => {
    for (let i = 0; i < 11; i++) {
      const batch = Array.from({ length: 1000 }, (_, n) => "sample " + (i * 1000 + n) + "\r\n");
      probe.rx.enqueue(new TextEncoder().encode(batch.join("")));
    }
  });
  await page.waitForTimeout(1000);
  const rows = await readLog();
  assert.equal(rows.length, 10_000);
  assert.ok(rows[0].endsWith("sample 1000"));
  assert.ok(rows.at(-1).endsWith("sample 10999"));

  await page.evaluate(() => probe.rx.error(new Error("device removed")));
  await page.waitForFunction(() => probe.closed === 2);
  assert.ok(await page.evaluate(() => probe.released));
  assert.deepEqual(errors, []);
  console.log({ packets: times.length, meanMs: (times.at(-1) - times[0]) / (times.length - 1), rows: rows.length });
} catch (error) {
  console.error(errors);
  await page.screenshot({ path: "output/playwright/failure.png" });
  throw error;
} finally {
  await browser.close();
}
