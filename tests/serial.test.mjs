import test from "node:test";
import assert from "node:assert/strict";
import { choose, openPort, supported } from "../crates/serial-io/web/serial.mjs";
import { clock, fileChunk } from "../web/platform.mjs";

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
  const selected=await choose();
  assert.equal(selected.name, "USB 0123:45AB");
  for (let i = 0; i < 2; i++) {
    const link = await openPort(selected, 230400, 7, 2, "even", "hardware");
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
  const selected=await choose();
  const link = await openPort(selected, 9600, 8, 1, "none", "none");
  const read = link.read();
  port.rx.error(new Error("disconnected"));
  await assert.rejects(read, /disconnected/);
  await assert.rejects(link.close(), /disconnected/);
  assert.equal(port.closed, true);
  assert.match(clock(), /^\d{2}:\d{2}:\d{2}\.\d{3}$/);
});

test("manual lines are independent and modem input order is CTS, DSR, DCD, RI", async () => {
  const port = device();
  const signals = [];
  port.setSignals = async values => signals.push(values);
  port.getSignals = async () => ({
    clearToSend: false, dataSetReady: true, dataCarrierDetect: true, ringIndicator: false,
  });
  serial(async () => port);
  const selected=await choose();
  const link = await openPort(selected, 115200, 8, 1, "none", "none");
  assert.equal(signals.length, 0);
  await link.setPin(true, true);
  await link.setPin(false, false);
  assert.deepEqual(signals, [{ dataTerminalReady: true }, { requestToSend: false }]);
  assert.deepEqual(await link.pins(), [false, true, true, false]);
  port.setSignals = async () => { throw new Error("not supported"); };
  await assert.rejects(link.setPin(true, false), /not supported/);
  await link.close();
});

test("file chunks preserve binary data and a short final block", async () => {
  const bytes = Uint8Array.from({ length: 8205 }, (_, i) => (i * 239) & 255);
  const file = new File([bytes], "fixture.bin");
  const pieces = [];
  for (let offset = 0; offset < file.size; offset += 4096) {
    pieces.push(await fileChunk(file, offset, offset + 4096));
  }
  assert.deepEqual(pieces.map(piece => piece.length), [4096, 4096, 13]);
  assert.deepEqual(new Uint8Array(Buffer.concat(pieces)), bytes);
});
