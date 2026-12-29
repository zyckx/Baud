import { chromium } from "playwright-core";
import { run } from "./web/fixture.mjs";
import { liveMonitor, portAndLayout } from "./web/monitor.mjs";
import { timedAndSequential, binaryTransfer } from "./web/sender.mjs";
import { commandPersistence, offlineLoopback, selectionReplacement } from "./web/commands.mjs";

const scenarios = [liveMonitor, portAndLayout, timedAndSequential, binaryTransfer, commandPersistence, offlineLoopback, selectionReplacement];
const browser = await chromium.launch({ channel: "chrome", headless: true });
try {
  for (const scenario of scenarios) {
    await run(browser, scenario, process.env.SERIAL_GPUI_URL || "http://127.0.0.1:8080/");
  }
} finally {
  await browser.close();
}
