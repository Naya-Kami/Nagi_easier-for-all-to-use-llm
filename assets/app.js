'use strict';
const $ = (id) => document.getElementById(id);
const paths = {
  expand: 'M8 4H4v4m12-4h4v4M4 16v4h4m8 0h4v-4M9 9 4 4m11 5 5-5M9 15l-5 5m11-5 5 5',
  zoom: 'M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0ZM16 16l6 6M7 10h6M10 7v6',
  shrink: 'M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0ZM16 16l6 6M7 10h6',
  guide: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM9.5 9a2.6 2.6 0 1 1 3.9 2.2c-1.2.7-1.4 1-1.4 2.3M12 17h.01',
  display: 'M4 4h16a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM12 17v4m-4 0h8',
  moon: 'M20.8 14a9 9 0 0 1-11-11 9.2 9.2 0 1 0 11 11Z',
  sun: 'M17 12a5 5 0 1 1-10 0 5 5 0 0 1 10 0ZM12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5',
  book: 'M5 6a3 3 0 0 1 3-3h11v18H8a3 3 0 0 1-3-3V6ZM5 18a3 3 0 0 1 3-3h11M14 3v8l-2.5-2L9 11V3',
  chevronUp: 'm6 15 6-6 6 6',
  radio: 'M2 8a16 16 0 0 1 20 0M5 12a11 11 0 0 1 14 0m-11 4a6 6 0 0 1 8 0m-4 4h.01',
  pause: 'M8 5v14M16 5v14',
  swap: 'M3 8h17l-4-4M21 16H4l4 4',
  layers: 'm12 3 10 5-10 5L2 8l10-5zM2 12l10 5 10-5M2 16l10 5 10-5',
  dice: 'M6 3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3M8 8h.3M16 16h.3M12 12h.3M8 16h.3M16 8h.3',
  menu: 'M3 6h18M3 12h13M3 18h9',
  sidebar: 'M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM9 4v16',
  compose:
    'M12 4H6a3 3 0 0 0-3 3v11a3 3 0 0 0 3 3h11a3 3 0 0 0 3-3v-6M10 11l8.1-8.1a2.1 2.1 0 0 1 3 3L13 14l-4 1z',
  down: 'm6 9 6 6 6-6',
  up: 'M12 20V4m-7 7 7-7 7 7',
  arrow: 'M5 19 19 5M6 5h13v13',
  close: 'm6 6 12 12M6 18 18 6',
  plus: 'M5 12h14M12 5v14',
  check: 'm4 12 5 5L20 6',
  chip: 'M5 5h14v14H5zM9 9h6v6H9zM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3',
  settings:
    'M3 7h3m5 0h10M3 17h10m5 0h3M11 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0M18 17a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0',
  map: 'm3 5 6-2 6 2 6-2v16l-6 2-6-2-6 2zM9 3v16M15 5v16',
  pen: 'm15 5 4 4M4 16 16.6 3.4a2.83 2.83 0 0 1 4 4L8 20l-5 1zM14 21h7',
  food: 'M4 3v6a3 3 0 0 0 6 0V3M7 3v18M19 21V3c-4 2-5 7-5 11h5',
  image:
    'M6 3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3zM3 17l5-5 4 4 5-6 4 5M11 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 1 1 3 0',
  chat: 'M20 14a5 5 0 0 1-5 5H9l-5 3v-6a6 6 0 0 1-1-3V9a6 6 0 0 1 6-6h6a5 5 0 0 1 5 5zM8 9h7M8 13h5',
  copy: 'M9 8h10a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2zM3 16V5a2 2 0 0 1 2-2h11',
  retry: 'M4 10a8 8 0 1 1 1 7M4 4v6h6',
  trash: 'M3 6h18M6 6l1 15h10l1-15M9 6V3h6v3M10 10v7M14 10v7',
  search: 'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6',
  more: 'M5 12h.1M12 12h.1M19 12h.1',
  folder: 'M3 7V5a2 2 0 0 1 2-2h5l2 3h8a2 2 0 0 1 2 2v2M2 10h20l-2 10H4z',
  save: 'M12 3v12m-5-5 5 5 5-5M3 16v4h18v-4',
  star: 'M10 3Q10 12 2 13Q10 14 10 22Q11 14 19 13Q11 12 10 3ZM19 2v6m-3-3h6',
  stop: 'M7 6H17Q18 6 18 7V17Q18 18 17 18H7Q6 18 6 17V7Q6 6 7 6Z',
  back: 'm15 6-6 6 6 6',
  next: 'm9 6 6 6-6 6',
  recent: 'M3 11a9 9 0 1 1 2 7M3 5v6h6M12 7v5l3 2',
  favorite: 'M12 2.6l3 6.1 6.8 1-4.9 4.8 1.15 6.8L12 18.1l-6.05 3.2L7.1 14.5 2.2 9.7l6.8-1z',
};
function icon(k) {
  return (
    '<svg aria-hidden="true" viewBox="0 0 24 24" fill="' +
    (k === 'stop' ? 'currentColor' : 'none') +
    '" stroke="currentColor" stroke-width="' +
    (k === 'more' ? 3.3 : 1.8) +
    '" stroke-linecap="round" stroke-linejoin="round"><path d="' +
    paths[k] +
    '"/></svg>'
  );
}
document.querySelectorAll('[data-icon]').forEach((el) => (el.innerHTML = icon(el.dataset.icon)));
function esc(s) {
  return String(s)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}
function glyph(k) {
  return '<i class="glyph ' + (k === 'image' ? 'violet' : '') + '">' + icon(k) + '</i>';
}
function button(act, k, title, id, cls) {
  return (
    '<button class="' +
    (cls || '') +
    '" data-act="' +
    act +
    '" data-id="' +
    esc(id || '') +
    '" title="' + esc(title) +
    '" aria-label="' +
    esc(title) +
    '">' +
    (k ? icon(k) : '') +
    (cls ? esc(title) : '') +
    '</button>'
  );
}
const main = $('main'),
  input = $('input'),
  panel = $('panel'),
  layer = $('layer'),
  sidebar = $('sidebar'),
  desktopWidth = Native.desktop && window.matchMedia('(min-width: 960px)');
let seq = 0,
  callbacks = {},
  state,
  mode = '',
  previousFocus,
  toastTimer,
  busy = '',
  locked = false,
  submitting = false;
function call(op, data) {
  return new Promise((resolve, reject) => {
    const n = ++seq;
    callbacks[n] = { resolve, reject };
    Native.perform(n, JSON.stringify(Object.assign({ op }, data)));
  });
}
async function runLocked(fn) {
  if (locked) return;
  locked = true;
  try {
    return await fn();
  } finally {
    locked = false;
  }
}
window.receive = (n, raw) => {
  const cb = callbacks[n];
  delete callbacks[n];
  if (!cb) return;
  let value;
  try {
    value = JSON.parse(raw);
  } catch (_) {
    cb.reject(new Error('応答を読み込めませんでした。'));
    return;
  }
  if (value && value.failure) cb.reject(new Error(value.failure));
  else cb.resolve(value);
};
function versionLabel() {
  return esc(Native.version()) + (Native.buildNumber ? '（ビルド' + esc(Native.buildNumber()) + '）' : '');
}
function toast(text) {
  clearTimeout(toastTimer);
  $('toast').textContent = text;
  $('toast').hidden = false;
  toastTimer = setTimeout(() => ($('toast').hidden = true), 2900);
}
function report(e) {
  toast(e.message || '操作できませんでした。');
}
function active() {
  return state.models.find((m) => m.id === state.active) || {
    name: state.models.length || isFourEdition() ? 'モデルを選択' : 'モデルを登録',
    type: state.chat && state.chat.image ? 'image' : 'chat',
  };
}
function current() {
  return state.chat ? state.chat.id : '';
}
function isImage() {
  return active().type === 'image';
}
function drawHeader() {
  paintStar();
  const model = active();
  const picker = $('picker');
  const sendButton = $('send');
  const label = busy ? '生成を停止' : '送信';
  $('app').classList.toggle('generating', !!busy);
  updatePictureShortcut(model);
  $('model').textContent = model.name;
  picker.querySelector('small').innerHTML = model.id
    ? '<em class="' + wifiStateClass() + '"></em>' + esc(wifiMode('端末内で実行')) +
      (model.loras && model.loras.length ? ' · LoRA ' + model.loras.length + '件' : '')
    : state.chat ? '以前のモデルは未登録です' : '端末内のファイルを選択';
  $('findChat').hidden = !state.chat;
  updatePlaceholder(model.type);
  if (sendButton.getAttribute('aria-label') !== label) sendButton.innerHTML = icon(busy ? 'stop' : 'up');
  sendButton.setAttribute('aria-label', label);
  if (Native.desktop) {
    sendButton.title = label;
    picker.title = model.name;
  }
}
const supportsImages = !Native.images || Native.images();
const suggestions = [
  ['map', '旅行プラン', '春の京都を半日で巡るプランを考えて。'],
  ['pen', '文章を作成', '打ち合わせ後のお礼メールを、丁寧で簡潔に書いて。'],
  ['food', '献立を考える', '鮭ときのこを使った、簡単な夕食の献立を考えて。'],
  supportsImages
    ? ['image', '画像を生成', 'a teal origami crane flying over a quiet lake, watercolor, warm sunrise']
    : ['chat', '翻訳する', '「お会いできてうれしいです」を自然な英語にしてください。'],
];
const artSuggestions = [
  ['map', '水彩の風景', 'misty mountains, a calm lake at sunrise, layered watercolor, soft colors'],
  ['pen', '線画イラスト', 'a quiet cafe on a Kyoto street, delicate ink drawing, white paper'],
  [
    'food',
    '料理の写真',
    'a stack of fluffy pancakes with berries, warm morning light, food photography',
  ],
  [
    'image',
    '幻想的な夜空',
    'a starry sky reflected in a mirror lake, glowing moon, fantasy illustration',
  ],
];
function home() {
  const art = isImage();
  const needsImage = !art && supportsImages && !state.models.some(m => m.type === 'image');
  main.innerHTML =
    '<div class="welcome"><img class="hero" src="nagi.webp" alt=""><h1>' +
    (art ? 'どんな絵を描きますか？' : '何をお手伝いしましょうか？') +
    '</h1><p>' +
    (art ? '構図や色、画風を言葉で伝えてください。' : '例を選ぶと、質問を編集してから送信できます。') +
    '</p><div class="suggestions">' +
    (art ? artSuggestions : suggestions)
      .map(
        (p, i) =>
          '<button class="tile" data-act="example" data-id="' +
          i +
          '" title="' + esc(p[2]) + '"><span>' +
          glyph(p[0]) +
          icon('arrow') +
          '</span>' +
          (i === 3 && needsImage ? '画像モデルを登録' : p[1]) +
          '<small>' + (i === 3 && needsImage ? '画像生成に使うファイルを選択' : esc(p[2])) + '</small></button>',
      )
      .join('') +
    '</div></div>';
}
function entry(e, modelName) {
  let result = '',
    actions = '';
  if (e.id === busy) {
    result = '<span class="status" id="progress" role="status"><i class="pulse"></i>準備中</span>';
    actions = button('hardware', 'chip', '端末情報', '', 'reuse');
  } else if (e.error) {
    result = '<span class="status failure">' + esc(e.reason || '前回の生成が中断されました。') + '</span>';
    actions = button('reuse', 'retry', '入力欄に戻す', e.id, 'reuse');
  } else if (e.file) {
    result =
      '<button class="output" data-act="preview" data-id="' +
      e.id +
      '"><img alt="生成された画像を開く" src="' +
      e.id +
      '.img"></button>';
    actions =
      button('export', 'save', '画像を保存', e.id, 'reuse') +
      (e.imageSettings ? button('preview', 'settings', '生成設定', e.id, 'reuse') : '');
  } else {
    result = format(e.reply || '');
    actions =
      button('copy', 'copy', '回答をコピー', e.id, 'messageAction') +
      button('reuse', 'pen', '質問を編集', e.id, 'messageAction');
    if (e.status === 'limit') actions += '生成上限に達しました';
    if (e.status === 'stopped') actions += '生成を停止しました';
    if (e.status === 'unsaved') actions += '未保存 · 必要な回答はコピーしてください';
  }
  return (
    '<div class="user">' +
    esc(e.text) +
    '</div><article class="assistant"><div class="author"><i>' +
    icon(e.type === 'image' ? 'image' : 'star') +
    '</i>' +
    '<span class="ellipsis" title="' + esc(modelName) + '">' + esc(modelName) + '</span>' +
    (busy === e.id ? '<span id="elapsed">0:00</span>' : '') +
    (e.loras && e.loras.length
      ? '<span class="replyLora">LoRA ' + e.loras.length + '件</span>'
      : '') +
    '</div><div class="body' + (busy !== e.id && !e.error && !e.file ? ' answer' : '') + '" id="body-' +
    e.id +
    '">' +
    result +
    '</div><div class="actions">' +
    actions +
    '</div></article>'
  );
}
// History is append-only. Keep unchanged messages, selections and decoded
// images in place during streaming, model changes and settings updates.
function renderThread() {
  let thread = main.querySelector('.thread');
  if (!thread || thread.dataset.chat !== current()) {
    main.innerHTML = '<div class="thread"></div>';
    thread = main.firstElementChild;
    thread.dataset.chat = current();
  }
  const modelsById = new Map(state.models.map(m => [m.id, m.name]));
  const entries = state.chat.entries;
  const added = document.createDocumentFragment();
  entries.forEach((item, i) => {
    const name = modelsById.get(item.modelId) || item.name;
    const generating = item.id === busy;
    const turn = thread.children[i] || document.createElement('div');
    const prior = turn.message;
    if (!prior || prior.id !== item.id || turn.generating !== generating ||
        turn.modelName !== name || prior.text !== item.text || prior.reply !== item.reply ||
        prior.status !== item.status || prior.error !== item.error || prior.reason !== item.reason ||
        prior.file !== item.file) {
      turn.className = 'turn';
      turn.innerHTML = entry(item, name);
      turn.modelName = name;
      turn.generating = generating;
      if (!prior) added.appendChild(turn);
    }
    turn.message = item;
  });
  while (thread.children.length > entries.length) thread.lastElementChild.remove();
  thread.appendChild(added);
}
function bottom() {
  main.scrollTop = main.scrollHeight;
  $('latest').hidden = true;
}
main.addEventListener('scroll', updateLatest, { passive: true });
function draw(value, scroll) {
  if (value.setup) setupInfo = value.setup;
  const keepSearch = !$('findBar').hidden && value.chat && value.chat.id === current();
  if (keepSearch) unmark();
  else endFind(false);
  state = value;
  trackGeneration();
  if (!sidebar.hidden) highlightChat();
  if (inMenu()) {
    drawStart();
    return;
  }
  drawHeader();
  refreshMeter();
  if (!state.chat) {
    $('latest').hidden = true;
    home();
    return;
  }
  const y = main.scrollTop;
  renderThread();
  if (keepSearch) searchThread(hit);
  else if (scroll) bottom();
  else main.scrollTop = y;
  updateLatest();
  main.querySelectorAll('.output img').forEach((img) => {
    if (img.onload) return;
    img.onload = () => {
      if (!img.isConnected) return;
      if (scroll && $('latest').hidden) bottom();
      else updateLatest();
    };
    img.onerror = () => {
      img.closest('button').disabled = true;
      img.alt = '画像を読み込めませんでした';
    };
  });
}
window.stream = (id, kind, text, append) => {
  const box = $('body-' + id);
  if (!box || busy !== id) return;
  const stick = nearBottom() && $('findBar').hidden;
  if (kind === 1) {
    box.innerHTML = '<span class="status" id="progress" role="status"><i class="pulse"></i>' + esc(text) + '</span>';
  } else {
    const raw = append ? (box.dataset.raw || '') + text : text;
    box.dataset.raw = raw;
    if (/^\s*(?:<think>|<\|channel>thought)/.test(raw)) {
      const split = splitThought(raw);
      if (split.open) {
        box.innerHTML = '<span class="status" id="progress" role="status"><i class="pulse"></i>考え中…</span>';
      } else if (box.firstChild && box.firstChild.nodeType === Node.TEXT_NODE && split.answer.startsWith(box.firstChild.data)) {
        box.firstChild.appendData(split.answer.slice(box.firstChild.length));
      } else {
        box.textContent = split.answer;
      }
    } else if (append) {
      if (box.firstChild && box.firstChild.nodeType === Node.TEXT_NODE && box.childNodes.length === 1) {
        box.firstChild.appendData(text);
      } else {
        box.textContent = text;
      }
    } else if (box.firstChild && box.firstChild.nodeType === Node.TEXT_NODE && text.startsWith(box.firstChild.data)) {
      box.firstChild.appendData(text.slice(box.firstChild.length));
    } else box.textContent = text;
  }
  if (stick) bottom();
  else updateLatest();
};
window.done = (raw) => {
  const stick = nearBottom() && $('findBar').hidden;
  const id = busy;
  busy = '';
  let v;
  try {
    v = JSON.parse(raw || '{}');
  } catch (_) {
    v = { failure: '保存できませんでした。' };
  }
  if (v && v.models) {
    draw(v, stick);
    const entries = v.chat && v.chat.entries;
    const last = entries && entries.length ? entries[entries.length - 1] : null;
    $('generationStatus').textContent = !last || last.error ? '生成を完了できませんでした' :
      last.status === 'stopped' ? '生成を停止しました' : '生成が完了しました';
  }
  else {
    const reason = (v && v.failure) || '保存できませんでした。';
    const item = state && state.chat && state.chat.entries && state.chat.entries.find(e => e.id === id);
    if (item) {
      const body = $('body-' + id);
      const recovered = body && (body.dataset.raw || (!body.querySelector('.status') ? body.textContent : ''));
      if (recovered) {
        item.reply = recovered;
        item.error = false;
        item.status = 'unsaved';
      } else item.reason = reason;
    }
    if (state) draw(state, stick);
    toast(reason);
  }
  if (typeof syncWifiState === 'function' && (wifiPeerList.length > 0 || wifiProviderStatus)) {
    syncWifiState();
  }
};
function updatePlaceholder(kind) {
  const compact = window.innerWidth <= 330;
  input.placeholder = kind === 'image' ? (compact ? '画像の説明' : '描きたい画像を入力') :
    (compact ? 'メッセージ' : 'メッセージを入力');
}
function resize() {
  if (!state || inMenu()) return;
  const stick = nearBottom() && $('findBar').hidden;
  input.style.height = 'auto';
  input.style.height = input.scrollHeight + 'px';
  refreshMeter();
  if (stick) bottom();
  else updateLatest();
}
let pendingText = '';
function offerText(text) {
  if (!input.value.trim() || input.value === text) return fill(text);
  pendingText = text;
  const append = !promptMeter(input.value + '\n' + text, isImage()).invalid;
  sheet('draft', '入力中の文章があります',
    '<div class="scroll stack"><p class="hint">今の下書きをどうしますか？</p>' +
    (append ? button('appendText', 'plus', '下書きに追記', '', 'primary') : '') +
    button('replaceText', 'swap', '下書きを置き換える', '', 'line') +
    button('cancel', '', 'キャンセル', '', 'line') + '</div>');
}
function fill(text) {
  input.value = text;
  resize();
  input.focus();
  input.setSelectionRange(text.length, text.length);
}
input.oninput = resize;
input.onkeydown = (e) => {
  if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229 && !e.shiftKey && !e.altKey &&
      (e.ctrlKey || e.metaKey || appearance.enterSends)) {
    e.preventDefault();
    if (!e.repeat && !busy && !locked && !mode) send().catch(report);
  }
};
window.addEventListener('resize', () => {
  if (state && !inMenu()) updatePlaceholder(active().type);
  resize();
  if (!mode && input === document.activeElement && $('latest').hidden) bottom();
});
async function send() {
  if (busy) {
    await call('stop');
    return;
  }
  if (submitting) return;
  if (!active().id) {
    if (state.models.length || isFourEdition()) models();
    else registration(isImage() ? 'image' : 'chat');
    return;
  }
  const draft = input.value;
  const text = draft.trim();
  if (!text) {
    input.focus();
    return;
  }
  if (promptMeter(text, isImage()).invalid) {
    input.focus();
    toast('入力内容を確認してください');
    return;
  }
  submitting = true;
  try {
    const out = await call('send', { text });
    const entries = out && out.view && out.view.chat && out.view.chat.entries;
    const lastEntry = entries && entries.length ? entries[entries.length - 1] : null;
    if (!lastEntry) return;
    busy = lastEntry.id;
    $('generationStatus').textContent = '生成を開始しました';
    if (input.value === draft) {
      input.value = '';
      resize();
      if (Native.desktop) input.focus();
      else input.blur();
    }
    draw(out.view, true);
    if (!sidebar.hidden) page(true).catch(report);
    if (typeof syncWifiState === 'function' && (wifiPeerList.length > 0 || wifiProviderStatus)) {
      setTimeout(() => { if (!$('wifiPanel')) syncWifiState(); }, 600);
    }
  } finally {
    submitting = false;
  }
}
function sheet(kind, title, content, left, back) {
  if (mode === 'hardware') stopHardware();
  if (mode === 'wifi') stopWifiRefresh();
  $('toast').hidden = true;
  if (!mode) previousFocus = document.activeElement;
  mode = kind;
  panel.dataset.mode = kind;
  layer.className = left ? 'left' : '';
  layer.hidden = false;
  panel.innerHTML =
    '<div class="panelHead">' +
    (back ? button(back, 'back', '戻る') : '') +
    '<h2>' +
    esc(title) +
    '</h2>' +
    button('close', 'close', '閉じる') +
    '</div>' +
    content;
  panel.setAttribute('aria-label', title);
  panel.focus();
  sidebar.inert = true;
  const behind = inMenu() ? startPage : $('app');
  behind.inert = true;
  behind.setAttribute('aria-hidden', 'true');
}
function close() {
  if (locked) return;
  if (mode === 'hardware') stopHardware();
  if (mode === 'wifi') stopWifiRefresh();
  if (mode === 'appearance' && appearancePreview) {
    appearancePreview = null;
    paintAppearance();
  }
  if (mode === 'prompts' || mode === 'editPrompt') library = null;
  pendingText = '';
  resetLoraNavigation();
  mode = '';
  layer.hidden = true;
  sidebar.inert = false;
  $('app').inert = false;
  startPage.inert = false;
  panel.innerHTML = '';
  $('app').removeAttribute('aria-hidden');
  startPage.removeAttribute('aria-hidden');
  if (previousFocus && previousFocus !== input && previousFocus.isConnected) previousFocus.focus({preventScroll:true});
  previousFocus = null;
}
window.back = () => {
  if (!mode) {
    if (!$('findBar').hidden) { endFind(true); return true; }
    if (inMenu() || busy || submitting) return false;
    showStart();
    return true;
  }
  if (transferInProgress) { stopTransfer(); return true; }
  if (locked) return true;
  if (mode === 'discard') { Promise.resolve(returnFromDiscard()).catch(report); return true; }
  if (mode === 'viewer') previewImage($('photoStage').dataset.id, 'viewPhoto');
  else if (mode === 'appearance') leaveAppearance();
  else if (mode === 'editPrompt') {
    leavePromptEditor(false);
  }
  else if (managingChat()) restoreHistory();
  else if (mode === 'forget' || mode === 'renameModel') showStorage().catch(report);
  else if ((mode === 'hardware' || mode === 'wifi') && parkedSettings) restoreStudio();
  else if (loraScreen()) backLora();
  else if (mode === 'storage' && panel.querySelector('[data-act="registered"]')) models();
  else if (mode === 'register' && !inMenu() && state.models.length) models();
  else close();
  return true;
};
document.onkeydown = (e) => {
  if (e.isComposing || e.keyCode === 229) return;
  if (!mode && !inMenu() && state && state.chat && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
    e.preventDefault();
    findInThread();
    return;
  }
  if (e.key === 'Escape' && !mode && !$('findBar').hidden) {
    e.preventDefault();
    endFind(true);
    return;
  }
  if (Native.desktop && !mode && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    if (locked || submitting || !state) return;
    if (sidebar.hidden) action('history').catch(report);
    if ($('search')) {
      $('search').focus();
      $('search').select();
    }
    return;
  }
  if (e.key === 'Escape' && !mode && sidebar.contains(e.target)) {
    if (e.target !== $('search') || !e.target.value) {
      (inMenu() ? $('menuManage') : input).focus();
    }
    return;
  }
  if ((mode === 'viewer' || mode === 'preview') && !e.altKey && !e.ctrlKey &&
      !e.metaKey && !e.shiftKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
    if (!$('photoStage') || !$('photoStage').classList.contains('zoomed')) {
      const control = panel.querySelector('[data-act="' + (e.key === 'ArrowLeft' ? 'previousPhoto' : 'nextPhoto') + '"]');
      if (control) { e.preventDefault(); control.click(); }
    }
  }
  if (e.key === 'Escape') window.back();
  if (mode && e.key === 'Tab') {
    const all = Array.from(panel.querySelectorAll('button,input,select,textarea,summary,[tabindex="0"]')).filter(
      (el) => !el.disabled && !el.closest('[inert]') && el.getClientRects().length,
    );
    if (!all.length) { e.preventDefault(); return; }
    let i = all.indexOf(document.activeElement);
    if (i === -1 || (e.shiftKey && i === 0) || (!e.shiftKey && i === all.length - 1)) {
      e.preventDefault();
      all[e.shiftKey ? all.length - 1 : 0].focus();
    }
  }
};
function size(n) {
  return n > 1e9 ? (n / 1e9).toFixed(2) + ' GB' : Math.round(n / 1e6) + ' MB';
}
function modelRow(m) {
  return (
    '<div class="row ' +
    (m.id === state.active ? 'active' : '') +
    '"><button data-act="select" data-id="' +
    m.id +
    '" title="' + esc(m.name) + '">' +
    glyph(m.type) +
    '<span class="ellipsis"><strong>' +
    esc(m.name) +
    '</strong><small>' +
    (isBundled(m) ? '内蔵 · ' : '') +
    (m.type === 'chat' ? 'GGUF' : imageLabel(m)) +
    ' · ' +
    size(m.size) +
    '</small></span></button>' +
    (m.id === state.active ? '<i>' + icon('check') + '</i>' : '') +
    '</div>'
  );
}
function tabs(add) {
  return (
    '<div class="choices"><button data-act="registered" class="' +
    (!add ? 'active' : '') +
    '">登録済み</button><button data-act="register" class="' +
    (add ? 'active' : '') +
    '">' +
    icon('plus') +
    '登録</button></div>'
  );
}
function modelSearch(id) {
  if (state.models.length < 4) return '';
  return '<div class="search modelSearch">' + icon('search') +
    '<input id="' + id + '" type="search" placeholder="モデル名・形式で検索" aria-label="モデル名・形式で検索" autocomplete="off"></div>' +
    '<p class="noModels hint" role="status" hidden>一致するモデルがありません</p>';
}
function filterModels(id, root) {
  const field = $(id);
  if (!field) return;
  const names = new Map(state.models.map(m => [
    m.id, searchKey([m.name, m.fileName, m.type === 'chat' ? 'チャット GGUF' : '画像生成 ' + imageLabel(m)].join(' ')),
  ]));
  const filter = () => {
    const term = searchKey(field.value);
    let count = 0;
    root.querySelectorAll('.category,.modelSection').forEach(group => {
      let visible = false;
      group.querySelectorAll('.startModel,.row').forEach(row => {
        const target = row.matches('button') ? row : row.querySelector('button');
        const name = names.get(target.dataset.id) || searchKey(target.textContent);
        row.hidden = !!term && (row.classList.contains('missing') || !name.includes(term));
        if (!row.hidden) { count++; visible = true; }
      });
      group.hidden = !!term && !visible;
    });
    root.querySelector('.noModels').hidden = !!count || !term;
  };
  field.oninput = filter;
  field.onkeydown = (e) => {
    if (e.key === 'Escape' && field.value) e.stopPropagation();
    if (e.key !== 'Enter' || e.isComposing || e.keyCode === 229) return;
    const choices = root.querySelectorAll('.startModel[data-act="begin"]:not([hidden]),.row:not([hidden]) [data-act="select"]');
    if (choices.length === 1) choices[0].click();
    else if (choices.length) choices[0].focus();
  };
  filter();
}
function models() {
  const images = state.models.filter((m) => m.type === 'image');
  sheet(
    'models',
    inMenu() ? '登録済みのモデル' : 'モデルを選択',
    '<div class="scroll">' +
      tabs(false) + modelSearch('pickerQuery') +
      '<section class="modelSection"><h3>チャット</h3>' + setupRow() +
      (state.models
        .filter((m) => m.type === 'chat')
        .map(modelRow)
        .join('') || button('addChat', 'plus', 'チャットモデルを登録', '', 'line')) +
      '</section><section class="modelSection"><h3>画像生成</h3>' +
      (images.length
        ? images.map(modelRow).join('')
        : supportsImages ? button('addImage', 'plus', '画像モデルを登録', '', 'line')
        : '<p class="hint">画像生成には64ビット端末が必要です。</p>') +
      '</section>' + button('storage', 'layers', 'モデル管理・LoRA', '', 'line spaced') +
      '<p class="hint spaced">' +
      (inMenu()
        ? state.models.length
          ? 'モデルを選ぶと新しい会話を開始します。登録したモデルはここで管理できます。'
          : '使いたいモデルの種類を選び、端末内のファイルを登録してください。'
        : '端末間の分散がオフのときはこの端末で生成します。モデルを切り替えると、切替前の会話は次の生成に使われません。') +
      '</p></div>',
  );
  filterModels('pickerQuery',panel);
}
let chosen, type;
function registration(kind, savedDraft, savedName) {
  if (kind === 'image' && !supportsImages) {
    toast('画像生成には64ビット端末が必要です');
    return;
  }
  chosen = null;
  type = kind || 'chat';
  const art = type === 'image';
  sheet(
    'register',
    'モデルを登録',
    '<div class="scroll">' +
      tabs(true) +
      '<label>モデルの種類</label><div class="choices"><button data-act="addChat" class="' +
      (!art ? 'active' : '') +
      '">' +
      icon('chat') +
      'チャット</button><button data-act="addImage" class="' +
      (art ? 'active' : '') +
      '"' + (supportsImages ? '' : ' disabled title="画像生成には64ビット端末が必要です"') + '>' +
      icon('image') +
      '画像生成</button></div>' +
      (art
        ? imageRegistration(savedDraft)
        : '<p class="hint">Qwen・Gemma・Llama・Mistralなどの会話用GGUF（単体）を選択してください。InstructのQ4がおすすめです。動作はモデルの形式と端末のメモリに依存します。</p>' +
          button('pick', 'folder', 'ファイルを選択', '', 'line') +
          '<div id="filename" class="hint"></div>') +
      '<div><label for="name">表示名</label><input id="name" maxlength="60" placeholder="モデルの名前"><p class="hint">信頼できるファイルのみ選んでください。アプリ内にコピーするため、ファイルと同じ容量の空きが必要です。</p><button class="primary" id="install" data-act="install">登録して使う</button>' +
      '<div id="imageLora">' + button('lora', 'layers', 'LoRAを追加・設定', type, 'line spaced') + '</div></div>' +
      '</div>',
  );
  if (savedName !== undefined && $('name')) $('name').value = savedName;
  if (art) renderFiles();
}
async function install() {
  const name = $('name').value.trim();
  if (!chosen) {
    toast('ファイルを選択してください');
    return;
  }
  if (!name) {
    $('name').focus();
    return;
  }
  if (!uniqueLabel(name,state.models) || (!isFourEdition() && state.models.some(m => m.builtin)
      && name.toLowerCase() === 'qwen3 0.6b')) {
    toast('同じ表示名のモデルがあります。名前を変えてください');
    $('name').focus();
    return;
  }
  startTransfer(false);
  let v;
  try {
    v = await call('register', { type, name, newChat: inMenu() });
  } finally { endTransfer(); }
  useModel(v);
  toast('モデルを登録しました');
}
function options(values, current, unit) {
  return values
    .map(
      (n) =>
        '<option value="' +
        n +
        '" ' +
        (n === current ? 'selected' : '') +
        '>' +
        n +
        unit +
        '</option>',
    )
    .join('');
}
let favoritesOnly = false;
let rows = [],
  query = '',
  hasMore = false,
  loading = false,
  historyScroll = 0,
  revision = 0,
  searchTimer;
// Both layouts use the same search, filters and paged results. Only one
// instance of the list exists, even if a window is resized with a dialog open.
const managingChat = () => ['rename', 'remove', 'options'].includes(mode);
let collapsed = false;
function layoutDesktop() {
  const wide = desktopWidth.matches;
  document.body.classList.toggle('wide', wide);
  document.querySelectorAll('header [data-act="history"]').forEach((el) => {
    el.setAttribute('aria-controls', wide ? 'sidebar' : 'panel');
    el.innerHTML = icon(wide ? 'sidebar' : 'menu');
  });

  const drawerOpen = mode === 'history';
  if (drawerOpen) {
    collapsed = false;
    close();
  }
  sidebar.hidden = !wide || collapsed;
  if (sidebar.hidden) {
    clearTimeout(searchTimer);
    revision++;
    $('historyDock').replaceChildren();
  } else {
    // Keep the row being edited, including items beyond the first page.
    historyPanel(managingChat(), favoritesOnly, query);
    if (drawerOpen) $('search').focus();
  }
  if (state && inMenu()) drawStart();
  resize();
}
function focusHistoryRow(event) {
  if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
  if (event.isComposing || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  const choices = [$('search'), ...sidebar.querySelectorAll('[data-act="open"]')];
  const index = choices.indexOf(event.target);
  if (index < 0) return;
  const next = choices[index + (event.key === 'ArrowDown' ? 1 : -1)];
  if (next) {
    event.preventDefault();
    next.focus();
  }
}
function initDesktop() {
  const head = sidebar.querySelector('.sidebarHead');
  head.prepend(document.querySelector('.wordmark').cloneNode(true));
  head.querySelector('button').innerHTML = icon('sidebar');
  document.querySelectorAll('header button[aria-label], .sidebarHead button, .composer button')
    .forEach((el) => (el.title = el.getAttribute('aria-label')));
  const shortcut = /Mac/.test(navigator.platform) ? '⌘' : 'Ctrl';
  sidebar.dataset.shortcut = shortcut + ' K';
  sidebar.addEventListener('keydown', focusHistoryRow);
  document.querySelector('.note').insertAdjacentHTML('beforeend', '<span class="sendHint"></span>');
  desktopWidth.addEventListener('change', layoutDesktop);
  layoutDesktop();
}
function highlightChat() {
  const id = inMenu() ? '' : current();
  const previous = sidebar.querySelector('[aria-current="true"]');
  if (previous) {
    if (previous.dataset.id === id) return;
    previous.parentElement.classList.remove('active');
    previous.setAttribute('aria-current', 'false');
  }
  const next = id && sidebar.querySelector('[data-act="open"][data-id="' + id + '"]');
  if (next) {
    next.parentElement.classList.add('active');
    next.setAttribute('aria-current', 'true');
  }
}
function highlightMatch(text, rawQuery) {
  const needle = rawQuery.trim().toLowerCase();
  if (!needle) return esc(text);
  let lower = '';
  const map = [];
  for (let i = 0; i < text.length; ) {
    const cp = text.codePointAt(i);
    const ch = String.fromCodePoint(cp);
    const next = i + ch.length;
    const lc = ch.toLowerCase();
    for (let k = 0; k < lc.length; k++) map.push({ start: i, end: next });
    lower += lc;
    i = next;
  }
  const found = lower.indexOf(needle);
  if (found === -1) return esc(text);
  const start = map[found].start;
  const end = map[found + needle.length - 1].end;
  return esc(text.slice(0, start)) + '<mark>' + esc(text.slice(start, end)) + '</mark>' + esc(text.slice(end));
}
function drawList(start = 0) {
  const list = $('historyList');
  if (!list) return;
  const day = new Date();
  const today = day.toDateString();
  day.setDate(day.getDate() - 1);
  const yesterday = day.toDateString();
  function dateLabel(time) {
    const d = new Date(time);
    const date = d.toDateString();
    if (date === today) return '今日';
    if (date === yesterday) return '昨日';
    return d.getFullYear() + '年' + (d.getMonth() + 1) + '月';
  }

  // Rebuild after midnight so the existing day headings stay accurate.
  const older = start && list.dataset.day === today && list.querySelector('[data-act="older"]');
  list.dataset.day = today;
  const selected = !sidebar.hidden && inMenu() ? '' : current();
  let group = older ? dateLabel(rows[start - 1].time) : '';
  const html = (older ? rows.slice(start) : rows)
    .map((r) => {
      const label = dateLabel(r.time);
      const heading = label === group ? '' : '<h3>' + label + '</h3>';
      group = label;
      const active = selected === r.id;
      const name = esc(r.name);
      const display = highlightMatch(r.name, query);
      return (
        heading +
        '<div class="row ' + (active ? 'active' : '') +
        '"><button data-act="open"' + (active ? ' aria-current="page"' : '') + ' aria-label="' +
        (r.favorite ? 'お気に入り、' : '') + name + '" ' +
        (Native.desktop ? 'title="' + name + '" ' : '') +
        'data-id="' + r.id + '">' +
        (r.favorite ? favoriteIcon(true) : icon(r.image ? 'image' : 'chat')) +
        '<span class="ellipsis">' + display + '</span></button>' +
        button('options', 'more', r.name + 'の操作', r.id) +
        '</div>'
      );
    })
    .join('');
  if (older) {
    older.insertAdjacentHTML('beforebegin', html);
    if (!hasMore) older.remove();
    return;
  }
  const focused = !sidebar.hidden && list.contains(document.activeElement)
    ? document.activeElement.dataset : null;
  list.innerHTML = html +
    (hasMore ? button('older', '', 'さらに読み込む', '', 'line spaced') : '') +
    (!rows.length
      ? '<div class="empty">' +
        glyph('chat') +
        (query
          ? '一致する履歴がありません'
          : favoritesOnly
            ? 'お気に入りはまだありません。<br>' + (Native.desktop
              ? '履歴の「…」から追加できます。'
              : '「すべて」で会話を長押しして追加できます。')
            : 'まだ履歴はありません') +
        '</div>'
      : '');
  list.scrollTop = historyScroll;
  // Restore keyboard focus when a filter or edit rebuilds the list.
  if (focused && focused.id) {
    const target = list.querySelector('[data-act="' + focused.act + '"][data-id="' + focused.id + '"]');
    (target || $('search')).focus({ preventScroll: true });
  }
}
async function page(reset) {
  if (!reset && (!hasMore || loading)) return;
  loading = true;
  const version = ++revision;
  if (reset) {
    rows = [];
    historyScroll = 0;
  }
  try {
    const out = await call('history', { start: rows.length, query, favoritesOnly });
    if (version !== revision || !$('historyList')) return;
    if (!reset) historyScroll = $('historyList').scrollTop;
    const start = rows.length;
    rows.push(...out.rows);
    hasMore = out.more;
    drawList(start);
  } finally {
    if (version === revision) loading = false;
  }
}
function restoreHistory() {
  if (sidebar.hidden) return historyPanel(true);
  close();
  drawList();
}
function historyPanel(restore, only = false, search = '') {
  clearTimeout(searchTimer);
  revision++;
  loading = false;
  if (!restore) {
    favoritesOnly = only;
    hasMore = false;
    query = search;
    historyScroll = 0;
  }
  const content =
    '<div class="pad">' +
      (inMenu() || !sidebar.hidden ? '' : button('new', 'plus', 'モデルを選んで新規作成', '', 'primary')) +
      '<div class="search">' +
      icon('search') +
      '<input type="search" id="search" aria-label="履歴を検索" placeholder="会話名を検索" autocomplete="off" value="' +
      esc(query) +
      '"></div><div class="choices" id="historyFilters"></div></div><div id="historyList"></div>';
  if (sidebar.hidden) {
    sheet('history', '履歴', content, true);
  } else {
    $('historyDock').innerHTML = content;
    $('search').setAttribute('aria-keyshortcuts', 'Control+k Meta+k');
    $('search').insertAdjacentHTML('afterend', '<kbd aria-hidden="true">' + sidebar.dataset.shortcut + '</kbd>');
  }
  updateFilters();
  $('search').oninput = (e) => {
    query = e.target.value;
    revision++;
    loading = false;
    hasMore = false;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      if ($('historyList')) page(true).catch(report);
    }, 120);
  };
  $('historyList').onscroll = (e) => {
    cancelHold();
    const list = e.target;
    if (list.scrollHeight - list.clientHeight - list.scrollTop < 75) page(false).catch(report);
  };
  if (restore) drawList();
  else page(true).catch(report);
}
function manage(act, id) {
  if ($('historyList')) historyScroll = $('historyList').scrollTop;
  const item = rows.find((r) => r.id === id);
  if (!item) return;
  const label = esc(item.name);
  if (act === 'options') {
    sheet(
      act,
      'チャットの管理',
      '<div class="scroll stack"><div class="hint">' +
        label +
        '</div>' +
        button(
          'favorite',
          'favorite',
          item.favorite ? 'お気に入りから外す' : 'お気に入りに追加',
          id,
          'line favoriteAction',
        ) +
        button('rename', 'pen', '名前を変更', id, 'line') +
        button('remove', 'trash', '削除', id, 'danger') +
        '</div>',
      false,
      'restore',
    );
  } else if (act === 'rename') {
    sheet(
      act,
      '名前を変更',
      '<div class="scroll stack"><input id="name" aria-label="履歴の名前" value="' +
        label +
        '" maxlength="80">' +
        button('saveName', '', '保存', id, 'primary') +
        '</div>',
      false,
      'restore',
    );
    $('name').focus();
    $('name').select();
  } else {
    sheet(
      act,
      '履歴を削除しますか？',
      '<div class="scroll stack"><div class="hint">「' +
        label +
        '」' +
        'の会話と生成画像を削除します。この操作は取り消せません。' +
        '</div>' +
        button('yes', 'trash', '削除する', id, 'danger') +
        button('cancel', '', 'キャンセル', '', 'line') +
        '</div>',
    );
  }
}
const startPage = $('startPage');
const inMenu = () => !startPage.hidden;
const drafts = new Map();
let savedPosition = 0,
  savedChat = '';
function keepDraft() {
  if (inMenu()) return;
  const key = current() || 'new:' + state.active;
  if (input.value) drafts.set(key, input.value);
  else drafts.delete(key);
}
function useModel(value) {
  if (inMenu()) return enterChat(value,false);
  if (!current() && state.active && state.active !== value.active) {
    keepDraft();
    const key = 'new:' + value.active;
    input.value = drafts.get(key) || '';
    drafts.delete(key);
    resize();
  }
  close();
  draw(value,false);
}
function favoriteIcon(on) {
  return '<i class="bookmark ' + (on ? 'marked' : '') + '">' + icon('favorite') + '</i>';
}
function startModel(m) {
  const info = (m.type === 'image' ? imageLabel(m) : 'GGUF') + ' · ' + size(m.size);
  return (
    '<button class="startModel" data-act="begin" data-id="' +
    m.id +
    '" title="' + esc(m.name) + '">' +
    glyph(m.type) +
    '<span class="modelText"><strong>' +
    esc(m.name) +
    '</strong><small>' +
    info +
    '</small></span>' +
    (isBundled(m) ? '<span class="builtIn">内蔵</span>' : '') +
    icon('next') +
    '</button>'
  );
}
function startCategory(kind) {
  const chat = kind === 'chat',
    models = state.models.filter((m) => m.type === kind);
  const title = chat ? 'チャット' : '画像生成';
  if (!chat && !supportsImages) {
    return '<section class="category image"><h3>画像生成</h3><p class="hint">画像生成には64ビット端末が必要です。</p></section>';
  }
  const content = models.length
    ? models.map(startModel).join('')
    : '<button data-act="' +
      (chat ? 'addChat' : 'addImage') +
      '" class="startModel missing">' +
      glyph(kind) +
      '<span class="modelText"><strong>' +
      (chat ? (isFourEdition() ? '手元のGGUFを使う' : 'チャットモデルを登録') : '画像モデルを登録') +
      '</strong><small>' +
      (chat ? 'GGUF ファイル' : imageFormatSummary()) +
      '</small></span>' +
      icon('plus') +
      '</button>';
  return (
    '<section class="category ' + kind + '"><h3>' +
    title +
    (!chat
      ? '<button class="pictureLink" data-act="picture">' + icon('settings') + '画質・サイズ</button>'
      : '') +
    '</h3><div class="modelGroup' + (models.length ? '' : ' unregistered') + '">' +
    (chat ? setupRow() : '') +
    content +
    '</div></section>'
  );
}
function shortcut(item) {
  return (
    '<div class="shortcut"><button class="jump" data-act="open" data-id="' +
    item.id +
    '">' +
    icon(item.image ? 'image' : 'chat') +
    '<span class="ellipsis">' +
    esc(item.name) +
    '</span></button>' +
    '<button aria-label="' +
    esc(item.name) +
    'をお気に入りから外す" data-act="unstar" data-id="' +
    item.id +
    '">' +
    favoriteIcon(true) +
    '</button></div>'
  );
}
// Fit the artwork into the space left by the actual model names and conversations.
function fitMenuArt() {
  if (
    !inMenu() ||
    !startPage.classList.contains('returning') ||
    !window.matchMedia('(max-width: 619px) and (orientation: portrait)').matches
  )
    return;
  const art = startPage.querySelector('.intro img');
  const grid = startPage.querySelector('.startGrid');
  const room = $('startScroll').clientHeight - grid.offsetHeight + art.offsetHeight +
    grid.querySelector('.homeTools').offsetHeight - 2;
  art.style.setProperty('--art-room', (room < 68 ? 0 : Math.min(135, room)) + 'px');
}
window.addEventListener('resize', fitMenuArt);
function drawStart() {
  const data = state.shortcuts;
  const last = data.last;
  startPage.classList.toggle('returning', !!last);
  startPage.classList.toggle('newInstall', !state.models.length && !last && !data.count);
  const firstRun = !state.models.length;
  $('startTitle').textContent = last ? 'おかえりなさい' : 'Nagiへようこそ';
  $('startHint').textContent = firstRun
    ? (isFourEdition() ? 'まずはチャット用のモデルを選びましょう。' : '端末にあるモデルを登録して始めましょう。')
    : (last ? '会話を再開するか、モデルを選んで新しく始めましょう。' : 'モデルを選んで、会話や画像生成を始めましょう。');
  $('categories').innerHTML = startCategory('chat') + startCategory('image');
  const tools = $('catalogTools');
  if (!tools.firstChild || state.models.length < 4) tools.innerHTML = modelSearch('catalogQuery');
  filterModels('catalogQuery', document.querySelector('.catalog'));
  $('lastChat').innerHTML =
    last && (!sidebar.hidden || !data.favorites.some((item) => item.id === last.id))
      ? '<button class="resume" data-act="open" data-id="' +
        last.id +
        '">' +
        icon('recent') +
        '<span><small>前回の会話を続ける</small><strong class="ellipsis">' +
        esc(last.name) +
        '</strong></span>' +
        icon('next') +
        '</button>'
      : '';
  $('savedCount').textContent = data.count ? ' ' + data.count : '';
  $('favorites').innerHTML = data.count
    ? data.favorites.map(shortcut).join('')
    : '<p class="guide">' + (Native.desktop
      ? '履歴の「…」からお気に入りに追加できます。'
      : '履歴の会話を長押しすると、ここに追加できます。') + '</p>';
  $('allSaved').hidden = !data.count;
  $('allSaved').innerHTML = 'すべて見る' + icon('next');
  $('menuManage').innerHTML = icon('layers') + '管理';
  $('menuManage').setAttribute('aria-label', 'モデル管理（登録済み' + state.models.length + '件）');
  document.querySelector('.modelNav h2').innerHTML = 'モデル' + (state.models.length
    ? '<span class="countBadge">' + state.models.length + '</span>' : '');
  fitMenuArt();
}
function showGuide() {
  const available = state.models.some(m => m.type === 'chat');
  const first = available ? 'ホームの「チャット」からモデルを選ぶと、新しい会話が開きます。' :
    (isFourEdition() ? '「Qwen3.5 4B」を選び、初回だけモデルをダウンロードします。空き容量の目安は3 GBです。' +
      'すでに会話用のGGUFがある場合は「手元のGGUFを使う」から登録できます。' :
      '手元の会話用GGUFファイルを「チャットモデルを登録」から選び、名前を付けて登録します。');
  const tips = [
    ['chat', 'チャットを始める',first],
    ['book','質問を送る','文章を入力して上向きの矢印を押します。本のボタンから例文を選んだり、よく使う文章を保存したりできます。'],
    ['image','画像を作る','画像生成には専用のモデルが必要です。「画像モデルを登録」でファイルを選び、「画質・サイズ」で仕上がりを調整します。'],
    ['recent','会話を続ける','最初に送信すると履歴に残ります。星を押すと、お気に入りからすぐに開けます。'],
    ['radio','ほかの端末と連携する','通常はこの端末で処理します。計算を分担するときだけ、信頼できる端末同士をWi-FiかTailscaleでつないでください。'],
  ];
  sheet('guide','Nagiの使い方',
    '<div class="scroll guideSteps" tabindex="0" role="region" aria-label="使い方の説明">' + tips.map(([k,title,body]) => '<div>' + glyph(k) +
      '<section><h3>' + title + '</h3><p class="hint">' + body + '</p></section></div>').join('') +
    '</div><div class="sheetFoot">' + button('close','check','ホームに戻る','','primary') + '</div>');
}
function showStart() {
  if (mode) close();
  $('toast').hidden = true;
  endFind(false);
  keepDraft();
  input.blur();
  savedChat = current();
  savedPosition = main.scrollTop;
  $('app').hidden = true;
  startPage.hidden = false;
  drawStart();
  if (!sidebar.hidden) highlightChat();
  $('startScroll').scrollTop = 0;
}
function enterChat(value, fromHistory) {
  $('toast').hidden = true;
  keepDraft();
  const same = inMenu() && fromHistory && savedChat === value.chat.id;
  const key = fromHistory ? value.chat.id : 'new:' + value.active;
  input.value = drafts.get(key) || '';
  drafts.delete(key);
  close();
  startPage.hidden = true;
  $('app').hidden = false;
  draw(value, !same);
  resize();
  if (same) main.scrollTop = savedPosition;
  updateLatest();
  if (Native.desktop) input.focus({ preventScroll: true });
}
function paintStar() {
  $('app').classList.toggle('withChat', !!state.chat);
  const star = $('starChat');
  star.hidden = !state.chat;
  if (star.hidden) return;
  const on = !!state.chat.favorite;
  star.innerHTML = favoriteIcon(on);
  star.setAttribute('aria-label', on ? 'お気に入りから外す' : 'お気に入りに追加');
  if (Native.desktop) star.title = star.getAttribute('aria-label');
  star.setAttribute('aria-pressed', String(on));
}
let marking = false;
async function setFavorite(id, value, feedback) {
  if (marking) return;
  marking = true;
  try {
    const result = await call('favorite', { id, value });
    state.shortcuts = result.shortcuts;
    if (state.chat && state.chat.id === id) state.chat.favorite = value;
    if (feedback) call('haptic').catch(() => {});
    paintStar();
    if (inMenu()) drawStart();
    if ($('historyList') || mode === 'options') {
      if ($('historyList')) historyScroll = $('historyList').scrollTop;
      const item = rows.find((r) => r.id === id);
      if (item) item.favorite = value;
      if (favoritesOnly && !value) rows = rows.filter((r) => r.id !== id);
      if (mode === 'options') restoreHistory();
      else if (!sidebar.hidden && (loading || (favoritesOnly && value && !item))) await page(true);
      else {
        drawList();
        updateFilters();
      }
      if (!rows.length && hasMore) await page(false);
    }
    toast(value ? 'お気に入りに追加しました' : 'お気に入りから外しました');
  } finally {
    marking = false;
  }
}
function updateFilters() {
  const bar = $('historyFilters');
  if (!bar) return;
  const focused = bar.contains(document.activeElement) && document.activeElement.dataset.act;
  bar.innerHTML =
    '<button data-act="all" aria-pressed="' +
    !favoritesOnly +
    '" class="' +
    (!favoritesOnly ? 'active' : '') +
    '">すべて</button>' +
    '<button data-act="onlySaved" aria-pressed="' +
    favoritesOnly +
    '" class="' +
    (favoritesOnly ? 'active' : '') +
    '">' +
    favoriteIcon(favoritesOnly) +
    'お気に入り</button>';
  if (focused) bar.querySelector('[data-act="' + focused + '"]').focus({preventScroll:true});
}
// The gesture only belongs to a title. Vertical scrolling, horizontal
// swiping, lifting a finger, or a second pointer cancels the hold.
let hold = null,
  eatNextTap = false,
  swallowTimer;
function cancelHold() {
  if (hold) clearTimeout(hold.timer);
  hold = null;
}
function startHold(e, x, y) {
  cancelHold();
  eatNextTap = false;
  const target = e.target.closest('#historyList [data-act="open"]');
  if (!target || mode !== 'history') return;
  const id = target.dataset.id;
  hold = {
    x,
    y,
    timer: setTimeout(() => {
      const item = rows.find((r) => r.id === id);
      if (!item || !target.isConnected || mode !== 'history') return;
      hold = null;
      start = null;
      eatNextTap = true;
      clearTimeout(swallowTimer);
      swallowTimer = setTimeout(() => (eatNextTap = false), 1800);
      setFavorite(id, !item.favorite, true).catch(report);
    }, 520),
  };
}
function moveHold(x, y) {
  if (hold && Math.hypot(x - hold.x, y - hold.y) > 10) cancelHold();
}
if (window.PointerEvent) {
  document.addEventListener('pointerdown', (e) => {
    if (!e.isPrimary || e.button !== 0) {
      cancelHold();
      return;
    }
    startHold(e, e.clientX, e.clientY);
  });
  document.addEventListener('pointermove', (e) => moveHold(e.clientX, e.clientY), { passive: true });
  document.addEventListener('pointerup', cancelHold);
  document.addEventListener('pointercancel', cancelHold);
} else {
  document.addEventListener(
    'touchstart',
    (e) => {
      if (e.touches.length !== 1) {
        cancelHold();
        return;
      }
      startHold(e, e.touches[0].clientX, e.touches[0].clientY);
    },
    { passive: true },
  );
  document.addEventListener(
    'touchmove',
    (e) => moveHold(e.touches[0].clientX, e.touches[0].clientY),
    { passive: true },
  );
  document.addEventListener('touchend', cancelHold);
  document.addEventListener('touchcancel', cancelHold);
}
window.addEventListener('blur', cancelHold);
document.addEventListener('visibilitychange', cancelHold);
document.addEventListener('contextmenu', (e) => {
  if (e.target.closest('#historyList [data-act="open"]')) e.preventDefault();
});
document.addEventListener(
  'click',
  (e) => {
    if (eatNextTap && e.detail !== 0) {
      eatNextTap = false;
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  },
  true,
);

async function switchChat(id) {
  if (!inMenu() && id === current()) {
    close();
    if (Native.desktop) input.focus({ preventScroll: true });
    return;
  }
  const curEntries = state && state.chat && state.chat.entries;
  const curLast = curEntries && curEntries.length ? curEntries[curEntries.length - 1] : null;
  if (inMenu() && id === current() && curLast && state.models.some(m => m.id === state.active) &&
      state.models.some(m => m.id === curLast.modelId)) {
    enterChat(state, true);
    return;
  }
  const v = await runLocked(() => call('open', { id }));
  if (!v) return;
  enterChat(v, true);
  const nextEntries = v && v.chat && v.chat.entries;
  const last = nextEntries && nextEntries.length ? nextEntries[nextEntries.length - 1] : null;
  if (last && last.modelId !== v.active) {
    toast(v.active ? '以前のモデルが未登録のため、' + active().name + 'を選択しました' : '続けるにはモデルを選択してください');
  }
}
async function action(act, id, el) {
  if (transferInProgress && (act === 'stopTransfer' || act === 'close')) return stopTransfer();
  if (locked || !state || submitting) return;
  if (act === 'four') return openSetup();
  if (act === 'getFour') return getFour();
  if (act === 'discardFour') return confirmDiscard();
  if (act === 'discardYes') return discardFour();
  if (
    busy &&
    [
      'open',
      'options',
      'models',
      'new',
      'history',
      'example',
      'settings',
      'picture',
      'lora',
      'storage',
      'reuseSettings',
      'reuse',
      'prompts',
    ].indexOf(act) >= 0
  ) {
    toast('生成が終わるか、停止してから操作してください');
    return;
  }
  switch (act) {
    case 'guide': showGuide(); return;
    case 'latest': bottom(); return;
    case 'find': findInThread(); return;
    case 'nextHit': showHit(1); return;
    case 'prevHit': showHit(-1); return;
    case 'endFind': endFind(true); return;
    case 'copyCode':
      await call('copy', { text: el.closest('.codeBlock').querySelector('code').textContent });
      toast('コードをコピーしました');
      return;
    case 'appearance': showAppearance(); return;
    case 'chooseAppearance': chooseAppearance(el.dataset.key, id); return;
    case 'saveAppearance': return saveAppearance();
    case 'prompts': return openLibrary();
    case 'libraryTab': libraryTab = id; listPrompts(); return;
    case 'editPrompt': editPrompt(id); return;
    case 'askDeletePrompt': askDeletePrompt(); return;
    case 'stopDeletePrompt': stopDeletePrompt(); return;
    case 'discardPrompt': return id === 'close' ? close() : renderLibrary();
    case 'savePrompt':
    case 'deletePrompt': return updatePrompt(act);
    case 'usePrompt': usePrompt(+id); return;
    case 'new':
      showStart();
      break;
    case 'saved':
      if (desktopWidth && desktopWidth.matches) {
        favoritesOnly = true;
        query = '';
        collapsed = false;
        layoutDesktop();
        $('search').focus();
      } else historyPanel(false, true);
      break;
    case 'all':
    case 'onlySaved':
      favoritesOnly = act === 'onlySaved';
      updateFilters();
      clearTimeout(searchTimer);
      hasMore = false;
      await page(true);
      break;
    case 'unstar':
      await setFavorite(id, false, false);
      break;
    case 'starChat':
      if (state.chat) await setFavorite(current(), !state.chat.favorite, false);
      break;
    case 'favorite': {
      const item = rows.find((r) => r.id === id);
      if (item) await setFavorite(id, !item.favorite, false);
      break;
    }
    case 'begin':
    case 'select': {
      const value = await runLocked(() => call('select', { id, newChat: inMenu() }));
      if (value) useModel(value);
      break;
    }
    case 'send':
      await send();
      break;
    case 'wifi':
      showWifi();
      break;
    case 'hardware':
      showHardware();
      break;
    case 'close':
      if (mode === 'appearance') return leaveAppearance();
      if (mode === 'editPrompt') return leavePromptEditor(true);
      if ((loraScreen() || mode === 'hardware' || mode === 'wifi') && parkedSettings) return restoreStudio();
      close();
      break;
    case 'cancel':
      window.back();
      break;
    case 'models':
      if (state.models.length || isFourEdition()) models();
      else registration('chat');
      break;
    case 'registered':
      models();
      break;
    case 'register':
    case 'addChat':
      registration('chat');
      break;
    case 'addImage':
      if (type === 'image' && mode === 'register') break;
      registration('image');
      break;
    case 'chooseFormat':
      chooseFormat(id);
      break;
    case 'clearSlot':
      clearImageSlot(id);
      break;
    case 'useComponent':
      return useComponentSlot(id);
    case 'downloadComponent':
      return downloadComponentSlot(id);
    case 'discardComponent':
      return discardComponentCache(id);
    case 'pick': {
      if (type === 'image') return pickImage(id);
      const item = await runLocked(() => call('pick'));
      if (!item || item.cancelled || mode !== 'register') return;
      const issue = fileIssue(item, type);
      chosen = issue ? null : item.file;
      $('filename').textContent = issue || item.file + (item.size > 0 ? ' · ' + modelSpace(item.size) : '');
      $('filename').classList.toggle('transferError', !!issue);
      $('name').value = issue ? '' : Array.from(item.file.replace(/\.[^.]+$/, '')).slice(0, 60).join('');
      $('install').disabled = !!issue;
      break;
    }
    case 'install':
      if (type === 'image') return installImage();
      await install();
      break;
    case 'history':
      if (desktopWidth && desktopWidth.matches) {
        collapsed = !sidebar.hidden;
        layoutDesktop();
        if (collapsed) (inMenu() ? startPage : $('app')).querySelector('[data-act="history"]').focus();
        else $('search').focus();
      } else historyPanel(false);
      break;
    case 'restore':
      restoreHistory();
      break;
    case 'older':
      await page(false);
      break;
    case 'open':
      await switchChat(id);
      break;
    case 'rename':
    case 'options':
    case 'remove':
      manage(act, id);
      break;
    case 'yes':
    case 'saveName': {
      const rename = mode === 'rename';
      const old = current(),
        name = rename ? $('name').value.trim() : '';
      const v = await runLocked(() => call(mode, { id, name }));
      if (!v) break;
      if (!rename) {
        drafts.delete(id);
        if (old === id) {
          input.value = '';
          resize();
        }
      }
      draw(v, false);
      {
        const item = rows.find((r) => r.id === id);
        if (rename && item) item.name = name;
        rows = rows.filter((r) =>
          rename ? r.name.toLowerCase().indexOf(query.trim().toLowerCase()) !== -1 : r.id !== id,
        );
        restoreHistory();
      }
      toast(rename ? '名前を変更しました' : '削除しました');
      break;
    }
    case 'copyPrompt':
    case 'copy': {
      const entry = state.chat && state.chat.entries && state.chat.entries.find((e) => e.id === id);
      if (!entry) break;
      const raw = entry[act === 'copy' ? 'reply' : 'text'] || '';
      const copied = act === 'copy' ? splitThought(raw).answer || raw : raw;
      await call('copy', { text: copied });
      toast('コピーしました');
      break;
    }
    case 'reuse': {
      const entry = state.chat && state.chat.entries && state.chat.entries.find((e) => e.id === id);
      if (!entry) break;
      offerText(entry.text);
      break;
    }
    case 'appendText':
    case 'replaceText': {
      const text = (act === 'appendText' ? input.value + '\n' : '') + pendingText;
      close();
      fill(text);
      break;
    }
    case 'export': {
      const res = await runLocked(() => call('export', { id }));
      if (res && !res.cancelled) toast('画像を保存しました');
      break;
    }
    case 'example': {
      const list = isImage() ? artSuggestions : suggestions;
      const ex = list[+id];
      if (!ex) break;
      let text = ex[2];
      if (!active().id && id !== '3') {
        registration('chat');
        return;
      }
      if (supportsImages && !isImage() && id === '3') {
        const image = state.models.find((m) => m.type === 'image');
        if (!image) {
          registration('image');
          return;
        }
        const selected = await runLocked(() => call('select', { id: image.id }));
        if (selected) useModel(selected);
      }
      offerText(text);
      break;
    }
    case 'quitApp':
      if (!Native.quit) break;
      await Native.quit();
      toast('Nagiを終了しました');
      setTimeout(() => window.close(), 150);
      break;
    default:
      await studioAction(act, id);
  }
}
let syncingBg = false;
async function resumeActiveJob(job) {
  if (!job || !job.id) return;
  if (busy === job.id && !inMenu()) {
    window.stream(job.id, job.code || 1, job.text || '処理中');
    return;
  }
  const v = await call('open', { id: job.chatId || job.id });
  busy = job.id;
  enterChat(v, true);
  window.stream(job.id, job.code || 1, job.text || '処理中');
}
window.syncBackground = async () => {
  if (!state || syncingBg) return;
  syncingBg = true;
  try {
    const st = await call('bgStatus');
    if (st && st.activeJob) {
      await resumeActiveJob(st.activeJob);
    } else if (busy) {
      busy = '';
      const id = current();
      const v = id && !inMenu() ? await call('open', { id }) : await call('menu');
      draw(v, true);
    }
    if (st && st.activeTransfer) {
      if (!transferInProgress) resumeTransfer(st.activeTransfer);
      else window.transferProgress(st.activeTransfer.done || 0, st.activeTransfer.total || 0, !!st.activeTransfer.verifying);
    } else if (transferResumed) {
      transferResumed = false;
      endTransfer();
      close();
      const v = await call('menu');
      draw(v, false);
      const last = st && st.lastTransfer;
      if (last && last.outcome === 'ok') {
        toast(last.message || '処理が完了しました');
      } else if (last && last.outcome === 'cancelled') {
        toast(last.message || '処理を中止しました');
      } else if (last && last.outcome === 'failure') {
        toast(last.message || '処理を完了できませんでした。');
      } else {
        toast('処理が終了しました');
      }
    }
  } catch (_) {
  } finally {
    syncingBg = false;
  }
};
document.addEventListener('click', (event) => {
  const el = event.target.closest('[data-act]');
  if (el && !(el.id === 'scrim' && transferInProgress)) action(el.dataset.act, el.dataset.id, el).catch(report);
});
let start;
document.addEventListener(
  'touchstart',
  (e) => {
    start =
      e.touches.length === 1 && !e.target.closest('input,textarea,select,pre,.tableScroll') ? e.touches[0] : null;
  },
  { passive: true },
);
document.addEventListener(
  'touchend',
  (e) => {
    if (!start || !e.changedTouches.length) return;
    const t = e.changedTouches[0],
      dx = t.clientX - start.clientX,
      dy = t.clientY - start.clientY;
    start = null;
    if (Math.abs(dx) < 62 || Math.abs(dx) < 1.7 * Math.abs(dy)) return;
    if (!mode && sidebar.hidden && dx > 0 && !window.getSelection().toString()) action('history').catch(report);
    else if (mode === 'history' && dx < 0) close();
  },
  { passive: true },
);
call('menu')
  .then((v) => {
    const ver = Native.version ? String(Native.version()).trim() : '';
    if (ver) {
      document.querySelectorAll('[data-version]').forEach((el) => {
        el.textContent = 'v' + ver;
        el.hidden = false;
      });
    }
    if (v.appearance) appearance = v.appearance;
    if (Native.desktop) initDesktop();
    paintAppearance();
    draw(v, false);
    if (typeof syncWifiState === 'function') syncWifiState();
    if (v.activeTransfer) resumeTransfer(v.activeTransfer);
    if (v.activeJob) resumeActiveJob(v.activeJob).catch(report);
  })
  .catch((e) => {
    $('startScroll').textContent = e.message;
  });
