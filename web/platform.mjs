export function ready() {
  // GPUI 0.3's IME diff trims a shared prefix even when that prefix is selected.
  // Route only those replacements through its complete-text handler, without using the OS clipboard.
  document.querySelector("textarea").addEventListener("beforeinput", event => {
    if (event.inputType !== "insertText" || event.isComposing || !event.cancelable || !event.data) return;
    const field = event.target;
    const { selectionStart: start, selectionEnd: end } = field;
    if (start === end || field.value[start] !== event.data[0]) return;
    const clipboardData = new DataTransfer();
    clipboardData.setData("text/plain", event.data);
    const paste = new ClipboardEvent("paste", { clipboardData, cancelable: true, bubbles: true });
    if (!field.dispatchEvent(paste)) event.preventDefault();
  });
  requestAnimationFrame(() => document.getElementById("loading")?.remove());
}

export function loadLocal(key) {
  return localStorage.getItem("serial-gpui." + key);
}

export function saveLocal(key, value) {
  localStorage.setItem("serial-gpui." + key, value);
}

export function clock() {
  const now = new Date();
  return now.toTimeString().slice(0, 8) + "." + String(now.getMilliseconds()).padStart(3, "0");
}

export function pickFile() {
  return new Promise(resolve => {
    const input = document.createElement("input");
    input.type = "file";
    input.oncancel = () => resolve(null);
    input.onchange = () => resolve(input.files[0] ?? null);
    input.click();
  });
}

export async function fileChunk(file, start, end) {
  return new Uint8Array(await file.slice(start, end).arrayBuffer());
}

export function download(name, bytes, binary) {
  const type = binary ? "application/octet-stream" : "text/plain;charset=utf-8";
  const url = URL.createObjectURL(new Blob([bytes], { type }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
