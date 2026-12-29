'use strict';

let wifiRole = 'off';
let wifiPeerList = [];
let wifiProviderStatus = null;
let wifiPanelVersion = 0;
let wifiBgTimer, wifiSyncRevision = 0;
let wifiLastSyncAt = 0;
let wifiSyncedOnce = false;
let wifiLastKey = '';
let wifiSavedLimit = 1024;
let stopWifiRefresh = () => {};

function wifiErrorMessage(value, command) {
  const code = value.startsWith('error:') ? value.slice(6) : '';
  if (code === 'pin') return 'PINコードが一致しません。提供側の画面に表示されている6桁の数字を確認してください。';
  if (code === 'timeout') return '相手端末から応答がありません。同じWi-Fi（またはTailscale）への接続と、TCP 45762の許可を確認してください。';
  if (code === 'refused') return '接続が拒否されました。提供側で「提供を開始」しているか確認してください。';
  if (code === 'version') return 'Nagiの版が一致していません。両端末を同じ版のNagiに更新してください。';
  if (code === 'self') return '自分自身のアドレスには接続できません。相手端末のアドレスを入力してください。';
  if (code === 'limit') return '同時に接続できる提供側は最大4台です。';
  if (code === 'route') return 'Tailscaleの経路を確認できませんでした。両端末でTailscaleに接続し、NagiをVPN対象に含めてください。';
  if (command === 'code' || command === 'regen' || command === 'kick') return '提供状態を確認してください。';
  if (command.startsWith('add ')) {
    return command.startsWith('add ts:')
      ? '接続できません。両端末のTailscale接続、アクセス制御、IPアドレス、PINを確認してください。'
      : '接続できません。同じLANか、IPアドレスと6桁のPINを確認してください。';
  }
  return '共有できません。ネットワークと設定を確認してください。';
}

async function wifiRequest(command) {
  const { value } = await call('wifi', { command });
  if (typeof value !== 'string' || value === 'error' || value.startsWith('error:')) {
    throw new Error(wifiErrorMessage(typeof value === 'string' ? value : 'error', command));
  }
  return value;
}

function parseWifiJson(raw, fallback) {
  if (!raw || raw === 'off') return fallback;
  try { return JSON.parse(raw); }
  catch (_) { return fallback; }
}

function formatWifiClock(ts) {
  if (!ts) return '';
  const d = new Date(ts);
  const pad = n => String(n).padStart(2, '0');
  return pad(d.getHours()) + ':' + pad(d.getMinutes()) + ':' + pad(d.getSeconds());
}

function wifiPeerName(peer) {
  if (!peer) return '提供側端末';
  const info = peer.info || {};
  return (info.name && info.name.trim()) || peer.ip || (peer.host || '').replace(/^ts:/, '') || '提供側端末';
}

function wifiHostPeerName(st) {
  if (!st) return 'ホスト端末';
  const name = st.peer && st.peer.name && st.peer.name.trim();
  return name || st.peerIp || 'ホスト端末';
}

function wifiPeerCounts() {
  let connected = 0, reconnecting = 0, disconnected = 0, computing = 0;
  const connectedPeers = [];
  for (const p of wifiPeerList) {
    if (p.state === 'connected') {
      connected++;
      connectedPeers.push(p);
      if (p.computing) computing++;
    } else if (p.state === 'reconnecting') {
      reconnecting++;
    } else {
      disconnected++;
    }
  }
  return { total: wifiPeerList.length, connected, reconnecting, disconnected, computing, connectedPeers };
}

function wifiSummary() {
  if (wifiProviderStatus && wifiProviderStatus.active) {
    const hostName = wifiHostPeerName(wifiProviderStatus);
    const peerIp = wifiProviderStatus.peerIp || '';
    if (wifiProviderStatus.computing) {
      return {
        state: 'computing',
        active: true,
        role: 'provider',
        homeText: '計算協力中 · ' + hostName,
        headerText: '提供側 · 計算協力中（' + hostName + '）',
        settingsText: '計算中 · ' + hostName,
        stripTitle: '計算を実行中',
        stripDetail: hostName + (peerIp && peerIp !== hostName ? '（' + peerIp + '）' : ''),
      };
    }
    if (wifiProviderStatus.connected) {
      return {
        state: 'connected',
        active: true,
        role: 'provider',
        homeText: '接続中 · ホスト（' + hostName + '）',
        headerText: '提供側 · 接続中（' + hostName + '）',
        settingsText: '接続中 · ' + hostName,
        stripTitle: 'ホスト接続中',
        stripDetail: hostName + (peerIp && peerIp !== hostName ? '（' + peerIp + '）' : ''),
      };
    }
    return {
      state: 'waiting',
      active: true,
      role: 'provider',
      homeText: '提供待機中 · 未接続',
      headerText: '提供待機中（未接続）',
      settingsText: '未接続（待機中）',
      stripTitle: '提供待機中（未接続）',
      stripDetail: 'ホスト側でPINを入力すると接続します',
    };
  }

  const c = wifiPeerCounts();
  if (c.total > 0) {
    const first = c.connectedPeers[0];
    const firstName = first ? wifiPeerName(first) : '';
    const rtt = first && Number.isFinite(Number(first.rttMs)) ? ' · ' + first.rttMs + ' ms' : '';
    if (c.computing > 0) {
      const target = c.connected === 1 ? firstName : c.computing + '/' + c.connected + '台';
      return {
        state: 'computing',
        active: true,
        role: 'host',
        homeText: '分散計算中 · ' + target,
        headerText: '分散計算中（' + target + '）',
        settingsText: '計算中 · ' + target,
        stripTitle: '分散計算中',
        stripDetail: c.connected === 1 ? firstName + rtt : c.computing + '/' + c.connected + '台が処理中',
      };
    }
    if (c.connected > 0) {
      const partial = c.reconnecting > 0 || c.disconnected > 0;
      if (partial) {
        return {
          state: 'reconnecting',
          active: true,
          role: 'host',
          homeText: '接続中 ' + c.connected + '/' + c.total + '台（一部切断）',
          headerText: '接続中 ' + c.connected + '/' + c.total + '台（一部切断）',
          settingsText: '一部切断 ' + c.connected + '/' + c.total + '台',
          stripTitle: '一部切断（' + c.connected + '/' + c.total + '台接続中）',
          stripDetail: '切断された端末を確認してください',
        };
      }
      const target = c.connected === 1 ? firstName : '提供側 ' + c.connected + '台';
      return {
        state: 'connected',
        active: true,
        role: 'host',
        homeText: '接続中 · ' + target + (c.connected === 1 ? rtt : ''),
        headerText: '接続中 · ' + target,
        settingsText: '接続中 · ' + target,
        stripTitle: c.connected === 1 ? '接続中' : '接続中（' + c.connected + '台）',
        stripDetail: c.connected === 1 ? firstName + rtt : firstName + ' ほか' + (c.connected - 1) + '台',
      };
    }
    if (c.reconnecting > 0) {
      return {
        state: 'reconnecting',
        active: true,
        role: 'host',
        homeText: '再接続中…（応答待ち）',
        headerText: 'ホスト · 再接続中…',
        settingsText: '再接続中…',
        stripTitle: '再接続中…',
        stripDetail: '提供側との通信回復を待っています',
      };
    }
    return {
      state: 'disconnected',
      active: true,
      role: 'host',
      homeText: '切断 · 接続が切れました',
      headerText: 'ホスト · 切断',
      settingsText: '切断',
      stripTitle: '接続が切れました',
      stripDetail: 'この端末のみで動作中 · 再接続してください',
    };
  }

  return {
    state: 'off',
    active: false,
    role: 'off',
    homeText: '分散オフ · この端末で生成',
    headerText: '',
    settingsText: 'オフ',
    stripTitle: '',
    stripDetail: '',
  };
}

function wifiStateClass() {
  return 'is-' + wifiSummary().state;
}

function wifiMode(fallback) {
  const s = wifiSummary();
  return s.active ? s.headerText : fallback;
}

function wifiLabels() {
  const s = wifiSummary();
  const stateCls = 'is-' + s.state;

  const label = $('wifiLabel');
  if (label) {
    label.textContent = s.settingsText;
    label.className = 'wifiStatusTag ' + stateCls;
  }

  const homeLabel = $('wifiHome');
  if (homeLabel) homeLabel.textContent = s.homeText;
  const homeBtn = $('wifiHomeBtn');
  if (homeBtn) {
    homeBtn.className = 'wifiPill ' + stateCls;
    homeBtn.setAttribute('aria-label', 'Wi-Fi・Tailscaleの接続状態: ' + s.homeText);
  }

  const strip = $('wifiStrip');
  if (strip) {
    strip.hidden = !s.active;
    strip.className = 'wifiStrip ' + stateCls;
    const stTitle = $('wifiStripTitle');
    const stDetail = $('wifiStripDetail');
    if (stTitle) stTitle.textContent = s.stripTitle;
    if (stDetail) stDetail.textContent = s.stripDetail;
    const actionEl = strip.querySelector('.wifiStripAction');
    if (actionEl) {
      actionEl.textContent = (s.state === 'connected' || s.state === 'computing') ? '詳細 ›' : '確認 ›';
    }
    strip.setAttribute('aria-label', 'Wi-Fi・Tailscaleの接続状態: ' + s.stripTitle + (s.stripDetail ? ' ' + s.stripDetail : ''));
  }

  if (state && !inMenu()) drawHeader();
}

function notifyWifiTransition() {
  const s = wifiSummary();
  const key = s.role + ':' + s.state + ':' +
    (s.role === 'provider' ? wifiHostPeerName(wifiProviderStatus) : wifiPeerCounts().connected);
  const prev = wifiLastKey;
  wifiLastKey = key;
  if (!wifiSyncedOnce) {
    wifiSyncedOnce = true;
    return;
  }
  if (!prev || prev === key || $('wifiPanel')) return;
  const prevParts = prev.split(':');
  const prevRole = prevParts[0];
  const prevState = prevParts[1];
  if (s.role === 'provider') {
    if (prevState === 'waiting' && (s.state === 'connected' || s.state === 'computing')) {
      toast(wifiHostPeerName(wifiProviderStatus) + ' と接続しました');
    } else if ((prevState === 'connected' || prevState === 'computing') && s.state === 'waiting') {
      toast('ホスト端末との接続が切れました');
    }
  } else if (s.role === 'host' && prevRole === 'host') {
    if (prevState !== 'disconnected' && s.state === 'disconnected') {
      toast('提供側との接続が切れました');
    } else if ((prevState === 'reconnecting' || prevState === 'disconnected') && s.state === 'connected') {
      toast('提供側に再接続しました');
    }
  }
}

function scheduleWifiBg() {
  clearTimeout(wifiBgTimer);
  if (document.hidden || $('wifiPanel')) return;
  const active = (wifiProviderStatus && wifiProviderStatus.active) || wifiPeerList.length > 0;
  if (active) wifiBgTimer = setTimeout(() => syncWifiState(), 2500);
}

async function syncWifiState() {
  clearTimeout(wifiBgTimer);
  if (document.hidden || $('wifiPanel')) return;
  const request = ++wifiSyncRevision;
  const startVer = wifiPanelVersion;
  try {
    const [peersRaw, statusRaw] = await Promise.all([wifiRequest('peers'), wifiRequest('status')]);
    if (request !== wifiSyncRevision || wifiPanelVersion !== startVer || $('wifiPanel')) return;
    wifiPeerList = parseWifiJson(peersRaw, []);
    if (!Array.isArray(wifiPeerList)) wifiPeerList = [];
    const st = parseWifiJson(statusRaw, null);
    wifiProviderStatus = st && st.active ? st : null;
    wifiLastSyncAt = Date.now();
    if (wifiProviderStatus) wifiRole = 'provider';
    else if (wifiPeerList.length > 0) wifiRole = 'host';
    else if (wifiRole !== 'off') wifiRole = 'off';
    wifiLabels();
    notifyWifiTransition();
  } catch (_) {
    // Keep existing badge text if a background poll fails transiently.
  } finally {
    if (request === wifiSyncRevision) scheduleWifiBg();
  }
}

document.addEventListener('visibilitychange', () => {
  if (document.hidden) clearTimeout(wifiBgTimer);
  else if (!$('wifiPanel')) syncWifiState();
});
let triggerWifiPanelRefresh = null;
window.syncWifiBackground = () => {
  if ($('wifiPanel') && triggerWifiPanelRefresh) triggerWifiPanelRefresh();
  else syncWifiState();
};

function formatPinDisplay(pin) {
  const digits = String(pin || '').replace(/[^0-9]/g, '');
  if (digits.length === 6) return digits.slice(0, 3) + '-' + digits.slice(3);
  return digits || '------';
}

function normalizeAsciiDigits(text) {
  return String(text || '')
    .replace(/[０-９]/g, ch => String.fromCharCode(ch.charCodeAt(0) - 0xfee0))
    .replace(/[‐‑‒–—−ー]/g, '-')
    .replace(/[\u3000\s]+/g, ' ')
    .trim();
}

function splitPastedPair(text) {
  const cleaned = normalizeAsciiDigits(text);
  let m = cleaned.match(/^((?:ts:)?[0-9a-f:.]{2,48})\s*\/\s*([0-9][0-9 -]{4,9}[0-9])$/i);
  if (!m) m = cleaned.match(/^((?:ts:)?[0-9a-f:.]{2,48})\s+([0-9]{3}-?[0-9]{3})$/i);
  if (!m) return null;
  const pin = m[2].replace(/[^0-9]/g, '');
  if (pin.length !== 6) return null;
  return { host: m[1].toLowerCase(), pin: formatPinDisplay(pin) };
}

function formatGiB(mib) {
  const n = Number(mib);
  if (!Number.isFinite(n) || n <= 0) return '';
  return (n / 1024).toFixed(1) + ' GiB';
}

function formatRamText(availMiB, totalMiB) {
  const a = formatGiB(availMiB);
  const t = formatGiB(totalMiB);
  if (a && t) return '空き ' + a + ' / 合計 ' + t;
  if (t) return '合計 ' + t;
  if (a) return '空き ' + a;
  return '取得できません';
}

function appendGridRow(grid, label, value) {
  const dt = document.createElement('dt');
  dt.textContent = label;
  const dd = document.createElement('dd');
  dd.textContent = value || '取得できません';
  grid.appendChild(dt);
  grid.appendChild(dd);
}

function setBanner(el, kind, stateLabel, title, detail, meta) {
  if (!el) return;
  el.className = 'wifiBanner is-' + kind;
  el.textContent = '';
  const dot = document.createElement('i');
  dot.className = 'wifiDot';
  dot.setAttribute('aria-hidden', 'true');
  el.appendChild(dot);
  const box = document.createElement('div');
  box.className = 'wifiBannerBody';
  const top = document.createElement('div');
  top.className = 'wifiBannerTop';
  if (stateLabel) {
    const tag = document.createElement('span');
    tag.className = 'wifiBannerState';
    tag.textContent = stateLabel;
    top.appendChild(tag);
  }
  const strong = document.createElement('strong');
  strong.textContent = title;
  top.appendChild(strong);
  box.appendChild(top);
  if (detail) {
    const span = document.createElement('span');
    span.className = 'wifiBannerDetail';
    span.textContent = detail;
    box.appendChild(span);
  }
  if (meta) {
    const m = document.createElement('span');
    m.className = 'wifiBannerMeta';
    m.textContent = meta;
    box.appendChild(m);
  }
  el.appendChild(box);
}

function showWifi() {
  clearTimeout(wifiBgTimer);
  const fromSettings = mode === 'settings';
  const version = ++wifiPanelVersion;
  parkStudio();
  sheet('wifi', 'Wi-Fi・Tailscale', `
    <div id="wifiPanel" class="scroll">
      <div class="wifiRoles" role="group" aria-label="この端末の役割">
        <button type="button" data-wifi-role="off" aria-pressed="true">オフ</button>
        <button type="button" data-wifi-role="host" aria-pressed="false"><i class="wifiRoleDot" id="wifiHostRoleDot" aria-hidden="true"></i>ホスト側</button>
        <button type="button" data-wifi-role="provider" aria-pressed="false"><i class="wifiRoleDot" id="wifiProviderRoleDot" aria-hidden="true"></i>リソース提供側</button>
      </div>

      <section id="wifiOffView">
        <div id="wifiOffBanner" class="wifiBanner is-off" role="status"></div>
        <section class="ramCard">
          <h3>役割を選択してください</h3>
          <div class="wifiRoleDesc">
            <div>
              <b>ホスト側（生成する端末）</b>
              <p class="hint">他の端末のCPU・GPU・メモリを借りて会話や画像を生成します。</p>
            </div>
            <div>
              <b>リソース提供側（計算を貸す端末）</b>
              <p class="hint">6桁のPINを表示し、ホスト側からの計算リクエストを処理します。</p>
            </div>
          </div>
          <p class="hint">通信は暗号化されますが、信頼できる端末同士だけで使ってください。オフのときはこの端末だけで生成します。</p>
        </section>
      </section>

      <section id="wifiHostView" hidden>
        <div id="wifiHostBanner" class="wifiBanner is-idle" role="status"></div>

        <div id="wifiPeerCards"></div>

        <section class="ramCard" id="wifiDiscovery">
          <div class="wifiCardHead">
            <h3>同じLANで見つかった端末</h3>
            <button type="button" class="line wifiSmallBtn" id="wifiDiscoverBtn">再検索</button>
          </div>
          <div id="wifiDiscoveryList"></div>
          <p class="hint" id="wifiDiscoveryHint">検索中…</p>
        </section>

        <section class="ramCard" id="wifiConnectCard">
          <h3>提供側に接続</h3>
          <p class="hint">提供側で「リソース提供側」→「提供を開始」を選ぶと、IPアドレスと6桁のPINが表示されます（最大4台）。</p>
          <label>相手のIPアドレス
            <input id="wifiHostIp" type="text" maxlength="52" autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="例: 192.168.0.9 または ts:100.x.y.z">
          </label>
          <label>6桁のPINコード
            <input id="wifiPinInput" type="text" inputmode="numeric" maxlength="12" autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="例: 482-915">
          </label>
          <p class="hint">「192.168.0.9/482915」のようにまとめて貼り付けると自動で分かれます。Tailscale経由は「ts:」を付けてください。</p>
          <button type="button" class="primary" id="wifiAdd">接続する</button>
          <button type="button" class="line spaced" id="wifiClear" hidden>すべて切断</button>
        </section>
        <p class="hint">接続先の変更は次の生成から有効です。対象は読み取り専用の重みを使う一部の行列計算で、切断時は残りの端末で続けます。</p>
      </section>

      <section id="wifiProviderView" hidden>
        <div id="wifiProviderSetup">
          <div id="wifiProviderSetupBanner" class="wifiBanner is-idle" role="status"></div>
          <section class="ramCard">
            <h3>計算とメモリを提供</h3>
            <label>共有するネットワーク<select id="wifiNetwork">
              <option value="lan">Wi-Fi（LAN）</option>
              <option value="ts">Tailscale</option>
            </select></label>
            <p class="hint" id="wifiNetworkHint"></p>
            <label>この端末のIPアドレス<select id="wifiIp"></select></label>
            <label>提供する機器<select id="wifiCompute">
              <option value="auto">CPUと対応GPUを自動で使う</option>
              <option value="cpu">CPUのみ</option>
            </select></label>
            <label>重み用のメモリ上限（RAMとGPUの合計）<select id="wifiLimit">
              ${[64,128,256,512,1024,2048,4096,8192,16384].map(n =>
                '<option value="' + n + '"' + (n === wifiSavedLimit ? ' selected' : '') + '>' +
                (n >= 1024 ? n + ' MiB（' + (n / 1024) + ' GiB）' : n + ' MiB') + '</option>').join('')}
            </select></label>
            <p class="hint">計算用の一時メモリは別に必要です。GPUが使えない場合はCPUで分担します。</p>
            <details class="wifiAdvanced">
              <summary>詳細設定（接続元IPを限定）</summary>
              <label>許可するホストのIPアドレス（任意）
                <input id="wifiAllow" type="text" maxlength="45" autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="1台に限定する場合に入力">
              </label>
              <p class="hint">空欄にすると、このネットワーク経由で接続でき、6桁のPINを知るホスト端末が接続できます。</p>
            </details>
            <button type="button" class="primary" id="wifiStart" disabled>提供を開始</button>
          </section>
        </div>

        <div id="wifiProviderLive" hidden>
          <div id="wifiProviderBanner" class="wifiBanner is-waiting" role="status"></div>

          <section class="ramCard wifiDeviceCard is-connected" id="wifiHostCard" hidden>
            <div class="wifiCardHead">
              <div>
                <h3 id="wifiHostName">ホスト端末</h3>
                <span class="wifiIpBadge" id="wifiHostPeerIp"></span>
              </div>
              <span class="wifiBadge is-connected" id="wifiHostBadge">接続中</span>
            </div>
            <dl class="wifiDeviceGrid" id="wifiHostGrid"></dl>
            <button type="button" class="line spaced" id="wifiKick">ホストを切断</button>
          </section>

          <section class="ramCard wifiPinCard" id="wifiPinCard">
            <h3 id="wifiPinHeading">接続情報（ホスト側に入力）</h3>
            <p id="wifiAddress"></p>
            <div class="wifiPinBox">
              <span class="wifiPinLabel">6桁PIN</span>
              <output id="wifiPinValue" class="wifiPinValue" tabindex="0">------</output>
            </div>
            <p class="wifiWarn" id="wifiPinRotated" hidden>誤入力が続いたためPINを自動更新しました。新しいPINをホスト側に入力してください。</p>
            <div class="wifiActions">
              <button type="button" class="line" id="wifiCopy">アドレスとPINをコピー</button>
              <button type="button" class="line" id="wifiRegen">PINを更新</button>
            </div>
            <p class="hint">提供中はこのアプリを開いておいてください。提供を停止するとPINは無効になります。</p>
          </section>

          <section class="ramCard">
            <h3>リソース使用状況</h3>
            <progress class="wifiBar" id="wifiUsageBar" max="100" value="0"></progress>
            <p id="wifiUsage" role="status"></p>
            <button type="button" class="line spaced" id="wifiStop">提供を停止</button>
          </section>
        </div>
      </section>
    </div>`, false, fromSettings ? 'cancel' : '');

  const root = $('wifiPanel');
  const current = () => root === $('wifiPanel') && version === wifiPanelVersion;
  // A native operation may finish after this sheet has been closed or reopened.
  // Never apply its result to another sheet or run its follow-up actions there.
  async function panelRequest(command) {
    const value = await wifiRequest(command);
    if (!current()) throw new Error('接続画面が閉じられました。');
    return value;
  }
  let timer, pending = false, revision = 0, discovering = false;
  let renderedPeers = '';
  let endpoints = [], discoveredItems = [], rendered = '', activeHost = '', activeCode = '';
  const selected = { lan: '', ts: '' };
  const network = () => $('wifiNetwork').value;
  const isTail = host => host.startsWith('ts:');
  const address = host => host.replace(/^ts:/, '');
  const describe = host => (isTail(host) ? 'Tailscale ' : 'LAN ') + address(host);

  setBanner(
    $('wifiOffBanner'),
    'off',
    '分散オフ',
    '未接続（この端末のみで生成）',
    '上の「ホスト側」または「リソース提供側」を選ぶと、別の端末と接続できます。',
  );
  setBanner(
    $('wifiProviderSetupBanner'),
    'idle',
    '未接続',
    '提供は停止中です',
    '下の「提供を開始」を押すと、ホスト側に入力するIPアドレスと6桁のPINが表示されます。',
  );

  function updateRoleDots() {
    const hostDot = $('wifiHostRoleDot');
    const provDot = $('wifiProviderRoleDot');
    if (hostDot) {
      const c = wifiPeerCounts();
      const cls = c.total === 0
        ? ''
        : c.computing > 0
          ? 'is-computing'
          : c.connected > 0
            ? (c.reconnecting > 0 || c.disconnected > 0 ? 'is-reconnecting' : 'is-connected')
            : c.reconnecting > 0
              ? 'is-reconnecting'
              : 'is-disconnected';
      hostDot.className = 'wifiRoleDot' + (cls ? ' ' + cls : '');
    }
    if (provDot) {
      const cls = !wifiProviderStatus
        ? ''
        : wifiProviderStatus.computing
          ? 'is-computing'
          : wifiProviderStatus.connected
            ? 'is-connected'
            : 'is-waiting';
      provDot.className = 'wifiRoleDot' + (cls ? ' ' + cls : '');
    }
  }

  function updateRoleButtons() {
    root.querySelectorAll('[data-wifi-role]').forEach(btn => {
      btn.setAttribute('aria-pressed', btn.dataset.wifiRole === wifiRole ? 'true' : 'false');
    });
    $('wifiOffView').hidden = wifiRole !== 'off';
    $('wifiHostView').hidden = wifiRole !== 'host';
    $('wifiProviderView').hidden = wifiRole !== 'provider';
    updateRoleDots();
  }

  function renderDiscoveryItems() {
    const list = $('wifiDiscoveryList');
    if (!list) return;
    list.textContent = '';
    for (const item of discoveredItems) {
      const row = document.createElement('div');
      row.className = 'wifiDiscoveryItem';
      const info = document.createElement('div');
      const b = document.createElement('b');
      b.textContent = item.name || item.os || 'Nagi';
      const small = document.createElement('small');
      small.textContent = item.ip + (item.os ? ' · ' + item.os : '');
      info.appendChild(b);
      info.appendChild(small);
      const already = wifiPeerList.find(p =>
        (p.ip === item.ip || address(p.host || '') === item.ip) && p.state === 'connected');
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'line wifiSmallBtn';
      if (already) {
        btn.textContent = '接続済み';
        btn.disabled = true;
      } else {
        btn.textContent = '選択';
        btn.onclick = () => {
          $('wifiHostIp').value = item.ip || '';
          $('wifiPinInput').focus();
        };
      }
      row.appendChild(info);
      row.appendChild(btn);
      list.appendChild(row);
    }
  }

  function renderPeers(raw) {
    if (!current()) return;
    const list = parseWifiJson(raw, []);
    wifiPeerList = Array.isArray(list) ? list : [];
    wifiLastSyncAt = Date.now();
    wifiLabels();
    updateRoleDots();
    const counts = wifiPeerCounts();
    const checked = formatWifiClock(wifiLastSyncAt);
    const connectedNames = counts.connectedPeers.map(wifiPeerName);

    if (counts.computing > 0) {
      const summary = connectedNames.length ? connectedNames.join('・') : '提供側端末';
      setBanner(
        $('wifiHostBanner'),
        'computing',
        '計算中',
        '提供側 ' + counts.connected + '台と接続中 · ' + counts.computing + '台で計算を実行中',
        summary + ' がリアルタイムで計算を分担しています。',
        checked ? '疎通確認 OK · 最終確認 ' + checked + '（2秒ごとに更新）' : '',
      );
    } else if (counts.connected > 0) {
      const partial = counts.reconnecting > 0 || counts.disconnected > 0;
      if (partial) {
        const parts = ['接続中 ' + counts.connected + '台'];
        if (counts.reconnecting > 0) parts.push('再接続中 ' + counts.reconnecting + '台');
        if (counts.disconnected > 0) parts.push('切断 ' + counts.disconnected + '台');
        setBanner(
          $('wifiHostBanner'),
          'reconnecting',
          '一部切断',
          '提供側 ' + counts.connected + '台と接続中（全' + counts.total + '台中）',
          parts.join(' / ') + '。切断された端末は下のカードから再接続または削除できます。',
          checked ? '最終確認 ' + checked + '（2秒ごとに更新）' : '',
        );
      } else {
        const first = counts.connectedPeers[0];
        const title = counts.connected === 1
          ? '提供側 1台と接続中 · ' + connectedNames[0]
          : '提供側 ' + counts.connected + '台と接続中';
        const detail = counts.connected === 1
          ? '通信が確立されています（応答 ' + (first.rttMs || 0) + ' ms）。次の生成から自動で計算を分散します。'
          : connectedNames.join('・') + ' と通信が確立されています。次の生成から自動で分散します。';
        setBanner(
          $('wifiHostBanner'),
          'connected',
          '接続中',
          title,
          detail,
          checked ? '疎通確認 OK · 最終確認 ' + checked + '（2秒ごとに更新）' : '',
        );
      }
    } else if (counts.reconnecting > 0) {
      setBanner(
        $('wifiHostBanner'),
        'reconnecting',
        '再接続中',
        '提供側と再接続中…',
        '通信が一時的に途切れました。自動で復帰を試みています。',
        checked ? '最終確認 ' + checked : '',
      );
    } else if (counts.total > 0) {
      setBanner(
        $('wifiHostBanner'),
        'disconnected',
        '切断',
        '提供側との接続が切れました',
        '現在は分散オフ（この端末のみ）で動作します。下のカードから「再接続の準備」または「削除」を選んでください。',
        checked ? '最終確認 ' + checked : '',
      );
    } else {
      setBanner(
        $('wifiHostBanner'),
        'idle',
        '未接続',
        'まだ提供側と接続していません',
        '下のLAN検索結果から選ぶか、相手のIPアドレスと6桁PINを入力して接続してください。',
      );
    }

    // Preserve keyboard focus and avoid rebuilding identical cards every poll.
    if (raw === renderedPeers) return;
    renderedPeers = raw;
    const container = $('wifiPeerCards');
    container.textContent = '';
    for (const peer of wifiPeerList) {
      const info = peer.info || {};
      const peerState = peer.state === 'connected'
        ? (peer.computing ? 'computing' : 'connected')
        : peer.state === 'reconnecting'
          ? 'reconnecting'
          : 'disconnected';
      const card = document.createElement('section');
      card.className = 'ramCard wifiDeviceCard is-' + peerState;

      const head = document.createElement('div');
      head.className = 'wifiCardHead';
      const titleBox = document.createElement('div');
      const title = document.createElement('h3');
      title.textContent = info.name || peer.host || '提供側端末';
      const ipTag = document.createElement('span');
      ipTag.className = 'wifiIpBadge';
      ipTag.textContent = (peer.tail ? 'Tailscale ' : 'LAN ') + (peer.ip || address(peer.host || ''));
      titleBox.appendChild(title);
      titleBox.appendChild(ipTag);
      head.appendChild(titleBox);

      const badge = document.createElement('span');
      badge.className = 'wifiBadge is-' + peerState;
      if (peer.state === 'connected') {
        badge.textContent = (peer.computing ? '計算中' : '接続中') + ' · ' + (peer.rttMs || 0) + ' ms';
      } else if (peer.state === 'reconnecting') {
        badge.textContent = '再接続中…';
      } else {
        badge.textContent = '切断';
      }
      head.appendChild(badge);
      card.appendChild(head);

      const grid = document.createElement('dl');
      grid.className = 'wifiDeviceGrid';
      appendGridRow(grid, 'OS', info.os || '取得できません');
      const threads = peer.threads || info.threads || 0;
      appendGridRow(grid, 'CPU', (info.cpu || '取得できません') + (threads ? '（最大' + threads + 'スレッド）' : ''));
      appendGridRow(grid, 'GPU', info.gpu || 'なし / CPUのみ');
      appendGridRow(grid, '空きメモリ', formatRamText(info.ramAvail, info.ramTotal));
      const modeText = (peer.compute || info.compute) === 'cpu' ? 'CPUのみ' : 'CPU＋対応GPU';
      const limit = peer.limit || info.limit || 0;
      appendGridRow(grid, '提供モード', modeText + (limit ? ' · 上限 ' + limit + ' MiB' : ''));
      appendGridRow(grid, '使用状況', (peer.used || 0) + ' / ' + limit + ' MiB' +
        (peer.gpuUsed ? '（GPU保持 ' + peer.gpuUsed + ' MiB）' : '') +
        ' · 計算 ' + (peer.products || 0) + '回');
      card.appendChild(grid);

      if (peer.state === 'disconnected') {
        const actions = document.createElement('div');
        actions.className = 'wifiActions spaced';
        const retryBtn = document.createElement('button');
        retryBtn.type = 'button';
        retryBtn.className = 'line';
        retryBtn.textContent = '再接続の準備';
        retryBtn.onclick = () => {
          $('wifiHostIp').value = peer.host || peer.ip || '';
          $('wifiPinInput').value = '';
          $('wifiConnectCard').scrollIntoView({ block: 'nearest' });
          $('wifiPinInput').focus();
          toast('IPを入力しました。提供側の6桁PINを入力してください');
        };
        const rmBtn = document.createElement('button');
        rmBtn.type = 'button';
        rmBtn.className = 'line';
        rmBtn.textContent = '削除';
        rmBtn.onclick = () => run(async () => {
          renderPeers(await panelRequest('remove ' + peer.host));
        });
        actions.appendChild(retryBtn);
        actions.appendChild(rmBtn);
        card.appendChild(actions);
      } else {
        const rmBtn = document.createElement('button');
        rmBtn.type = 'button';
        rmBtn.className = 'line spaced';
        rmBtn.textContent = '切断';
        rmBtn.onclick = () => run(async () => {
          renderPeers(await panelRequest('remove ' + peer.host));
        });
        card.appendChild(rmBtn);
      }
      container.appendChild(card);
    }
    $('wifiClear').hidden = wifiPeerList.length === 0;
    if (discoveredItems.length) renderDiscoveryItems();
  }

  function renderProviderStatus(raw) {
    if (!current()) return;
    const st = parseWifiJson(raw, null);
    wifiProviderStatus = st && st.active ? st : null;
    wifiLastSyncAt = Date.now();
    wifiLabels();
    updateRoleDots();
    const sharing = !!wifiProviderStatus;
    $('wifiProviderSetup').hidden = sharing;
    $('wifiProviderLive').hidden = !sharing;
    if (!sharing) {
      activeHost = '';
      activeCode = '';
      $('wifiPinValue').textContent = '------';
      $('wifiHostCard').hidden = true;
      $('wifiPinRotated').hidden = true;
      return;
    }

    const host = wifiProviderStatus.host || '';
    activeHost = host;
    $('wifiNetwork').value = isTail(host) ? 'ts' : 'lan';
    selected[network()] = host;
    $('wifiCompute').value = wifiProviderStatus.compute === 'cpu' ? 'cpu' : 'auto';
    if (wifiProviderStatus.limit) $('wifiLimit').value = String(wifiProviderStatus.limit);
    $('wifiAllow').value = wifiProviderStatus.allowed || '';

    const checked = formatWifiClock(wifiLastSyncAt);
    const hostName = wifiHostPeerName(wifiProviderStatus);
    const peerIp = wifiProviderStatus.peerIp || '';
    const isConnected = !!wifiProviderStatus.connected;
    const isComputing = !!wifiProviderStatus.computing;

    if (isComputing) {
      setBanner(
        $('wifiProviderBanner'),
        'computing',
        '計算中',
        'ホストの計算を実行中 · ' + hostName,
        '接続元: ' + (peerIp || hostName) + ' · ホストの生成処理を分担しています。',
        checked ? '疎通確認 OK · 最終確認 ' + checked + '（2秒ごとに更新）' : '',
      );
    } else if (isConnected) {
      setBanner(
        $('wifiProviderBanner'),
        'connected',
        '接続中',
        hostName + ' と接続中',
        '接続元: ' + (peerIp || hostName) + ' · 通信が確立されています。ホスト側が生成を始めると自動で計算を分担します。',
        checked ? '疎通確認 OK · 最終確認 ' + checked + '（2秒ごとに更新）' : '',
      );
    } else {
      setBanner(
        $('wifiProviderBanner'),
        'waiting',
        '未接続 · 待機中',
        'ホストの接続を待機中',
        'まだどのホストとも接続していません。下のIPアドレスと6桁PINをホスト側のNagiに入力してください。',
        checked ? '待機中 · 最終確認 ' + checked + '（2秒ごとに更新）' : '',
      );
    }

    const pinCard = $('wifiPinCard');
    if (pinCard) pinCard.classList.toggle('is-secondary', isConnected);
    const pinHeading = $('wifiPinHeading');
    if (pinHeading) {
      pinHeading.textContent = isConnected
        ? '別のホストに切り替える場合の接続情報'
        : '接続情報（ホスト側に入力）';
    }

    $('wifiAddress').textContent = describe(host) + '\n' +
      (wifiProviderStatus.allowed ? '許可する接続元　' + wifiProviderStatus.allowed : '接続元IPの指定なし');
    $('wifiPinRotated').hidden = !wifiProviderStatus.pinRotated;

    const peer = wifiProviderStatus.peer;
    if (isConnected && peer) {
      const hostCard = $('wifiHostCard');
      hostCard.hidden = false;
      hostCard.className = 'ramCard wifiDeviceCard ' + (isComputing ? 'is-computing' : 'is-connected');
      $('wifiHostName').textContent = peer.name || 'ホスト端末';
      $('wifiHostPeerIp').textContent = peerIp;
      const badge = $('wifiHostBadge');
      if (badge) {
        badge.className = 'wifiBadge ' + (isComputing ? 'is-computing' : 'is-connected');
        badge.textContent = isComputing ? '計算中' : '接続中';
      }
      const grid = $('wifiHostGrid');
      grid.textContent = '';
      appendGridRow(grid, 'OS', peer.os || '取得できません');
      appendGridRow(grid, 'CPU', (peer.cpu || '取得できません') + (peer.threads ? '（最大' + peer.threads + 'スレッド）' : ''));
      appendGridRow(grid, 'GPU', peer.gpu || 'なし / CPUのみ');
      appendGridRow(grid, 'メモリ', formatRamText(peer.ramAvail, peer.ramTotal));
    } else {
      $('wifiHostCard').hidden = true;
    }

    const limit = wifiProviderStatus.limit || 1;
    const used = wifiProviderStatus.used || 0;
    const pct = Math.min(100, Math.round((used / limit) * 100));
    $('wifiUsageBar').value = pct;
    const cpu = wifiProviderStatus.compute === 'cpu' ? 'CPUのみ' : 'CPUと対応GPUを自動使用';
    const parallelism = Number(wifiProviderStatus.threads) ? '（CPU 最大' + wifiProviderStatus.threads + 'スレッド）' : '';
    $('wifiUsage').textContent = [
      '使用メモリ ' + used + ' / ' + limit + ' MiB（' + pct + '%）',
      cpu + parallelism,
      '計算回数 ' + (wifiProviderStatus.products || 0) + '回（GPU併用 ' + (wifiProviderStatus.gpuProducts || 0) + '回）',
      'GPUで保持中の重み ' + (wifiProviderStatus.gpuUsed || 0) + ' MiB',
    ].join('\n');
  }

  function applyCode(code) {
    if (!current() || !activeHost) return;
    if (!code.startsWith(activeHost + '/') || !/\/[0-9]{6}$/.test(code)) return;
    activeCode = code;
    const pin = code.slice(activeHost.length + 1);
    $('wifiPinValue').textContent = formatPinDisplay(pin);
  }

  function renderInterfaces(value) {
    if (!current()) return;
    if (value !== undefined) endpoints = value.split(' ').slice(1).filter(Boolean);
    const kind = network(), tail = kind === 'ts';
    const ips = endpoints.filter(ip => isTail(ip) === tail);
    const key = kind + ' ' + ips.join(' ');
    if (key === rendered) return;
    rendered = key;
    $('wifiNetworkHint').textContent = tail
      ? '別の回線でも使えます。全端末のTailscaleアプリで同じネットワーク（tailnet）に接続し、NagiをVPNの対象に含めてください。TCP 45762を許可してください。'
      : '信頼できる同じLANで使用します。Wi-Fiや有線LANのプライベートIPv4を選んでください。';
    const select = $('wifiIp');
    select.options.length = 0;
    if (!ips.length) {
      select.add(new Option(tail ? 'TailscaleのIPを検出できません' : 'LANのIPを検出できません', ''));
    } else {
      if ((!tail && ips.length > 1) || (selected[kind] && !ips.includes(selected[kind])))
        select.add(new Option('IPアドレスを選択', ''));
      for (const ip of ips) select.add(new Option(address(ip), ip));
      if (ips.includes(selected[kind])) select.value = selected[kind];
      if (select.value) selected[kind] = select.value;
    }
    $('wifiStart').disabled = !select.value;
  }

  async function runDiscover() {
    if (discovering || !current() || wifiRole !== 'host') return;
    discovering = true;
    const hint = $('wifiDiscoveryHint');
    const list = $('wifiDiscoveryList');
    hint.textContent = '同じLANの提供側を検索中…';
    try {
      const raw = await panelRequest('discover');
      if (!current()) return;
      const items = parseWifiJson(raw, []);
      discoveredItems = Array.isArray(items) ? items : [];
      list.textContent = '';
      if (!discoveredItems.length) {
        hint.textContent = '自動で見つかりませんでした。提供側で「提供を開始」しているか確認するか、下にIPアドレスを手動で入力してください。';
        return;
      }
      hint.textContent = discoveredItems.length + '台の端末が見つかりました。「選択」を押して6桁PINを入力してください。';
      renderDiscoveryItems();
    } catch (_) {
      discoveredItems = [];
      if (current()) hint.textContent = '自動検索できませんでした。下にIPアドレスを手動で入力してください。';
    } finally {
      discovering = false;
    }
  }

  function schedule() {
    clearTimeout(timer);
    if (!current() || document.hidden) return;
    let delay = 5000;
    if (wifiRole === 'provider' && wifiProviderStatus) delay = 2000;
    else if (wifiRole === 'host' && wifiPeerList.length > 0) delay = 2000;
    else if (wifiRole === 'provider' && !$('wifiIp').value) delay = 2500;
    else return;
    timer = setTimeout(refresh, delay);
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
      if (current()) schedule();
      else window.syncWifiBackground();
    }
  }

  async function refresh() {
    if (pending || !current() || document.hidden) return;
    const request = ++revision;
    const valid = () => current() && revision === request;
    try {
      if (wifiRole === 'provider') {
        const statusRaw = await panelRequest('status');
        if (!valid()) return;
        renderProviderStatus(statusRaw);
        if (wifiProviderStatus) {
          const code = await panelRequest('code');
          if (valid()) applyCode(code);
        } else {
          const ips = await panelRequest('interfaces');
          if (valid()) renderInterfaces(ips);
        }
      } else if (wifiRole === 'host') {
        const peersRaw = await panelRequest('peers');
        if (!valid()) return;
        renderPeers(peersRaw);
      }
    } catch (err) {
      if (valid()) report(err);
    } finally {
      if (valid()) schedule();
    }
  }

  function visibility() {
    if (document.hidden) clearTimeout(timer);
    else refresh();
  }
  document.addEventListener('visibilitychange', visibility);
  triggerWifiPanelRefresh = refresh;
  window.addEventListener('online', refresh);
  window.addEventListener('offline', refresh);
  stopWifiRefresh = () => {
    clearTimeout(timer);
    triggerWifiPanelRefresh = null;
    document.removeEventListener('visibilitychange', visibility);
    window.removeEventListener('online', refresh);
    window.removeEventListener('offline', refresh);
    stopWifiRefresh = () => {};
    wifiLastKey = wifiSummary().role + ':' + wifiSummary().state + ':' +
      (wifiSummary().role === 'provider' ? wifiHostPeerName(wifiProviderStatus) : wifiPeerCounts().connected);
    wifiSyncedOnce = true;
    // The caller removes the sheet synchronously, after this callback.
    // Until then scheduleWifiBg sees the old panel and skips the timer.
    Promise.resolve().then(scheduleWifiBg);
  };

  root.querySelectorAll('[data-wifi-role]').forEach(btn => {
    btn.onclick = () => {
      const target = btn.dataset.wifiRole;
      if (target === wifiRole) return;
      run(async () => {
        try {
          if (wifiProviderStatus && target !== 'provider') {
            renderProviderStatus(await panelRequest('stop'));
          }
          if (wifiPeerList.length > 0 && target !== 'host') {
            renderPeers(await panelRequest('clear'));
          }
          wifiRole = target;
          updateRoleButtons();
          if (target === 'provider' && !wifiProviderStatus) {
            rendered = '';
            renderInterfaces(await panelRequest('interfaces'));
          } else if (target === 'host') {
            renderPeers(await panelRequest('peers'));
            runDiscover();
          }
        } catch (err) {
          wifiRole = wifiProviderStatus ? 'provider' : wifiPeerList.length > 0 ? 'host' : 'off';
          updateRoleButtons();
          throw err;
        }
      });
    };
  });

  $('wifiNetwork').onchange = () => renderInterfaces();
  $('wifiLimit').onchange = () => {
    const val = Number($('wifiLimit').value);
    if (Number.isFinite(val) && val >= 64) wifiSavedLimit = val;
  };
  $('wifiIp').onchange = () => {
    selected[network()] = $('wifiIp').value;
    $('wifiStart').disabled = !$('wifiIp').value;
  };
  $('wifiStart').onclick = () => run(async () => {
    const host = $('wifiIp').value;
    if (!host || !endpoints.includes(host) || isTail(host) !== (network() === 'ts'))
      throw new Error('共有するIPアドレスを選んでください。');
    const limitVal = Number($('wifiLimit').value);
    if (Number.isFinite(limitVal) && limitVal >= 64) wifiSavedLimit = limitVal;
    const allowed = $('wifiAllow').value.trim();
    const args = ['start', host, $('wifiLimit').value, $('wifiCompute').value];
    if (allowed) {
      if (!/^[0-9a-f:.]+$/i.test(allowed) || allowed.includes(':') !== address(host).includes(':'))
        throw new Error('ホスト側のIPを同じ種類（IPv4またはIPv6）で1つ入力してください。');
      args.push(allowed);
    }
    renderProviderStatus(await panelRequest(args.join(' ')));
    if (wifiProviderStatus) applyCode(await panelRequest('code'));
    if (current()) root.scrollTop = 0;
  });
  $('wifiStop').onclick = () => run(async () => {
    renderProviderStatus(await panelRequest('stop'));
    if (current()) {
      rendered = '';
      renderInterfaces(await panelRequest('interfaces'));
    }
  });
  $('wifiRegen').onclick = () => run(async () => {
    const code = await panelRequest('regen');
    applyCode(code);
    $('wifiPinRotated').hidden = true;
    toast('PINを更新しました');
  });
  $('wifiKick').onclick = () => run(async () => {
    renderProviderStatus(await panelRequest('kick'));
    toast('ホストとの接続を解除しました');
  });

  async function copyCode(text) {
    try {
      if (Native.desktop) await navigator.clipboard.writeText(text);
      else await call('copy', { text, sensitive: true });
      if (current()) toast('アドレスとPINをコピーしました');
    } catch (_) {
      if (current()) toast('表示されているIPとPINを手動で入力してください');
    }
  }
  $('wifiCopy').onclick = () => run(async () => {
    const code = await panelRequest('code');
    applyCode(code);
    await copyCode(code);
  });
  $('wifiPinValue').onclick = () => {
    if (activeCode) copyCode(activeCode);
  };

  function handleSmartPaste(e) {
    const pasted = (e.clipboardData || window.clipboardData)?.getData('text') || '';
    const split = splitPastedPair(pasted);
    if (!split) return;
    e.preventDefault();
    $('wifiHostIp').value = split.host;
    $('wifiPinInput').value = split.pin;
  }
  $('wifiHostIp').addEventListener('paste', handleSmartPaste);
  $('wifiPinInput').addEventListener('paste', handleSmartPaste);
  $('wifiDiscoverBtn').onclick = () => runDiscover();

  $('wifiAdd').onclick = () => run(async () => {
    let host = normalizeAsciiDigits($('wifiHostIp').value).toLowerCase();
    let pinRaw = normalizeAsciiDigits($('wifiPinInput').value);
    const combined = splitPastedPair(host) || splitPastedPair(pinRaw);
    if (combined) {
      host = combined.host;
      pinRaw = combined.pin;
      $('wifiHostIp').value = host;
      $('wifiPinInput').value = pinRaw;
    }
    const pin = pinRaw.replace(/[ -]/g, '');
    if (!/^(?:(?:[0-9]{1,3}\.){3}[0-9]{1,3}|ts:[a-f0-9:.]{2,45})$/.test(host))
      throw new Error('IPアドレスを正しく入力してください（Tailscaleは「ts:」を付けてください）。');
    if (host.includes('.') && !host.includes(':', 3) &&
        address(host).split('.').some(n => !/^(0|[1-9][0-9]{0,2})$/.test(n) || Number(n) > 255))
      throw new Error('IPアドレスを正しく入力してください。');
    if (!/^[0-9]{6}$/.test(pin))
      throw new Error('6桁のPINコードを入力してください。');
    renderPeers(await panelRequest('add ' + host + '/' + pin));
    $('wifiPinInput').value = '';
    if (current()) root.scrollTop = 0;
    const added = wifiPeerList.find(p => p.host === host || p.ip === address(host));
    toast((added ? wifiPeerName(added) + ' と' : '') + '接続しました');
  });
  $('wifiClear').onclick = () => run(async () => {
    renderPeers(await panelRequest('clear'));
    toast('すべての接続を解除しました');
  });

  run(async () => {
    const [peersRaw, statusRaw] = await Promise.all([wifiRequest('peers'), wifiRequest('status')]);
    if (!current()) return;
    renderPeers(peersRaw);
    renderProviderStatus(statusRaw);
    wifiRole = wifiProviderStatus ? 'provider' : wifiPeerList.length ? 'host' : 'off';
    updateRoleButtons();
    if (wifiProviderStatus) applyCode(await panelRequest('code'));
    if (wifiRole === 'provider' && !wifiProviderStatus) {
      renderInterfaces(await panelRequest('interfaces'));
    } else if (wifiRole === 'host') {
      runDiscover();
    }
  });
}
