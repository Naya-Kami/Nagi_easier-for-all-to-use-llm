'use strict';

// Query model names once per visit. Only physical memory needs live updates.
let stopHardware = () => {};

function showHardware() {
  const fromSettings = mode === 'settings';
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
  call('hardware').catch(() => ({})).then((models) => {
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
