import { once } from "node:events";
import { createReadStream, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { extname } from "node:path";
import { chromium } from "playwright-core";
import { contents } from "../scripts/package.mjs";
import { run } from "./web/fixture.mjs";
import { liveMonitor, logSelection, portAndLayout, searchRestoresScroll } from "./web/monitor.mjs";
import { timedAndSequential, collapsedComposer, binaryTransfer } from "./web/sender.mjs";
import { commandPersistence, filteredCommands, offlineLoopback, selectionReplacement } from "./web/commands.mjs";
import { duplexAndControlLines, chooserAndDrawer } from "./web/session.mjs";

const scenarios = [
  liveMonitor, logSelection, searchRestoresScroll, portAndLayout, duplexAndControlLines, chooserAndDrawer,
  timedAndSequential, collapsedComposer, binaryTransfer, commandPersistence, filteredCommands,
  offlineLoopback, selectionReplacement,
];
const browser = await chromium.launch({ channel: "chrome", headless: true });
let server;
try {
  let base = process.env.SERIAL_GPUI_URL;
  if (!base) {
    const dir = new URL("../dist/web/", import.meta.url);
    const files = contents("web", readFileSync(new URL("serial.js", dir), "utf8"));
    const types = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript",
      ".wasm": "application/wasm", ".svg": "image/svg+xml" };
    server = createServer((req, res) => {
      const file = req.url === "/" ? "index.html" : req.url.slice(1);
      if (!Object.hasOwn(files, file)) return res.writeHead(404).end();
      res.setHeader("Content-Type", types[extname(file)] ?? "text/plain");
      createReadStream(new URL(file, dir)).pipe(res);
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    base = `http://127.0.0.1:${server.address().port}/`;
  }
  for (const scenario of scenarios) {
    await run(browser, scenario, base);
  }
} finally {
  server?.close();
  await browser.close();
}
