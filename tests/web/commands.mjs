import assert from "node:assert/strict";

export async function selectionReplacement({page, click, key, fill, connect, wait}) {
  await connect();
  const lines = ["AT", "AT+GMR", "AT+GMR+READ", "查询", "查询温度", "查询温度", "😀", "😀测量"];
  for (const text of lines) {
    await fill("editor", text);
    await key("Control+Enter");
  }
  await wait(300);
  const sent = await page.evaluate(() => probe.sent);
  assert.deepEqual(sent.map(bytes => Buffer.from(bytes).toString()), lines);
  await click("connect");
}

export async function commandPersistence({page, click, fill, key, log, connect, ready, until, wait}) {
  const presets = () => page.evaluate(() => JSON.parse(localStorage["serial-gpui.commands"]));
  await page.evaluate(() => {
    localStorage["serial-gpui.commands"] = JSON.stringify([
      { text:"AT", hex:false, ending:"CrLf" },
      { text:"00 FF", hex:true, ending:"None" },
    ]);
  });
  await page.reload();
  await ready();
  await connect();
  await click([260,609]);
  await until(() => probe.sent.length===1);
  assert.deepEqual(await page.evaluate(() => probe.sent[0]), [0,255]);

  await click("gbk");
  await fill([510,640], "查询温度");
  await key("Control+Enter");
  await until(() => probe.sent.length === 2);
  const bytes = [178,233,209,175,206,194,182,200];
  assert.deepEqual(await page.evaluate(() => probe.sent[1]), bytes);
  await click("logGbk");
  assert.ok((await log()).at(-1).endsWith("查询温度"));
  await click("saveDraft");
  await wait(430);
  await page.keyboard.insertText("温度计");
  await key("Control+Enter");
  await until(() => JSON.parse(localStorage["serial-gpui.commands"]).length === 3);
  assert.equal(await page.evaluate(() => probe.sent.length), 2);
  const saved = await presets();
  assert.equal(saved[0].name,"温度计");
  assert.equal(saved[0].format,"Gbk");
  assert.equal(saved[1].ending,"CrLf");
  assert.equal(saved[2].format,"Hex");
  await wait(350);

  await click([229,562]);
  await wait(430);
  await fill([490,319],"新的名称");
  await key("Escape");
  await wait(430);
  assert.deepEqual(await presets(),saved);
  await click("connect");
  await until(() => probe.closed === 1);
  await page.reload();
  await ready();
  await connect();
  await click([90,563]);
  assert.deepEqual(await page.evaluate(() => probe.sent),[]);
  await key("Control+Enter");
  await until(() => probe.sent.length===1);
  assert.deepEqual(await page.evaluate(() => probe.sent[0]),bytes);
}

export async function filteredCommands({ page, connect, fill, click, key, until, painted }) {
  await connect();
  await fill("editor", "DRAFT");
  await click("filterCommands");
  await page.keyboard.insertText("gmr");
  await painted();
  await key("Control+Enter");
  assert.deepEqual(await page.evaluate(() => probe.sent), []);
  await key("Control+Enter");
  await until(() => probe.sent.length === 1);
  const gmr = [65, 84, 43, 71, 77, 82, 13, 10];
  assert.deepEqual(await page.evaluate(() => probe.sent[0]), gmr);

  await click("batch");
  await fill("commandQuery", "fe");
  await click("pickMatches");
  await fill("commandQuery", "gmr");
  await key("Enter");
  await key("Escape");
  assert.equal(await page.evaluate(() => probe.sent.length), 1);
  await fill([405, 770], "100");
  await click("send");
  await until(() => probe.sent.length >= 3);
  assert.deepEqual(await page.evaluate(() => probe.sent), [gmr, gmr, [170, 85, 1, 0, 254]]);
}

export async function offlineLoopback({page, click, log, key, wait}) {
  await page.evaluate(() => Object.defineProperty(navigator,"serial",{value:undefined}));
  await click("connect");
  await wait(350);
  await click("loop");
  await wait(380);
  await click([104,656]);
  await key("Control+Enter");
  await click("logHex");
  const history = await log();
  assert.equal(history.length,4);
  const greeting = Buffer.from("Hello, Baud!\r\n").toString("hex").toUpperCase().match(/../g).join(" ");
  assert.ok(history[0].endsWith("\tTX\t" + greeting));
  assert.ok(history[1].endsWith("\tRX\t" + greeting));
  assert.ok(history[2].endsWith("\tTX\tAA 55 01 00 FE"));
  assert.ok(history[3].endsWith("\tRX\tAA 55 01 00 FE"));
  assert.equal(await page.evaluate(() => probe.choices),0);
}
