// Exercise the actual embedded page, desktop bridge and local HTTP server.
// The example bridge seeds a disposable history and stands in for inference.
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const { spawn, execFileSync } = require('node:child_process');
const { randomUUID } = require('node:crypto');
const { once } = require('node:events');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const readline = require('node:readline');

const dir = fs.mkdtempSync(path.join(process.env.CAPTURES || os.tmpdir(), 'nagi-desktop-'));
const chat = randomUUID(), art = randomUUID();
function core(commands) {
  const input = commands.map((cmd) => JSON.stringify({ fourB: true, ...cmd })).join('\n') + '\n';
  const output = execFileSync('./target/debug/examples/bridge', [dir], { input, maxBuffer: 16 * 1024 * 1024 });
  const results = output.toString().trim().split('\n').map((v) => JSON.parse(v));
  for (const result of results) assert(!result.failure, result.failure);
  return results.at(-1);
}
function seed() {
  const image = randomUUID(), anotherImage = randomUUID();
  const time = new Date(2020, 1, 1).getTime();
  const commands = [
    { op: 'register', id: art, type: 'image', name: 'SD 1.5', size: 2000000000 },
    { op: 'send', id: image, text: '水彩の風景', time: new Date(2020, 0, 1).getTime() },
    { op: 'finish', id: image, status: 'done' },
    { op: 'send', id: anotherImage, text: '夜明けの海', time: new Date(2020, 0, 2).getTime() },
    { op: 'finish', id: anotherImage, status: 'done' },
    { op: 'register', id: chat, type: 'chat', preferred: true, name: 'テスト'.repeat(19), size: 2700000000 },
  ];
  fs.copyFileSync('assets/nagi.webp', path.join(dir, image + '.img'));
  fs.copyFileSync('assets/nagi.webp', path.join(dir, anotherImage + '.img'));
  for (let i = 1; i <= 21; i++) {
    const id = randomUUID();
    commands.push(
      { op: 'new' },
      { op: 'send', id, text: '会話 ' + i, time },
      { op: 'finish', id, reply: '回答 ' + i, status: 'done' },
    );
    if (i === 1) commands.push({ op: 'rename', id, name: '長いタイトル'.repeat(12) });
  }
  core(commands);
}

async function test() {
  const server = spawn('./target/debug/nagi', ['--no-browser', '--data-dir', dir]);
  const lines = readline.createInterface({ input: server.stdout });
  let browser;
  try {
    const [start] = await once(lines, 'line');
    browser = await chromium.launch({
      executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
      args: ['--no-sandbox'],
    });
    const page = await browser.newPage({ viewport: { width: 1080, height: 760 }, reducedMotion: 'reduce' });
    const errors = [];
    page.on('pageerror', (error) => errors.push(error));
    page.setDefaultTimeout(Number(process.env.NAGI_TEST_TIMEOUT) || 5000);
    const click = (selector) => page.locator(selector).first().click();
    const resize = async (width, height) => {
      await page.setViewportSize({ width, height });
      await page.waitForFunction((wide) => document.getElementById('sidebar').hidden !== wide, width >= 960);
    };
    const rows = (n) =>
      page.waitForFunction((n) => document.querySelectorAll('#historyList .row').length === n, n);
    const focus = (id) => page.evaluate(() => document.activeElement.id).then((v) => assert.equal(v, id));
    await page.goto(start.replace(/^NAGI_URL=/, ''));
    await page.waitForSelector('#sidebar .empty');
    await click('.brandbar [data-act=appearance]');
    await click('[data-key=font][data-id="18"]');
    await click('[data-act=saveAppearance]');
    await page.locator('#layer').waitFor({state:'hidden'});
    assert.equal(core([{ op:'menu' }]).appearance.font,18);
    await click('.startModel[data-act=addImage]');
    const methods = await page.locator('.imageMethods').boundingBox();
    const slots = await page.locator('.imageSlotsWrap').boundingBox();
    assert(methods.x + methods.width <= slots.x);
    assert(await page.locator('#sidebar').evaluate((s) => s.inert));
    await page.keyboard.press('Escape');

    seed();
    await page.reload();
    await rows(20);
    await click('[data-act=begin][data-id="' + chat + '"]');
    await page.waitForSelector('.tile');
    await focus('input');
    assert.equal(await page.locator('#input').evaluate(el => getComputedStyle(el).fontSize),'18px');
    await click('#app [data-act=prompts]');
    await click('#panel [data-act=editPrompt]');
    await page.fill('#promptTitle','テスト');
    await page.fill('#promptText','会話に含めない内容');
    await click('#panel [data-act=savePrompt]');
    await page.waitForSelector('.promptItem [data-act=editPrompt]');
    assert.equal(core([{ op:'prompts' }]).items.length,1);
    await page.keyboard.press('Escape');
    for (const [width, height] of [
      [1080, 760], [1366, 768], [1920, 1080], [960, 540], [900, 760], [680, 600],
    ]) {
      await resize(width, height);
      const geometry = await page.evaluate(() => {
        const main = document.getElementById('main');
        const tiles = [...document.querySelectorAll('.tile')].map((t) => t.getBoundingClientRect());
        const rect = (id) => document.getElementById(id).getBoundingClientRect();
        return [
          main.scrollWidth <= main.clientWidth && main.scrollHeight <= main.clientHeight + 1,
          tiles.length === 4 && tiles.every((t) => t.top === tiles[0].top && t.bottom <= rect('main').bottom),
          rect('send').bottom <= innerHeight && rect('chatButtons').right <= innerWidth,
          rect('sidebar').width <= 308 && rect('sidebar').right <= rect('main').left,
        ];
      });
      assert(geometry.every(Boolean), width + 'x' + height + ' ' + geometry);
    }

    // Expanding the window with the drawer open must leave a single interactive list.
    await click('#app [data-act=history]');
    await page.fill('#search', '会話 20');
    await rows(1);
    await resize(1080, 760);
    await rows(1);
    assert.equal(await page.locator('#search').count(), 1);
    assert.equal(await page.inputValue('#search'), '会話 20');
    assert(!(await page.isVisible('#layer')));
    await page.keyboard.press('Control+k');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await page.getByText('回答 20', { exact: true }).waitFor();
    await page.fill('#input', '下書き');
    await page.keyboard.press('Control+k');
    await focus('search');
    await page.keyboard.press('Escape');
    await rows(20);
    await click('#historyList [data-act=open]');
    await page.getByText('回答 21', { exact: true }).waitFor();
    assert.equal(await page.inputValue('#input'), '');
    await click('#sidebar [data-act=onlySaved]');
    await rows(0);
    await click('#starChat');
    await rows(1);
    await page.waitForSelector('#sidebar [aria-current=true]');
    await click('#sidebar [data-act=options]');
    await click('[data-act=favorite]');
    await page.waitForSelector('#sidebar .empty');
    assert(!(await page.isVisible('#layer')));
    await click('#sidebar [data-act=all]');
    await rows(20);
    await click('#sidebar [data-act=history]');
    assert(!(await page.isVisible('#sidebar')));
    await page.keyboard.press('Control+k');
    await focus('search');
    await rows(20);
    await click('#historyList [data-act=open]:has-text("会話 20")');
    await page.waitForFunction(() => document.getElementById('input').value === '下書き');

    // The second page, including a long title, survives a resize during rename.
    const last = await page.locator('#historyList [data-act=open]').nth(19).elementHandle();
    await last.focus();
    await rows(22);
    assert(await last.evaluate((el) => el === document.activeElement));
    assert.deepEqual(await page.locator('#historyList h3').allTextContents(), ['2020年2月', '2020年1月']);
    assert.equal(await page.locator('#historyList [data-act=older]').count(), 0);
    await page.keyboard.press('ArrowDown');
    assert.match(await page.locator(':focus').innerText(), /長いタイトル/);
    await click('#historyList .row:has-text("長いタイトル") [data-act=options]');
    await click('[data-act=rename]');
    await resize(800, 680);
    await page.fill('#name', '変更後');
    await resize(1080, 760);
    await click('[data-act=saveName]');
    await page.waitForSelector('#sidebar .row:has-text("変更後")');
    await click('#sidebar .row:has-text("変更後") [data-act=options]');
    await click('[data-act=remove]');
    await click('[data-act=yes]');
    await rows(21);
    await click('#sidebar [data-act=open]:has-text("水彩の風景")');
    await click('.output');
    await page.waitForSelector('.photoSpecs');
    assert((await page.locator('.preview').boundingBox()).x < (await page.locator('.photoSpecs').boundingBox()).x);
    assert.equal(await page.textContent('.photoPrompt p'),'水彩の風景');
    await page.keyboard.press('ArrowRight');
    assert.equal(await page.textContent('.photoPrompt p'),'夜明けの海');
    await click('[data-act=viewPhoto]');
    await page.waitForSelector('#photoStage');
    await click('#photoStage button');
    assert(await page.isVisible('#photoStage.zoomed'));
    await click('.viewerTools [data-act=zoomPhoto]');
    await click('[data-act=previousPhoto]');
    assert.equal(await page.textContent('.photoNav span'),'1 / 2');
    await page.keyboard.press('Escape');
    assert.equal(await page.textContent('.photoPrompt p'),'水彩の風景');
    await page.keyboard.press('Escape');
    await click('#chatButtons [data-act=new]');
    await click('[data-act=begin][data-id="' + chat + '"]');

    const devices = [
      {kind:'integrated', name:'Intel Iris Xe'},
      {kind:'discrete', name:'RTX 4060'},
      {kind:'discrete', name:'RTX 4060'},
      {kind:'software', name:'llvmpipe'},
    ];
    const lookup = route => {
      const cmd = JSON.parse(route.request().postDataJSON().raw);
      if (cmd.op !== 'hardware') return route.continue();
      return route.fulfill({json:{cpu:'Test CPU', computeGpus:devices, gpus:[{name:'Unsupported'}]}});
    };
    await page.route('**/api/perform', lookup);
    await click('.composer [data-act=settings]');
    await page.waitForSelector('#compute input[value="cpu"]', {state:'attached'});
    assert.deepEqual(await page.locator('#compute b').allTextContents(),
      ['自動で選ぶ', 'Intel Iris Xe', 'RTX 4060', 'RTX 4060', 'Test CPU']);
    assert.match(await page.textContent('#computeHint'), /RTX 4060/);
    assert.equal(await page.isChecked('#highPerformance'), false);
    await page.check('#highPerformance');
    const device = 'discrete:1:RTX 4060';
    await page.check('#compute input[value="' + device + '"]');
    assert.equal(await page.locator('#compute input:checked').count(), 1);
    await click('[data-act=saveSettings]');
    await page.locator('#panel').waitFor({ state: 'hidden' });
    assert.equal(core([{ op: 'load' }]).compute, device);
    await click('.composer [data-act=settings]');
    assert.equal(await page.inputValue('#compute input:checked'), device);
    assert.equal(await page.isChecked('#highPerformance'), true);
    await click('[data-act=resetSettings]');
    assert.equal(await page.isChecked('#highPerformance'), false);
    assert.equal(await page.inputValue('#compute input:checked'), 'auto');
    await page.keyboard.press('Escape');
    devices.length = 0;
    await click('.composer [data-act=settings]');
    await page.waitForSelector('#compute input[value="cpu"]', {state:'attached'});
    assert.deepEqual(await page.locator('#compute b').allTextContents(), ['自動で選ぶ', 'Test CPU']);
    assert.equal(await page.inputValue('#compute input:checked'), 'cpu');
    await page.keyboard.press('Escape');
    await page.unroute('**/api/perform', lookup);

    const id = randomUUID();
    await page.route('**/api/perform', (route) => {
      const cmd = JSON.parse(route.request().postDataJSON().raw);
      if (cmd.op !== 'send') return route.continue();
      return route.fulfill({ json: core([{ ...cmd, id, time: Date.now() }]) });
    });
    await page.fill('#input', '送信テスト');
    await page.keyboard.press('Enter');
    assert.equal(await page.inputValue('#input'), '送信テスト\n');
    await page.keyboard.press('Control+Enter');
    await page.waitForSelector('#sidebar [aria-current=true]:has-text("送信テスト")');
    await focus('input');
    await click('#sidebar [data-act=open]:has-text("会話 20")');
    assert(await page.isVisible('#progress'));
    await click('.actions [data-act=hardware]');
    await page.waitForSelector('#ramBar:visible');
    await page.waitForFunction(() => document.querySelector('#cpuModel').textContent !== '確認中…');
    assert.match(await page.textContent('#ramTotal'), /GiB/);
    assert.match(await page.textContent('#ramPercent'), /^\d+%$/);
    await page.keyboard.press('Escape');
    assert(await page.isVisible('#progress'));
    const done = core([{ op: 'finish', id, reply: '完了', status: 'done' }]);
    await page.evaluate((v) => window.done(JSON.stringify(v)), done);
    await page.getByText('完了', { exact: true }).waitFor();
    assert.deepEqual(errors, []);
    console.log('Desktop layout, history, keyboard, dialogs and generation guards OK');
  } finally {
    await browser?.close();
    server.kill();
  }
}
test().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
