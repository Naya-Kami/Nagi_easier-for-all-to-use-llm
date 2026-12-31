'use strict';

// Appearance is stored by the app. Desktop web origins change on restart,
// and Android does not give the WebView persistent browser storage.
const systemDark = window.matchMedia('(prefers-color-scheme: dark)');
let appearance = { theme: 'system', font: 16, enterSends: false };
let appearancePreview = null;
function paintAppearance() {
  const view = appearancePreview || appearance;
  const system = Native.systemDark ? Native.systemDark() : systemDark.matches;
  const dark = view.theme === 'dark' || (view.theme === 'system' && system);
  const root = document.documentElement;
  if (Native.paintBars && root.dataset.theme !== (dark ? 'dark' : 'light')) Native.paintBars(dark);
  root.dataset.theme = dark ? 'dark' : 'light';
  root.style.setProperty('--reading-size', view.font + 'px');
  const shortcut = /Mac/.test(navigator.platform) ? '⌘' : 'Ctrl';
  const hint = document.querySelector('.sendHint');
  if (hint)
    hint.innerHTML =
      (view.enterSends ? '' : '<kbd>' + shortcut + '</kbd> + ') +
      '<kbd>Enter</kbd> で送信' +
      (view.enterSends ? ' · Shift + Enter で改行' : '');
  $('send').setAttribute(
    'aria-keyshortcuts',
    view.enterSends ? 'Enter Control+Enter Meta+Enter' : 'Control+Enter Meta+Enter',
  );
}
if (systemDark.addEventListener) systemDark.addEventListener('change', paintAppearance);
else systemDark.addListener(paintAppearance);
function showAppearance() {
  parkStudio();
  appearancePreview = Object.assign({}, appearance);
  const choice = (key, label, options) =>
    '<h3>' +
    label +
    '</h3><div class="choices" role="group" aria-label="' +
    label +
    '">' +
    options
      .map(
        ([id, text, k]) =>
          '<button data-act="chooseAppearance" data-key="' +
          key +
          '" data-id="' +
          id +
          '">' +
          (k ? icon(k) : '') +
          text +
          '</button>',
      )
      .join('') +
    '</div>';
  sheet(
    'appearance',
    '表示と入力',
    '<div class="scroll appearance">' +
      choice('theme', 'テーマ', [
        ['system', '端末に合わせる', 'display'],
        ['light', 'ライト', 'sun'],
        ['dark', 'ダーク', 'moon'],
      ]) +
      choice('font', '会話の文字サイズ', [
        [15, '小'],
        [16, '標準'],
        [18, '大'],
        [20, '特大'],
      ]) +
      '<div class="sampleText">' +
      icon('star') +
      'こんにちは、Nagiです。<br>この大きさで会話を表示します。</div>' +
      choice('enterSends', 'Enter キーの動作', [
        ['false', '改行する'],
        ['true', '送信する'],
      ]) +
      '<p class="hint" id="enterHint"></p>' +
      (Native.desktop
        ? '<div class="keys"><div>履歴を検索 <kbd>' +
          (/Mac/.test(navigator.platform) ? '⌘' : 'Ctrl') +
          ' K</kbd></div><div>会話内を検索 <kbd>' +
          (/Mac/.test(navigator.platform) ? '⌘' : 'Ctrl') +
          ' F</kbd></div><div>閉じる・ホームに戻る <kbd>Esc</kbd></div></div>'
        : '') +
      '</div><div class="sheetFoot">' +
      button('saveAppearance', 'check', '設定を保存', '', 'primary') +
      '</div>',
    false,
    parkedSettings ? 'cancel' : '',
  );
  refreshAppearance();
}
function refreshAppearance() {
  panel
    .querySelectorAll('[data-key]')
    .forEach((el) =>
      el.setAttribute(
        'aria-pressed',
        String(appearancePreview[el.dataset.key]) === el.dataset.id ? 'true' : 'false',
      ),
    );
  $('enterHint').textContent = appearancePreview.enterSends
    ? '改行は Shift + Enter。日本語の変換中は送信しません。'
    : '送信は ' +
      (/Mac/.test(navigator.platform) ? '⌘' : 'Ctrl') +
      ' + Enter または送信ボタンから。';
  paintAppearance();
}
function chooseAppearance(key, id) {
  appearancePreview[key] = key === 'font' ? Number(id) : key === 'enterSends' ? id === 'true' : id;
  refreshAppearance();
}
function leaveAppearance() {
  appearancePreview = null;
  paintAppearance();
  if (parkedSettings) restoreStudio();
  else close();
  resize();
}
async function saveAppearance() {
  locked = true;
  try {
    appearance = await call('appearance', appearancePreview);
    state.appearance = appearance;
  } finally {
    locked = false;
  }
  leaveAppearance();
  toast('表示と入力の設定を保存しました');
}

// Match both limits in the native engine. HTML maxlength counts UTF-16
// units and can silently cut a pasted Japanese prompt in the middle.
const utf8 = new TextEncoder();
function promptMeter(raw, image) {
  const text = raw.trim();
  const limit = image ? 12000 : 8192;
  const length = Array.from(text).length;
  const bytes = image ? 0 : utf8.encode(text).length;
  const invalid = length > limit || bytes > 16000 || text.includes('\0');
  let label = length.toLocaleString('ja') + ' / ' + limit.toLocaleString('ja') + ' 文字';
  if (bytes >= 12000) label += ' · ' + bytes.toLocaleString('ja') + ' / 16,000 バイト';
  if (invalid)
    label = text.includes('\0') ? '使えない文字が含まれています' : '上限を超えています　' + label;
  return { invalid, label, show: invalid || length >= 500 || bytes >= 12000 };
}
function refreshMeter() {
  const value = input.value;
  const meter =
    value.length < 500 && !value.includes('\0')
      ? { show: false, invalid: false }
      : promptMeter(value, isImage());
  const count = $('inputCount');
  count.hidden = !meter.show;
  count.classList.toggle('invalid', meter.invalid);
  const label = meter.show ? meter.label : '';
  if (count.textContent !== label) count.textContent = label;
  input.setAttribute('aria-invalid', String(meter.invalid));
  $('send').disabled = !busy && meter.invalid;
  $('send').classList.toggle('stop', !!busy);
  $('send').classList.toggle('ready', !!value.trim());
}

// Only emit known markup. Model output, including links and HTML, never
// becomes a navigation target, executable content, or an external request.
function inlineText(text) {
  let html = '',
    from = 0;
  const tokens = /\x60([^\x60\n]+)\x60|\*\*([^*\n]+)\*\*|~~([^~\n]+)~~/g;
  let m;
  while ((m = tokens.exec(text))) {
    const tag = m[1] ? 'code' : m[2] ? 'strong' : 'del';
    html +=
      esc(text.slice(from, m.index)) +
      '<' +
      tag +
      '>' +
      esc(m[1] || m[2] || m[3]) +
      '</' +
      tag +
      '>';
    from = tokens.lastIndex;
  }
  return html + esc(text.slice(from));
}
function tableCells(line) {
  return line
    .trim()
    .replace(/^\||\|$/g, '')
    .split('|')
    .map((s) => s.trim());
}
function splitThought(text) {
  const raw = String(text || '').replace(/\r\n?/g, '\n');
  const m = raw.match(/^\s*<think>\n?([\s\S]*?)(?:<\/think>\s*([\s\S]*)|$)/);
  if (m) {
    const closed = raw.includes('</think>');
    return { thought: m[1].trim(), answer: closed ? (m[2] || '').trim() : '', open: !closed };
  }
  const g = raw.match(/^\s*<\|channel>thought\n?([\s\S]*?)(?:<channel\|>\s*([\s\S]*)|$)/);
  if (g) {
    const closed = raw.includes('<channel|>');
    return { thought: g[1].trim(), answer: closed ? (g[2] || '').trim() : '', open: !closed };
  }
  return { thought: '', answer: raw, open: false };
}
function format(text) {
  const split = splitThought(text);
  let prefix = '';
  if (split.thought) {
    prefix =
      '<details class="thoughtBlock"><summary>思考過程</summary><div class="thoughtBody">' +
      esc(split.thought).replace(/\n/g, '<br>') +
      '</div></details>';
    if (!split.answer) return prefix;
  }
  const lines = split.answer.split('\n');
  let out = prefix,
    group = '';
  function endGroup() {
    if (group) out += '</' + group + '>';
    group = '';
  }
  function beginGroup(tag, start = '') {
    if (tag === group) return;
    endGroup();
    group = tag;
    out += '<' + tag + start + '>';
  }
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    let m;
    if (!line.trim()) {
      endGroup();
    } else if ((m = line.match(/^ {0,3}(\x60{3,}|~{3,})(.*)$/))) {
      endGroup();
      const fence = m[1];
      const fenceChar = fence[0];
      const info = m[2].trim();
      const block = [];
      const closeRe = new RegExp('^ {0,3}' + fenceChar + '{' + fence.length + ',}\\s*$');
      if (info.endsWith(fence) && info.length > fence.length) {
        block.push(m[2].slice(0, m[2].lastIndexOf(fence)));
      } else {
        while (++i < lines.length && !closeRe.test(lines[i])) block.push(lines[i]);
      }
      const language = /^[a-z0-9_+#.-]{1,30}$/i.test(info) ? info : 'コード';
      out +=
        '<div class="codeBlock"><div class="codeHead"><span>' +
        esc(language) +
        '</span>' +
        button('copyCode', 'copy', 'コードをコピー', '', 'codeCopy') +
        '</div>' +
        '<pre tabindex="0"><code>' +
        esc(block.join('\n')) +
        '</code></pre></div>';
    } else if ((m = line.match(/^ {0,3}(#{1,6})\s+(.+)$/))) {
      endGroup();
      const level = Math.min(m[1].length + 1, 6);
      out += '<h' + level + '>' + inlineText(m[2]) + '</h' + level + '>';
    } else if (/^ {0,3}(-{3,}|\*{3,}|_{3,})\s*$/.test(line)) {
      endGroup();
      out += '<hr>';
    } else if ((m = line.match(/^\s*(?:[-+*]|(\d{1,8})[.)])\s+(.+)$/))) {
      beginGroup(m[1] ? 'ol' : 'ul', m[1] ? ' start="' + Number(m[1]) + '"' : '');
      out += '<li>' + inlineText(m[2]) + '</li>';
    } else if (
      line.includes('|') &&
      i + 1 < lines.length &&
      lines[i + 1].includes('|') &&
      tableCells(lines[i + 1]).every((x) => /^:?-{3,}:?$/.test(x))
    ) {
      endGroup();
      const row = (cells, tag) =>
        '<tr>' +
        cells.map((cell) => '<' + tag + '>' + inlineText(cell) + '</' + tag + '>').join('') +
        '</tr>';
      out +=
        '<div class="tableScroll" tabindex="0"><table><thead>' +
        row(tableCells(line), 'th') +
        '</thead><tbody>';
      i++;
      while (i + 1 < lines.length && lines[i + 1].includes('|'))
        out += row(tableCells(lines[++i]), 'td');
      out += '</tbody></table></div>';
    } else {
      const quote = /^ {0,3}> ?/.test(line);
      const tag = quote ? 'blockquote' : 'p';
      if (group === tag) out += '\n';
      beginGroup(tag);
      out += inlineText(quote ? line.replace(/^ {0,3}> ?/, '') : line);
    }
  }
  endGroup();
  return out;
}

// Highlight only the selected occurrence. A search for a single common
// character must not create thousands of extra elements in long threads.
let matches = [],
  hit = -1,
  highlighted = [];
function unmark() {
  for (const { original, span } of highlighted) {
    if (span && span.isConnected) span.replaceWith(original);
  }
  highlighted = [];
}
function showHit(step) {
  unmark();
  const count = matches.length;
  $('findCount').textContent = count
    ? ((hit + step + count) % count) + 1 + ' / ' + count
    : $('findText').value.trim()
      ? '0 件'
      : '';
  $('findBar')
    .querySelectorAll('[data-act$="Hit"]')
    .forEach((el) => (el.disabled = !count));
  if (!count) return;
  hit = (hit + step + count) % count;
  const { nodes, start, end } = matches[hit];
  for (const { original, offset } of nodes) {
    if (!original || !original.isConnected) continue;
    const text = original.data;
    if (offset >= end) break;
    if (offset + text.length <= start) continue;
    const a = Math.max(0, start - offset),
      b = end - offset;
    const span = document.createElement('span');
    const mark = document.createElement('mark');
    mark.textContent = text.slice(a, b);
    span.append(text.slice(0, a), mark, text.slice(b));
    original.replaceWith(span);
    highlighted.push({ original, span });
  }
  if (highlighted.length && highlighted[0].span.firstElementChild)
    highlighted[0].span.firstElementChild.scrollIntoView({ block: 'center', inline: 'nearest' });
  updateLatest();
}
function searchThread(previous = 0) {
  unmark();
  matches = [];
  hit = -1;
  const needle = $('findText').value.trim();
  if (needle) {
    const literal = new RegExp(needle.replace(/[.*+?^$()|[\]\\]/g, '\\$&'), 'gi');
    main
      .querySelectorAll(
        '.user, .thoughtBody, .answer > p, .answer > h2, .answer > h3, .answer > h4, .answer > h5, .answer > h6, .answer li, .answer th, .answer td, .answer pre, .answer blockquote',
      )
      .forEach((block) => {
        const walker = document.createTreeWalker(block, NodeFilter.SHOW_TEXT);
        const nodes = [];
        let text = '',
          original,
          found;
        while ((original = walker.nextNode())) {
          nodes.push({ original, offset: text.length });
          text += original.data;
        }
        while ((found = literal.exec(text)))
          matches.push({ nodes, start: found.index, end: literal.lastIndex });
      });
  }
  if (typeof previous === 'number' && previous >= 0 && matches.length)
    hit = Math.min(previous, matches.length - 1) - 1;
  showHit(1);
}
function findInThread() {
  if (!state.chat || inMenu()) return;
  $('findBar').hidden = false;
  $('findChat').setAttribute('aria-expanded', 'true');
  $('findText').focus();
  $('findText').select();
  $('findText').oninput = searchThread;
  $('findText').onkeydown = (e) => {
    if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
      e.preventDefault();
      showHit(e.shiftKey ? -1 : 1);
    }
  };
  searchThread();
}
function endFind(restore) {
  if ($('findBar').hidden) return;
  unmark();
  matches = [];
  $('findText').value = '';
  $('findBar').hidden = true;
  $('findChat').setAttribute('aria-expanded', 'false');
  if (restore) $('findChat').focus({ preventScroll: true });
  updateLatest();
}

const nearBottom = () => main.scrollHeight - main.clientHeight - main.scrollTop < 72;
function updateLatest() {
  $('latest').hidden = !state || !state.chat || inMenu() || nearBottom();
}
let elapsedTimer = 0,
  startedAt = 0,
  timedJob = '';
function trackGeneration() {
  if (!busy) {
    clearInterval(elapsedTimer);
    elapsedTimer = 0;
    timedJob = '';
    return;
  }
  if (timedJob === busy) return;
  timedJob = busy;
  startedAt = Date.now();
  clearInterval(elapsedTimer);
  elapsedTimer = setInterval(() => {
    const elapsed = $('elapsed');
    if (!elapsed || document.hidden) return;
    const seconds = Math.max(0, Math.floor((Date.now() - startedAt) / 1000));
    elapsed.textContent = Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0');
  }, 1000);
}
