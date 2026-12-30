import { chromium } from "playwright-core";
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
try {
  for (const scenario of scenarios) {
    await run(browser, scenario, process.env.SERIAL_GPUI_URL || "http://127.0.0.1:8080/");
  }
} finally {
  await browser.close();
}
