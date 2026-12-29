export function supported() {
  return Boolean(navigator.serial);
}

export async function choose() {
  if (!supported()) throw new Error("请用 Chrome 或 Edge 通过 HTTPS 访问");
  let selected;
  try {
    selected = await navigator.serial.requestPort();
  } catch (error) {
    if (error.name === "NotFoundError" || error.name === "AbortError") return;
    throw error;
  }
  const { usbVendorId, usbProductId } = selected.getInfo();
  if (usbVendorId == null || usbProductId == null) return { port: selected, name: "SerialPort" };
  const code = n => n.toString(16).toUpperCase().padStart(4, "0");
  return { port: selected, name: "USB " + code(usbVendorId) + ":" + code(usbProductId) };
}

export async function openPort({ port }, baudRate, dataBits, stopBits, parity, flowControl) {
  await port.open({ baudRate, dataBits, stopBits, parity, flowControl, bufferSize: 65536 });
  return new SerialLink(port);
}

export class SerialLink {
  constructor(port) {
    this.port = port;
    this.reader = port.readable.getReader();
    this.writer = port.writable.getWriter();
  }

  async read() {
    const { value, done } = await this.reader.read();
    return done ? null : value;
  }

  async write(bytes) {
    await this.writer.write(bytes);
  }

  async setPin(dtr, level) {
    await this.port.setSignals(dtr ? { dataTerminalReady: level } : { requestToSend: level });
  }

  async pins() {
    const s = await this.port.getSignals();
    return [s.clearToSend, s.dataSetReady, s.dataCarrierDetect, s.ringIndicator];
  }

  async close() {
    try {
      await this.reader.cancel();
    } finally {
      this.reader.releaseLock();
      this.writer.releaseLock();
      await this.port.close();
    }
  }
}
