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
function imageFormatSummary() {
  const list = state.imageFormats || [];
  if (list.length <= 4) return list.map((f) => esc(f.name)).join(' · ');
  return 'SD 1.5 · SDXL · FLUX · Anima <span>他' + (list.length - 4) + '方式</span>';
}
function canUseLora(model) {
  const f = model.type === 'image' && imageFormat(model.imageFormat);
  return model.type === 'chat' || (f && f.lora);
}
function imageRegistration(saved) {
  imageDraft = saved || { method: '', items: {}, autoName: '', error: '' };
  return '<section id="imageFiles"></section>';
}
function imageComponent(id) {
  return (state.imageComponents || []).find((c) => c.id === id);
}
function componentInfo(id) {
  return (state.componentState && state.componentState[id]) || { ready: false, bytes: 0, partBytes: 0 };
}
function presetButtons(part, baseVariant) {
  if (!isFourEdition() || !part.presets || !part.presets.length) return '';
  const filtered = part.presets.filter((pid) => {
    const c = imageComponent(pid);
    return c && (!baseVariant || !c.variant || c.variant === baseVariant);
  });
  const multi = filtered.length > 1;
  const rows = filtered
    .map((pid) => {
      const c = imageComponent(pid);
      if (!c) return '';
      const info = componentInfo(pid);
      const badge = c.uncensored
        ? '<span class="presetBadge uncensored">無検閲</span>'
        : multi
          ? '<span class="presetBadge">標準</span>'
          : '';
      const act = info.ready ? 'useComponent' : 'downloadComponent';
      const detail = info.ready
        ? '保存済みを使う'
        : info.partBytes > 0
          ? '再開 · ' + modelSpace(info.partBytes) + ' / ' + modelSpace(c.bytes)
          : modelSpace(c.bytes);
      return (
        '<button class="presetBtn' +
        (info.ready ? ' cached' : '') +
        '" data-act="' +
        act +
        '" data-id="' +
        esc(part.role + ':' + pid) +
        '">' +
        icon(info.ready ? 'check' : 'save') +
        '<span class="presetText"><b>' +
        esc(c.label) +
        badge +
        '</b><small>' +
        esc(c.note) +
        '</small></span><span class="presetSize">' +
        esc(detail) +
        '</span></button>'
      );
    })
    .join('');
  return rows ? '<div class="presetList">' + rows + '</div>' : '';
}
function flux2PairError(baseVariant, encoderVariant) {
  if (!baseVariant || !encoderVariant || baseVariant === encoderVariant) return '';
  return baseVariant === '9b'
    ? 'FLUX.2 Klein 9B本体にはQwen3 8Bエンコーダが必要です。qwen_3_8b.safetensors 等を選んでください。'
    : 'FLUX.2 Klein 4B本体にはQwen3 4Bエンコーダが必要です。qwen_3_4b.safetensors を選んでください。';
}
function requiredPartCount(f) {
  return f.parts.filter((p) => !p.optional).length;
}
function renderFiles() {
  const d = imageDraft;
  const selected = d.method && imageFormat(d.method);
  const parts = selected
    ? selected.parts
    : [{ role: 'base', title: 'モデル本体', example: '単体モデルまたは分割モデルの本体（.safetensors / .gguf）' }];
  const requiredParts = parts.filter((p) => !p.optional);
  const missing = requiredParts.filter((p) => !d.items[p.role]);
  const total = parts.reduce(
    (sum, p) => sum + (d.items[p.role] ? d.items[p.role].size + (d.items[p.role].pad || 0) : 0),
    0,
  );
  const copyTotal = parts.reduce((sum, p) => {
    const item = d.items[p.role];
    if (!item) return sum;
    const pad = item.pad || 0;
    return sum + (!item.componentId || pad > 0 ? item.size + pad : 0);
  }, 0);
  const freeKnown = typeof d.free === 'number' && typeof d.reserve === 'number';
  const lowSpace = freeKnown && copyTotal + d.reserve > d.free;
  const issues = d.items.base && d.items.base.probe.issues;
  const mismatch = issues && selected && issues[selected.id];
  const baseVariant =
    selected && selected.id === 'flux2klein' && d.items.base && d.items.base.probe
      ? d.items.base.probe.variant || ''
      : '';
  const encVariant =
    selected && selected.id === 'flux2klein' && d.items.encoder && d.items.encoder.probe
      ? d.items.encoder.probe.variant || ''
      : '';
  const pairError = flux2PairError(baseVariant, encVariant);
  const error =
    d.error ||
    mismatch ||
    pairError ||
    (lowSpace
      ? 'コピーにはあと' + missingSpace(copyTotal + d.reserve - d.free) + '以上の空きが必要です。'
      : '');
  const verified = state.imageFormats.filter((f) => f.verifiedOn);
  const experimental = state.imageFormats.filter((f) => !f.verifiedOn);
  const verifiedCards = verified
    .map(
      (f) =>
        '<button class="methodCard verified" data-act="chooseFormat" aria-pressed="' +
        (d.method === f.id) +
        '" data-id="' +
        esc(f.id) +
        '"><span class="methodTop"><strong>' +
        esc(f.name) +
        '</strong><span class="methodCount">' +
        requiredPartCount(f) +
        'ファイル</span></span><small class="methodMeta"><span>' +
        esc(f.verifiedOn) +
        '</span> <span class="methodBadge">対応済み</span></small></button>',
    )
    .join('');
  const expCards = experimental
    .map(
      (f) =>
        '<button class="methodCard experimental" data-act="chooseFormat" aria-pressed="' +
        (d.method === f.id) +
        '" data-id="' +
        esc(f.id) +
        '"><strong>' +
        esc(f.name) +
        '</strong><small>' +
        requiredPartCount(f) +
        (f.flexible ? 'ファイル〜' : 'ファイル') +
        ' · 試験中</small></button>',
    )
    .join('');
  const slots = parts
    .map((p, i) => {
      const item = d.items[p.role];
      const ok = item && selected && !(p.role === 'base' && mismatch) && !(p.role === 'encoder' && pairError);
      const presets = !item && selected ? presetButtons(p, baseVariant) : '';
      const flags = [];
      if (item && item.componentId) flags.push('共有部品');
      if (item && item.probe && p.role === 'base') {
        if (item.probe.prediction === 'edm_v') flags.push('EDM V-pred検出');
        else if (item.probe.prediction === 'v' || item.probe.vpred) flags.push('V-pred検出');
        if (item.probe.ztsnr) flags.push('ZTSNR');
      }
      const clearBtn =
        item && p.optional
          ? '<button class="clearSlot" data-act="clearSlot" data-id="' +
            esc(p.role) +
            '">' +
            esc(p.title) +
            'を外す</button>'
          : '';
      return (
        '<button class="imageSlot' +
        (ok ? ' ready' : '') +
        (p.optional ? ' optional' : '') +
        '" data-act="pick" data-id="' +
        esc(p.role) +
        '"><i>' +
        (ok ? icon('check') : i + 1) +
        '</i><span><b>' +
        esc(p.title) +
        '</b><small>' +
        (item
          ? esc(item.file) +
            ' · ' +
            modelSpace(item.size) +
            (flags.length ? '（' + flags.join(' · ') + '）' : '')
          : esc(p.example)) +
        '</small></span>' +
        icon(item ? 'swap' : 'folder') +
        '</button>' +
        clearBtn +
        presets
      );
    })
    .join('');
  const info = !selected
    ? d.items.base
      ? '自動判定できませんでした。方式を選ぶか、「汎用（単体）」「汎用（分割構成）」をお試しください。'
      : '本体を選ぶと中身から方式を判定します（.safetensors / .gguf 対応）。手動での選択もできます。'
    : selected.instructions;
  // A low-space or wrong-file message must not hide the remaining roles.
  const pending =
    selected && missing.length ? '未選択　' + missing.map((p) => p.title).join('・') : '';
  const capacity =
    total && !error && !pending
      ? (copyTotal === total ? 'コピーする容量　' : '合計容量　') + modelSpace(total)
      : '';
  const countLabel =
    requiredParts.length + (parts.length > requiredParts.length ? 'ファイル〜' : 'ファイル');
  $('imageFiles').innerHTML =
    '<div class="imageMethods"><div class="imageLead"><b>画像生成の方式</b>' +
    (d.method
      ? '<button data-act="chooseFormat" data-id="">自動に戻す</button>'
      : '<span class="imageAuto">自動判定</span>') +
    '</div>' +
    (verifiedCards
      ? '<div class="methodSection">動作確認済み</div><div class="methodChoices verifiedGrid">' +
        verifiedCards +
        '</div>'
      : '') +
    (expCards
      ? '<div class="methodSection">試験中（その他の方式）</div><div class="methodChoices expGrid">' +
        expCards +
        '</div>'
      : '') +
    '</div><div class="imageSlotsWrap"><div class="imageSlotsHead"><b>ファイルを選択</b><span>' +
    (selected ? esc(selected.name) + ' · ' + countLabel : '本体から自動判定') +
    '</span></div><p class="hint imageHint">' +
    esc(info) +
    '</p>' +
    slots +
    '<div id="fileFeedback" role="status" class="' +
    (error ? 'transferError' : 'hint') +
    '">' +
    [error, pending, capacity].filter(Boolean).map(esc).join('<br>') +
    '</div></div>';
  $('install').disabled = !!mismatch || !!pairError || lowSpace || !selected || !!missing.length;
  $('imageLora').hidden = !!selected && !selected.lora;
}
function probeMatches(p) {
  if (!p) return [];
  if (Array.isArray(p.matches) && p.matches.length) return p.matches;
  return p.format ? [{ format: p.format, role: p.role }] : [];
}
function chooseFormat(id) {
  const d = imageDraft;
  if (d.method !== id) {
    const base = d.items.base;
    const baseMatches = base ? probeMatches(base.probe) : [];
    const nextFormat = id && imageFormat(id);
    const keepBase =
      base &&
      id &&
      ((nextFormat && nextFormat.flexible) ||
        !baseMatches.length ||
        baseMatches.some((m) => m.format === id && m.role === 'base'));
    d.items = keepBase ? { base } : {};
    if (!d.items.base && $('name').value === d.autoName) $('name').value = '';
    d.method = id;
  }
  d.error = '';
  renderFiles();
}
function clearImageSlot(role) {
  const d = imageDraft;
  if (!d || !role || !d.items[role]) return;
  delete d.items[role];
  d.error = '';
  renderFiles();
}
async function pickImage(role) {
  if (!role || locked) return;
  const d = imageDraft;
  const previous = d.items[role];
  locked = true;
  try {
    const currentFormat = d.method && imageFormat(d.method);
    const item = await call('pick', {
      slot: role,
      flexible: !!(currentFormat && currentFormat.flexible),
    });
    if (item.cancelled || d !== imageDraft || mode !== 'register') return;
    const p = item.probe;
    if (!p || !item.token) throw new Error('ファイルの中身を確認できません。');
    const matches = probeMatches(p);
    if (currentFormat && currentFormat.flexible) {
      if (p.issues && p.issues[d.method]) throw new Error(p.issues[d.method]);
    } else {
      if (matches.length) {
        const roleMatches = matches.filter((m) => m.role === role);
        const exact = d.method
          ? matches.find((m) => m.format === d.method && m.role === role)
          : roleMatches.length === 1
            ? roleMatches[0]
            : null;
        if (exact) {
          d.method = exact.format;
        } else {
          const sameFormat = d.method && matches.find((m) => m.format === d.method);
          if (sameFormat) {
            const f = imageFormat(sameFormat.format);
            const part = f && f.parts.find((v) => v.role === sameFormat.role);
            if (!part) throw new Error('未対応のファイルです。');
            throw new Error('「' + part.title + '」用のファイルです。選択欄を確認してください。');
          }
          if (d.method && roleMatches.length) {
            const names = Array.from(
              new Set(roleMatches.map((m) => (imageFormat(m.format) || {}).name).filter(Boolean)),
            );
            throw new Error(
              (names.length ? names.join('・') + '用です。' : '') +
                '方式を変更するか、別のファイルを選んでください。',
            );
          }
          if (!d.method && roleMatches.length > 1) {
            throw new Error('複数の方式で共通のファイルです。先に方式か本体を選んでください。');
          }
          const first = matches[0];
          const f = imageFormat(first.format);
          const part = f && f.parts.find((v) => v.role === first.role);
          if (!part) throw new Error('未対応のファイルです。');
          throw new Error('「' + part.title + '」用のファイルです。選択欄を確認してください。');
        }
      } else if (role !== 'base') {
        throw new Error('追加ファイルの構成が一致しません。指定のファイルを選んでください。');
      }
    }
    if (d.method === 'flux2klein' && role === 'encoder') {
      const baseVariant = d.items.base && d.items.base.probe ? d.items.base.probe.variant || '' : '';
      const pairErr = flux2PairError(baseVariant, p.variant || '');
      if (pairErr) throw new Error(pairErr);
    }
    if (d.method === 'flux2klein' && role === 'base' && d.items.encoder && d.items.encoder.probe) {
      if (flux2PairError(p.variant || '', d.items.encoder.probe.variant || '')) {
        delete d.items.encoder;
      }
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
    if (previous) {
      d.items[role] = previous;
    } else {
      delete d.items[role];
      if (role === 'base' && $('name') && $('name').value === d.autoName) $('name').value = '';
    }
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
        const next = $('imageFiles').querySelector('.imageSlot:not(.ready):not(.optional)');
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
    if (d.items[p.role]) tokens[p.role] = d.items[p.role].token;
  });
  const newChat = inMenu();
  startTransfer(false);
  let value;
  try {
    const baseProbe = d.items.base && d.items.base.probe;
    const detectedPred =
      baseProbe && (baseProbe.prediction === 'v' || baseProbe.prediction === 'edm_v')
        ? baseProbe.prediction
        : '';
    value = await call('register', {
      type: 'image',
      imageFormat: format.id,
      name,
      tokens,
      newChat,
      ...(detectedPred ? { prediction: detectedPred } : {}),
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
function applyPickedItem(d, role, item) {
  const p = item.probe;
  if (!p || !item.token) throw new Error('ファイルの中身を確認できません。');
  const currentFormat = d.method && imageFormat(d.method);
  const matches = probeMatches(p);
  if (currentFormat && currentFormat.flexible) {
    if (p.issues && p.issues[d.method]) throw new Error(p.issues[d.method]);
  } else {
    if (matches.length) {
      const roleMatches = matches.filter((m) => m.role === role);
      const exact = d.method
        ? matches.find((m) => m.format === d.method && m.role === role)
        : roleMatches.length === 1
          ? roleMatches[0]
          : null;
      if (exact) {
        d.method = exact.format;
      } else {
        const sameFormat = d.method && matches.find((m) => m.format === d.method);
        if (sameFormat) {
          const f = imageFormat(sameFormat.format);
          const part = f && f.parts.find((v) => v.role === sameFormat.role);
          if (!part) throw new Error('未対応のファイルです。');
          throw new Error('「' + part.title + '」用のファイルです。選択欄を確認してください。');
        }
        if (d.method && roleMatches.length) {
          const names = Array.from(
            new Set(roleMatches.map((m) => (imageFormat(m.format) || {}).name).filter(Boolean)),
          );
          throw new Error(
            (names.length ? names.join('・') + '用です。' : '') +
              '方式を変更するか、別のファイルを選んでください。',
          );
        }
        throw new Error('選択欄とファイルの役割が一致しません。');
      }
    } else if (role !== 'base') {
      throw new Error('追加ファイルの構成が一致しません。指定のファイルを選んでください。');
    }
  }
  if (d.method === 'flux2klein' && role === 'encoder') {
    const baseVariant = d.items.base && d.items.base.probe ? d.items.base.probe.variant || '' : '';
    const pairErr = flux2PairError(baseVariant, p.variant || '');
    if (pairErr) throw new Error(pairErr);
  }
  if (d.method === 'flux2klein' && role === 'base' && d.items.encoder && d.items.encoder.probe) {
    if (flux2PairError(p.variant || '', d.items.encoder.probe.variant || '')) {
      delete d.items.encoder;
    }
  }
  d.items[role] = item;
  d.free = item.free;
  d.reserve = item.reserve;
  d.error = '';
}
async function useComponentSlot(spec) {
  if (locked || !spec) return;
  const idx = spec.indexOf(':');
  if (idx <= 0) return;
  const role = spec.slice(0, idx);
  const cid = spec.slice(idx + 1);
  const d = imageDraft;
  locked = true;
  try {
    const item = await call('useComponent', { slot: role, id: cid });
    if (d !== imageDraft || mode !== 'register') return;
    applyPickedItem(d, role, item);
  } catch (e) {
    if (d === imageDraft) d.error = e.message;
  } finally {
    locked = false;
    if (mode === 'register' && d === imageDraft && $('imageFiles')) {
      renderFiles();
      const feedback = $('fileFeedback');
      if (d.error) feedback.scrollIntoView({ block: 'nearest' });
    }
  }
}
async function downloadComponentSlot(spec) {
  if (locked || !spec || !imageDraft) return;
  const idx = spec.indexOf(':');
  if (idx <= 0) return;
  const role = spec.slice(0, idx);
  const cid = spec.slice(idx + 1);
  const preset = imageComponent(cid);
  if (!preset) return;
  const savedDraft = imageDraft;
  const savedName = $('name') ? $('name').value : '';
  startTransfer(true, preset.label);
  let res;
  let errMsg = '';
  try {
    res = await call('downloadComponent', { id: cid });
  } catch (e) {
    if (transferCancelled) toast(e.message);
    else errMsg = e.message;
  } finally {
    endTransfer();
  }
  try {
    state.componentState = res && res.componentState
      ? res.componentState
      : await call('componentStatus');
  } catch (_) {}
  registration('image', savedDraft, savedName);
  if (res && !errMsg) {
    toast(preset.label + 'を保存しました');
    await useComponentSlot(role + ':' + cid);
  } else if (errMsg) {
    savedDraft.error = errMsg;
    renderFiles();
    $('fileFeedback').scrollIntoView({ block: 'nearest' });
  }
}
async function discardComponentCache(cid) {
  if (locked || !cid) return;
  locked = true;
  try {
    const res = await call('discardComponent', { id: cid });
    if (res && res.componentState) state.componentState = res.componentState;
  } finally {
    locked = false;
  }
  if (mode === 'storage') await showStorage();
  toast('共有部品を削除しました');
}
