'use strict';
// LoRA files live in a shared library. The base-model picker changes which
// model is being edited; it never changes the active conversation or prompt.
let loraType = 'image',
  targetId = '',
  loraOrigin = '',
  parkedSettings = null,
  importChoice = null;
function loraScreen() {
  return ['lora', 'loraImport', 'forgetLora'].indexOf(mode) !== -1;
}
function resetLoraNavigation() {
  parkedSettings = null;
  importChoice = null;
  loraOrigin = '';
}
function loraBase(kind, prefer) {
  const choices = state.models.filter((m) => m.type === kind && canUseLora(m));
  return (
    choices.find((m) => m.id === prefer) || choices.find((m) => m.id === state.active) || choices[0]
  );
}
function loraLink(kind) {
  const target = loraBase(kind);
  const labels = ((target && target.loras) || []).map((v) => v.name + ' × ' + v.weight);
  return (
    '<button class="loraLink" data-act="lora" data-id="' +
    kind +
    '">' +
    icon('layers') +
    '<b>LoRA</b><span>' +
    esc(labels.join(' / ') || '追加・設定') +
    '</span>' +
    icon('next') +
    '</button>'
  );
}
// Preserve unsaved fields, listeners and scroll position across child sheets.
function parkStudio() {
  if (mode !== 'settings') return;
  parkedSettings = { nodes: document.createDocumentFragment(), y: $('settingsScroll').scrollTop };
  while (panel.firstChild) parkedSettings.nodes.appendChild(panel.firstChild);
}
function restoreStudio() {
  if (mode === 'hardware') stopHardware();
  if (mode === 'wifi') stopWifiRefresh();
  if (!parkedSettings) return;
  const parked = parkedSettings;
  resetLoraNavigation();
  panel.innerHTML = '';
  panel.appendChild(parked.nodes);
  mode = 'settings';
  panel.dataset.mode = mode;
  panel.setAttribute('aria-label', '生成設定');
  panel.querySelectorAll('.loraLink').forEach((el) => (el.outerHTML = loraLink(el.dataset.id)));
  panel.focus();
  $('settingsScroll').scrollTop = parked.y;
  wifiLabels();
}
function backLora() {
  if (mode !== 'lora') {
    renderLora();
    return;
  }
  if (parkedSettings) {
    restoreStudio();
    return;
  }
  if (loraOrigin === 'storage') {
    showStorage().catch(report);
    return;
  }
  if (loraOrigin === 'register') {
    registration(loraType);
    return;
  }
  close();
}
function openLora(kind) {
  loraOrigin = mode;
  parkStudio();
  loraType =
    kind ||
    (state.models.some((m) => m.type === 'image') || state.loras.some((m) => m.type === 'image')
      ? 'image'
      : 'chat');
  targetId = '';
  renderLora();
}
function adapterItem(m, base) {
  const ref = base && (base.loras || []).find((a) => a.id === m.id);
  const v = ref ? ref.weight : 0.8;
  const label = esc(m.name);
  const count = state.models.filter((b) => (b.loras || []).some((a) => a.id === m.id)).length;
  return `<div class="adapter ${ref ? 'on' : ''}">
    <div class="adapterHead">
      <span class="diskName"><strong>${label}</strong><small>${modelSpace(m.size)}${count ? ' · ' + count + 'モデルで有効' : ''}</small></span>
      <button class="toggle" data-act="toggleLora" data-id="${m.id}" role="switch" aria-checked="${!!ref}" aria-label="${label}を使う" ${base ? '' : 'disabled'}><i></i></button>
      ${button('forgetLora', 'trash', m.name + 'を削除', m.id)}
    </div>
    ${ref ? strengthControl(v, m.id, label) : ''}
  </div>`;
}
function strengthControl(value, id, label) {
  return `<label class="strength">強さ<input type="range" class="weight" min="0.05" max="2" step="0.05" aria-label="${label}の強さ" value="${value}" data-id="${id}"><output>${value.toFixed(2)}</output></label>`;
}
function bindStrength() {
  panel.querySelectorAll('.weight').forEach((slider) => {
    progressTrack(slider);
    slider.oninput = () => {
      progressTrack(slider);
      slider.nextElementSibling.textContent = (+slider.value).toFixed(2);
    };
    if (slider.dataset.id)
      slider.onchange = () => {
        updateLora(slider.dataset.id, +slider.value).catch(report);
      };
  });
}
function renderLora(keepY) {
  const scroll = keepY && $('adapterScroll') ? $('adapterScroll').scrollTop : 0;
  const art = loraType === 'image',
    base = loraBase(loraType, targetId);
  targetId = base ? base.id : '';
  const models = state.models.filter((m) => m.type === loraType && canUseLora(m));
  const items = state.loras.filter((m) => m.type === loraType);
  const count = base && base.loras ? base.loras.length : 0;
  const format = art ? '画像モデル用 · .safetensors' : 'チャット用 · .gguf';
  const summary = art
    ? 'ベースモデルの方式に合う .safetensors 形式のLoRAを使えます。'
    : 'ベースモデルと同じ構成で学習したGGUF形式のLoRAが必要です。';
  const deviceOk = !art || !Native.images || Native.images();
  const tabs =
    loraOrigin === 'storage'
      ? `<div class="choices storageTabs"><button data-act="backLora">${icon('layers')}モデル</button><button class="active" aria-pressed="true">LoRA（${state.loras.length}）</button></div>`
      : '';
  const actions = button('pickLora', 'plus', 'LoRAを追加', '', 'primary');
  const picker = models
    .map(
      (m) =>
        '<option value="' +
        m.id +
        '" ' +
        (m.id === targetId ? 'selected' : '') +
        '>' +
        esc(m.name) +
        '</option>',
    )
    .join('');
  const title = loraOrigin === 'storage' ? 'モデル管理' : 'LoRAの設定';
  sheet(
    'lora',
    title,
    `
    <div id="adapterScroll" class="scroll">
    ${tabs}
    <div class="adapterType">
      <button data-act="loraKind" data-id="image" aria-pressed="${art}">${icon('image')}画像生成</button>
      <button data-act="loraKind" data-id="chat" aria-pressed="${!art}">${icon('chat')}チャット</button>
    </div>
    ${base ? `<label for="loraBase">ベースモデル</label><select id="loraBase">${picker}</select>` : '<p class="callout">' + (deviceOk ? 'LoRAの追加は先にできます。使うには' + (art ? '画像' : 'チャット') + 'モデルも登録してください。' : '画像生成には64ビット端末が必要です。') + '</p>'}
    <div class="settingTitle"><h3>LoRA</h3><span>${base ? count + ' / 3 件を使用中' : items.length + ' 件を登録済み'}</span></div>
    ${items.length ? items.map((m) => adapterItem(m, base)).join('') : '<div class="empty">' + glyph('layers') + '登録済みのLoRAはありません<br><small>' + format + '</small></div>'}
    <p class="hint">${summary}${base ? ' 選択と強さはモデルごとに自動保存します。' : ''}</p>
    ${deviceOk ? actions : ''}
    ${items.length && deviceOk ? '<p class="hint formatNote">' + format + '</p>' : ''}
    </div>`,
    false,
    loraOrigin === 'storage' ? '' : 'backLora',
  );
  if ($('loraBase'))
    $('loraBase').onchange = () => {
      targetId = $('loraBase').value;
      renderLora();
    };
  bindStrength();
  $('adapterScroll').scrollTop = scroll;
}
async function updateLora(id, weight) {
  if (locked) return;
  const base = loraBase(loraType, targetId);
  if (!base) return;
  const items = (base.loras || []).map((a) => ({ id: a.id, weight: a.weight }));
  const i = items.findIndex((v) => v.id === id);
  if (weight !== undefined) {
    if (i < 0) return;
    items[i].weight = weight;
  } else if (i >= 0) items.splice(i, 1);
  else if (items.length < 3) items.push({ id, weight: (base.loraWeights || {})[id] || 0.8 });
  else {
    toast('同時に使えるLoRAは3件までです');
    return;
  }
  locked = true;
  try {
    const v = await call('setLoras', { id: base.id, loras: items });
    draw(v, false);
  } finally {
    locked = false;
    renderLora(true);
  }
}
async function pickLora() {
  const item = await runLocked(() => call('pick'));
  if (!item || item.cancelled || mode !== 'lora') return;
  const ext = loraType === 'image' ? '.safetensors' : '.gguf';
  const issue = fileIssue(item, loraType);
  if (issue) {
    toast(issue);
    return;
  }
  importChoice = item;
  const base = loraBase(loraType, targetId);
  const apply = base && (base.loras || []).length < 3;
  const title = Array.from(item.file.slice(0, -ext.length)).slice(0, 60).join('');
  sheet(
    'loraImport',
    'LoRAを追加',
    `
    <div class="scroll">
    <p class="hint fileLabel">${icon('folder')}<span>${esc(item.file)}${item.size > 0 ? ' · ' + modelSpace(item.size) : ''}</span></p>
    <label for="loraName">表示名</label><input id="loraName" maxlength="60" value="${esc(title)}" placeholder="LoRAの名前">
    ${apply ? '<p class="hint">適用先　<strong>' + esc(base.name) + '</strong></p>' + strengthControl(0.8, '', esc(title)) : base ? '<p class="hint">すでに3件使用中です。登録後、別のLoRAをオフにしてから使えます。</p>' : ''}
    <p class="hint">端末内にコピーします。信頼できる配布元のファイルを選んでください。</p>
    <button class="primary" id="install" data-act="installLora" data-id="${apply ? base.id : ''}">${apply ? '追加して使う' : '追加する'}</button>
    ${apply ? button('installLora', '', '追加のみ', '', 'line spaced') : ''}
    </div>`,
    false,
    'backLora',
  );
  bindStrength();
}
async function installLora(target) {
  if (mode !== 'loraImport' || !importChoice) return;
  const name = $('loraName').value.trim();
  if (!name) {
    $('loraName').focus();
    return;
  }
  const weight = target ? +panel.querySelector('.weight').value : 0.8;
  if (!uniqueLabel(name,state.loras.filter(m => m.type === loraType))) {
    toast('同じ名前のLoRAがあります。名前を変えてください');
    $('loraName').focus();
    return;
  }
  startTransfer(false);
  let v;
  try {
    v = await call('registerLora', { name, type: loraType, target: target || '', weight });
  } finally { endTransfer(); }
  draw(v, false);
  renderLora();
  importChoice = null;
  toast(target ? 'LoRAを追加して有効にしました' : 'LoRAを追加しました');
}
function confirmLora(id) {
  const item = state.loras.find((v) => v.id === id);
  if (!item) return;
  const affected = state.models.filter((m) => (m.loras || []).some((v) => v.id === id));
  sheet(
    'forgetLora',
    'LoRAを削除しますか？',
    '<div class="scroll stack"><div class="confirmName">' +
      glyph('layers') +
      '<strong>' +
      esc(item.name) +
      '</strong></div>' +
      '<p class="hint">アプリ内のコピー（' +
      modelSpace(item.size) +
      '）を削除します。' +
      (affected.length ? '使用中の' + affected.length + 'モデルからも外れます。' : '') +
      '元ファイル、ベースモデル、会話、生成画像は残ります。</p>' +
      button('eraseLora', 'trash', '削除する', id, 'danger') +
      button('cancel', '', 'キャンセル', '', 'line') +
      '</div>',
  );
}
async function loraAction(act, id) {
  switch (act) {
    case 'lora':
      openLora(id);
      break;
    case 'loraKind':
      loraType = id;
      targetId = '';
      renderLora();
      break;
    case 'backLora':
      backLora();
      break;
    case 'toggleLora':
      await updateLora(id);
      break;
    case 'pickLora':
      await pickLora();
      break;
    case 'installLora':
      await installLora(id);
      break;
    case 'forgetLora':
      confirmLora(id);
      break;
    case 'eraseLora':
      locked = true;
      try {
        draw(await call('forgetLora', { id }), false);
        renderLora();
        toast('LoRAを削除しました');
      } finally {
        locked = false;
      }
      break;
  }
}
