import assert from "node:assert/strict";

export async function timedAndSequential({page, click, key, fill, until, connect, wait}) {
  await connect();
  await click([97,562]);
  await fill("interval", "150");
  await click("repeat");
  await click("send");
  await until(() => probe.sent.length >= 8);
  await click("send");
  await wait(350);
  const times = await page.evaluate(() => probe.times);
  assert.deepEqual(await page.evaluate(() => probe.sent.at(-1)), [65,84,13,10]);
  await wait(550);
  assert.equal(await page.evaluate(() => probe.sent.length), times.length);
  console.log({ packets: times.length, meanMs: (times.at(-1)-times[0])/(times.length-1) });

  await page.evaluate(() => { probe.delay=240; probe.sent=[]; });
  await fill("interval", "40");
  await fill("count", "7");
  await click("send");
  await until(() => probe.sent.length >= 7);
  await wait(750);
  assert.equal(await page.evaluate(() => probe.sent.length), 7);
  await page.evaluate(() => { probe.delay=0; probe.sent=[]; });

  await click("batch");
  await click([74,690]); // select the last preset before the first
  await click([47,595]);
  await fill([405,770], "120");
  await fill([502,770], "2");
  await click("send");
  await until(() => probe.sent.length >= 4);
  await wait(420);
  const pair = [[65,84,13,10],[170,85,1,0,254]];
  assert.deepEqual(await page.evaluate(() => probe.sent), [...pair, ...pair]);
  await click("closeSource");
  await click("history");
  await click([120,560]); // restores the previous HEX command
  await click("repeat");
  await key("Control+Enter");
  await until(() => probe.sent.length === 5);
  assert.deepEqual(await page.evaluate(() => probe.sent.at(-1)), pair[1]);
  await click("repeat");
  await fill("count","0");
  await click("send");
  await until(() => probe.sent.length >= 7);
  await click("connect");
  await until(() => probe.closed === 1);
  const count = await page.evaluate(() => probe.sent.length);
  await connect();
  await wait(500);
  assert.equal(await page.evaluate(() => probe.sent.length),count);
}

export async function collapsedComposer({page, click, key, fill, until, connect, wait}) {
  await connect();
  await fill("editor", "AT+READ?");
  await key("Control+Shift+m");
  await key("Control+Shift+m");
  await key("Control+Enter");
  await until(() => probe.sent.length === 1);
  assert.equal(Buffer.from(await page.evaluate(() => probe.sent[0])).toString(), "AT+READ?");
  await click("foldComposer");
  await key("Control+Enter");
  assert.equal(await page.evaluate(() => probe.sent.length), 1);
  await fill("interval", "100");
  await click("repeat");
  await click("send");
  await until(() => probe.sent.length >= 4);
  await click("utf8");
  const count = await page.evaluate(() => probe.sent.length);
  await page.waitForFunction(before => probe.sent.length > before, count);
  await key("Control+Shift+m");
  await key("Control+Enter");
  await wait(250);
  const stopped = await page.evaluate(() => probe.sent.length);
  await wait(550);
  assert.equal(await page.evaluate(() => probe.sent.length), stopped);
}

export async function binaryTransfer({page, click, download, until, connect, painted, wait, hover}) {
  const bytes = Buffer.from(Array.from({length:8205},(_,i) => (i*131)&255));
  // Keep interception active between picks so Chromium never opens an unhandled dialog.
  const multiSelect = [];
  page.on("filechooser", chooser => multiSelect.push(chooser.isMultiple()));
  await connect();
  const pick = async buffer => {
    // Let the canvas paint the button before sending the user gesture that opens the picker.
    await hover("file");
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"), click("file")]);
    await chooser.setFiles({name:"传输验证.bin",mimeType:"application/octet-stream",buffer});
    await painted();
  };
  await pick(bytes);
  assert.deepEqual(await page.evaluate(() => probe.sent), []);
  await click("send");
  await until(() => probe.sent.length >= 3);
  await wait(400);
  const chunks = await page.evaluate(() => probe.sent);
  assert.deepEqual(chunks.map(chunk => chunk.length),[4096,4096,13]);
  assert.deepEqual(Buffer.from(chunks.flat()), bytes);
  assert.deepEqual(await download("bin"),bytes);

  await click("closeSource");
  await click("clear");
  await page.evaluate(() => { probe.sent=[]; probe.holdAt=2; });
  const large = Buffer.alloc(4096*50, 0x7e);
  await pick(large);
  assert.deepEqual(multiSelect, [false, false]);
  await click("send");
  await until(() => !!probe.releaseWrite);
  await click("send");
  await click("send");
  await page.evaluate(() => probe.releaseWrite());
  await wait(350);
  const sent = await page.evaluate(() => probe.sent.length);
  assert.equal(sent, 2);
  await wait(500);
  assert.equal(await page.evaluate(() => probe.sent.length),sent);
  assert.deepEqual(await download("bin"), large.subarray(0, sent*4096));
  await click("connect");
  await until(() => probe.closed === 1);
  assert.ok(await page.evaluate(() => probe.released));
}
