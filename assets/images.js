'use strict';

// Format definitions and file roles come from Rust, just like the engine job.
// This screen stores opaque SAF selection tokens, never a user-supplied path.
let imageDraft;
function imageFormat(id) {
  return state.imageFormats.find((f) => f.id === (id || 'sd15'));
}
function imageLabel(model) {
  const f = imageFormat(model.imageFormat);
  return f ? f.name : '未対応の方式';
}
function activeFormat() {
  return active().type === 'image' && active().id ? imageFormat(active().imageFormat) : null;
}
function canUseLora(model) {
  const f = model.type === 'image' && imageFormat(model.imageFormat);
  return model.type === 'chat' || (f && f.lora);
}
function imageRegistration() {
  imageDraft = { method: '', items: {}, autoName: '', error: '' };
  return '<section id="imageFiles"></section>';
}
function renderFiles() {
  const d = imageDraft;
  const selected = d.method && imageFormat(d.method);
  const parts = selected
    ? selected.parts
    : [{ role: 'base', title: 'モデル本体', example: '単体モデルまたは分割モデルの本体' }];
  const missing = parts.filter((p) => !d.items[p.role]);
  const total = parts.reduce((sum, p) => sum + (d.items[p.role] ? d.items[p.role].size : 0), 0);
  const issues = d.items.base && d.items.base.probe.issues;
  const mismatch = issues && selected && issues[selected.id];
  const error =
    d.error ||
    mismatch ||
    (total + d.reserve > d.free
      ? 'コピーにはあと' + missingSpace(total + d.reserve - d.free) + '以上の空きが必要です。'
      : '');
  const formats = state.imageFormats
    .map(
      (f) =>
        '<button data-act="chooseFormat" aria-pressed="' +
        (d.method === f.id) +
        '" data-id="' +
        esc(f.id) +
        '"><strong>' +
        esc(f.name) +
        '</strong><small>' +
        f.parts.length +
        'ファイル<br>' +
        (f.verifiedOn
          ? '<span>' + esc(f.verifiedOn) + '</span> <span>対応済み</span>'
          : '試験中') +
        '</small></button>',
    )
    .join('');
  const slots = parts
    .map((p, i) => {
      const item = d.items[p.role];
      const ok = item && selected && !(p.role === 'base' && mismatch);
      return (
        '<button class="imageSlot' +
        (ok ? ' ready' : '') +
        '" data-act="pick" data-id="' +
        esc(p.role) +
        '"><i>' +
        (ok ? icon('check') : i + 1) +
        '</i><span><b>' +
        esc(p.title) +
        '</b><small>' +
        (item ? esc(item.file) + ' · ' + modelSpace(item.size) : esc(p.example)) +
        '</small></span>' +
        icon(item ? 'swap' : 'folder') +
        '</button>'
      );
    })
    .join('');
  const info = !selected
    ? d.items.base
      ? '自動判定できませんでした。方式を選ぶと構成を再確認します。'
      : '本体を選ぶと中身から方式を判定します。手動での選択もできます。'
    : selected.instructions;
  // A low-space or wrong-file message must not hide the remaining roles.
  const pending =
    selected && missing.length ? '未選択　' + missing.map((p) => p.title).join('・') : '';
  const capacity = total && !error && !pending ? 'コピーする容量　' + modelSpace(total) : '';
  $('imageFiles').innerHTML =
    '<div class="imageLead"><b>画像生成の方式</b>' +
    (d.method ? '<button data-act="chooseFormat" data-id="">自動に戻す</button>' : '') +
    '</div><div class="methodChoices">' +
    formats +
    '</div>' +
    '<p class="hint">' +
    esc(info) +
    '</p>' +
    slots +
    '<div id="fileFeedback" role="status" class="' +
    (error ? 'transferError' : 'hint') +
    '">' +
    [error, pending, capacity].filter(Boolean).map(esc).join('<br>') +
    '</div>';
  $('install').disabled = !!mismatch || total + d.reserve > d.free || !selected || !!missing.length;
  $('imageLora').hidden = !!selected && !selected.lora;
}
function chooseFormat(id) {
  const d = imageDraft;
  if (d.method !== id) {
    const base = d.items.base;
    d.items = base && id && (!base.probe.format || id === base.probe.format) ? { base } : {};
    if (!d.items.base && $('name').value === d.autoName) $('name').value = '';
    d.method = id;
  }
  d.error = '';
  renderFiles();
}
async function pickImage(role) {
  if (!role || locked) return;
  const d = imageDraft;
  const previous = d.items[role];
  locked = true;
  try {
    const item = await call('pick', { slot: role });
    if (item.cancelled || d !== imageDraft || mode !== 'register') return;
    const p = item.probe;
    if (!p || !item.token) throw new Error('ファイルの中身を確認できません。');
    if (p.format) {
      const f = imageFormat(p.format);
      const part = f && f.parts.find((v) => v.role === p.role);
      if (!part) throw new Error('未対応のファイルです。');
      if (role !== p.role)
        throw new Error('「' + part.title + '」用のファイルです。選択欄を確認してください。');
      if (d.method && d.method !== p.format)
        throw new Error(f.name + '用です。方式を変更するか、別のファイルを選んでください。');
      d.method = p.format;
    } else if (role !== 'base') {
      throw new Error('追加ファイルの構成が一致しません。指定のファイルを選んでください。');
    }
    d.items[role] = item;
    d.free = item.free;
    d.reserve = item.reserve;
    d.error = '';
    if (role === 'base' && (!$('name').value || $('name').value === d.autoName)) {
      d.autoName = Array.from(item.file.replace(/\.[^.]+$/, ''))
        .slice(0, 60)
        .join('');
      $('name').value = d.autoName;
    }
  } catch (e) {
    delete d.items[role];
    if (role === 'base' && $('name') && $('name').value === d.autoName) $('name').value = '';
    d.error = e.message;
  } finally {
    locked = false;
    if (mode === 'register' && d === imageDraft && $('imageFiles')) {
      renderFiles();
      const feedback = $('fileFeedback');
      if (d.error || feedback.classList.contains('transferError')) {
        feedback.scrollIntoView({ block: 'nearest' });
      } else if (d.method && d.items[role] !== previous) {
        // The detected format can add rows below the visible area. On a
        // short landscape screen keep the next required picker in view.
        const next = $('imageFiles').querySelector('.imageSlot:not(.ready)');
        feedback.scrollIntoView({ block: 'nearest' });
        if (next) next.scrollIntoView({ block: 'nearest' });
      }
    }
  }
}
async function installImage() {
  const d = imageDraft;
  const format = imageFormat(d.method);
  if (!d.method || !format || $('install').disabled) return;
  const name = $('name').value.trim();
  if (!name || !uniqueLabel(name, state.models)) {
    toast(name ? '同じ表示名のモデルがあります。名前を変えてください' : '表示名を入力してください');
    $('name').focus();
    return;
  }
  const tokens = {};
  format.parts.forEach((p) => {
    tokens[p.role] = d.items[p.role].token;
  });
  const newChat = inMenu();
  startTransfer(false);
  let value;
  try {
    value = await call('register', {
      type: 'image',
      imageFormat: format.id,
      name,
      tokens,
      newChat,
    });
  } catch (e) {
    if (transferCancelled) toast(e.message);
    else d.error = e.message;
  } finally {
    endTransfer();
  }
  if (!value) {
    renderFiles();
    if (d.error) $('fileFeedback').scrollIntoView({ block: 'nearest' });
    return;
  }
  imageDraft = null;
  useModel(value);
  toast(format.name + 'を登録しました');
}
