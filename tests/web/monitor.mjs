import assert from "node:assert/strict";

export async function liveMonitor({ page, click, key, fill, download, log, until, connect, wait }) {
  await page.evaluate(() => { probe.cancel = true; });
  await click("connect");
  await until(() => probe.choices === 1);
  assert.equal(await page.evaluate(() => probe.opens.length), 0);
  await page.evaluate(() => { probe.cancel = false; });
  await connect();
  assert.ok(await page.evaluate(() => probe.active));
  assert.deepEqual(await page.evaluate(() => probe.opens[0]), {
    baudRate: 115200, dataBits: 8, stopBits: 1, parity: "none", flowControl: "none", bufferSize: 65536,
  });
  assert.deepEqual(await page.evaluate(() => probe.signals), []);
  await click("dtr");
  await click("rts");
  assert.deepEqual(await page.evaluate(() => probe.signals), [
    { dataTerminalReady: true }, { requestToSend: true },
  ]);
  await page.evaluate(() => { probe.pinError = true; });
  await click("dtr");
  await click("hex");
  await fill("editor", "AA F");
  await key("Control+Enter");
  assert.equal(await page.evaluate(() => probe.sent.length), 0);

  await fill("editor", "01 03 00 00 00 0A");
  await click("checksum");
  await click("crc16");
  await click("send");
  await until(() => probe.sent.length === 1);
  const request = [1, 3, 0, 0, 0, 10, 197, 205];
  assert.deepEqual(await page.evaluate(() => probe.sent[0]), request);
  await click("logHex");
  const lines = await log();
  assert.equal(lines.length, 2);
  assert.ok(lines[0].endsWith("\tTX\t01 03 00 00 00 0A C5 CD"));
  assert.ok(lines[1].endsWith("\tRX\t01 03 00 00 00 0A C5 CD"));
  await click("rx");
  await key("Control+f");
  await page.keyboard.type("010300");
  await wait(200);
  await click("copy");
  await until(() => probe.copy.includes("C5 CD"));
  assert.equal(await page.evaluate(() => probe.copy.trimEnd()), lines[1]);
  await click("pause");
  await page.evaluate(() => probe.rx.enqueue(new TextEncoder().encode("while paused\r\n")));
  assert.deepEqual(await log(), [lines[1]]);
  assert.deepEqual([...await download("bin")], request);
  await click("pause");
  await key("Escape");
  await click("all");
  await click("logUtf8");
  assert.ok((await log()).at(-1).endsWith("while paused"));
  await click("clear");
  await page.evaluate(() => probe.rx.enqueue(new TextEncoder().encode("unfinished")));
  await wait(250);
  await click("connect");
  await until(() => probe.closed === 1);
  await connect();
  await page.evaluate(() => probe.rx.enqueue(new TextEncoder().encode("next-session\r\n")));
  await wait(250);
  assert.equal((await log()).length, 2);
  await click("clear");

  await page.evaluate(() => {
    for (let i = 0; i < 11; i++) {
      const batch = Array.from({ length: 1000 }, (_, n) => "sample " + (i * 1000 + n) + "\r\n");
      probe.rx.enqueue(new TextEncoder().encode(batch.join("")));
    }
  });
  await wait(900);
  const rows = await log();
  assert.equal(rows.length, 10_000);
  assert.ok(rows[0].endsWith("sample 1000"));
  assert.ok(rows.at(-1).endsWith("sample 10999"));
  await page.evaluate(() => probe.rx.error(new Error("device removed")));
  await until(() => probe.closed === 2);
  assert.ok(await page.evaluate(() => probe.released));
}

export async function portAndLayout({ page, click, key, fill, log, until, connect, wait }) {
  await fill([75, 232], "9600");
  for (const point of [[126, 300], [68, 342], [255, 300], [218, 368],
    [124, 367], [59, 461], [247, 368], [203, 437]]) await click(point);
  await connect();
  assert.deepEqual(await page.evaluate(() => probe.opens[0]), {
    baudRate: 9600, dataBits: 7, stopBits: 2, parity: "even", flowControl: "hardware", bufferSize: 65536,
  });
  await click("rts");
  await click("dtr");
  assert.deepEqual(await page.evaluate(() => probe.signals), [{ dataTerminalReady: true }]);
  await page.evaluate(() => {
    const points = Array.from({length: 140}, (_, i) => "T:" + (20 + Math.sin(i/9)).toFixed(3) + ",RH:54.2\n");
    probe.rx.enqueue(new TextEncoder().encode(points.join("")));
  });
  await wait(350);
  await click("plot");
  await click("theme");
  await click("pause");
  await page.setViewportSize({width:390,height:820});
  await wait(450);
  await click([267,24]);
  await click([223,39]);
  await wait(400);
  await click([223,39]);
  await key("Escape");
  await page.setViewportSize({width:1280,height:820});
  await wait(350);
  await click("pause");
  await click("plot");
  assert.equal((await log()).length, 140);
  await click("connect");
  await until(() => probe.closed === 1);
  await page.reload();
  await page.waitForSelector("#loading", {state:"detached"});
  await wait(350);
  await connect();
  assert.equal(await page.evaluate(() => probe.opens[0].baudRate), 9600);
  assert.equal(await page.evaluate(() => JSON.parse(localStorage["serial-gpui.preferences"]).dark), true);
}
