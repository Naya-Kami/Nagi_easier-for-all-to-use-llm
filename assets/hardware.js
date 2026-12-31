'use strict';

// Query model names once per visit. Only physical memory needs live updates.
let stopHardware = () => {};

// Hardware is read once when settings open. Keep the draft and the request on
// this sheet so a slow driver can't update a later visit or undo a reset.
function setupCompute(selected) {
  const list = $('compute');
  const hint = $('computeHint');
  list.dataset.choice = selected;
  const choices = [];
  function add(value, name, detail) {
    const row = document.createElement('label');
    row.className = 'computeChoice';
    row.innerHTML = '<input type="radio" name="compute"><span><b></b><small></small><i aria-hidden="true"></i></span>';
    const radio = row.querySelector('input');
    radio.value = value;
    radio.checked = list.dataset.choice === value;
    row.querySelector('b').textContent = name;
    row.querySelector('small').textContent = detail;
    list.appendChild(row);
    choices.push(radio);
  }
  add('auto', '自動で選ぶ', 'おすすめ');
  list.onchange = (event) => {
    list.dataset.choice = event.target.value;
    hint.textContent = computeMessage(list);
  };
  let probeFailed = false;
  list.models = call('hardware').catch(() => {
    probeFailed = true;
    return null;
  });
  list.models.then((models) => {
    if (probeFailed || !models) {
      add('cpu', 'CPU', 'GPUを使わない');
      const target = list.dataset.choice;
      let match = choices.find((r) => r.value === target);
      if (!match && target) {
        const label = target === 'integrated' ? '内蔵GPU' : target === 'discrete' ? '専用GPU' : target.split(':').slice(2).join(':') || target;
        add(target, label, '現在の設定を維持');
        match = choices[choices.length - 1];
      }
      const active = match || choices[0];
      active.checked = true;
      list.dataset.choice = active.value;
      hint.textContent = '機器情報を取得できませんでした。現在の設定を維持します。';
      return;
    }
    const gpus = (models.computeGpus || models.gpus || []).filter((gpu) =>
      (gpu.kind === 'integrated' || gpu.kind === 'discrete') && gpu.name && gpu.name.trim());
    const counts = new Map();
    for (const gpu of gpus) {
      const name = gpu.name.trim();
      const key = gpu.kind + ':' + name;
      const index = counts.get(key) || 0;
      counts.set(key, index + 1);
      const duplicate = gpus.some(other => other !== gpu && other.kind === gpu.kind && other.name.trim() === name);
      const value = Native.desktop || duplicate ? gpu.kind + ':' + index + ':' + name : gpu.kind;
      const kind = gpu.kind === 'integrated' ? '内蔵GPU' : '専用GPU';
      add(value, name, duplicate ? kind + ' ' + (index + 1) : kind);
    }
    add('cpu', models.cpu || 'CPU', models.cpu ? 'CPUのみ' : 'GPUを使わない');
    // Map older preferences for a GPU type to its first available adapter.
    const target = list.dataset.choice;
    const match = choices.find(r => r.value === target ||
      ((target === 'integrated' || target === 'discrete') && r.value.startsWith(target + ':')));
    const active = match || choices[choices.length - 1];
    active.checked = true;
    list.dataset.choice = active.value;
    hint.textContent = match ? computeMessage(list) : '前回のGPUが見つからないため、CPUを使います。';
  });
}
function computeMessage(list) {
  const selected = list.dataset.choice;
  if (selected === 'cpu') return 'CPUだけで生成します。';
  if (selected !== 'auto') return '選んだGPUが使えないときは、CPUを使います。';
  const gpu = list.querySelector('input[value^="discrete"]') || list.querySelector('input[value^="integrated"]');
  if (gpu) return '優先する機器　' + gpu.nextElementSibling.querySelector('b').textContent;
  return list.querySelector('input[value="cpu"]') ? 'この端末ではCPUを使います。' : '使える機器を確認中…';
}

function showHardware() {
  const fromSettings = mode === 'settings';
  const picker = fromSettings && $('compute');
  const request = (picker && picker.models) || call('hardware').catch(() => ({}));
  if (picker && !picker.models) picker.models = call('hardware').catch(() => ({}));
  parkStudio();
  sheet(
    'hardware',
    '端末情報',
    `<div class="scroll" id="hardwareInfo">
      <section class="ramCard" aria-labelledby="ramTitle">
        <div class="ramHead"><h3 id="ramTitle">メモリ使用量</h3><span>端末全体</span></div>
        <div class="ramNumbers">
          <div><strong id="ramUsed">確認中…</strong><span id="ramTotal"></span></div>
          <b id="ramPercent"></b>
        </div>
        <progress id="ramBar" aria-label="端末全体のメモリ使用率" max="100" hidden></progress>
        <div id="ramAvailable"></div>
      </section>
      <dl class="deviceModels">
        <dt>${Native.desktop ? 'CPU' : 'CPU / SoC'}</dt><dd id="cpuModel">確認中…</dd>
        <dt>GPU</dt><dd id="gpuModels">確認中…</dd>
        <dt>メモリ型番</dt><dd id="ramModels">確認中…</dd>
      </dl>
      <p class="hint">使用量は端末全体の総容量から利用可能なメモリを引いた目安です。約2秒ごとに更新します。</p>
    </div>`,
    false,
    fromSettings ? 'cancel' : '',
  );

  const info = $('hardwareInfo');
  let timer, pending = false;
  const current = () => info === $('hardwareInfo');
  request.then((models) => {
    if (!current()) return;
    $('cpuModel').textContent = models.cpu || '取得できません';
    const gpu = $('gpuModels');
    gpu.textContent = '';
    for (const device of models.gpus || []) {
      if (!device.name) continue;
      const line = document.createElement('div');
      const kind = { integrated: '内蔵', discrete: '専用', software: 'ソフトウェア' }[device.kind];
      if (kind) {
        const tag = document.createElement('span');
        tag.textContent = kind;
        line.appendChild(tag);
      }
      line.appendChild(document.createTextNode(device.name));
      gpu.appendChild(line);
    }
    if (!gpu.childElementCount) gpu.textContent = '取得できません';
    $('ramModels').textContent = (models.ramModels || []).join('\n') || '取得できません';
  });

  async function refresh() {
    clearTimeout(timer);
    if (!current() || document.hidden || pending) return;
    pending = true;
    const { total, available } = await call('memory').catch(() => ({}));
    pending = false;
    if (!current() || document.hidden) return;
    const valid = Number.isSafeInteger(total) && total > 0 && Number.isSafeInteger(available)
      && available >= 0 && available <= total;
    const gib = (bytes) => (bytes / 1073741824).toFixed(2);
    const percent = valid ? Math.round(100 * (total - available) / total) : 0;
    $('ramUsed').textContent = valid ? gib(total - available) : '取得できません';
    $('ramTotal').textContent = valid ? ' / ' + gib(total) + ' GiB' : '';
    $('ramPercent').textContent = valid ? percent + '%' : '';
    $('ramBar').hidden = !valid;
    $('ramBar').value = percent;
    $('ramAvailable').textContent = valid ? '利用可能　' + gib(available) + ' GiB' : '';
    timer = setTimeout(refresh, 2000);
  }

  document.addEventListener('visibilitychange', refresh);
  stopHardware = () => {
    clearTimeout(timer);
    document.removeEventListener('visibilitychange', refresh);
    stopHardware = () => {};
  };
  refresh();
}
