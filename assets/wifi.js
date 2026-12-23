'use strict';

let wifiPeers = '', wifiSharing = false, wifiPanelVersion = 0;
let stopWifiRefresh = () => {};

async function wifiRequest(command) {
  const { value } = await call('wifi', { command });
  if (typeof value !== 'string' || value === 'error') {
    if (command === 'code') throw new Error('共有状態を確認してください。');
    if (command.startsWith('add ')) throw new Error(command.startsWith('add ts:')
      ? '接続できません。両端末のTailscale接続、アクセス制御、接続元IP、Nagiの版とコードを確認してください。'
      : '接続できません。両端末のLAN、接続元IP、Nagiの版とコードを確認してください。');
    throw new Error('共有できません。ネットワークとIPアドレスを確認してください。');
  }
  if (command !== 'code' && value.includes('/')) throw new Error('Nagi本体と推論エンジンを同じ版に更新してください。');
  return value;
}

function wifiMode(fallback) {
  if (wifiSharing) return wifiPeers ? '提供中・分散設定済み' : '計算を提供中';
  return wifiPeers ? '分散を設定済み' : fallback;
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
  sheet('wifi', 'Wi-Fi・Tailscale', `
    <div id="wifiPanel" class="scroll">
      <p class="hint">信頼できる端末だけで使ってください。通信は暗号化されますが、提供側はモデルの重みと入力に由来する中間データを読めます。</p>
      <section class="ramCard">
        <h3>計算とメモリを提供</h3>
        <div id="wifiSetup">
          <label>共有するネットワーク<select id="wifiNetwork">
            <option value="lan">Wi-Fi（LAN）</option>
            <option value="ts">Tailscale</option>
          </select></label>
          <p class="hint" id="wifiNetworkHint"></p>
          <label>この端末のIPアドレス<select id="wifiIp"></select></label>
          <label>許可する生成側のIPアドレス（任意）<input id="wifiAllow" type="text" maxlength="45"
            autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="1台に限定する場合に入力"></label>
          <p class="hint">空欄にすると、このネットワーク経由で接続でき、コードを知る端末が計算を依頼できます。</p>
          <label>提供する機器<select id="wifiCompute">
            <option value="auto">CPUと対応GPUを自動で使う</option>
            <option value="cpu">CPUのみ</option>
          </select></label>
          <label>重み用のメモリ上限（RAMとGPUの合計）<select id="wifiLimit">
            ${[64,128,256,512,1024,2048,4096,8192].map(n =>
              '<option value="' + n + '"' + (n === 256 ? ' selected' : '') + '>' + n + ' MiB</option>').join('')}
          </select></label>
          <p class="hint">計算用の一時メモリは別に必要です。GPUが使えない場合はCPUで分担します。</p>
          <button class="primary" id="wifiStart" disabled>共有を開始</button>
        </div>
        <div id="wifiLive" hidden>
          <p id="wifiAddress"></p>
          <label id="wifiSecret" hidden>接続コード<textarea id="wifiCode" rows="3" readonly autocomplete="off" spellcheck="false"></textarea></label>
          <div class="wifiActions">
            <button class="line" id="wifiReveal" aria-controls="wifiSecret" aria-expanded="false">コードを表示</button>
            <button class="line" id="wifiCopy">コードをコピー</button>
          </div>
          <p class="hint">コードは接続用の鍵です。コピー履歴にご注意ください。表示は30秒で隠れ、共有を停止するとコードが無効になります。提供中はこのアプリを開いておいてください。</p>
          <p id="wifiUsage" role="status"></p>
          <button class="line" id="wifiStop">共有を停止</button>
        </div>
      </section>
      <section>
        <h3>ほかの端末を使って生成</h3>
        <p class="hint">全端末で同じ版のNagiを使い、提供側のコードを1台ずつ追加してください（最大4台）。計算速度・空きメモリ・通信速度に応じて分担します。この端末のGPUも使うときは、生成設定で「自動で選ぶ」かGPUを選んで保存します。</p>
        <p class="hint">「ts:」で始まるコードはTailscale経由です。先に両端末でTailscaleを接続してください。</p>
        <label>相手の接続コード<input id="wifiInput" type="text" maxlength="81" autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="提供側のコードを貼り付け"></label>
        <button class="primary" id="wifiAdd">接続を確認して追加</button>
        <p id="wifiPeers"></p>
        <button class="line" id="wifiClear" hidden>接続先をすべて解除</button>
      </section>
      <p class="hint">接続先の変更は次の生成から有効です。対象は読み取り専用の重みを使う一部の行列計算です。転送に時間がかかることがあります。切断時は残りの端末で続けます。</p>
    </div>`, false, 'cancel');
  const root = $('wifiPanel');
  const current = () => root === $('wifiPanel');
  let timer, pending = false, revision = 0, hideTimer, secretVersion = 0;
  let endpoints = [], rendered = '', activeHost = '';
  const selected = { lan: '', ts: '' };
  const network = () => $('wifiNetwork').value;
  const isTail = host => host.startsWith('ts:');
  const address = host => host.replace(/^ts:/, '');
  const describe = host => (isTail(host) ? 'Tailscale ' : 'LAN ') + address(host);
  function hideCode() {
    ++secretVersion;
    clearTimeout(hideTimer);
    $('wifiCode').value = '';
    $('wifiSecret').hidden = true;
    $('wifiReveal').textContent = 'コードを表示';
    $('wifiReveal').setAttribute('aria-expanded', 'false');
  }
  function renderPeers(value) {
    if (version !== wifiPanelVersion) return;
    wifiPeers = value;
    wifiLabels();
    if (!current()) return;
    $('wifiPeers').textContent = value ? '接続先　' + value.split(' ').map(describe).join('\n') : '接続先なし';
    $('wifiClear').hidden = !value;
  }
  function renderStatus(value) {
    if (version !== wifiPanelVersion) return;
    wifiSharing = value !== 'off';
    wifiLabels();
    if (!current()) return;
    $('wifiSetup').hidden = wifiSharing;
    $('wifiLive').hidden = !wifiSharing;
    const [host, limit, used, products, connected, threads, gpu, gpuProducts, mode, allowed, peer] = value.split(' ');
    if (!wifiSharing || host !== activeHost) hideCode();
    activeHost = wifiSharing ? host : '';
    if (wifiSharing) {
      $('wifiNetwork').value = isTail(host) ? 'ts' : 'lan';
      selected[network()] = host;
      $('wifiCompute').value = mode === 'cpu' ? 'cpu' : 'auto';
      $('wifiLimit').value = limit;
      $('wifiAllow').value = allowed === '-' ? '' : allowed;
      $('wifiAddress').textContent = describe(host) + '\n' +
        (allowed === '-' ? '接続元IPの指定なし' : '許可する接続元　' + allowed);
    }
    const cpu = mode === 'cpu' ? 'CPUのみ' : 'CPUと対応GPUを自動使用';
    const parallelism = Number(threads) ? '（CPU 最大' + threads + 'スレッド）' : '';
    $('wifiUsage').textContent = wifiSharing ? [
      (connected === '1' ? '接続中　' + peer : '待機中') + ' · ' + used + ' / ' + limit + ' MiB',
      cpu + parallelism,
      '計算回数 ' + products + '回（GPU併用 ' + (gpuProducts || 0) + '回）',
      'GPUで保持中の重み ' + (gpu || 0) + ' MiB',
    ].join('\n') : '';
  }
  function renderInterfaces(value) {
    if (!current()) return;
    if (value !== undefined) endpoints = value.split(' ').slice(1);
    const kind = network(), tail = kind === 'ts';
    const ips = endpoints.filter(ip => isTail(ip) === tail);
    const key = kind + ' ' + ips.join(' ');
    if (key === rendered) return;
    rendered = key;
    $('wifiNetworkHint').textContent = tail
      ? '別の回線でも使えます。全端末のTailscaleアプリで同じネットワーク（tailnet）に接続し、NagiをVPNの対象に含めてください。生成側からこの端末へのTCP 45762だけを許可してください。'
      : '信頼できる同じLANで使用します。Wi-Fiや有線LANのプライベートIPv4を選んでください。';
    const select = $('wifiIp');
    select.options.length = 0;
    if (!ips.length) {
      select.add(new Option(tail ? 'TailscaleのIPを検出できません' : 'LANのIPを検出できません', ''));
    } else {
      // Never silently change the chosen address if a network disappears.
      if ((!tail && ips.length > 1) || (selected[kind] && !ips.includes(selected[kind])))
        select.add(new Option('IPアドレスを選択', ''));
      for (const ip of ips) select.add(new Option(address(ip), ip));
      if (ips.includes(selected[kind])) select.value = selected[kind];
      if (select.value) selected[kind] = select.value;
    }
    $('wifiStart').disabled = !select.value;
  }
  function schedule() {
    clearTimeout(timer);
    if (current() && !document.hidden)
      timer = setTimeout(refresh, wifiSharing || !$('wifiIp').value ? 2000 : 5000);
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
      // A restarted helper loses its in-memory list. Keep the displayed
      // destinations in sync without overwriting a later add/clear action.
      const peers = await wifiRequest('peers');
      if (!valid()) return;
      if (peers !== wifiPeers) renderPeers(peers);
      if (!wifiSharing) {
        const ips = await wifiRequest('interfaces');
        if (valid()) renderInterfaces(ips);
      }
    } catch (err) {
      if (valid()) {
        hideCode();
        report(err);
      }
    } finally {
      if (valid()) schedule();
    }
  }
  function visibility() {
    if (document.hidden) {
      hideCode();
      clearTimeout(timer);
    } else refresh();
  }
  document.addEventListener('visibilitychange', visibility);
  window.addEventListener('pagehide', hideCode);
  window.addEventListener('online', refresh);
  window.addEventListener('offline', refresh);
  stopWifiRefresh = () => {
    clearTimeout(timer);
    hideCode();
    $('wifiInput').value = '';
    document.removeEventListener('visibilitychange', visibility);
    window.removeEventListener('pagehide', hideCode);
    window.removeEventListener('online', refresh);
    window.removeEventListener('offline', refresh);
    stopWifiRefresh = () => {};
  };
  $('wifiNetwork').onchange = () => renderInterfaces();
  $('wifiIp').onchange = () => {
    selected[network()] = $('wifiIp').value;
    $('wifiStart').disabled = !$('wifiIp').value;
  };
  $('wifiStart').onclick = () => run(async () => {
    const host = $('wifiIp').value;
    if (!host || !endpoints.includes(host) || isTail(host) !== (network() === 'ts'))
      throw new Error('共有するIPアドレスを選んでください。');
    const allowed = $('wifiAllow').value.trim();
    const args = ['start', host, $('wifiLimit').value, $('wifiCompute').value];
    if (allowed) {
      if (!/^[0-9a-f:.]+$/i.test(allowed) || allowed.includes(':') !== address(host).includes(':'))
        throw new Error('生成側のIPを同じ種類（IPv4またはIPv6）で1つ入力してください。');
      args.push(allowed);
    }
    renderStatus(await wifiRequest(args.join(' ')));
  });
  $('wifiStop').onclick = () => run(async () => {
    hideCode();
    renderStatus(await wifiRequest('stop'));
    if (current()) renderInterfaces(await wifiRequest('interfaces'));
  });
  async function withCode(action) {
    const request = secretVersion;
    const code = await wifiRequest('code');
    if (!current() || document.hidden || request !== secretVersion || !activeHost) return;
    if (!code.startsWith(activeHost + '/') || !/\/[a-f0-9]{32}$/.test(code))
      throw new Error('共有状態が変わりました。もう一度確認してください。');
    await action(code);
  }
  $('wifiReveal').onclick = () => {
    if (!$('wifiSecret').hidden) return hideCode();
    run(() => withCode(code => {
      $('wifiCode').value = code;
      $('wifiSecret').hidden = false;
      $('wifiReveal').textContent = 'コードを隠す';
      $('wifiReveal').setAttribute('aria-expanded', 'true');
      hideTimer = setTimeout(hideCode, 30000);
    }));
  };
  $('wifiCopy').onclick = () => run(() => withCode(async code => {
    try {
      if (Native.desktop) await navigator.clipboard.writeText(code);
      else await call('copy', { text: code, sensitive: true });
      if (current()) toast('接続コードをコピーしました');
    } catch (_) { if (current()) toast('コードを表示して手動でコピーしてください'); }
  }));
  $('wifiCode').onclick = e => e.target.select();
  $('wifiAdd').onclick = () => run(async () => {
    const input = $('wifiInput');
    const code = input.value.trim().toLowerCase();
    if (!/^(?:(?:[0-9]{1,3}\.){3}[0-9]{1,3}|ts:[a-f0-9:.]{2,45})\/[a-f0-9]{32}$/.test(code))
      throw new Error('接続コードをすべて入力してください。');
    input.value = '';
    renderPeers(await wifiRequest('add ' + code));
  });
  $('wifiClear').onclick = () => run(async () => renderPeers(await wifiRequest('clear')));
  run(async () => {
    renderPeers(await wifiRequest('peers'));
    renderStatus(await wifiRequest('status'));
    if (current() && !wifiSharing) renderInterfaces(await wifiRequest('interfaces'));
  });
}
