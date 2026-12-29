import test from "node:test";
import assert from "node:assert/strict";
import { choose, clock, openPort, supported } from "../web/serial.mjs";

function device() {
  return {
    getInfo: () => ({ usbVendorId: 0x123, usbProductId: 0x45ab }),
    async open(options) {
      this.options = options;
      this.readable = new ReadableStream({ start: ctrl => { this.rx = ctrl; } });
      this.writable = new WritableStream({ write: chunk => this.rx.enqueue(chunk) });
    },
    async close() {
      assert.equal(this.readable.locked, false);
      assert.equal(this.writable.locked, false);
      this.closed = true;
    }
  };
}

function serial(requestPort) {
  Object.defineProperty(navigator, "serial", { configurable: true, value: { requestPort } });
}

test("missing Web Serial, cancellation, and real permission errors", async () => {
  assert.equal(supported(), false);
  await assert.rejects(choose(), /Chrome/);
  for (const name of ["NotFoundError", "AbortError"]) {
    serial(async () => { throw new DOMException("cancel", name); });
    assert.equal(await choose(), undefined);
  }
  serial(async () => { throw new DOMException("denied", "SecurityError"); });
  await assert.rejects(choose(), /denied/);
});

test("open parameters, exact bytes, cancel outstanding read and reconnect", async () => {
  const port = device();
  serial(async () => port);
  assert.equal(await choose(), "USB 0123:45AB");
  for (let i = 0; i < 2; i++) {
    const link = await openPort(230400, 7, 2, "even", "hardware");
    assert.deepEqual(port.options, {
      baudRate: 230400, dataBits: 7, stopBits: 2, parity: "even", flowControl: "hardware", bufferSize: 65536
    });
    const bytes = Uint8Array.from({length: 256}, (_, index) => index);
    const read = link.read();
    await link.write(bytes);
    assert.deepEqual(await read, bytes);
    const pending = link.read();
    await link.close();
    assert.equal(await pending, null);
    assert.ok(port.closed);
  }
});

test("unplug reports stream failure and releases locks", async () => {
  const port = device();
  serial(async () => port);
  await choose();
  const link = await openPort(9600, 8, 1, "none", "none");
  const read = link.read();
  port.rx.error(new Error("disconnected"));
  await assert.rejects(read, /disconnected/);
  await assert.rejects(link.close(), /disconnected/);
  assert.equal(port.closed, true);
  assert.match(clock(), /^\d{2}:\d{2}:\d{2}\.\d{3}$/);
});
