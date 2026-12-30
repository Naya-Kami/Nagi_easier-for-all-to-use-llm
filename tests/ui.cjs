const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { spawn } = require('node:child_process');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const os = require('node:os');
const out = fs.mkdtempSync(path.join(process.env.CAPTURES || os.tmpdir(), 'nagi-'));
console.log(out);
const rust = spawn('./target/debug/examples/bridge', [out]);
const queue = [];
require('node:readline')
  .createInterface({ input: rust.stdout })
  .on('line', (line) => queue.shift()(JSON.parse(line)));
const dispatch = (data) =>
  new Promise((resolve) => {
    queue.push(resolve);
    rust.stdin.write(JSON.stringify(data) + '\n');
  });
async function main() {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
    args: ['--no-sandbox'],
  });
  try {
    const page = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true });
    page.setDefaultTimeout(Number(process.env.NAGI_TEST_TIMEOUT) || 4000);
    const errors = [];
    page.on('pageerror', (err) => {
      console.error(err);
      errors.push(err);
    });
    const four = !!process.env.FOURB;
    await page.exposeFunction('bridge', async (n, raw) => {
      const obj = JSON.parse(raw);
      if (four) obj.fourB = true;
      if (obj.op === 'download4B') {
        await page.evaluate(() => window.transferProgress(123456789,2740937888,false));
        Object.assign(obj,{op:'register',name:'Qwen3.5 4B',preferred:true,type:'chat',size:2700000000,newChat:true});
      }
      if (['register', 'send'].includes(obj.op)) {
        obj.id = randomUUID();
        obj.time = Date.now();
      }
      const response =
        obj.op === 'pick'
          ? { file: 'sample.gguf', size: 500000000 }
          : obj.op === 'haptic'
            ? {}
            : await dispatch(obj);
      await page.evaluate(([n, raw]) => window.receive(n, raw), [n, JSON.stringify(response)]);
      if (obj.op === 'send') {
        await page.evaluate((id) => window.stream(id, 2, '生成中'), obj.id);
        const r = await dispatch({
          op: 'finish',
          id: obj.id,
          reply:
            obj.text === '「ありがとう」を英語で何と言いますか？'
              ? 'Thank you.'
              : '**テスト**\n' + obj.text,
          status: 'done',
        });
        await page.evaluate((raw) => window.done(raw), JSON.stringify(r));
      }
    });
    await page.addInitScript(f => (window.Native = {setup4B: () => f, perform: (n, raw) => window.bridge(n, raw) }),four);
    await page.route('https://nagi.invalid/**', (route) =>
      route.fulfill({ path: path.resolve('assets', path.basename(route.request().url())) }),
    );
    await page.goto('https://nagi.invalid/index.html');
    const shot = async (name) => {
      await page.waitForTimeout(255);
      await page.screenshot({ path: path.join(out, name + '.png') });
    };
    const click = async (act) =>
      ((await page.locator('#panel').isVisible()) ? page.locator('#panel') : page)
        .locator('button[data-act="' + act + '"]:visible')
        .first()
        .click();
    if (four) {
      for (const [width,height] of [[320,568],[844,390],[390,844]]) {
        await page.setViewportSize({width,height});
        await page.waitForSelector('[data-act="four"]');
        await shot('four-'+width);
        await click('four');
        await shot('setup-'+width);
        assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
        await click('close');
      }
      await click('four');
      await click('getFour');
      await page.waitForSelector('#app:not([hidden])');
      assert.equal(await page.textContent('#model'),'Qwen3.5 4B');
      await page.reload();
      await page.waitForSelector('[data-act="begin"]');
      assert.equal(await page.locator('[data-act="four"]').count(),0);
      assert.deepEqual(errors,[]);
      console.log('4B setup UI OK');
      return;
    }
    await page.waitForSelector('[data-act="begin"]');
    const screens = [
      [390, 844],
      [320, 568],
      [360, 640],
      [412, 915],
      [768, 1024],
      [1280, 720],
      [844, 390],
      [640, 320],
      [568, 320],
      [360, 282],
      [280, 600],
      [1024, 1366],
    ];
    for (const [width, height] of screens) {
      await page.setViewportSize({ width, height });
      await shot('menu-' + width + 'x' + height);
      const layout = await page.evaluate(() => {
        const root = document.getElementById('startScroll');
        return [
          root.scrollWidth - root.clientWidth,
          root.scrollHeight - root.clientHeight,
          document.querySelector('.startModel').getBoundingClientRect().bottom,
        ];
      });
      console.log('menu', width, height, layout);
      assert(layout[0] <= 1 && layout[2] <= height);
    }
    await page.setViewportSize({ width: 390, height: 844 });
    await click('begin');
    await page.waitForSelector('.tile');
    await page.fill('#input', '未送信の質問');
    await page.evaluate(() => window.back());
    await click('begin');
    await page.waitForSelector('.tile');
    assert.equal(await page.inputValue('#input'), '未送信の質問');
    await page.fill('#input', '');
    for (const [width, height] of screens) {
      await page.setViewportSize({ width, height });
      await shot(width + 'x' + height);
      const geom = await page.evaluate(() => {
        const button = document.querySelector('#send').getBoundingClientRect(),
          main = document.getElementById('main');
        return {
          overflow: main.scrollWidth - main.clientWidth,
          scroll: main.scrollHeight - main.clientHeight,
          bottom: button.bottom,
          visible: button.top >= 0 && button.right <= window.innerWidth,
        };
      });
      console.log(width, height, geom);
      assert(geom.overflow <= 1 && geom.visible && geom.bottom <= height + 1);
    }
    await page.setViewportSize({ width: 390, height: 844 });
    await click('models');
    await shot('models');
    await click('register');
    await shot('register');
    await click('pick');
    await page.waitForFunction(() => document.querySelector('#name').value === 'sample');
    await click('install');
    await page.waitForFunction(() => document.getElementById('model').textContent === 'sample');
    await click('models');
    await click('select');
    await page.locator('#panel').waitFor({ state: 'hidden' });
    await page.waitForSelector('.tile');
    await click('example');
    await click('send');
    await page.waitForSelector('.actions button');
    await shot('chat');
    await click('history');
    await shot('history');
    await click('options');
    await click('rename');
    await page.fill('#name', '名前の変更');
    await click('saveName');
    await page.getByText('名前の変更', { exact: true }).last().waitFor();
    await click('options');
    await click('remove');
    await click('yes');
    await page.waitForSelector('.empty');
    await click('close');
    await click('settings');
    await shot('settings');
    await click('saveSettings');
    await page.locator('.tile').last().click();
    await shot('image');
    await click('close');
    await page.fill('#input', '<b>TEST</b>');
    await click('send');
    await page.waitForSelector('.actions button');
    assert.equal(await page.locator('.user').textContent(), '<b>TEST</b>');
    assert.equal(await page.locator('.user b').count(), 0);
    await dispatch({
      op: 'rename',
      id: (await dispatch({ op: 'load' })).chat.id,
      name: '週末の献立',
    });
    await click('new');
    await click('begin');
    await page.waitForSelector('.tile');
    await page.evaluate(async () => {
      const st = await call('load');
      st.active = '';
      st.models = [];
      draw(st, true);
    });
    await shot('lite');
    await click('models');
    await page.waitForSelector('#install');
    await click('close');
    await page.evaluate(async () => draw(await call('load'), true));
    const cdp = await page.context().newCDPSession(page);
    for (const [type, x] of [
      ['touchStart', 25],
      ['touchMove', 125],
      ['touchMove', 225],
      ['touchEnd', 0],
    ]) {
      await cdp.send('Input.dispatchTouchEvent', { type, touchPoints: x ? [{ x, y: 300 }] : [] });
      await page.waitForTimeout(60);
    }
    await page.waitForSelector('#historyList');
    await click('close');
    await click('models');
    await click('storage');
    await page.locator('button[data-act="forget"]:not([data-id="qwen"])').click();
    await click('eraseModel');
    await page.waitForSelector('.diskRow');
    await click('close');
    await page.fill('#input', '「ありがとう」を英語で何と言いますか？');
    await click('send');
    await page.waitForSelector('.actions button');
    await shot('translation');
    const thoughtCheck = await page.evaluate(() => ({
      html: format('<think>思考<b>1</b></think>\n\n**答え**'),
      split: splitThought('<think>内部メモ</think>\n\n本文です'),
    }));
    assert(thoughtCheck.html.includes('<details class="thoughtBlock">'));
    assert(thoughtCheck.html.includes('思考&lt;b&gt;1&lt;/b&gt;'));
    assert(thoughtCheck.html.includes('<strong>答え</strong>'));
    assert.equal(thoughtCheck.split.thought, '内部メモ');
    assert.equal(thoughtCheck.split.answer, '本文です');
    await click('history');
    await page.waitForSelector('#historyList .row');
    await shot('saved');
    await click('close');
    await page.locator('[data-act="starChat"]').click();
    await page.waitForSelector('#starChat[aria-pressed="true"]');
    await page.fill('#input', '会話の下書き');
    await click('new');
    await page.waitForSelector('.shortcut');
    await shot('pinned');
    await page.setViewportSize({ width: 360, height: 696 });
    await shot('oneFavorite');
    const oneArt = await page.locator('.intro img').boundingBox();
    assert(oneArt.height > 110);
    await page.setViewportSize({ width: 390, height: 844 });
    await click('open');
    await page.waitForSelector('.user');
    assert.equal(await page.inputValue('#input'), '会話の下書き');
    await page.evaluate(() => window.back());
    await page.reload();
    await page.waitForSelector('.shortcut');
    await click('open');
    await page.waitForSelector('#starChat[aria-pressed="true"]');
    await click('history');
    await page.waitForSelector('#historyList .row');
    await click('onlySaved');
    await page.waitForFunction(() => document.querySelectorAll('#historyList .row').length === 1);
    await shot('onlySaved');
    await click('options');
    await shot('starOptions');
    await click('favorite');
    await page.waitForSelector('#historyList .empty');
    await click('all');
    await page.waitForFunction(() => document.querySelectorAll('#historyList .row').length === 2);
    const row = page.locator('#historyList .row button[data-act="open"]').last();
    const rect = await row.boundingBox(),
      x = rect.x + 40,
      y = rect.y + 15;
    const touch = async (type, x, y) =>
      cdp.send('Input.dispatchTouchEvent', {
        type,
        touchPoints: type === 'touchEnd' || type === 'touchCancel' ? [] : [{ x, y }],
      });
    // A finger moving vertically must not toggle a favorite.
    await touch('touchStart', x, y);
    await touch('touchMove', x, y - 35);
    await page.waitForTimeout(620);
    await touch('touchEnd');
    assert.equal(await page.locator('#historyList .marked').count(), 0);
    await touch('touchStart', x, y);
    await page.waitForTimeout(630);
    await touch('touchEnd');
    await page.waitForSelector('#historyList .marked');
    assert.equal(await page.locator('#historyList .marked').count(), 1);
    await page.waitForTimeout(250);
    await shot('longPress');
    await click('close');
    assert.equal(await page.locator('.user').textContent(), '「ありがとう」を英語で何と言いますか？');
    await click('new');
    await page.waitForSelector('.shortcut');
    await shot('favoritesMenu');
    await click('saved');
    await page.waitForSelector('#historyList .row');
    assert.equal(await page.locator('#historyList .row').count(), 1);
    await page.fill('#search', '献立');
    await page.waitForFunction(() => !loading && query === '献立');
    await page.waitForTimeout(200);
    assert.equal(await page.locator('#historyList .row').count(), 1);
    await page.fill('#search', 'ありがとう');
    await page.waitForSelector('#historyList .empty');
    await click('all');
    await page.waitForSelector('#historyList .row');
    assert.equal(await page.locator('#historyList .row').count(), 1);
    await click('open');
    await page.waitForSelector('.user');
    assert.equal(await page.locator('.user').textContent(), '「ありがとう」を英語で何と言いますか？');
    await click('new');
    await click('saved');
    await page.waitForSelector('#historyList .row');
    await click('close');
    await click('unstar');
    await page.waitForSelector('#favorites .guide');
    await click('begin');
    await page.waitForSelector('.tile');
    // Fill older threads to exercise grouped, paginated scrolling.
    for (let i = 0; i < 30; i++) {
      const id = randomUUID();
      await dispatch({ op: 'new' });
      await dispatch({ op: 'send', id, time: Date.now() - i * 86400000, text: '会話 ' + i });
      await dispatch({ op: 'finish', id, reply: '回答' });
    }
    await click('history');
    await page.waitForFunction(() => document.querySelectorAll('#historyList .row').length === 20);
    await page.locator('#historyList').evaluate((el) => (el.scrollTop = el.scrollHeight));
    await page.waitForFunction(() => document.querySelectorAll('#historyList .row').length === 32);
    await page.fill('#search', '会話 17');
    await page.waitForFunction(() => document.querySelectorAll('#historyList .row').length === 1);
    await click('open');
    assert.equal(await page.locator('.user').textContent(), '会話 17');
    await page.evaluate(() => window.back());
    await page.waitForSelector('#startPage');
    await click('history');
    await page.waitForSelector('#historyList .row.active [aria-current="true"]');
    assert.equal(await page.locator('#historyList .row.active').innerText(), '会話 17');
    await click('options');
    await click('favorite');
    await page.waitForSelector('#historyList .marked');
    await click('close');
    await click('saved');
    await page.waitForSelector('#historyList .row');
    await click('options');
    await click('remove');
    await click('yes');
    await page.waitForSelector('#historyList .empty');
    await click('close');
    assert.equal(await page.locator('.shortcut').count(), 0);
    await click('begin');
    await page.waitForSelector('.tile');
    await page.fill('#input', '長文の質問です。'.repeat(120));
    await click('send');
    await page.waitForSelector('.actions button');
    await page.locator('#main').evaluate((m) => {
      m.scrollTop = 229;
    });
    await click('history');
    await page.waitForSelector('#historyList .row');
    await click('close');
    assert.equal(await page.locator('#main').evaluate((m) => m.scrollTop), 229);
    await page.evaluate(() => window.back());
    await page.locator('.resume').click();
    await page.waitForSelector('#main .user');
    assert.equal(await page.locator('#main').evaluate((m) => m.scrollTop), 229);
    await click('new');
    const stubs = (await dispatch({ op: 'history' })).rows.slice(1, 6);
    for (const item of stubs) await dispatch({ op: 'favorite', value: true, id: item.id });
    await page.reload();
    await page.waitForSelector('.shortcut');
    assert.equal(await page.locator('.shortcut').count(), 3);
    await page.setViewportSize({ width: 360, height: 696 });
    await shot('threeFavorites');
    assert((await page.locator('.intro img').evaluate((img) => img.offsetHeight)) < oneArt.height);
    assert(
      (await page
        .locator('.shortcut')
        .last()
        .evaluate((el) => el.getBoundingClientRect().bottom)) <= 696,
    );
    for (const [width, height] of screens) {
      await page.setViewportSize({ width, height });
      await page.evaluate(
        () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))),
      );
      const layout = await page.evaluate(() => {
        const root = document.getElementById('startScroll');
        return {
          overflow: root.scrollWidth - root.clientWidth,
          bottom: document.querySelector('.shortcut:last-child').getBoundingClientRect().bottom,
        };
      });
      assert(layout.overflow <= 1);
      if (width === 390 && height === 844) assert(layout.bottom <= height);
    }
    await page.setViewportSize({ width: 390, height: 844 });
    await click('saved');
    await page.waitForFunction(() => document.querySelectorAll('#historyList .row').length === 5);
    await click('close');
    await page.evaluate(async () => {
      const st = await call('menu');
      st.models = [];
      st.active = '';
      st.shortcuts = { favorites: [], count: 0, last: null };
      draw(st, false);
    });
    await shot('introLite');
    assert.equal(await page.locator('#startPage [data-act="begin"]').count(), 0);
    await click('addChat');
    await page.waitForSelector('#install');
    await click('close');
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    rust.kill();
  }
}
main().catch((e) => {
  console.error(e);
  process.exit(1);
});
