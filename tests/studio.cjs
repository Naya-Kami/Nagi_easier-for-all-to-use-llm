// WebView end-to-end tests with the real Rust bridge. SAF, generated pixels,
// and file lengths are fixtures. The native engines are tested separately.
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { spawn } = require('node:child_process');
const { randomUUID } = require('node:crypto');
const dir = fs.mkdtempSync(path.join(process.env.CAPTURES || os.tmpdir(), 'nagi-studio-'));
console.log(dir);
const rust = spawn('./target/debug/examples/bridge', [dir]);
const queue = [];
require('node:readline')
  .createInterface({ input: rust.stdout })
  .on('line', (line) => queue.shift()(JSON.parse(line)));
const dispatch = (cmd) =>
  new Promise((resolve) => {
    queue.push(resolve);
    rust.stdin.write(JSON.stringify(cmd) + '\n');
  });
function sparse(file, size) {
  const f = fs.openSync(path.join(dir, file), 'w');
  fs.ftruncateSync(f, size);
  fs.closeSync(f);
}
async function main() {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
    args: ['--no-sandbox'],
  });
  try {
    const page = await browser.newPage({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      deviceScaleFactor: +process.env.ART_SCALE || 1,
    });
    page.setDefaultTimeout(Number(process.env.NAGI_TEST_TIMEOUT) || 5000);
    let modelReads = 0, memoryReads = 0, availableGiB = 3;
    let hardware = {
      cpu: 'Qualcomm Snapdragon 8 Gen 3',
      gpus: [{ kind: 'integrated', name: 'Adreno (TM) 750' }],
      ramModels: [],
    };
    let pick = {},
      job;
    const errors = [];
    page.on('pageerror', (e) => {
      console.error(e);
      errors.push(e);
    });
    const tailHost = 'ts:100.101.102.103', tailPeer = '100.66.77.88';
    const tailIPv6 = 'ts:fd7a:115c:a1e0:ab12:4843:cd96:1234:5678';
    const mockHostProfile = {
      role: 'host', name: 'Host Laptop', os: 'Linux', cpu: 'Ryzen 7', gpu: 'RTX 4060 (専用)',
      ramTotal: 16384, ramAvail: 10240, threads: 16, compute: 'host', limit: 0,
    };
    const mockPeerProfile = (name, os, compute, limit) => ({
      role: 'provider', name, os, cpu: 'Snapdragon 8 Gen 3', gpu: 'Adreno 750 (内蔵)',
      ramTotal: 12288, ramAvail: 6144, threads: 8, compute, limit,
    });
    let tailConnected = false, pinSeq = 123456;
    let sharing = null, peerList = [], wifiConnected = false, holdStatus = false, pendingStatus;
    const providerCode = () => sharing ? sharing.host + '/' + String(pinSeq).padStart(6, '0') : 'error';
    await page.exposeFunction('bridge', async (n, raw) => {
      const a = JSON.parse(raw);
      if (a.op === 'wifi') {
        let value = 'error';
        if (a.command === 'interfaces') value = 'ips' + (wifiConnected ? ' 192.168.0.8' : '') +
          (tailConnected ? ' ' + tailHost + ' ' + tailIPv6 : '');
        if (a.command === 'discover') {
          value = JSON.stringify(wifiConnected ? [{ ip: '192.168.0.9', name: 'Pixel 9', os: 'Android 15' }] : []);
        }
        if (a.command === 'status') {
          value = sharing ? JSON.stringify(sharing) : 'off';
          if (holdStatus) {
            pendingStatus = [n, value];
            return;
          }
        }
        if (a.command === 'peers') value = JSON.stringify(peerList);
        if (a.command === 'start 192.168.0.8 1024 auto') {
          sharing = {
            active: true, host: '192.168.0.8', limit: 1024, used: 12, products: 20,
            gpuUsed: 8, gpuProducts: 15, threads: 4, compute: 'auto', allowed: '',
            pinRotated: false, connected: true, computing: false, peerIp: '192.168.0.9', peer: mockHostProfile,
          };
          value = JSON.stringify(sharing);
        }
        if (a.command === 'start 192.168.0.8 1024 cpu') {
          sharing = {
            active: true, host: '192.168.0.8', limit: 1024, used: 0, products: 0,
            gpuUsed: 0, gpuProducts: 0, threads: 0, compute: 'cpu', allowed: '',
            pinRotated: false, connected: false, computing: false, peerIp: '', peer: null,
          };
          value = JSON.stringify(sharing);
        }
        if (a.command === 'start ' + tailHost + ' 1024 cpu ' + tailPeer) {
          sharing = {
            active: true, host: tailHost, limit: 1024, used: 0, products: 0,
            gpuUsed: 0, gpuProducts: 0, threads: 0, compute: 'cpu', allowed: tailPeer,
            pinRotated: true, connected: true, computing: true, peerIp: tailPeer, peer: mockHostProfile,
          };
          value = JSON.stringify(sharing);
        }
        if (a.command === 'code') value = providerCode();
        if (a.command === 'regen' && sharing) {
          pinSeq = 654321;
          sharing.pinRotated = false;
          value = providerCode();
        }
        if (a.command === 'kick' && sharing) {
          sharing.connected = false;
          sharing.computing = false;
          sharing.peerIp = '';
          sharing.peer = null;
          value = JSON.stringify(sharing);
        }
        if (a.command === 'stop') { sharing = null; value = 'off'; }
        if (a.command === 'add 192.168.0.9/482915') {
          peerList = [{
            host: '192.168.0.9', ip: '192.168.0.9', tail: false, state: 'connected',
            rttMs: 4, computing: false, used: 32, limit: 512, gpuUsed: 16,
            products: 10, gpuProducts: 7, threads: 8, compute: 'auto',
            info: mockPeerProfile('Pixel 9', 'Android 15', 'auto', 512),
          }];
          value = JSON.stringify(peerList);
        }
        if (a.command === 'add ' + tailIPv6 + '/654321') {
          peerList = [{
            host: tailIPv6, ip: tailIPv6.slice(3), tail: true, state: 'connected',
            rttMs: 28, computing: false, used: 0, limit: 256, gpuUsed: 0,
            products: 0, gpuProducts: 0, threads: 4, compute: 'cpu',
            info: mockPeerProfile('Remote Box', 'Linux', 'cpu', 256),
          }];
          value = JSON.stringify(peerList);
        }
        if (a.command === 'add 192.168.0.10/111222') {
          peerList = peerList.concat([{
            host: '192.168.0.10', ip: '192.168.0.10', tail: false, state: 'disconnected',
            rttMs: 0, computing: false, used: 0, limit: 256, gpuUsed: 0,
            products: 0, gpuProducts: 0, threads: 4, compute: 'cpu',
            info: mockPeerProfile('Dropped Tablet', 'Android 14', 'cpu', 256),
          }]);
          value = JSON.stringify(peerList);
        }
        if (a.command.startsWith('remove ')) {
          const target = a.command.slice(7);
          peerList = peerList.filter(p => p.host !== target);
          value = JSON.stringify(peerList);
        }
        if (a.command === 'clear') { peerList = []; value = '[]'; }
        await page.evaluate(([n, value]) => window.receive(n, JSON.stringify({ value })), [n, value]);
        return;
      }
      if (a.op === 'hardware' || a.op === 'memory') {
        if (a.op === 'hardware') modelReads++;
        else memoryReads++;
        const info = a.op === 'hardware'
          ? hardware : { total: 8 * 2 ** 30, available: availableGiB * 2 ** 30 };
        await page.evaluate(([n, v]) => window.receive(n, JSON.stringify(v)), [n, info]);
        return;
      }
      if (['register', 'registerLora', 'send'].includes(a.op)) {
        a.id = randomUUID();
        a.time = Date.now();
      }
      if (a.op === 'register' || a.op === 'registerLora') {
        a.size = pick.size;
        a.fileName = pick.file;
        sparse(a.id + (a.op === 'register' ? '.model' : '.lora'), a.size);
      }
      if (a.op === 'storage') a.free = 18650000000;
      const response =
        a.op === 'pick' ? (a.slot ? { ...pick, token: randomUUID(), probe:{format:'sd15', role:'base'} } : pick)
        : a.op === 'export' || a.op === 'haptic' ? {} : await dispatch(a);
      if (a.op === 'send') job = response.job;
      await page.evaluate(([n, v]) => window.receive(n, v), [n, JSON.stringify(response)]);
      if (a.op === 'send') {
        const v = await dispatch({ op: 'finish', id: a.id, reply: 'テスト用の返答', status: 'done' });
        await page.evaluate((raw) => window.done(raw), JSON.stringify(v));
      }
    });
    await page.addInitScript(
      () => (window.Native = { perform: (n, raw) => window.bridge(n, raw), images: () => true }),
    );
    await page.route('https://nagi.invalid/**', (route) => {
      const file = path.basename(route.request().url());
      return route.fulfill({
        path: path.resolve(process.env.ASSET_DIR || 'assets', file.endsWith('.img') ? 'nagi.webp' : file),
      });
    });
    const shot = async (name) => {
      await page.waitForTimeout(270);
      await page.evaluate(() => (document.querySelector('#toast').hidden = true));
      await page.screenshot({ path: path.join(dir, name + '.png') });
    };
    const click = async (act, id) => {
      const root = (await page.isVisible('#panel')) ? page.locator('#panel') : page;
      await root
        .locator(
          'button[data-act="' +
            act +
            '"]' +
            (id !== undefined ? '[data-id="' + id + '"]' : '') +
            ':visible',
        )
        .first()
        .click();
    };
    const wait = async (m) =>
      page.waitForSelector('#panel[data-mode="' + m + '"]', { state: 'visible' });
    const back = async () => page.evaluate(() => window.back());
    const slider = async (selector, value) => {
      await page
        .locator(selector)
        .first()
        .evaluate((el, v) => {
          el.value = v;
          el.dispatchEvent(new Event('input', { bubbles: true }));
          el.dispatchEvent(new Event('change', { bubbles: true }));
        }, String(value));
      await page.waitForFunction(() => !locked);
    };
    const tests = [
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
      [320, 220],
    ];
    const layouts = async (kind) => {
      for (const [width, height] of tests) {
        await page.setViewportSize({ width, height });
        const geom = await page.evaluate(() => {
          const p = document.getElementById('panel'),
            sc = p.querySelector('.scroll'),
            foot = document.getElementById('settingsFoot');
          const b = p.getBoundingClientRect(),
            saved = foot ? foot.querySelector('.primary').getBoundingClientRect() : null;
          return {
            overflow: sc.scrollWidth - sc.clientWidth,
            scrollHeight: sc.clientHeight,
            bottom: b.bottom,
            right: b.right,
            top: b.top,
            save: saved ? saved.bottom : 0,
          };
        });
        assert(
          geom.overflow <= 1 &&
            geom.scrollHeight >= 32 &&
            geom.bottom <= height + 1 &&
            geom.right <= width + 1 &&
            geom.top >= -1 &&
            geom.save <= height + 1,
          JSON.stringify({ kind, width, height, geom }),
        );
        if ([320, 768, 844, 280].includes(width) && height > 260) await shot(kind + '-' + width);
      }
      await page.setViewportSize({ width: 390, height: 844 });
      console.log('layout ok', kind, tests.length);
    };
    await page.goto('https://nagi.invalid/index.html');
    await page.waitForSelector('[data-act="begin"]');
    assert.match(await page.locator('#wifiHomeBtn').getAttribute('class'), /\bis-off\b/);
    assert.match(await page.textContent('#wifiHome'), /分散オフ/);
    // Clicking the home status pill opens Wi-Fi directly without a back button.
    await page.click('#wifiHomeBtn');
    await wait('wifi');
    assert.equal(await page.locator('#panel .panelHead [data-act="cancel"]').count(), 0);
    assert.match(await page.textContent('#wifiOffBanner'), /分散オフ/);
    await click('close');
    await shot('Menu');
    await click('picture');
    await wait('settings');
    await page.waitForSelector('#compute input[value="cpu"]', {state:'attached'});
    assert.deepEqual(await page.locator('#compute b').allTextContents(),
        ['自動で選ぶ', 'Adreno (TM) 750', 'Qualcomm Snapdragon 8 Gen 3']);
    assert.match(await page.textContent('#computeHint'), /Adreno/);
    assert.equal(await page.locator('#compute input:checked').count(), 1);
    assert.equal(await page.isChecked('#highPerformance'), false);
    await page.check('#highPerformance');
    await shot('Image-Settings');
    await layouts('settings');
    assert.equal(memoryReads, 0);
    await page.check('#compute input[value="cpu"]');
    await click('wifi');
    await wait('wifi');
    // Default role is off.
    assert.equal(await page.isVisible('#wifiOffView'), true);
    // Switch to Provider role.
    await page.click('[data-wifi-role="provider"]');
    await page.waitForSelector('#wifiProviderSetup', { state: 'visible' });
    assert.match(await page.textContent('#wifiProviderSetupBanner'), /未接続/);
    await page.waitForFunction(() => document.getElementById('wifiIp').options.length === 1);
    assert.equal(await page.isDisabled('#wifiStart'), true);
    wifiConnected = true;
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await page.waitForFunction(() => !document.getElementById('wifiStart').disabled);
    await page.click('#wifiStart');
    await page.waitForSelector('#wifiProviderLive', { state: 'visible' });
    // 6-digit PIN is immediately visible without any reveal click, and connected host card appears above PIN card.
    assert.equal(await page.textContent('#wifiPinValue'), '123-456');
    assert.equal(await page.isVisible('#wifiHostCard'), true);
    const hostCardBox = await page.locator('#wifiHostCard').boundingBox();
    const pinCardBox = await page.locator('#wifiPinCard').boundingBox();
    assert(hostCardBox.y < pinCardBox.y, 'connected host card should appear above PIN card');
    assert.match(await page.locator('#wifiPinCard').getAttribute('class'), /\bis-secondary\b/);
    assert.match(await page.locator('#wifiHomeBtn').getAttribute('class'), /\bis-connected\b/);
    assert.match(await page.textContent('#wifiHome'), /Host Laptop/);
    assert.match(await page.textContent('#wifiHostName'), /Host Laptop/);
    assert.match(await page.textContent('#wifiHostGrid'), /Ryzen 7/);
    assert.match(await page.textContent('#wifiHostGrid'), /RTX 4060/);
    assert.match(await page.textContent('#wifiUsage'), /最大4スレッド/);
    assert.match(await page.textContent('#wifiUsage'), /GPU併用 15回/);
    await layouts('wifi-provider');
    await page.click('#wifiRegen');
    await page.waitForFunction(() => document.getElementById('wifiPinValue').textContent === '654-321');
    await page.click('#wifiKick');
    await page.waitForSelector('#wifiHostCard', { state: 'hidden' });
    assert.match(await page.locator('#wifiProviderBanner').getAttribute('class'), /\bis-waiting\b/);
    assert.match(await page.textContent('#wifiProviderBanner'), /未接続 · 待機中/);
    assert.match(await page.locator('#wifiHomeBtn').getAttribute('class'), /\bis-waiting\b/);
    assert.match(await page.textContent('#wifiHome'), /提供待機中 · 未接続/);
    assert.doesNotMatch(await page.locator('#wifiPinCard').getAttribute('class'), /\bis-secondary\b/);
    // An older status response arriving late must not undo the stop.
    holdStatus = true;
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await page.click('#wifiStop');
    await page.waitForSelector('#wifiProviderSetup', { state: 'visible' });
    holdStatus = false;
    assert.ok(pendingStatus);
    await page.evaluate(([n, value]) => window.receive(n, JSON.stringify({ value })), pendingStatus);
    assert.equal(await page.isVisible('#wifiProviderLive'), false);
    // Tailscale provider flow with advanced IP filter.
    await page.selectOption('#wifiNetwork', 'ts');
    assert.equal(await page.isDisabled('#wifiStart'), true);
    tailConnected = true;
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await page.waitForFunction(() => !document.getElementById('wifiStart').disabled);
    assert.deepEqual(await page.locator('#wifiIp option').allTextContents(), [tailHost.slice(3), tailIPv6.slice(3)]);
    await page.locator('.wifiAdvanced summary').click();
    await page.fill('#wifiAllow', tailPeer);
    await page.selectOption('#wifiCompute', 'cpu');
    await page.click('#wifiStart');
    await page.waitForSelector('#wifiAddress');
    assert.match(await page.textContent('#wifiAddress'), /Tailscale 100\.101\.102\.103/);
    assert.match(await page.textContent('#wifiAddress'), new RegExp(tailPeer));
    assert.equal(await page.isVisible('#wifiPinRotated'), true);
    assert.match(await page.textContent('#wifiProviderBanner'), /ホストの計算を実行中/);
    assert.equal(await page.textContent('#wifiHostBadge'), '計算中');
    // Switching role to Host automatically stops Provider and runs LAN discovery.
    await page.click('[data-wifi-role="host"]');
    await page.waitForSelector('#wifiHostView', { state: 'visible' });
    assert.equal(sharing, null);
    await page.waitForSelector('.wifiDiscoveryItem');
    assert.match(await page.textContent('.wifiDiscoveryItem'), /Pixel 9/);
    await page.click('.wifiDiscoveryItem button');
    assert.equal(await page.inputValue('#wifiHostIp'), '192.168.0.9');
    await page.fill('#wifiPinInput', '４８２ー９１５');
    await page.click('#wifiAdd');
    await page.waitForSelector('#wifiPeerCards .wifiDeviceCard');
    assert.match(await page.textContent('#wifiHostBanner'), /提供側 1台と接続中/);
    assert.match(await page.textContent('#wifiHostBanner'), /Pixel 9/);
    assert.match(await page.locator('#wifiHomeBtn').getAttribute('class'), /\bis-connected\b/);
    assert.match(await page.textContent('#wifiHome'), /Pixel 9/);
    assert.match(await page.locator('#wifiStrip').getAttribute('class'), /\bis-connected\b/);
    assert.equal(await page.isDisabled('.wifiDiscoveryItem button'), true);
    assert.equal(await page.textContent('.wifiDiscoveryItem button'), '接続済み');
    assert.match(await page.textContent('#wifiPeerCards'), /Pixel 9/);
    assert.match(await page.textContent('#wifiPeerCards'), /Snapdragon 8 Gen 3/);
    assert.match(await page.textContent('#wifiPeerCards'), /4 ms/);
    // Polling unchanged data must not replace the focused disconnect button.
    await page.evaluate(async () => {
      const button = document.querySelector('#wifiPeerCards button');
      button.focus();
      const synced = wifiLastSyncAt;
      window.dispatchEvent(new Event('online'));
      await new Promise((resolve, reject) => {
        const started = Date.now();
        const check = () => {
          if (wifiLastSyncAt !== synced) return resolve();
          if (Date.now() - started > 10000) return reject(new Error('No Wi-Fi refresh'));
          requestAnimationFrame(check);
        };
        check();
      });
      if (document.activeElement !== button) throw new Error('Wi-Fi refresh lost focus');
    });
    await layouts('wifi-host');
    // Partial disconnect (1 connected + 1 disconnected) warns clearly and offers retry prep / delete.
    await page.fill('#wifiHostIp', '192.168.0.10');
    await page.fill('#wifiPinInput', '111-222');
    await page.click('#wifiAdd');
    await page.waitForFunction(() => document.querySelectorAll('#wifiPeerCards .wifiDeviceCard').length === 2);
    assert.match(await page.locator('#wifiHostBanner').getAttribute('class'), /\bis-reconnecting\b/);
    assert.match(await page.textContent('#wifiHostBanner'), /一部切断/);
    assert.match(await page.textContent('#wifiHome'), /一部切断/);
    await page.locator('#wifiPeerCards .wifiDeviceCard.is-disconnected button', { hasText: '再接続の準備' }).click();
    assert.equal(await page.inputValue('#wifiHostIp'), '192.168.0.10');
    // Remove connected peer so only disconnected peer remains -> red disconnected state.
    await page.locator('#wifiPeerCards .wifiDeviceCard.is-connected button', { hasText: '切断' }).click();
    await page.waitForFunction(() => document.querySelectorAll('#wifiPeerCards .wifiDeviceCard').length === 1);
    assert.match(await page.locator('#wifiHostBanner').getAttribute('class'), /\bis-disconnected\b/);
    assert.match(await page.locator('#wifiHomeBtn').getAttribute('class'), /\bis-disconnected\b/);
    assert.match(await page.locator('#wifiStrip').getAttribute('class'), /\bis-disconnected\b/);
    // Delete the disconnected peer card.
    await page.locator('#wifiPeerCards .wifiDeviceCard.is-disconnected button', { hasText: '削除' }).click();
    await page.waitForSelector('#wifiPeerCards .wifiDeviceCard', { state: 'detached' });
    // Smart paste combined Tailscale address and PIN.
    await page.fill('#wifiHostIp', tailIPv6 + '/654321');
    await page.click('#wifiAdd');
    await page.waitForSelector('#wifiClear', { state: 'visible' });
    assert.match(await page.textContent('#wifiPeerCards'), /Remote Box/);
    assert.match(await page.textContent('#wifiPeerCards'), new RegExp('Tailscale ' + tailIPv6.slice(3)));
    // Verify Settings shows color-coded connected pill before clearing.
    await back();
    await wait('settings');
    assert.match(await page.locator('#wifiLabel').getAttribute('class'), /\bwifiStatusTag\b/);
    assert.match(await page.locator('#wifiLabel').getAttribute('class'), /\bis-connected\b/);
    assert.match(await page.textContent('#wifiLabel'), /Remote Box/);
    // Leaving the sheet must resume polling, including on return to settings.
    peerList[0].info.name = 'Renamed Box';
    await page.waitForFunction(() => document.getElementById('wifiLabel').textContent.includes('Renamed Box'),
        null, { timeout: 15000 });
    await click('wifi');
    await wait('wifi');
    await page.click('#wifiClear');
    await page.waitForSelector('#wifiClear', { state: 'hidden' });
    await page.click('[data-wifi-role="off"]');
    await page.waitForSelector('#wifiOffView', { state: 'visible' });
    await back();
    await wait('settings');
    assert.match(await page.locator('#wifiLabel').getAttribute('class'), /\bis-off\b/);
    assert.equal(await page.isChecked('#highPerformance'), true);
    await click('hardware');
    await wait('hardware');
    await page.waitForFunction(() => document.getElementById('ramUsed').textContent === '5.00');
    assert.equal(await page.textContent('#cpuModel'), hardware.cpu);
    assert.match(await page.textContent('#gpuModels'), /内蔵Adreno/);
    assert.match(await page.textContent('#ramModels'), /取得できません/);
    assert.match(await page.textContent('#ramTotal'), /8.00 GiB/);
    assert.equal(await page.locator('#hardwareInfo progress').count(), 1);
    await shot('Hardware');
    availableGiB = 2;
    await page.waitForFunction(() => document.getElementById('ramBar').value === 75);
    assert.equal(modelReads, 1);
    assert.equal(await page.textContent('#ramUsed'), '6.00');
    const setHidden = (hidden) => page.evaluate((hidden) => {
      if (hidden) Object.defineProperty(document, 'hidden', { configurable: true, value: true });
      else delete document.hidden;
      document.dispatchEvent(new Event('visibilitychange'));
    }, hidden);
    await setHidden(true);
    const pausedAt = memoryReads;
    availableGiB = 0;
    await page.waitForTimeout(2200);
    assert.equal(memoryReads, pausedAt);
    await setHidden(false);
    await page.waitForFunction(() => document.getElementById('ramBar').value === 100);
    assert.equal(modelReads, 1);
    assert.equal(await page.textContent('#ramUsed'), '8.00');
    await back();
    await wait('settings');
    const count = memoryReads;
    assert.equal(await page.inputValue('#compute input:checked'), 'cpu');
    await page.waitForTimeout(2200);
    assert.equal(memoryReads, count);
    hardware = {
      cpu: 'Test <b>CPU</b>',
      gpus: [{kind:'integrated', name:'Intel(R) Iris(R) Xe Graphics'},
        {kind:'discrete', name:'NVIDIA GeForce RTX 4060 Laptop GPU'}],
      ramModels: ['MT62F1G64D4AH-031 XT', 'X'.repeat(65)],
    };
    availableGiB = 4;
    await click('hardware');
    await wait('hardware');
    await page.waitForSelector('#gpuModels div + div');
    assert.equal(await page.textContent('#cpuModel'), hardware.cpu);
    assert.equal(await page.locator('#cpuModel b').count(), 0);
    assert.match(await page.textContent('#gpuModels'), /専用NVIDIA/);
    assert.equal(await page.textContent('#ramModels'), hardware.ramModels.join('\n'));
    await layouts('hardware');
    await click('close');
    await wait('settings');
    assert.equal(await page.inputValue('#compute input:checked'), 'cpu');
    hardware = {};
    availableGiB = 10;
    await click('hardware');
    await wait('hardware');
    await page.waitForFunction(() => document.getElementById('ramUsed').textContent === '取得できません');
    assert.equal(await page.isVisible('#ramBar'), false);
    assert.equal(await page.textContent('#ramPercent'), '');
    availableGiB = 8;
    await page.waitForSelector('#ramBar:visible');
    assert.equal(await page.textContent('#ramUsed'), '0.00');
    assert.equal(await page.textContent('#ramPercent'), '0%');
    await click('cancel');
    await wait('settings');
    await page.check('#compute input[value="auto"]');
    await page.selectOption('#pixelPreset', '256x256');
    assert.match(await page.textContent('#effort'), /384 × 384 px.*標準/);
    await page.selectOption('#pixelPreset', '384x384');
    await click('quality', 28);
    await click('ratio', 3);
    assert.equal(await page.inputValue('#pixelPreset'), '288x512');
    await page.selectOption('#pixelPreset', '832x1216');
    assert.equal(await page.inputValue('#widthPx'), '832');
    assert.equal(await page.inputValue('#heightPx'), '1216');
    assert.equal(await page.locator('#effort').getAttribute('class'), 'high');
    await click('ratio', 3);
    await page.selectOption('#pixelPreset', '1080x1920');
    assert.equal(await page.inputValue('#widthPx'), '1080');
    assert.equal(await page.inputValue('#heightPx'), '1920');
    assert.equal(await page.locator('#effort').getAttribute('class'), 'high');
    await page.selectOption('#pixelPreset', '576x1024');
    await shot('Wallpaper');
    assert.equal(await page.locator('#effort').getAttribute('class'), 'high');
    await click('editSize');
    await click('swap');
    assert.equal(await page.inputValue('#widthPx'), '1024');
    await page.fill('#widthPx', '2049');
    await click('saveSettings');
    await wait('settings');
    assert.equal((await dispatch({ op: 'load' })).imageSettings.width, 384);
    await page.fill('#widthPx', '６４９');
    await page.fill('#heightPx', '416');
    await click('tuning');
    await slider('#steps', 21);
    assert.equal(await page.inputValue('#stepsInput'), '21');
    await page.fill('#stepsInput', '0');
    await click('saveSettings');
    await wait('settings');
    assert.equal((await dispatch({ op: 'load' })).imageSettings.steps, 16);
    await page.fill('#stepsInput', '１０１');
    await click('saveSettings');
    await wait('settings');
    assert.equal((await dispatch({ op: 'load' })).imageSettings.steps, 16);
    await page.fill('#stepsInput', '２０');
    assert.equal(await page.inputValue('#steps'), '20');
    await click('stepUp');
    assert.equal(await page.inputValue('#stepsInput'), '21');
    await click('stepDown');
    await click('stepChip', 1);
    assert.equal(await page.inputValue('#stepsInput'), '1');
    assert.equal(await page.inputValue('#steps'), '1');
    await click('fastDistilled');
    assert.equal(await page.inputValue('#stepsInput'), '4');
    assert.equal(await page.inputValue('#cfg'), '1.5');
    await slider('#steps', 21);
    await slider('#cfg', 5.5);
    await page.fill('#seed', '2147483648');
    await click('saveSettings');
    await wait('settings');
    await click('randomSeed');
    assert(+(await page.inputValue('#seed')) >= 0);
    await click('clearSeed');
    assert.equal(await page.inputValue('#seed'), '');
    await page.fill('#seed', '12345678');
    await page.fill('#negative', 'blurry, watermark, text');
    await page.selectOption('#sampler', 'dpm++2m');
    await page.selectOption('#schedule', 'karras');
    await page.selectOption('#prediction', 'v');
    await page.selectOption('#cache', 'fast');
    await page.selectOption('#weightType', 'q4_K');
    await page.selectOption('#weightType', 'q5_K');
    await page.selectOption('#weightType', 'q8_0');
    await page.selectOption('#clipSkip', '2');
    await page.locator('#moreTuning').evaluate((e) => e.scrollIntoView({ block: 'start' }));
    await shot('Advanced');
    await layouts('advanced');
    await click('lora', 'image');
    await wait('lora');
    await shot('No-Base');
    await back();
    await wait('settings');
    assert.equal(await page.inputValue('#widthPx'), '６４９');
    assert.equal(await page.inputValue('#negative'), 'blurry, watermark, text');
    await click('tabChat');
    assert.equal(await page.inputValue('#compute input:checked'), 'auto');
    await page.check('#compute input[value="integrated"]');
    await page.selectOption('#budget', '1024');
    await page.check('#thinking');
    await click('tabImage');
    await click('saveSettings');
    await page.locator('#panel').waitFor({ state: 'hidden' });
    await page.reload();
    await page.waitForSelector('[data-act="begin"]');
    const saved = await dispatch({ op: 'load' });
    assert.equal(saved.compute, 'integrated');
    assert.equal(saved.highPerformance, true);
    assert.equal(saved.thinking, true);
    assert.equal(saved.budget, 1024);
    assert.deepEqual(saved.imageSettings, {
      width: 649,
      height: 416,
      steps: 21,
      cfg: 5.5,
      seed: 12345678,
      negative: 'blurry, watermark, text',
      sampler: 'dpm++2m',
      schedule: 'karras',
      clipSkip: 2,
      prediction: 'v',
      rngType: 'auto',
      samplerRngType: 'auto',
      flowShift: 0,
      eta: 0,
      distilledGuidance: 0,
      cfgRescale: 0,
      ztsnr: 'auto',
      cache: 'fast',
      weightType: 'q8_0',
    });
    await click('picture');
    assert(await page.isVisible('#manualSize'));
    await shot('Custom');
    assert.equal(await page.isChecked('#highPerformance'), true);
    await click('resetSettings');
    assert.equal(await page.isChecked('#highPerformance'), false);
    await click('close');
    assert.equal((await dispatch({ op: 'load' })).imageSettings.width, 649);
    await click('addImage');
    await wait('register');
    await shot('Register');
    pick = { file: 'SD 1.5.safetensors', size: 2132625894 };
    await click('pick');
    await page.waitForFunction(() => document.querySelector('#name').value === 'SD 1.5');
    await click('install');
    await page.waitForSelector('#imageSummary:visible');
    const base = (await dispatch({ op: 'load' })).active;
    await page.fill('#input', 'a watercolor of a quiet lake, soft light');
    await click('picture');
    await click('resetSettings');
    await page.waitForSelector('#guideBar:visible');
    assert.match(await page.textContent('#guideBar'), /SD 1\.5.*12〜30ステップ/);
    await click('quality', 28);
    assert.match(await page.textContent('#guideBar'), /推奨 16 \/ CFG 7/);
    await click('applyGuide');
    assert.equal(await page.inputValue('#stepsInput'), '16');
    assert.equal(await page.inputValue('#cfg'), '7');
    await click('quality', 28);
    await click('ratio', 1);
    await page.selectOption('#pixelPreset', '384x512');
    await click('lora', 'image');
    await wait('lora');
    pick = { file: 'watercolor.safetensors', size: 72005280 };
    await click('pickLora');
    await wait('loraImport');
    await page.fill('#loraName', '水彩タッチ');
    await slider('.weight', 0.7);
    await shot('Add-LoRA');
    await click('installLora');
    await wait('lora');
    await page.waitForSelector('.adapter.on');
    await slider('.weight', 0.85);
    assert.equal((await dispatch({ op: 'load' })).models[1].loras[0].weight, 0.85);
    await click('toggleLora');
    await page.waitForSelector('[role=switch][aria-checked=false]');
    await click('toggleLora');
    await page.waitForSelector('[role=switch][aria-checked=true]');
    assert.equal(await page.inputValue('.weight'), '0.85');
    await slider('.weight', 0.75);
    for (const [file, size, v] of [
      ['やわらかい光.safetensors', 36440123, 0.45],
      ['鉛筆スケッチ.safetensors', 14700886, 0],
    ]) {
      pick = { file, size };
      await click('pickLora');
      await wait('loraImport');
      if (v) await slider('.weight', v);
      await click('installLora', v ? base : '');
      await wait('lora');
      await page.waitForFunction(() => !locked);
    }
    await shot('LoRA');
    await layouts('lora');
    await back();
    await wait('settings');
    assert.equal(await page.inputValue('#pixelPreset'), '384x512');
    assert.equal(await page.inputValue('#steps'), '28');
    await shot('Quality');
    await click('saveSettings');
    await page.waitForSelector('#imageSummary:visible');
    assert.equal(await page.inputValue('#input'), 'a watercolor of a quiet lake, soft light');
    await shot('Image-Chat');
    await click('send');
    await page.waitForSelector('button.output img');
    assert.equal(job.loras.length, 2);
    assert.equal(job.loras[0].weight, 0.75);
    assert.equal(job.loras[1].weight, 0.45);
    assert.equal(job.imageSettings.width, 384);
    assert.equal(job.imageSettings.height, 512);
    assert.equal(job.imageSettings.steps, 28);
    assert(Number.isInteger(job.imageSettings.seed));
    await click('preview');
    await wait('preview');
    await page.waitForSelector('.photoSpecs');
    assert((await page.innerText('.photoSpecs')).includes('水彩タッチ'));
    await click('reuseSettings');
    await wait('settings');
    assert.equal(+(await page.inputValue('#seed')), job.imageSettings.seed);
    await click('saveSettings');
    await page.locator('#panel').waitFor({ state: 'hidden' });
    assert((await page.inputValue('#input')).startsWith('a watercolor'));
    await click('picture');
    await wait('settings');
    assert.equal(await page.isChecked('#savePerModel'), false);
    await page.check('#savePerModel');
    await click('tuning');
    await click('stepChip', 4);
    await click('saveSettings');
    await page.locator('#panel').waitFor({ state: 'hidden' });
    assert.match(await page.textContent('#imageSummary'), /4ステップ/);
    const perModelState = await dispatch({ op: 'load' });
    assert.equal(perModelState.imageSettings.steps, 28);
    assert.equal(perModelState.models.find((m) => m.id === base).imageSettings.steps, 4);
    await click('picture');
    await wait('settings');
    assert.match(await page.textContent('#modelScope'), /専用の設定を使用中/);
    await shot('Per-Model');
    await click('clearModelSettings');
    await page.waitForSelector('#savePerModel:visible');
    assert.equal(await page.inputValue('#stepsInput'), '28');
    await click('close');
    assert.match(await page.textContent('#imageSummary'), /28ステップ/);
    assert.equal((await dispatch({ op: 'load' })).models.find((m) => m.id === base).imageSettings, undefined);
    await click('starChat');
    await page.waitForSelector('#starChat[aria-pressed=true]');
    await click('new');
    await page.waitForSelector('.shortcut');
    sparse('qwen.model', 396705472);
    await shot('Multiple');
    await click('storage');
    await wait('storage');
    await shot('Storage');
    await layouts('storage');
    await click('renameModel',base);
    await wait('renameModel');
    await shot('Rename');
    assert.match(await page.textContent('.originalName'),/SD 1\.5\.safetensors/);
    await page.fill('#modelLabel', 'Qwen3 0.6B');
    await click('saveModelName');
    await page.waitForSelector('#labelError:visible');
    await page.fill('#modelLabel','私の水彩 <SD>');
    await click('saveModelName');
    await wait('storage');
    await click('renameModel','qwen');
    await page.fill('#modelLabel','雑談用');
    await page.press('#modelLabel','Enter');
    await wait('storage');
    await page.reload();
    await page.waitForSelector('button[data-act=begin]');
    await click('storage');
    await wait('storage');
    const labels = await page.locator('.diskRow .diskName strong').allTextContents();
    assert(labels.includes('私の水彩 <SD>') && labels.includes('雑談用'));
    assert.equal((await dispatch({op:'load'})).active,base);
    await shot('Renamed');
    await click('lora');
    await wait('lora');
    await shot('Library');
    await click('forgetLora');
    await wait('forgetLora');
    await shot('Delete-LoRA');
    await click('cancel');
    await wait('lora');
    await click('forgetLora');
    await click('eraseLora');
    await wait('lora');
    let st = await dispatch({ op: 'load' });
    assert.equal(st.loras.length, 2);
    assert.equal(st.models[1].loras.length, 1);
    assert.equal(st.chat.entries[0].loras.length, 2);
    await click('loraKind', 'chat');
    pick = { file: 'Short-form.gguf', size: 12410000 };
    await click('pickLora');
    await wait('loraImport');
    await click('installLora');
    await wait('lora');
    await page.waitForSelector('.adapter.on');
    await shot('Chat-LoRA');
    await click('backLora');
    await wait('storage');
    await click('forget', 'qwen');
    await wait('forget');
    await shot('Delete-Builtin');
    await click('eraseModel');
    await wait('storage');
    assert(!fs.existsSync(path.join(dir, 'qwen.model')));
    await shot('Restore');
    await click('bringBack');
    await page.waitForSelector('.diskRow [data-id="qwen"]');
    await click('forget', base);
    await wait('forget');
    await shot('Delete-Model');
    await click('cancel');
    await wait('storage');
    assert(fs.existsSync(path.join(dir, base + '.model')));
    await click('forget', base);
    await click('eraseModel');
    await wait('storage');
    assert(!fs.existsSync(path.join(dir, base + '.model')));
    st = await dispatch({ op: 'load' });
    assert.equal(st.models.length, 1);
    assert.equal(st.active, '');
    assert.equal(st.loras.length, 3);
    assert.equal(st.shortcuts.count, 1);
    assert.equal(st.chat.entries[0].imageSettings.seed, job.imageSettings.seed);
    await click('close');
    await click('open');
    await page.waitForSelector('button.output');
    await click('preview');
    await wait('preview');
    assert((await page.innerText('.photoSpecs')).includes('水彩タッチ'));
    await click('close');
    assert.deepEqual(errors, []);
    console.log('studio tests passed');
  } finally {
    await browser.close();
    rust.kill();
  }
}
main().catch((e) => {
  console.error(e);
  rust.kill();
  process.exit(1);
});
