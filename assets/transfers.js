'use strict';

// The setup entry belongs to the 4B edition only. Refresh space and cached
// bytes immediately before showing the sheet, including after a failed fetch.
let setupInfo = null;
let transferInProgress = '';
let transferCancelled = false;
let transferResumed = false;
let discardOrigin = '';
const isFourEdition = () => !!(Native.setup4B && Native.setup4B());
const isBundled = (m) => m.builtin && !isFourEdition();
const missingSpace = (bytes) => Math.ceil(bytes / 1000000) + ' MB';

function setupRow() {
  if (!isFourEdition() || state.models.some((m) => m.preferred)) return '';
  const bytes = setupInfo && setupInfo.bytes;
  const total = setupInfo && setupInfo.total;
  const detail = bytes && bytes === total ? '取得済み · 確認して使う'
    : bytes ? '再開 · ' + size(bytes) + ' 取得済み'
    : '初回セットアップ · ' + (total ? size(total) : '約2.7 GB');
  return '<button data-act="four" class="startModel setupModel">' + glyph('chat') +
    '<span class="modelText"><strong>Qwen3.5 4B</strong><small>' + detail +
    '</small></span>' + icon(bytes === total && bytes ? 'check' : 'save') + '</button>';
}
async function refreshSetup() {
  const info = await call('storage');
  setupInfo = info.setup;
  if (inMenu()) drawStart();
}
async function openSetup() {
  locked = true;
  try {
    await refreshSetup();
    fourSetup();
  } finally { locked = false; }
}
function fourSetup(error) {
  const info = setupInfo || {total: 2740937888, bytes: 0, reserve: 64000000};
  const partial = info.bytes > 0;
  const remaining = Math.max(0, info.total - info.bytes);
  const needed = remaining + info.reserve;
  const low = info.free < needed;
  const done = remaining === 0;
  const title = done ? '確認して使う' : partial ? 'ダウンロードを再開' : 'ダウンロードして使う';
  const note = done ? '保存済みのデータを検証します。再ダウンロードは不要です。'
    : '初回だけ Hugging Face（Unsloth）から取得します。Wi-Fiの利用をおすすめします。';
  const space = typeof info.free === 'number' ? '<div class="transferStat"><span>端末の空き</span><b>' +
    modelSpace(info.free) + '</b></div>' : '';
  const ram = info.ram && info.ram < 5.5e9
    ? '<p class="hint">この端末のメモリは約' + size(info.ram) +
      'です。動作が重い場合は小型のGGUFをお試しください。</p>' : '';
  sheet('setup', 'Qwen3.5 4B',
    '<div class="scroll transferSheet stack">' +
    '<div class="transferCard"><div class="transferStat"><strong>GGUF · Q4_K_M</strong><b>' +
    size(info.total) + '</b></div>' +
    (partial ? '<progress aria-label="取得した割合" max="' + info.total + '" value="' + info.bytes + '"></progress>' : '') +
    (remaining && partial ? '<div class="transferStat"><span>残りの通信量' +
      '</span><b>' + modelSpace(remaining) + '</b></div>' : '') + space + '</div>' +
    (error ? '<p class="transferError" role="alert">' + esc(error) + '</p>' : '') +
    (low ? '<p class="transferError" role="alert">あと' + missingSpace(needed - info.free) +
      '以上の空きが必要です。</p>' + button('storage', 'layers', 'モデル管理を開く', '', 'line')
      : '<p class="hint">' + note + ' 端末間の分散がオフのときはこの端末で処理します。</p>') + ram +
    '<button class="primary" data-act="getFour"' + (low ? ' disabled' : '') + '>' + icon(done ? 'check' : 'save') +
    title + '</button>' + button('addChat','folder','手元のGGUFを登録','','line') +
    (partial ? button('discardFour','trash','一時データを削除','','discardLink') : '') + '</div>');
}
function confirmDiscard() {
  discardOrigin = mode;
  sheet('discard', '一時データを削除しますか？',
    '<div class="scroll stack"><p>Qwen3.5 4Bの取得済みデータ（' + modelSpace(setupInfo.bytes) +
    '）を削除します。次回は最初から取得します。登録済みモデルと会話は残ります。</p>' +
    button('discardYes','trash','削除する','','danger') + button('cancel','','キャンセル','','line') + '</div>');
}
function returnFromDiscard() {
  if (discardOrigin === 'storage') return showStorage();
  fourSetup();
}
async function discardFour() {
  locked = true;
  try {
    await call('discard4B');
    await refreshSetup();
  } finally { locked = false; }
  await returnFromDiscard();
  toast('一時データを削除しました');
}
function transferPanel(download) {
  return '<div class="transferCard" id="transferStatus"><div class="transferStat">' +
    '<strong id="transferStage" role="status">' + (download ? '準備中…' : 'コピー中…') +
    '</strong><b id="transferPercent"></b></div><progress id="transferBar" max="1" aria-label="進み具合"></progress>' +
    '<div id="transferBytes"></div></div>' +
    button('stopTransfer',download ? 'pause' : 'close',download ? '一時停止' : 'コピーを中止','','line spaced');
}
function startTransfer(download, title, resumed) {
  transferInProgress = download ? 'download' : 'copy';
  transferCancelled = false;
  transferResumed = !!resumed;
  locked = true;
  if (download || resumed) {
    const label = title || (download ? 'Qwen3.5 4B' : 'モデルをコピー中');
    const hint = download
      ? 'バックグラウンドでも取得を続けます。一時停止しても、あとから続きの取得ができます。'
      : 'バックグラウンドでもコピーを続けます。必要に応じて中止できます。';
    sheet('downloading', label,
      '<div class="scroll transferSheet">' + transferPanel(download) +
      '<p class="hint">' + hint + '</p></div>');
  } else {
    // Keep the header's cancel action available even on a short screen.
    panel.querySelectorAll('button:enabled:not([data-act="close"]),input:enabled').forEach((el) => {
      el.dataset.transferLock = '1';
      el.disabled = true;
    });
    const installBtn = $('install');
    if (installBtn) {
      installBtn.hidden = true;
      installBtn.insertAdjacentHTML('beforebegin', transferPanel(false));
    }
    const stopBtn = panel.querySelector('[data-act="stopTransfer"]');
    if (stopBtn) stopBtn.scrollIntoView({ block: 'nearest' });
  }
  const closeBtn = panel.querySelector('.panelHead [data-act="close"]');
  if (closeBtn) {
    closeBtn.setAttribute('aria-label', download ? '取得を一時停止' : 'コピーを中止');
  }
}
function resumeTransfer(info) {
  if (!info || transferInProgress) return;
  startTransfer(!!info.download, info.title || '', true);
  window.transferProgress(info.done || 0, info.total || 0, !!info.verifying);
}
window.transferFinished = (raw) => {
  if (!transferResumed) return;
  transferResumed = false;
  endTransfer();
  close();
  let v = {};
  try { v = JSON.parse(raw || '{}'); } catch (_) {}
  if (v.failure) {
    refreshSetup().catch(() => {});
    toast(v.failure);
  } else if (v.componentId) {
    if (v.componentState) state.componentState = v.componentState;
    toast('共有部品の取得が完了しました');
  } else if (v.models) {
    setupInfo = null;
    draw(v, false);
    toast('モデルの登録が完了しました');
  } else {
    call('menu').then((m) => draw(m, false)).catch(() => {});
  }
};
function stopTransfer() {
  if (!transferInProgress || transferCancelled) return;
  transferCancelled = true;
  if ($('transferStage')) {
    $('transferStage').textContent = transferInProgress === 'download' ? '一時停止しています…' : '中止しています…';
  }
  const stopBtn = panel.querySelector('[data-act="stopTransfer"]');
  if (stopBtn) stopBtn.disabled = true;
  Native.cancelTransfer();
}
function endTransfer() {
  if (transferInProgress === 'copy' && $('transferStatus') && $('install')) {
    $('transferStatus').remove();
    const stopBtn = panel.querySelector('[data-act="stopTransfer"]');
    if (stopBtn) stopBtn.remove();
    $('install').hidden = false;
    panel.querySelectorAll('[data-transfer-lock]').forEach((el) => {
      delete el.dataset.transferLock;
      el.disabled = false;
    });
  }
  const closeBtn = panel.querySelector('.panelHead [data-act="close"]');
  if (closeBtn) closeBtn.setAttribute('aria-label', '閉じる');
  locked = false;
  transferInProgress = '';
}
window.transferProgress = (done, total, verifying) => {
  if (transferCancelled || !transferInProgress || !$('transferBar')) return;
  const complete = total > 0 && done >= total;
  const label = transferInProgress === 'download' ? 'ダウンロード中' : 'コピー中';
  $('transferStage').textContent = complete && verifying ? '登録中…' :
    verifying ? 'ファイルを検証中' : complete ? '形式を確認中…' : label;
  if (total > 0) {
    const ratio = Math.max(0, Math.min(1, done / total));
    $('transferBar').value = ratio;
    $('transferPercent').textContent = Math.floor(100 * ratio) + '%';
  }
  $('transferBytes').textContent = modelSpace(done) + (total > 0 ? ' / ' + modelSpace(total) : '');
};
async function getFour() {
  const newChat = inMenu();
  startTransfer(true);
  let v;
  try {
    v = await call('download4B', {newChat});
  } catch (e) {
    try { await refreshSetup(); }
    catch (refreshError) { setupInfo = null; }
    fourSetup(transferCancelled ? '' : e.message);
    if (transferCancelled) toast(e.message);
    return;
  } finally { endTransfer(); }
  setupInfo = null;
  useModel(v);
  toast('Qwen3.5 4Bを登録しました');
}
function fileIssue(item, kind) {
  const ext = kind === 'image' ? '.safetensors' : '.gguf';
  if (!item.file.toLowerCase().endsWith(ext)) return ext + ' ファイルを選んでください。';
  if (item.size > 0 && typeof item.free === 'number' && item.size + item.reserve > item.free)
    return 'コピーには、あと' + missingSpace(item.size + item.reserve - item.free) + '以上の空きが必要です。';
  return '';
}
function uniqueLabel(name, list) {
  return !list.some((m) => m.name.toLowerCase() === name.toLowerCase());
}
