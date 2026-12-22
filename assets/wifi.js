'use strict';

let wifiPeers = '', wifiSharing = false, wifiPanelVersion = 0;
let stopWifiRefresh = () => {};

async function wifiRequest(command) {
  const { value } = await call('wifi', { command });
  if (typeof value !== 'string' || value === 'error') {
    throw new Error(command.startsWith('add ')
      ? '接続できません。相手の共有状態・コード・Wi-Fiを確認してください。'
      : '共有を開始できません。Wi-Fiとアドレスを確認してください。');
  }
  return value;
}

function wifiMode(fallback) {
  if (wifiSharing) return wifiPeers ? 'Wi-Fi 提供・分散設定中' : 'Wi-Fi 提供中';
  return wifiPeers ? 'Wi-Fi 分散を設定済み' : fallback;
}

function wifiLabels() {
  const label = $('wifiLabel');
  if (label) label.textContent = [wifiSharing && '提供中', wifiPeers && '接続先あり'].filter(Boolean).join(' · ') || 'オフ';
  const homeLabel = $('wifiHome');
  if (homeLabel) homeLabel.textContent = wifiMode('この端末で生成');
  if (state && !inMenu()) drawHeader();
}

function showWifi() {
  const version = ++wifiPanelVersion;
  parkStudio();
  sheet('wifi', 'Wi-Fi 分散', `
    <div id="wifiPanel" class="scroll">
      <p class="hint">同じWi-Fiにある信頼できる端末だけで使ってください。モデルの重みと入力に由来する中間データを暗号化して送ります。相手は復号できます。</p>
      <section class="ramCard">
        <h3>CPUとメモリを提供</h3>
        <div id="wifiSetup">
          <label>Wi-FiのIPv4アドレス<select id="wifiIp"></select></label>
          <label>重み用のメモリ上限<select id="wifiLimit">
            ${[64,128,256,512,1024,2048,4096,8192].map(n =>
              '<option value="' + n + '"' + (n === 256 ? ' selected' : '') + '>' + n + ' MiB</option>').join('')}
          </select></label>
          <button class="primary" id="wifiStart" disabled>共有を開始</button>
        </div>
        <div id="wifiLive" hidden>
          <label>接続コード<textarea id="wifiCode" rows="3" readonly spellcheck="false"></textarea></label>
          <button class="line" id="wifiCopy">コードをコピー</button>
          <p class="hint">相手の端末にコードを入力してください。共有を停止すると無効になります。提供中はこのアプリを開いておいてください。</p>
          <p id="wifiUsage" role="status"></p>
          <button class="line" id="wifiStop">共有を停止</button>
        </div>
      </section>
      <section>
        <h3>ほかの端末を使って生成</h3>
        <p class="hint">提供側で共有を開始し、1台ずつ追加します（最大4台）。次の生成からGPU設定にかかわらずCPUで分担します。切断時はこの端末で続けます。</p>
        <label>相手の接続コード<input id="wifiInput" type="text" maxlength="48" autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="192.168.1.10/…"></label>
        <button class="primary" id="wifiAdd">接続を確認して追加</button>
        <p id="wifiPeers"></p>
        <button class="line" id="wifiClear" hidden>接続先をすべて解除</button>
      </section>
      <p class="hint">変更はすぐに反映され、アプリ終了時に解除されます。対象は読み取り専用の重みを使う一部の行列計算です。初回の転送や通信で遅くなることがあります。</p>
    </div>`, false, 'cancel');
  const root = $('wifiPanel');
  const current = () => root === $('wifiPanel');
  let timer, pending = false, revision = 0;
  function renderPeers(value) {
    if (version !== wifiPanelVersion) return;
    wifiPeers = value;
    wifiLabels();
    if (!current()) return;
    $('wifiPeers').textContent = value ? '接続先　' + value.split(' ').join('、') : '接続先なし';
    $('wifiClear').hidden = !value;
  }
  function renderStatus(value) {
    if (version !== wifiPanelVersion) return;
    wifiSharing = value !== 'off';
    wifiLabels();
    if (!current()) return;
    $('wifiSetup').hidden = wifiSharing;
    $('wifiLive').hidden = !wifiSharing;
    const [code, limit, used, products, connected] = value.split(' ');
    const field = $('wifiCode');
    if (field.value !== code) field.value = wifiSharing ? code : '';
    $('wifiUsage').textContent = wifiSharing
      ? (connected === '1' ? '接続中' : '待機中') + ' · ' + used + ' / ' + limit + ' MiB\n計算回数　' + products
      : '';
  }
  function renderInterfaces(value) {
    if (!current()) return;
    const ips = value.split(' ').slice(1);
    const select = $('wifiIp'), selected = select.value;
    select.options.length = 0;
    for (const ip of ips) select.add(new Option(ip, ip));
    if (ips.includes(selected)) select.value = selected;
    if (!ips.length) select.add(new Option('Wi-Fi未接続', ''));
    $('wifiStart').disabled = !ips.length;
  }
  function schedule() {
    clearTimeout(timer);
    if (current() && !document.hidden && (wifiSharing || !$('wifiIp').value))
      timer = setTimeout(refresh, 2000);
  }
  async function run(task) {
    if (pending || !current()) return;
    ++revision;
    pending = true;
    clearTimeout(timer);
    root.setAttribute('aria-busy', 'true');
    try { await task(); }
    catch (err) { if (current()) report(err); }
    finally {
      pending = false;
      root.removeAttribute('aria-busy');
      schedule();
    }
  }
  // A background poll must never block a click or overwrite a later action.
  async function refresh() {
    if (pending || !current() || document.hidden) return;
    const request = ++revision;
    const valid = () => current() && revision === request;
    try {
      const status = await wifiRequest('status');
      if (!valid()) return;
      renderStatus(status);
      if (!wifiSharing) {
        const ips = await wifiRequest('interfaces');
        if (valid()) renderInterfaces(ips);
      }
    } catch (err) {
      if (valid()) report(err);
    } finally {
      if (valid()) schedule();
    }
  }
  document.addEventListener('visibilitychange', refresh);
  window.addEventListener('online', refresh);
  window.addEventListener('offline', refresh);
  stopWifiRefresh = () => {
    clearTimeout(timer);
    document.removeEventListener('visibilitychange', refresh);
    window.removeEventListener('online', refresh);
    window.removeEventListener('offline', refresh);
    stopWifiRefresh = () => {};
  };
  $('wifiStart').onclick = () => run(async () => {
    renderStatus(await wifiRequest('start ' + $('wifiIp').value + ' ' + $('wifiLimit').value));
  });
  $('wifiStop').onclick = () => run(async () => {
    renderStatus(await wifiRequest('stop'));
    if (current()) renderInterfaces(await wifiRequest('interfaces'));
  });
  $('wifiCopy').onclick = async () => {
    const field = $('wifiCode');
    field.select();
    try {
      if (Native.desktop) await navigator.clipboard.writeText(field.value);
      else await call('copy', { text: field.value });
      toast('接続コードをコピーしました');
    } catch (_) { toast('選択したコードを手動でコピーしてください'); }
  };
  $('wifiCode').onclick = e => e.target.select();
  $('wifiAdd').onclick = () => run(async () => {
    const input = $('wifiInput');
    const code = input.value.trim().toLowerCase();
    if (!/^([0-9]{1,3}\.){3}[0-9]{1,3}\/[a-f0-9]{32}$/.test(code)) throw new Error('接続コードをすべて入力してください。');
    renderPeers(await wifiRequest('add ' + code));
    input.value = '';
  });
  $('wifiClear').onclick = () => run(async () => renderPeers(await wifiRequest('clear')));
  run(async () => {
    renderPeers(await wifiRequest('peers'));
    renderStatus(await wifiRequest('status'));
    if (current() && !wifiSharing) renderInterfaces(await wifiRequest('interfaces'));
  });
}
