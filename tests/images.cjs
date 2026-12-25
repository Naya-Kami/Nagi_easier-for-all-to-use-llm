// Exercise the image registration UI against the Rust index and simulated
// Android SAF results. See formats.rs and tests/android for real header checks.
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { randomUUID } = require('node:crypto');
const fs = require('node:fs'),
  path = require('node:path');
const dir = fs.mkdtempSync(
  path.join(process.env.CAPTURES || require('node:os').tmpdir(), 'nagi-images-'),
);
console.log(dir);
const rust = spawn('./target/debug/examples/bridge', [dir]);
const queue = [];
require('node:readline')
  .createInterface({ input: rust.stdout })
  .on('line', (s) => queue.shift()(JSON.parse(s)));
function dispatch(a) {
  return new Promise((r) => {
    queue.push(r);
    rust.stdin.write(JSON.stringify({ ...a, lite: true }) + '\n');
  });
}
async function run() {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
    args: ['--no-sandbox'],
  });
  try {
    const page = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true });
    page.setDefaultTimeout(Number(process.env.NAGI_TEST_TIMEOUT) || 7000);
    let pick, recorded;
    const errors = [],
      picked = new Map();
    page.on('pageerror', (e) => errors.push(e.message));
    await page.exposeFunction('perform', async (n, raw) => {
      const a = JSON.parse(raw);
      if (a.op === 'register') {
        assert.equal(a.type, 'image');
        a.id = randomUUID();
        a.size = 0;
        a.files = {};
        for (const [role, token] of Object.entries(a.tokens)) {
          const item = picked.get(token);
          assert.equal(role, item.probe.role);
          a.files[role] = { fileName: item.file, size: item.size };
          a.size += item.size;
        }
        a.fileName = a.files.base.fileName;
        recorded = a;
      }
      if (a.op === 'pick' && pick.token) picked.set(pick.token, pick);
      const v = a.op === 'pick' ? pick : await dispatch(a);
      await page.evaluate(([n, v]) => receive(n, JSON.stringify(v)), [n, v]);
    });
    await page.addInitScript(
      () => (window.Native = { perform: window.perform, images: () => true, setup4B: () => false }),
    );
    await page.route('https://nagi.invalid/**', (r) =>
      r.fulfill({ path: path.resolve('assets', path.basename(r.request().url())) }),
    );
    const click = async (act, id = '') => {
      const root = (await page.isVisible('#panel')) ? page.locator('#panel') : page;
      await root
        .locator(
          'button[data-act="' + act + '"]' + (id ? '[data-id="' + id + '"]' : '') + ':visible',
        )
        .first()
        .click();
      await page.waitForFunction(() => !locked);
    };
    const shot = async (name) => {
      await page.waitForTimeout(250);
      await page.screenshot({ path: path.join(dir, name + '.png') });
    };
    const file = (name, role, format = 'anima', size = 1000) => ({
      token: randomUUID(),
      file: name,
      size,
      probe: { format, role },
      free: 6500000000,
      reserve: 64000000,
    });
    const feedback = () => page.textContent('#fileFeedback');
    await page.goto('https://nagi.invalid/index.html');
    await click('addImage');
    const method = (id) => page.locator('#imageFiles [data-act=chooseFormat][data-id="' + id + '"]');
    assert.match(await method('sd15').textContent(), /1ファイル.*対応済み/);
    assert.match(await method('anima').textContent(), /3ファイル.*Base v1\.0 対応済み/);
    assert.match(await method('sd2').textContent(), /1ファイル.*SD-Turbo · Linux.*対応済み/);
    assert.match(await method('sdxl').textContent(), /1ファイル.*Turbo · Linux.*対応済み/);
    assert.match(await method('sd3').textContent(), /1ファイル.*3\.5M 一体 · Linux.*対応済み/);
    assert.match(await method('sd35').textContent(), /4ファイル.*3\.5M 分割 · Linux.*対応済み/);
    assert.match(await method('flux1').textContent(), /4ファイル.*schnell · Linux.*対応済み/);
    assert.match(await method('flux2klein').textContent(), /3ファイル.*4B FP8 · Linux.*対応済み/);
    assert.match(await method('zimage').textContent(), /3ファイル.*Turbo · Linux.*対応済み/);
    assert.match(await method('chroma').textContent(), /3ファイル.*HD FP8 · Linux.*対応済み/);
    assert.match(await method('qwenimage').textContent(), /3ファイル.*FP8 · Linux.*対応済み/);
    for (const f of await page.evaluate(() => state.imageFormats)) {
      const label = await method(f.id).textContent();
      assert.equal(label.includes('対応済み'), !!f.verifiedOn);
      assert.equal(label.includes('試験中'), !f.verifiedOn);
    }
    await shot('Automatic');
    // Shared auxiliary files work across all compatible formats and reject wrong slots/formats.
    await click('chooseFormat', 'flux1');
    pick = {
      ...file('clip_l.safetensors', 'clipl', 'sd35', 246144152),
      probe: {
        format: 'sd35',
        role: 'clipl',
        matches: [
          { format: 'sd35', role: 'clipl' },
          { format: 'flux1', role: 'clipl' },
        ],
      },
    };
    await click('pick', 'clipl');
    assert.match(await feedback(), /未選択/);
    await click('pick', 'txxl');
    assert.match(await feedback(), /CLIP-L.*選択欄/);
    await click('chooseFormat', 'anima');
    await click('pick', 'encoder');
    assert.match(await feedback(), /CLIP-L.*選択欄/);
    await click('chooseFormat');
    pick = { failure: 'Safetensorsのヘッダーが破損しています。' };
    await click('pick', 'base');
    assert.match(await feedback(), /破損/);
    pick = file('unknown.safetensors', '', '');
    pick.probe.issues = {
      anima: 'Anima本体の構成が一致しません。',
      sd15: 'SD 1.5のUNetがありません。',
    };
    await click('pick', 'base');
    assert.match(await page.textContent('#imageFiles'), /自動判定できません/);
    assert(await page.isDisabled('#install'));
    await click('chooseFormat', 'anima');
    assert.match(await page.textContent('#imageFiles'), /Aesthetic v1\.1は未検証/);
    assert.match(await feedback(), /Anima本体の構成/);
    assert(await page.isDisabled('#install'));
    await click('chooseFormat', 'sd15');
    assert.match(await feedback(), /UNet/);
    assert(await page.isDisabled('#install'));
    await click('chooseFormat');
    await page.setViewportSize({ width: 360, height: 720 });
    pick = file('looks-like-sd15.bin', 'base', 'anima', 4182230656);
    pick.free = 4000000000;
    await click('pick', 'base');
    assert.match(await feedback(), /空き.*未選択.*テキストエンコーダ・VAE/);
    assert(await page.isDisabled('#install'));
    pick.free = 6500000000;
    await click('pick', 'base');
    assert(await page.evaluate(() => {
      const panel = document.querySelector('#panel .scroll').getBoundingClientRect();
      const button = document.querySelector('.imageSlot[data-id=encoder]');
      const next = button.getBoundingClientRect();
      const note = document.querySelector('#fileFeedback').getBoundingClientRect();
      return getComputedStyle(button).userSelect === 'none' &&
        next.top >= panel.top - 1 && note.bottom <= panel.bottom + 1;
    }));
    assert.equal(await page.inputValue('#name'), 'looks-like-sd15');
    await page.fill('#name', '水彩画');
    assert(await page.isDisabled('#install'));
    await shot('Missing');
    pick = file('wrong.safetensors', 'base', 'sd15');
    await click('pick', 'encoder');
    assert.match(await feedback(), /選択欄/);
    pick = { failure: 'GGUFは会話用です。' };
    await click('pick', 'encoder');
    assert.match(await feedback(), /GGUF.*未選択.*テキストエンコーダ・VAE/);
    await shot('WrongEncoder');
    pick = file('qwen_3_06b_base.safetensors', 'encoder', 'anima', 1192135096);
    await click('pick', 'encoder');
    assert.match(await feedback(), /VAE/);
    assert(await page.isDisabled('#install'));
    pick = { ...file('qwen_image_vae.safetensors', 'vae', 'anima', 253806246), free: 4000000000 };
    await click('pick', 'vae');
    assert.match(await feedback(), /空き/);
    assert(await page.isDisabled('#install'));
    pick.free = 6500000000;
    await click('pick', 'vae');
    assert.equal(await page.inputValue('#name'), '水彩画');
    assert(await page.isEnabled('#install'));
    assert(!(await page.isVisible('#imageLora')));
    for (const [width, height] of [
      [280, 600],
      [320, 568],
      [360, 282],
      [844, 390],
      [768, 1024],
      [1280, 720],
      [390, 844],
    ]) {
      await page.setViewportSize({ width, height });
      assert(
        await page.evaluate(() =>
          Array.from(document.querySelectorAll('#panel,.scroll,.imageSlot')).every(
            (e) => e.scrollWidth <= e.clientWidth + 1,
          ),
        ),
      );
      await page.evaluate(() => (document.querySelector('#panel .scroll').scrollTop = 0));
      await shot('Anima-' + width);
    }
    await click('install');
    await page.waitForSelector('#imageSummary:visible');
    assert.equal(recorded.size, 5628171998);
    assert.equal(recorded.imageFormat, 'anima');
    await click('picture');
    await page.waitForSelector('#settingsScroll');
    assert(!(await page.isVisible('#clipSkip')));
    assert(!(await page.isVisible('[data-act=lora][data-id=image]')));
    await click('close');
    await click('new');
    await click('storage');
    await page.waitForSelector('.diskName strong');
    assert.match(await page.textContent('.diskRow'), /Anima/);
    await click('renameModel', recorded.id);
    const names = await page.locator('.originalName').allTextContents();
    assert.equal(names.length, 3);
    assert.match(names[1], /qwen_3_06b_base/);
    assert.match(names[2], /qwen_image_vae/);
    await page.fill('#modelLabel', '晴れの日の絵');
    await click('saveModelName');
    await page.reload();
    await page.waitForSelector('button[data-act=begin]');
    assert.match(await page.textContent('button[data-act=begin]'), /晴れの日の絵/);
    const state = await dispatch({ op: 'load' });
    assert.equal(state.active, recorded.id);
    assert.deepEqual(state.models[0].files, recorded.files);
    assert.deepEqual(errors, []);
    console.log(
      'Image picker roles, missing parts, auto/manual, disk, 7 layouts, registration, rename and reload OK',
    );
  } finally {
    await browser.close();
    rust.kill();
  }
}
run().catch((e) => {
  console.error(e);
  process.exit(1);
});
