let selected;

const commandsKey = "serial-gpui.commands";
export function loadCommands() {
  return localStorage.getItem(commandsKey);
}

export function saveCommands(value) {
  localStorage.setItem(commandsKey, value);
}

export function supported() {
  return Boolean(navigator.serial);
}

export async function choose() {
  if (!supported()) throw new Error("请用 Chrome 或 Edge 通过 HTTPS 访问");
  try {
    selected = await navigator.serial.requestPort();
  } catch (error) {
    if (error.name === "NotFoundError" || error.name === "AbortError") return;
    throw error;
  }
  const { usbVendorId, usbProductId } = selected.getInfo();
  if (usbVendorId == null || usbProductId == null) return "SerialPort";
  const code = n => n.toString(16).toUpperCase().padStart(4, "0");
  return "USB " + code(usbVendorId) + ":" + code(usbProductId);
}

export async function openPort(baudRate, dataBits, stopBits, parity, flowControl) {
  const port = selected;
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

export function clock() {
  const now = new Date();
  return now.toTimeString().slice(0, 8) + "." + String(now.getMilliseconds()).padStart(3, "0");
}

export function download(name, text) {
  const url = URL.createObjectURL(new Blob([text], { type: "text/plain;charset=utf-8" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
