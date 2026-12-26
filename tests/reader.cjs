// Reading, input, appearance and the prompt library use the same core on
// mobile and desktop. Replace only clipboard, system colours and inference.
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const { spawn } = require('node:child_process');
const readline = require('node:readline');
const dir = fs.mkdtempSync(path.join(process.env.CAPTURES || os.tmpdir(), 'nagi-reader-'));
console.log(dir);
const rust = spawn('./target/debug/examples/bridge', [dir]);
const queue = [];
readline
  .createInterface({ input: rust.stdout })
  .on('line', (line) => queue.shift()(JSON.parse(line)));
const dispatch = (data) =>
  new Promise((resolve) => {
    queue.push(resolve);
    rust.stdin.write(JSON.stringify(data) + '\n');
  });
const answer = [
  '## 京都で過ごす半日',
  '早起きして、**朝の京都**を楽しみましょう。散策のあとは \x60お茶\x60 でひと休み。',
  '',
  '1. 伏見稲荷大社を参拝',
  '2. 鴨川沿いを散歩',
  '3. 祇園で昼食',
  '',
  '| 時刻 | 訪問先 | ポイント |',
  '| --- | --- | --- |',
  '| 8時 | 伏見稲荷 | 千本鳥居 |',
  '| 10時 | 鴨川 | 川沿いの桜 |',
  '',
  '> 春の京都は朝がおすすめです。',
  '',
  '\x60\x60\x60js',
  'const place = "<京都>";',
  'console.log(place);',
  '\x60\x60\x60',
  '<script>throw "unsafe"</script><img src="https://example.org/fail">',
].join('\n');
async function main() {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
    args: ['--no-sandbox'],
  });
  let sends = 0,
    copied = '',
    job;
  const errors = [];
  try {
    const page = await browser.newPage({
      viewport: { width: 390, height: 844 },
      reducedMotion: 'reduce',
      colorScheme: 'light',
    });
    page.setDefaultTimeout(Number(process.env.NAGI_TEST_TIMEOUT) || 8000);
    page.on('pageerror', (error) => {
      errors.push(error);
      console.error(error);
    });
    page.on('request', (request) => {
      if (!request.url().startsWith('https://nagi.invalid/')) errors.push(request.url());
    });
    await page.exposeFunction('bridge', async (n, raw) => {
      const a = JSON.parse(raw);
      if (a.op === 'send') {
        sends++;
        a.id = job = randomUUID();
        a.time = Date.now();
      }
      if (a.op === 'copy') copied = a.text;
      const data = ['copy', 'stop', 'hardware'].includes(a.op) ? {} : await dispatch(a);
      await page.evaluate(([n, raw]) => window.receive(n, raw), [n, JSON.stringify(data)]);
    });
    await page.addInitScript(() => {
      window.Native = {
        perform: window.bridge,
        version: () => '2.0.1',
        buildNumber: () => 21,
        images: () => !location.search.includes('text-only'),
      };
    });
    await page.route('https://nagi.invalid/**', (route) =>
      route.fulfill({
        path: path.resolve('assets', path.basename(new URL(route.request().url()).pathname)),
      }),
    );
    const click = (act) =>
      page
        .locator('button[data-act="' + act + '"]:visible')
        .last()
        .click();
    const shown = (selector) => page.waitForSelector(selector + ':visible');
    const shot = (name) => page.screenshot({ path: path.join(dir, name + '.png') });
    const value = () => page.inputValue('#input');
    const finish = async (reply) => {
      const data = await dispatch({ op: 'finish', id: job, reply, status: 'done' });
      assert(!data.failure, data.failure);
      await page.evaluate((v) => window.done(JSON.stringify(v)), data);
    };
    const key = (text) => page.keyboard.press(text);
    const theme = (name) =>
      page.waitForFunction((t) => document.documentElement.dataset.theme === t, name);
    const choice = (name, id) => page.click('[data-key="' + name + '"][data-id="' + id + '"]');
    const viewport = async (width, height) => {
      await page.setViewportSize({ width, height });
      await page.evaluate(
        () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))),
      );
      const overflow = await page.evaluate(() =>
        [
          '#startScroll',
          '#app > header',
          '#main',
          '.composer',
          '#panel',
          '.scroll',
          '#historyList',
          '#findBar',
        ].flatMap((sel) =>
          Array.from(document.querySelectorAll(sel))
            .filter((el) => el.clientWidth && el.scrollWidth > el.clientWidth + 1)
            .map((el) => [sel, el.clientWidth, el.scrollWidth]),
        ),
      );
      assert.deepEqual(overflow, [], width + '×' + height + ' ' + JSON.stringify(overflow));
    };
    await page.goto('https://nagi.invalid/index.html');
    await shown('[data-act=begin]');
    await shot('home');
    await click('settings');
    await shown('.versionRow');
    assert.match(await page.locator('.versionRow').textContent(), /v2\.0\.1（ビルド21）/);
    await key('Escape');
    await page.emulateMedia({ colorScheme: 'dark' });
    await theme('dark');
    await shot('night');
    await click('appearance');
    await choice('theme', 'light');
    await theme('light');
    await key('Escape');
    await theme('dark');
    await click('appearance');
    await choice('theme', 'dark');
    await choice('font', '18');
    await choice('enterSends', 'true');
    await shot('appearance');
    await viewport(280, 460);
    await shot('appearance-small');
    await click('saveAppearance');
    await page.waitForSelector('#panel', { state: 'hidden' });
    await page.emulateMedia({ colorScheme: 'light' });
    await page.reload();
    await theme('dark');
    assert.deepEqual((await dispatch({ op: 'menu' })).appearance, {
      theme: 'dark',
      font: 18,
      enterSends: true,
    });
    await viewport(390, 844);
    await click('begin');
    await shown('.tile');
    await shot('welcome');
    await click('settings');
    await page.selectOption('#budget', '1024');
    await page.click('#panel [data-act=appearance]');
    await choice('font', '20');
    await click('close');
    assert.equal(await page.inputValue('#budget'), '1024');
    await shot('settings');
    await click('close');
    await click('prompts');
    await shown('.promptItem');
    await shot('library');
    await page.fill('#promptSearch', '議事録');
    assert.equal(await page.locator('.promptItem').count(), 1);
    await click('usePrompt');
    assert.match(await value(), /決まったこと/);
    assert.equal(sends, 0);
    await page.fill('#input', '未送信の下書き');
    await click('prompts');
    await click('editPrompt');
    assert.equal(await page.inputValue('#promptText'), '未送信の下書き');
    await page.fill('#promptTitle', '<質問>');
    await page.fill('#promptText', '京都のお店を教えて。');
    await shot('editor');
    await key('Escape');
    await shown('[data-act=discardPrompt]');
    await click('stopDeletePrompt');
    assert.equal(await page.inputValue('#promptTitle'), '<質問>');
    await click('savePrompt');
    await shown('.promptItem');
    assert.equal(await page.textContent('.promptItem b'), '<質問>');
    await click('usePrompt');
    await click('appendText');
    assert.equal(await value(), '未送信の下書き\n京都のお店を教えて。');
    await click('prompts');
    await page.click('.promptItem [data-act="editPrompt"]');
    await page.fill('#promptTitle', '変更後');
    await click('askDeletePrompt');
    await key('Escape');
    assert.equal(await page.inputValue('#promptTitle'), '変更後');
    await click('savePrompt');
    await page.getByText('変更後', { exact: true }).waitFor();
    await page.click('.promptItem [data-act="editPrompt"]');
    await click('askDeletePrompt');
    await click('deletePrompt');
    await shown('#libraryList .empty');
    await click('close');
    assert.equal(await value(), '未送信の下書き\n京都のお店を教えて。');
    await page.fill('#input', 'あ'.repeat(5334));
    assert(await page.isDisabled('#send'));
    assert.match(await page.textContent('#inputCount'), /16,002/);
    await key('Enter');
    assert.equal(sends, 0);
    await page.fill('#input', 'x'.repeat(8193));
    assert(await page.isDisabled('#send'));
    await page.fill('#input', '🙂'.repeat(4000));
    assert(await page.isEnabled('#send'));
    await page.fill('#input', '京都のプランを考えて。');
    await page.dispatchEvent('#input', 'keydown', { key: 'Enter', isComposing: true });
    await key('Shift+Enter');
    assert.equal(sends, 0);
    await key('Enter');
    await shown('#progress');
    assert.equal(sends, 1);
    await page.waitForFunction(() => document.querySelector('#elapsed').textContent !== '0:00');
    await shot('busy');
    await page.evaluate(() => window.stream(busy, 2, '答え\n'.repeat(110)));
    await page.evaluate(() => {
      document.getElementById('main').scrollTop = 120;
    });
    await shown('#latest');
    await page.evaluate(() => window.stream(busy, 2, '答え\n'.repeat(120)));
    assert.equal(await page.locator('#main').evaluate((el) => el.scrollTop), 120);
    await click('latest');
    await page.waitForSelector('#latest', { state: 'hidden' });
    await finish(answer);
    await shown('.answer');
    assert.equal(await page.locator('.answer img,.answer script,.answer a').count(), 0);
    assert.equal(await page.locator('.answer li').count(), 3);
    assert.equal(await page.locator('.answer tbody tr').count(), 2);
    assert.equal(await page.locator('.answer strong').textContent(), '朝の京都');
    assert.equal(
      await page.locator('.thread').evaluate((el) => getComputedStyle(el).fontSize),
      '18px',
    );
    await click('copyCode');
    assert.equal(copied, 'const place = "<京都>";\nconsole.log(place);');
    await click('copy');
    assert.equal(copied, answer);
    await key('Control+f');
    await page.fill('#findText', '京都');
    assert.equal(await page.textContent('#findCount'), '1 / 5');
    await key('Shift+Enter');
    assert.equal(await page.textContent('#findCount'), '5 / 5');
    await click('nextHit');
    assert.equal(await page.textContent('#findCount'), '1 / 5');
    await page.fill('#findText', '朝の京都を');
    assert.equal(await page.locator('#main mark').count(), 2);
    await shot('find');
    await page.fill('#findText', '[');
    assert.equal(await page.textContent('#findCount'), '0 件');
    await key('Escape');
    assert.equal(await page.locator('#main mark').count(), 0);
    await page.evaluate(() => {
      document.getElementById('main').scrollTop = 0;
    });
    for (const [w, h] of [
      [280, 560],
      [320, 568],
      [390, 844],
      [844, 390],
      [768, 1024],
    ]) {
      await viewport(w, h);
      await shot('thread-' + w);
      await click('find');
      await viewport(w, h);
      await click('endFind');
    }
    await click('new');
    await click('appearance');
    await choice('theme', 'system');
    await choice('enterSends', 'false');
    await choice('font', '16');
    await click('saveAppearance');
    await theme('light');
    for (const name of ['Llama', 'Gemma', 'ＭＩＳＴＲＡＬ', 'DeepSeek']) {
      await dispatch({ op: 'register', id: randomUUID(), name, type: 'chat', size: 3e9 });
    }
    await page.reload();
    await shown('#catalogQuery');
    await page.fill('#catalogQuery', 'mistral');
    assert.equal(await page.locator('#categories [data-act="begin"]:visible').count(), 1);
    await shot('filter');
    await key('Enter');
    await page.waitForFunction(
      () => document.getElementById('model').textContent === 'ＭＩＳＴＲＡＬ',
    );
    await click('models');
    await page.fill('#pickerQuery', 'not registered');
    await shown('#panel .noModels');
    await page.fill('#pickerQuery', 'gguf');
    assert.equal(await page.locator('[data-act="select"]:visible').count(), 5);
    await click('close');
    await viewport(390, 844);
    await page.fill('#input', '京都のプランを考えて。');
    await click('send');
    await shown('#progress');
    await finish(answer);
    await page.evaluate(() => {
      document.getElementById('main').scrollTop = 0;
    });
    await shot('day-thread');
    // A subsequent response must not replace earlier paragraphs or reset
    // an open search when the model finishes.
    const first = await page.locator('.answer').first().elementHandle();
    await page.fill('#input', '続きをお願いします');
    await click('send');
    await shown('#progress');
    await click('find');
    await page.fill('#findText', '京都');
    await key('Enter');
    await finish('京都の続き');
    assert.equal(await page.textContent('#findCount'), '2 / 6');
    assert(await first.evaluate((element) => element.isConnected));
    await key('Escape');
    await click('new');
    await click('guide');
    await shown('.guideSteps');
    await page.locator('.guideSteps').focus();
    await key('Escape');
    // A 32-bit WebView can only run text models.
    await page.goto('https://nagi.invalid/index.html?text-only');
    await shown('[data-act=begin]');
    assert.equal(await page.locator('.category [data-act=addImage]').count(), 0);
    await click('begin');
    await shown('.tile');
    await page.locator('.tile').last().click();
    assert.match(await value(), /英語/);
    assert.deepEqual(errors, []);
    console.log(
      'Reader, themes, prompt library, search, limits, IME, streaming, copy and responsive layout OK',
    );
  } finally {
    rust.kill();
    await browser.close();
  }
}
main().catch((e) => {
  console.error(e);
  process.exitCode = 1;
  rust.kill();
});
