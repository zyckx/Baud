import assert from "node:assert/strict";

// GPUI draws into one canvas. Keep the desktop viewport and positions in one place.
export const controls = {
  connect: [149, 417], dtr: [57, 461], rts: [107, 461],
  utf8: [447, 609], gbk: [501, 609], hex: [545, 609], editor: [480, 660],
  checksum: [1110, 610], crc16: [1080, 673], send: [1192, 770], file: [985, 609],
  interval: [442, 772], repeat: [335, 771], count: [532, 772],
  all: [463, 99], rx: [503, 99], tx: [537, 99], plot: [815, 98],
  logUtf8: [884, 98], logGbk: [937, 98], logHex: [982, 98],
  find: [1036, 98], pause: [1072, 98], time: [1108, 98], copy: [1171, 98],
  export: [1201, 98], txt: [1100, 142], bin: [1100, 174], clear: [1233, 98],
  batch: [229, 517], add: [263, 518], history: [142, 519], library: [72, 516],
  filterCommands: [195, 518], commandQuery: [123, 562], pickMatches: [232, 596],
  saveDraft: [933, 610], foldComposer: [1042, 773], copySelection: [1150, 545], nextHit: [1198, 140],
  theme: [1203, 26], loop: [1129, 27], closeSource: [1203, 624],
};

function simulateDevice() {
  const probe = window.probe = {
    choices: 0, opens: [], ready: 0, sent: [], times: [], signals: [], closed: 0,
    delay: 0, pinError: false, cancel: false, copy: "",
  };
  const port = {
    getInfo: () => ({ usbVendorId: 0xcafe, usbProductId: 0x5050 }),
    async open(options) {
      probe.opens.push(options);
      let receiver;
      this.readable = new ReadableStream({
        start(ctrl) { receiver = probe.rx = ctrl; },
        cancel() { receiver = null; },
      });
      this.writable = new WritableStream({
        async write(bytes) {
          probe.sent.push([...bytes]);
          probe.times.push(performance.now());
          if (probe.delay) await new Promise(resolve => setTimeout(resolve, probe.delay));
          if (probe.holdWrite || probe.sent.length === probe.holdAt) {
            await new Promise(resolve => { probe.releaseWrite = resolve; });
          }
          // Model a response after the driver has acknowledged the write.
          setTimeout(() => receiver?.enqueue(bytes), 0);
        }
      });
    },
    async setSignals(values) {
      if (probe.holdPin) await new Promise(resolve => { probe.releasePin = resolve; });
      if (probe.pinError) throw new Error("Unsupported control line");
      probe.signals.push(values);
    },
    async getSignals() {
      probe.ready = probe.opens.length;
      return { clearToSend: true, dataSetReady: false, dataCarrierDetect: true, ringIndicator: false };
    },
    async close() {
      probe.released = !this.readable.locked && !this.writable.locked;
      probe.closed++;
    }
  };
  Object.defineProperty(navigator, "serial", {
    configurable: true,
    value: {
      async requestPort() {
        probe.active = navigator.userActivation.isActive;
        probe.choices++;
        if (probe.holdChoice) await new Promise(resolve => { probe.releaseChoice = resolve; });
        if (probe.cancel) throw new DOMException("cancel", "NotFoundError");
        return port;
      }
    }
  });
  Object.defineProperty(navigator, "clipboard", {
    value: { async writeText(value) { probe.copy = value; } }
  });
}

export async function run(browser, scenario, base) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 820 }, acceptDownloads: true });
  const errors = [];
  page.setDefaultTimeout(15000);
  page.on("pageerror", e => errors.push(e.message));
  page.on("console", msg => { if (msg.type() === "error") errors.push(msg.text()); });
  await page.addInitScript(simulateDevice);
  if (["timedAndSequential", "filteredCommands"].includes(scenario.name)) {
    await page.addInitScript(() => {
      localStorage["serial-gpui.commands"] = JSON.stringify([
        { text: "AT", format: "Utf8", ending: "CrLf" },
        { text: "AT+GMR", format: "Utf8", ending: "CrLf" },
        { text: "AA 55 01 00 FE", format: "Hex", ending: "None" },
      ]);
    });
  }
  const wait = ms => page.waitForTimeout(ms);
  const until = predicate => page.waitForFunction(predicate);
  // GPUI hit-tests the last painted canvas. A fixed delay can end before a single frame.
  const painted = () => page.evaluate(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(resolve))));
  async function ready() {
    await page.waitForSelector("canvas");
    await page.waitForSelector("#loading", { state: "detached" });
    await painted();
  }
  async function hover(target) {
    await page.mouse.move(...controls[target]);
    await painted();
  }
  async function click(target) {
    const [x, y] = Array.isArray(target) ? target : controls[target];
    await page.mouse.click(x, y);
    await painted();
  }
  async function key(key) {
    await page.keyboard.press(key);
    await painted();
  }
  async function fill(target, text) {
    await click(target);
    await key("Control+a");
    if (/^\d+$/.test(text)) await page.keyboard.type(text, { delay: 35 });
    else await page.keyboard.insertText(text);
    await painted();
  }
  async function download(type = "txt") {
    await click("export");
    const pending = page.waitForEvent("download");
    await click(type);
    const item = await pending;
    assert.ok(item.suggestedFilename().endsWith("." + type));
    const chunks = [];
    for await (const data of await item.createReadStream()) chunks.push(data);
    return Buffer.concat(chunks);
  }
  const log = async () => (await download()).toString("utf8").trimEnd().split("\n");
  async function connect() {
    const before = await page.evaluate(() => probe.opens.length);
    await click("connect");
    // Session starts polling pins once it has accepted the open event.
    await page.waitForFunction(n => probe.ready > n, before);
    await painted();
  }
  try {
    await page.goto(base);
    await ready();
    await scenario({ page, ready, painted, hover, click, fill, key, download, log, wait, until, connect });
    assert.deepEqual(errors, []);
    console.log("PASS", scenario.name);
  } catch (error) {
    console.error("FAIL", scenario.name, errors, error.message);
    await page.screenshot({ path: "output/playwright/failure.png" })
      .catch(capture => console.error("Screenshot failed", capture.message));
    throw error;
  } finally {
    await page.close();
  }
}
