import assert from "node:assert/strict";

export async function duplexAndControlLines({ page, click, key, connect, until, fill, log, painted }) {
  await connect();
  await page.evaluate(() => { probe.holdPin = true; });
  await click("dtr");
  await until(() => !!probe.releasePin);
  await click("dtr");
  await page.evaluate(() => { probe.holdPin = false; probe.releasePin(); });
  await until(() => probe.signals.length === 2);
  assert.deepEqual(await page.evaluate(() => probe.signals), [
    { dataTerminalReady: true }, { dataTerminalReady: false },
  ]);

  await fill("editor", "AT");
  await page.evaluate(() => { probe.holdWrite = true; });
  await key("Control+Enter");
  await until(() => !!probe.releaseWrite);
  await page.evaluate(() => probe.rx.enqueue(new TextEncoder().encode("incoming\n")));
  await painted();
  const during = await log();
  assert.equal(during.length, 1);
  assert.ok(during[0].endsWith("\tRX\tincoming"));

  // A blocked system write must not prevent disconnecting or leak into the next session.
  await click("connect");
  await until(() => probe.closed === 1);
  assert.ok(await page.evaluate(() => probe.released));
  await connect();
  await page.evaluate(() => {
    probe.holdWrite = false;
    probe.releaseWrite();
    probe.rx.enqueue(new TextEncoder().encode("next\n"));
  });
  await painted();
  const lines = await log();
  assert.equal(lines.length, 2);
  assert.ok(lines[1].endsWith("\tRX\tnext"));
}

export async function chooserAndDrawer({ page, click, key, until, fill, wait, painted }) {
  await page.evaluate(() => { probe.holdChoice = true; });
  await click("connect");
  await until(() => !!probe.releaseChoice);
  await click("loop");
  await page.evaluate(() => probe.releaseChoice());
  await until(() => probe.ready === 1);
  await painted();
  await fill("editor", "AT");
  await page.setViewportSize({width: 390, height: 820});
  await painted();
  await click([265, 24]);
  await wait(260);
  await key("Control+Enter");
  await key("Control+f");
  await key("Tab");
  await key("Shift+Tab");
  await key("Control+Enter");
  assert.deepEqual(await page.evaluate(() => probe.sent), []);
  await key("Escape");
  await painted();
  await key("Control+Enter");
  await until(() => probe.sent.length > 0);
  assert.deepEqual(await page.evaluate(() => probe.sent), [[65, 84]]);
}
