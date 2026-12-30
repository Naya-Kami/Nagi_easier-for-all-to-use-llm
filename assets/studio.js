'use strict';

// The longest edge is kept when changing the ratio, if the shorter edge
// can still fit. A typed dimension is never silently rounded on save.
const ratios = [
  [1, 1, '正方形', [256, 320, 384, 448, 512, 640, 768, 896, 1024, 1280, 1536, 2048]],
  [3, 4, '縦長', [384, 448, 512, 640, 768, 896, 1024, 1152, 1280, 1536, 2048]],
  [4, 3, '横長', [384, 448, 512, 640, 768, 896, 1024, 1152, 1280, 1536, 2048]],
  [9, 16, '壁紙', [512, 640, 768, 896, 1024, 1152, 1280, 1536, 1920, 2048]],
  [16, 9, 'ワイド', [512, 640, 768, 896, 1024, 1152, 1280, 1536, 1920, 2048]],
];
const sdxlSizePresets = [
  [832, 1216, 'SDXL 縦長'],
  [1216, 832, 'SDXL 横長'],
  [896, 1152, 'SDXL 3:4付近'],
  [1152, 896, 'SDXL 4:3付近'],
  [768, 1344, 'SDXL 9:16付近'],
  [1344, 768, 'SDXL 16:9付近'],
  [1024, 1536, '2:3 高解像度'],
  [1536, 1024, '3:2 高解像度'],
];
const qualityLabels = [
  ['下書き', '構図を手早く確認'],
  ['標準', '速さと描き込みのバランス'],
  ['高画質', '時間をかけて描き込む'],
];
const defaultGuide = {
  steps: 16,
  stepsMin: 12,
  stepsMax: 30,
  presets: [8, 16, 28],
  cfg: 7,
  cfgMin: 5,
  cfgMax: 9,
  note: '標準は16〜28ステップ・CFG 7前後。蒸留モデル（Turbo / Schnell 等）は1〜8ステップ・CFG 1〜2が目安です。',
};
const quickSteps = [1, 4, 8, 16, 20, 28, 40, 50];
const samplers = {
  auto: '自動',
  euler_a: 'Euler a',
  euler: 'Euler',
  'dpm++2m': 'DPM++ 2M',
  'dpm++2mv2': 'DPM++ 2M v2',
  'dpm++2m_sde': 'DPM++ 2M SDE',
  'dpm++2m_sde_bt': 'DPM++ 2M SDE (Brownian)',
  'dpm++2s_a': 'DPM++ 2S a',
  dpm2: 'DPM2',
  heun: 'Heun',
  res_multistep: 'RES Multistep',
  res_2s: 'RES 2S',
  er_sde: 'ER-SDE',
  euler_a_cfg_pp: 'Euler a CFG++',
  euler_cfg_pp: 'Euler CFG++',
  euler_ge: 'Euler GE',
  lcm: 'LCM',
  tcd: 'TCD',
  ddim_trailing: 'DDIM Trailing',
  ipndm: 'iPNDM',
  ipndm_v: 'iPNDM-v',
  lms: 'LMS',
};
const twoStepSamplers = new Set(['heun', 'dpm2', 'dpm++2s_a', 'res_2s']);
const schedules = {
  auto: '自動',
  discrete: 'Discrete',
  karras: 'Karras',
  exponential: 'Exponential',
  ays: 'AYS (Align Your Steps)',
  simple: 'Simple',
  sgm_uniform: 'SGM Uniform',
  beta: 'Beta',
  smoothstep: 'SmoothStep',
  kl_optimal: 'KL Optimal',
  bong_tangent: 'Bong Tangent',
  gits: 'GITS',
  lcm: 'LCM',
  flux: 'Flux',
  flux2: 'Flux2',
  logit_normal: 'Logit-Normal',
};
const ztsnrModes = {
  auto: '自動（モデルに合わせる）',
  on: 'オン（ZTSNR 強制）',
  off: 'オフ（無効化）',
};
const cacheModes = {
  off: 'オフ（標準）',
  fast: '高速キャッシュ（自動）',
  spectrum: 'Spectrum（多項式予測）',
};
const weightTypes = {
  auto: '自動（空きメモリで最適化）',
  none: 'そのまま（無量子化）',
  q8_0: 'Q8_0（省メモリ・高画質）',
  q5_K: 'Q5_K（省メモリ・画質バランス）',
  q4_K: 'Q4_K（高効率4bit・軽量おすすめ）',
  q4_0: 'Q4_0（最軽量・最速）',
};
const clipSkips = { 0: '自動', 1: '1', 2: '2' };
const predictions = {
  auto: '自動（モデルに合わせる）',
  eps: 'EPS（標準ノイズ予測）',
  v: 'V-pred（速度予測）',
  edm_v: 'EDM V-pred',
  flow: 'Flow（SD3 / Z-Image / Anima 等）',
  flux_flow: 'FLUX Flow',
};
const predictionShort = {
  eps: 'EPS',
  v: 'V-pred',
  edm_v: 'EDM V-pred',
  flow: 'Flow',
  flux_flow: 'FLUX Flow',
};
const flowFormatIds = new Set(['sd3', 'sd35', 'flux1', 'flux2klein', 'zimage', 'chroma', 'anima', 'qwenimage']);
const flowShiftPresets = [0, 1, 2, 3, 5, 7];
const predictionHints = {
  auto: '自動（モデルヘッダーと方式から判定）。通常はこのままで問題ありません。',
  eps: 'EPS: SD 1.5 / SDXL / Illustrious / Hassaku XL 等の標準ノイズ予測向け。',
  v: 'V-pred: NoobAI-XL v-pred や SD 2.1 (768) 等の速度予測向け。白飛びや色の飽和が出る場合は CFG Rescale（0.5〜0.7）をお試しください。',
  edm_v: 'EDM V-pred: CosXL / Playground v2.5 等の EDM 速度予測向け。',
  flow: 'Flow: SD 3 / 3.5・Z-Image・Chroma・Anima・Qwen-Image 等の Flow 系向け。',
  flux_flow: 'FLUX Flow: FLUX.1 / FLUX.2 系の Flow 予測向け。',
};
const rngTypes = {
  auto: '自動',
  cuda: 'CUDA（GPU互換）',
  cpu: 'CPU',
  std_default: '標準（std）',
};
const imageDefaults = {
  width: 384,
  height: 384,
  steps: 16,
  cfg: 7,
  sampler: 'auto',
  schedule: 'auto',
  clipSkip: 0,
  seed: null,
  negative: '',
  prediction: 'auto',
  rngType: 'auto',
  samplerRngType: 'auto',
  flowShift: 0,
  eta: 0,
  distilledGuidance: 0,
  cfgRescale: 0,
  ztsnr: 'auto',
  cache: 'off',
  weightType: 'auto',
};
let reuseEntry = null;
let currentSettingsGuide = defaultGuide;

function activeImageModel() {
  const m = inMenu() ? null : active();
  return m && m.type === 'image' && m.id ? m : null;
}
function formatNumber(n) {
  return Number.isInteger(n) ? String(n) : String(n.toFixed(1));
}
function buildGuide(format, model) {
  const base = (format && format.guide) || defaultGuide;
  const label = format ? format.name : '';
  const source = model
    ? [model.name, model.fileName, model.files && model.files.base && model.files.base.fileName]
        .filter(Boolean)
        .join(' ')
        .toLowerCase()
    : '';
  let result = { ...base, label, hint: '', prediction: 'auto' };
  if (source) {
    const hints = [];
    if (/(?:^|[^a-z0-9])(schnell|4[-_ ]?steps?)(?:$|[^a-z0-9])/.test(source)) {
      result = {
        ...result,
        steps: 4,
        stepsMin: 2,
        stepsMax: 8,
        presets: [2, 4, 8],
        cfg: 1,
        cfgMin: 1,
        cfgMax: 1.5,
      };
      hints.push('高速モデル（4ステップ目安）');
    } else if (/z[-_ ]?image[-_ ]?turbo|(?:^|[^a-z0-9])8[-_ ]?steps?(?:$|[^a-z0-9])/.test(source)) {
      result = {
        ...result,
        steps: 8,
        stepsMin: 4,
        stepsMax: 12,
        presets: [4, 8, 12],
        cfg: 1,
        cfgMin: 1,
        cfgMax: 1.5,
      };
      hints.push('高速モデル（8ステップ目安）');
    } else if (/(?:^|[^a-z0-9])turbo(?:$|[^a-z0-9])/.test(source)) {
      result = {
        ...result,
        steps: 4,
        stepsMin: 1,
        stepsMax: 6,
        presets: [1, 2, 4],
        cfg: 1,
        cfgMin: 1,
        cfgMax: 2,
      };
      hints.push('Turbo系（1〜4ステップ目安）');
    } else if (/(?:^|[^a-z0-9])(lightning|lcm|hyper)(?:$|[^a-z0-9])/.test(source)) {
      result = {
        ...result,
        steps: 6,
        stepsMin: 4,
        stepsMax: 8,
        presets: [4, 6, 8],
        cfg: 1.5,
        cfgMin: 1,
        cfgMax: 2,
      };
      hints.push('蒸留・高速系（4〜8ステップ目安）');
    }
    const detected = model && model.detectedPrediction;
    if (detected === 'edm_v') {
      result.prediction = 'edm_v';
      hints.push('EDM V-pred系');
    } else if (detected === 'v') {
      result.prediction = 'v';
      hints.push('V-pred系（詳細設定でV-pred推奨）');
    } else if (/(edm[-_ ]?v|cosxl)/.test(source)) {
      result.prediction = 'edm_v';
      hints.push('EDM V-pred系');
    } else if (/v[-_ ]?pred/.test(source)) {
      result.prediction = 'v';
      hints.push('V-pred系（詳細設定でV-pred推奨）');
    }
    result.hint = hints.join(' / ');
  } else if (model && model.detectedPrediction === 'edm_v') {
    result.prediction = 'edm_v';
    result.hint = 'EDM V-pred系';
  } else if (model && model.detectedPrediction === 'v') {
    result.prediction = 'v';
    result.hint = 'V-pred系（詳細設定でV-pred推奨）';
  }
  return result;
}
function presetLabel(guide, steps) {
  const idx = guide.presets.indexOf(steps);
  return idx >= 0 ? qualityLabels[idx][0] : '';
}
function effectiveImageSettings(model) {
  return (model && model.imageSettings) || state.imageSettings;
}
function summaryText(opts, model = activeImageModel()) {
  const guide = buildGuide(model && imageFormat(model.imageFormat), model);
  const q = presetLabel(guide, opts.steps);
  const pred = opts.prediction && opts.prediction !== 'auto' ? ' · ' + (predictionShort[opts.prediction] || opts.prediction) : '';
  return (
    opts.width + ' × ' + opts.height + ' px　' + (q ? q + ' · ' : '') + opts.steps + 'ステップ' + pred
  );
}
function updatePictureShortcut(model) {
  const b = $('imageSummary');
  b.hidden = model.type !== 'image';
  $('app').classList.toggle('drawing', !b.hidden);
  if (b.hidden) return;
  const imageModel = model.id ? model : null;
  const text = summaryText(effectiveImageSettings(imageModel), imageModel);
  b.innerHTML = icon('settings') + '<span>' + esc(text) + '</span>' + icon('next');
  b.setAttribute('aria-label', '画像の設定を変更　' + text);
}
function pressed(el, on) {
  el.setAttribute('aria-pressed', String(on));
}
function settingsSection(image) {
  $('imagePanel').hidden = !image;
  $('chatPanel').hidden = image;
  pressed($('tabImage'), image);
  pressed($('tabChat'), !image);
  $('settingsScroll').scrollTop = 0;
}
function optionLabels(items) {
  const entries = Array.isArray(items) ? items : Object.entries(items);
  return entries
    .map(([k, v]) => '<option value="' + esc(k) + '">' + v + '</option>')
    .join('');
}
function modelScopeHtml(model) {
  if (!model) return '';
  if (model.imageSettings) {
    return (
      '<div class="scopeBar" id="modelScope"><span><b>このモデル専用の設定を使用中</b>' +
      '<small>画像設定だけが対象です。生成に使う機器は全モデル共通です。</small></span>' +
      '<button type="button" class="scopeClear" data-act="clearModelSettings">共通設定に戻す</button></div>'
    );
  }
  return (
    '<label class="scopeCheck" id="modelScope"><input type="checkbox" id="savePerModel">' +
    '<span><b>このモデル専用として保存（任意）</b>' +
    '<small>オンにすると画像設定をこのモデルだけに保存します。生成に使う機器は全モデル共通です。</small></span></label>'
  );
}
function settings(kind, entry) {
  const picture = kind === 'image' || (kind !== 'chat' && isImage());
  reuseEntry = entry || null;
  const cover = entry
    ? '<p class="callout">この画像の設定を読み込みました。シードを変えると、同じ文章で別の構図を試せます。</p>'
    : '';
  const canDraw = !Native.images || Native.images();
  const model = activeImageModel();
  const format = model && imageFormat(model.imageFormat);
  const guide = buildGuide(format, model);
  currentSettingsGuide = guide;
  const quality = guide.presets
    .map(
      (n, i) =>
        '<button data-act="quality" data-id="' +
        n +
        '"><b>' +
        qualityLabels[i][0] +
        '</b><small>' +
        n +
        'ステップ</small></button>',
    )
    .join('');
  const stepChipList = Array.from(new Set(quickSteps.concat(guide.presets, [guide.steps]))).sort(
    (a, b) => a - b,
  );
  const stepChips = stepChipList
    .map(
      (n) =>
        '<button type="button" class="stepChip" data-act="stepChip" data-id="' +
        n +
        '">' +
        n +
        '</button>',
    )
    .join('');
  const guideHead = [guide.label, guide.hint].filter(Boolean).join(' · ');
  const guideBar = guideHead
    ? '<div class="guideBar" id="guideBar"><span><b>' +
      esc(guideHead) +
      '</b><small>目安 ' +
      guide.stepsMin +
      '〜' +
      guide.stepsMax +
      'ステップ / CFG ' +
      formatNumber(guide.cfgMin) +
      '〜' +
      formatNumber(guide.cfgMax) +
      '</small></span><button type="button" class="guideApply" data-act="applyGuide">推奨を適用</button></div>'
    : '';
  const scopeHtml = modelScopeHtml(model);
  const shapes = ratios
    .map((r, i) => {
      const unit = 23 / Math.max(r[0], r[1]);
      return (
        '<button data-act="ratio" data-id="' +
        i +
        '" aria-label="' +
        r[2] +
        ' ' +
        r[0] +
        ' 対 ' +
        r[1] +
        '"><i><span style="width:' +
        r[0] * unit +
        'px;height:' +
        r[1] * unit +
        'px"></span></i><small>' +
        r[0] +
        ' : ' +
        r[1] +
        '</small></button>'
      );
    })
    .join('');
  const note = !canDraw
    ? '画像生成には64ビット端末が必要です。'
    : state.models.some((m) => m.type === 'image')
      ? ''
      : '画像モデルを登録すると、この設定で生成できます。';
  sheet(
    'settings',
    '生成設定',
    `
    <div class="studioTabs choices">
      <button id="tabChat" data-act="tabChat">${icon('chat')}チャット</button>
      <button id="tabImage" data-act="tabImage">${icon('image')}画像生成</button>
    </div>
    <div class="scroll" id="settingsScroll">
      <div id="imagePanel">
        ${cover}
        <div class="settingTitle"><h3>画質</h3><span id="stepInfo"></span></div>
        <div class="picks quality" role="group" aria-label="画質">${quality}</div>
        ${guideBar}
        <div class="settingTitle"><h3>画像サイズ</h3><span id="ratioInfo"></span></div>
        <div class="picks ratios" role="group" aria-label="縦横比">${shapes}</div>
        <div class="resolutionLine">
          <select id="pixelPreset" aria-label="画像サイズを選択"></select>
          <button id="editSize" data-act="editSize">${icon('pen')}数値入力</button>
        </div>
        <div id="manualSize" hidden>
          <div class="numbers">
            <label>幅（px）<input id="widthPx" type="text" inputmode="numeric" maxlength="4" autocomplete="off"></label>
            ${button('swap', 'swap', '幅と高さを入れ替え')}
            <label>高さ（px）<input id="heightPx" type="text" inputmode="numeric" maxlength="4" autocomplete="off"></label>
          </div>
          <p class="hint">各辺256〜2,048 px。64の倍数以外は中央を切り出して保存します。</p>
        </div>
        <div id="effort" role="status"><i></i><span></span></div>
        ${format && !format.lora ? '<p class="hint">' + esc(format.name) + 'ではLoRAは使えません。</p>' : loraLink('image')}
        <button id="moreTuning" data-act="tuning" aria-expanded="false" aria-controls="fineTune">
          <span><b>詳細設定</b><small id="tuneInfo"></small></span>${icon('down')}
        </button>
        <div id="fineTune" hidden>
          <div class="settingTitle"><h3>生成パラメーター</h3><span>基本調整</span></div>
          <div class="stepControl">
            <label for="stepsInput">ステップ数</label>
            <div class="stepStepper">
              <button type="button" data-act="stepDown" aria-label="ステップ数を1減らす">−</button>
              <input id="stepsInput" type="text" inputmode="numeric" maxlength="3" autocomplete="off" aria-label="ステップ数を入力">
              <button type="button" data-act="stepUp" aria-label="ステップ数を1増やす">＋</button>
            </div>
          </div>
          <input id="steps" type="range" min="1" max="100" step="1" aria-label="ステップ数のスライダー">
          <div class="stepChips" role="group" aria-label="よく使うステップ数">${stepChips}<button type="button" class="stepChip" data-act="fastDistilled">蒸留高速 4歩</button></div>
          <p class="hint" id="stepAdvice"></p>
          <label for="cfg">指示の強さ（CFG）<output id="cfgValue"></output></label>
          <input id="cfg" type="range" min="1" max="15" step="0.5">
          <p class="hint" id="cfgAdvice">大きくすると指示に近づきますが、色が強く出ることがあります。</p>
          <label for="seed">シード</label>
          <div class="seedLine">
            <input id="seed" type="text" inputmode="numeric" maxlength="10" placeholder="毎回ランダム" autocomplete="off">
            ${button('randomSeed', 'dice', 'ランダムな数値で固定')}
            <button data-act="clearSeed">自動</button>
          </div>
          <p class="hint">空欄なら毎回変わります。同じ構図を試すときは0〜2,147,483,647の整数で固定します。</p>
          <label for="negative">除外したい要素<small>ネガティブプロンプト</small></label>
          <textarea id="negative" maxlength="600" rows="2" placeholder="例　blurry, watermark, text"></textarea>
          <div class="settingTitle"><h3>サンプリング</h3><span>手法</span></div>
          <label for="sampler">サンプラー</label>
          <select id="sampler">${optionLabels(samplers)}</select>
          ${format && !format.clip
            ? '<label for="schedule">スケジューラー</label><select id="schedule">' + optionLabels(schedules) + '</select><select id="clipSkip" hidden>' + optionLabels(clipSkips) + '</select>'
            : '<div class="methodLine"><label>スケジューラー<select id="schedule">' + optionLabels(schedules) + '</select></label><label>CLIPスキップ<select id="clipSkip">' + optionLabels(clipSkips) + '</select></label></div>'}
          <div class="settingTitle"><h3>モデル方式・再現性</h3><span>迷ったら自動</span></div>
          <div class="methodLine">
            <label>予測方式（Prediction）<select id="prediction">${optionLabels(predictions)}</select></label>
            <label>Zero Terminal SNR<select id="ztsnr">${optionLabels(ztsnrModes)}</select></label>
          </div>
          <p class="hint" id="predictionAdvice"></p>
          <label for="cfgRescale">CFG Rescale（V-pred 推奨 0.5〜0.7）<output id="cfgRescaleValue"></output></label>
          <input id="cfgRescale" type="range" min="0" max="1" step="0.05">
          <p class="hint">V-pred / ZTSNR モデルで白飛びや色飽和を抑えます。0 で無効。</p>
          <div class="methodLine">
            <label>乱数生成器（RNG）<select id="rngType">${optionLabels(rngTypes)}</select></label>
            <label>サンプラーRNG（任意）<select id="samplerRngType">${optionLabels(rngTypes)}</select></label>
          </div>
          <label for="eta">ETA（任意・SDE/DDIM系）<output id="etaValue"></output></label>
          <input id="eta" type="range" min="0" max="2" step="0.1">
          <div id="flowShiftGroup">
            <label for="flowShift">Flow Shift（任意）<output id="flowShiftValue"></output></label>
            <input id="flowShift" type="range" min="0" max="20" step="0.5">
            <div class="stepChips" role="group" aria-label="よく使うFlow Shift">${flowShiftPresets.map((n) => '<button type="button" class="stepChip" data-act="flowShiftChip" data-id="' + n + '">' + (n === 0 ? '自動' : n) + '</button>').join('')}</div>
            <label for="distilledGuidance">Distilled Guidance（任意・FLUX.1 dev等）<output id="distilledGuidanceValue"></output></label>
            <input id="distilledGuidance" type="range" min="0" max="15" step="0.5">
          </div>
          <div class="settingTitle"><h3>高速化・省メモリ</h3><span>任意</span></div>
          <div class="methodLine">
            <label>高速化キャッシュ<select id="cache">${optionLabels(cacheModes)}</select></label>
            <label>重みの軽量化<select id="weightType">${optionLabels(weightTypes)}</select></label>
          </div>
          <p class="hint">高速化キャッシュ（6ステップ以上）は途中の計算を省略して生成を約1.5倍高速化します。重みの軽量化は自動時に空きメモリに応じて Q8_0 / Q5_K / Q4_K で省メモリ化します（VAE は元の高精度を維持、V-pred 系は自動時最大 Q8_0、量子化済み GGUF・FP8 はそのまま使用）。</p>
        </div>
        ${note ? '<p class="hint supportNote">' + note + '</p>' : ''}
        ${scopeHtml}
      </div>
      <div id="chatPanel" hidden>
        <label for="budget">返答の長さの上限</label>
        <select id="budget" aria-describedby="budgetHint">${options([256, 512, 1024], state.budget, ' トークン')}</select>
        <div class="budgetInfo">
          <strong id="budgetLabel"></strong>
          <div class="budgetTrack" aria-hidden="true"><i></i><i></i><i></i></div>
          <p class="hint" id="budgetHint">履歴・質問・返答の合計は空きメモリに応じて最大2,048〜8,192トークンまで自動調整されます。入力が長い場合やモデルの制限によって、返答が短くなったり、古い発言が省かれたりします。</p>
        </div>
        <label class="computeChoice performanceChoice">
          <input id="thinking" type="checkbox" role="switch" aria-labelledby="thinkingTitle" aria-describedby="thinkingHint">
          <span><b id="thinkingTitle">じっくり考える（思考モード）</b>
            <small id="thinkingHint">Qwen3 / Gemma 4 などの軽量モデルで、回答前に短い思考を行って精度を高めます。応答が少し長くなります。</small>
            <i aria-hidden="true"></i></span>
        </label>
        ${loraLink('chat')}
      </div>
      <div id="runtimeSettings">
        <div class="settingTitle"><h3 id="computeTitle">生成に使う機器</h3><span>全モデル共通</span></div>
        <div id="compute" role="radiogroup" aria-labelledby="computeTitle" aria-describedby="computeHint"></div>
        <p class="hint" id="computeHint" role="status">使える機器を確認中…</p>
        <label class="computeChoice performanceChoice">
          <input id="highPerformance" type="checkbox" role="switch" aria-labelledby="performanceTitle" aria-describedby="performanceHint">
          <span><b id="performanceTitle">性能を優先</b>
            <small id="performanceHint">CPUの使用上限を引き上げます。発熱や電池消費が増えることがあります。</small>
            <i aria-hidden="true"></i></span>
        </label>
        <button class="hardwareLink" data-act="hardware" aria-haspopup="dialog">
          ${icon('chip')}<b>端末情報</b><span>CPU・GPU・メモリ</span>${icon('next')}
        </button>
        <button class="hardwareLink" data-act="wifi" aria-haspopup="dialog">
          ${icon('radio')}<b>Wi-Fi・Tailscale</b><span id="wifiLabel" class="wifiStatusTag is-off">オフ</span>${icon('next')}
        </button>
        <button class="hardwareLink" data-act="appearance" aria-haspopup="dialog">
          ${icon('display')}<b>表示と入力</b><span>テーマ・文字サイズ</span>${icon('next')}
        </button>
        ${Native.version ? '<p class="hint versionRow">バージョン: v' + versionLabel() + '</p>' : ''}
        ${button('licenses', '', 'Nagiについて・ライセンス', '', 'line spaced')}
        <div id="about" hidden><h3>Nagi ${Native.version ? versionLabel() : ''}</h3><p class="hint">端末間の分散は任意です。オフの場合はこの端末で生成します。アプリを削除すると、履歴や追加モデルも削除されます。</p><p class="hint">© 2026 Naya-Kami. All rights reserved.</p>
        <h3>オープンソースライセンス</h3><div id="license" class="body hint">読み込み中…</div></div>
      </div>
    </div>
    <div id="settingsFoot"><button data-act="resetSettings">初期値に戻す</button>
      <button class="primary" data-act="saveSettings">${icon('check')}設定を保存</button>
    </div>`,
  );
  wifiLabels();
  setupCompute(state.compute || 'auto');
  $('budget').onchange = () => {
    const value = $('budget').value;
    $('budgetLabel').textContent = ({256:'短めの回答向け',512:'普段の会話向け',1024:'長めの説明向け'})[value];
    $('chatPanel').dataset.budget = value;
  };
  $('budget').onchange();
  $('thinking').checked = state.thinking === true;
  $('highPerformance').checked = state.highPerformance === true;
  settingsSection(picture);
  populateImage(entry ? entry.imageSettings : effectiveImageSettings(model));
  $('pixelPreset').onchange = () => {
    if ($('pixelPreset').value === 'custom') {
      manualSize(true);
      $('widthPx').focus();
      return;
    }
    const dims = $('pixelPreset').value.split('x');
    setDimensions(dims[0], dims[1]);
  };
  $('steps').oninput = () => {
    $('stepsInput').value = $('steps').value;
    refreshStudio();
  };
  $('stepsInput').oninput = () => {
    const n = num('stepsInput');
    if (validSteps(n)) $('steps').value = n;
    refreshStudio();
  };
  ['widthPx', 'heightPx', 'cfg', 'cfgRescale', 'flowShift', 'eta', 'distilledGuidance', 'seed', 'negative'].forEach(
    (id) => ($(id).oninput = refreshStudio),
  );
  ['sampler', 'schedule', 'clipSkip', 'prediction', 'ztsnr', 'rngType', 'samplerRngType', 'cache', 'weightType'].forEach(
    (id) => ($(id).onchange = refreshStudio),
  );
}
function populateImage(opts) {
  $('widthPx').value = opts.width;
  $('heightPx').value = opts.height;
  ['steps', 'cfg', 'sampler', 'schedule', 'negative', 'clipSkip'].forEach(
    (id) => ($(id).value = opts[id]),
  );
  $('prediction').value = opts.prediction || 'auto';
  $('ztsnr').value = opts.ztsnr || 'auto';
  $('cfgRescale').value = Number.isFinite(opts.cfgRescale) ? opts.cfgRescale : 0;
  $('rngType').value = opts.rngType || 'auto';
  $('samplerRngType').value = opts.samplerRngType || 'auto';
  $('flowShift').value = Number.isFinite(opts.flowShift) ? opts.flowShift : 0;
  $('eta').value = Number.isFinite(opts.eta) ? opts.eta : 0;
  $('distilledGuidance').value = Number.isFinite(opts.distilledGuidance) ? opts.distilledGuidance : 0;
  $('cache').value = opts.cache || 'off';
  $('weightType').value = opts.weightType || 'auto';
  $('stepsInput').value = opts.steps;
  $('seed').value = opts.seed === null ? '' : opts.seed;
  refreshStudio();
  manualSize(
    !ratios.some(
      (r) =>
        r[0] * opts.height === r[1] * opts.width && r[3].includes(Math.max(opts.width, opts.height)),
    ) && !sdxlSizePresets.some((p) => p[0] === opts.width && p[1] === opts.height),
  );
}
function unicodeDigits(v) {
  return v.trim().replace(/[０-９]/g, (n) => String.fromCharCode(n.charCodeAt(0) - 0xfee0));
}
function num(id) {
  const s = unicodeDigits($(id).value);
  return /^[0-9]+$/.test(s) ? Number(s) : -1;
}
function validSteps(n) {
  return Number.isInteger(n) && n >= 1 && n <= 100;
}
function readStudio() {
  return {
    width: num('widthPx'),
    height: num('heightPx'),
    steps: num('stepsInput'),
    cfg: +$('cfg').value,
    seed: $('seed').value.trim() === '' ? null : num('seed'),
    negative: $('negative').value.trim(),
    sampler: $('sampler').value,
    schedule: $('schedule').value,
    clipSkip: +$('clipSkip').value,
    prediction: $('prediction').value,
    rngType: $('rngType').value,
    samplerRngType: $('samplerRngType').value,
    flowShift: +$('flowShift').value,
    eta: +$('eta').value,
    distilledGuidance: +$('distilledGuidance').value,
    cfgRescale: +$('cfgRescale').value,
    ztsnr: $('ztsnr').value,
    cache: $('cache').value,
    weightType: $('weightType').value,
  };
}
function dimensions(r, longest) {
  const scale = longest / Math.max(r[0], r[1]);
  return [r[0] * scale, r[1] * scale];
}
function setDimensions(w, h) {
  $('widthPx').value = w;
  $('heightPx').value = h;
  refreshStudio();
}
function chooseRatio(i) {
  const o = readStudio(),
    longest = Math.max(o.width, o.height),
    r = ratios[i];
  const dim = dimensions(
    r,
    r[3].reduce((x, y) => (Math.abs(y - longest) < Math.abs(x - longest) ? y : x)),
  );
  setDimensions(dim[0], dim[1]);
}
function manualSize(open) {
  $('manualSize').hidden = !open;
  $('editSize').setAttribute('aria-expanded', String(open));
  $('editSize').innerHTML = icon(open ? 'check' : 'pen') + (open ? '入力完了' : '数値入力');
}
function validDimension(n) {
  return n >= 256 && n <= 2048;
}
function validSize(w, h) {
  return validDimension(w) && validDimension(h);
}
function progressTrack(el) {
  el.style.setProperty('--progress', ((+el.value - el.min) / (el.max - el.min)) * 100 + '%');
}
function setSteps(value) {
  const n = Math.max(1, Math.min(100, Math.round(Number(value) || currentSettingsGuide.steps)));
  $('steps').value = n;
  $('stepsInput').value = n;
  refreshStudio();
}
function refreshStudio() {
  progressTrack($('steps'));
  progressTrack($('cfg'));
  progressTrack($('cfgRescale'));
  progressTrack($('flowShift'));
  progressTrack($('eta'));
  progressTrack($('distilledGuidance'));
  const o = readStudio();
  const guide = currentSettingsGuide;
  const dimValid = validSize(o.width, o.height);
  const stepsValid = validSteps(o.steps);
  const aspect = dimValid ? ratios.find((r) => r[0] * o.height === r[1] * o.width) : null;
  const sdxlPreset = dimValid ? sdxlSizePresets.find((p) => p[0] === o.width && p[1] === o.height) : null;
  const qIdx = stepsValid ? guide.presets.indexOf(o.steps) : -1;
  panel
    .querySelectorAll('[data-act="quality"]')
    .forEach((el) => pressed(el, stepsValid && +el.dataset.id === o.steps));
  panel
    .querySelectorAll('[data-act="stepChip"]')
    .forEach((el) => pressed(el, stepsValid && +el.dataset.id === o.steps));
  panel
    .querySelectorAll('[data-act="flowShiftChip"]')
    .forEach((el) => pressed(el, +el.dataset.id === o.flowShift));
  panel
    .querySelectorAll('[data-act="ratio"]')
    .forEach((el) => pressed(el, ratios[el.dataset.id] === aspect));
  const stepOutOfRange = stepsValid && (o.steps < guide.stepsMin || o.steps > guide.stepsMax);
  const cfgOutOfRange = o.cfg < guide.cfgMin || o.cfg > guide.cfgMax;
  $('stepInfo').textContent = !stepsValid
    ? '1〜100の整数を入力'
    : qIdx >= 0
      ? qualityLabels[qIdx][1]
      : 'カスタム · ' + o.steps + 'ステップ' + (stepOutOfRange ? '（推奨外）' : '');
  $('stepInfo').classList.toggle('warnText', !stepsValid || stepOutOfRange);
  $('ratioInfo').textContent = aspect ? aspect[2] : sdxlPreset ? sdxlPreset[2] : 'カスタム';
  const presets = aspect ? aspect[3].map((n) => dimensions(aspect, n)) : [];
  if (!aspect && !sdxlPreset && dimValid) presets.push([o.width, o.height]);
  if (aspect && !aspect[3].includes(Math.max(o.width, o.height)))
    presets.unshift([o.width, o.height]);
  const sdxlOptions = sdxlSizePresets
    .map((p) => '<option value="' + p[0] + 'x' + p[1] + '">' + p[0] + ' × ' + p[1] + ' px（' + p[2] + '）</option>')
    .join('');
  const preset = $('pixelPreset');
  preset.innerHTML =
    presets
      .map((p) => '<option value="' + p.join('x') + '">' + p.join(' × ') + ' px</option>')
      .join('') +
    '<optgroup label="定番・高解像度サイズ">' + sdxlOptions + '</optgroup>' +
    '<option value="custom">サイズを指定</option>';
  preset.value = dimValid ? o.width + 'x' + o.height : 'custom';
  $('cfgValue').textContent = o.cfg.toFixed(1);
  $('cfgRescaleValue').textContent = o.cfgRescale > 0 ? o.cfgRescale.toFixed(2) : 'オフ';
  $('flowShiftValue').textContent = o.flowShift > 0 ? o.flowShift.toFixed(1) : '自動';
  $('etaValue').textContent = o.eta > 0 ? o.eta.toFixed(1) : '自動';
  $('distilledGuidanceValue').textContent = o.distilledGuidance > 0 ? o.distilledGuidance.toFixed(1) : '自動';
  const predAdvice = $('predictionAdvice');
  if (predAdvice) {
    const activeM = activeImageModel();
    const isFlowFmt = !!(activeM && flowFormatIds.has(activeM.imageFormat));
    const isUnetFmt = !!(activeM && ['sd15', 'sd2', 'sdxl'].includes(activeM.imageFormat));
    const famMismatch =
      o.prediction !== 'auto' &&
      ((isFlowFmt && ['eps', 'v', 'edm_v'].includes(o.prediction)) ||
        (isUnetFmt && ['flow', 'flux_flow'].includes(o.prediction)));
    const recMismatch = guide.prediction !== 'auto' && o.prediction !== guide.prediction;
    predAdvice.textContent = famMismatch
      ? '警告: 現在のモデル方式と予測方式が一致していない可能性があります。「自動」を推奨します。'
      : predictionHints[o.prediction] || predictionHints.auto;
    predAdvice.classList.toggle('warnText', famMismatch || recMismatch);
  }
  const stepAdvice = $('stepAdvice');
  stepAdvice.classList.toggle('warnText', !stepsValid || stepOutOfRange);
  stepAdvice.textContent = !stepsValid
    ? '1〜100の整数で入力してください。'
    : (stepOutOfRange
        ? '推奨範囲（' + guide.stepsMin + '〜' + guide.stepsMax + '）の外です。'
        : '') + guide.note;
  const cfgAdvice = $('cfgAdvice');
  cfgAdvice.classList.toggle('warnText', cfgOutOfRange);
  cfgAdvice.textContent = cfgOutOfRange
    ? 'この方式の推奨CFGは ' +
      formatNumber(guide.cfgMin) +
      '〜' +
      formatNumber(guide.cfgMax) +
      ' です。大きくすると指示に近づきますが、崩れや色の飽和が起きることがあります。'
    : '大きくすると指示に近づきますが、色が強く出ることがあります。';
  const guideBar = $('guideBar');
  if (guideBar) {
    const predMismatch = guide.prediction !== 'auto' && o.prediction !== guide.prediction;
    const out = !stepsValid || stepOutOfRange || cfgOutOfRange || predMismatch;
    const matched = stepsValid && o.steps === guide.steps && o.cfg === guide.cfg && !predMismatch;
    guideBar.classList.toggle('warn', out);
    const applyBtn = guideBar.querySelector('.guideApply');
    if (applyBtn) {
      const predTag =
        guide.prediction === 'v' ? ' / V-pred' : guide.prediction === 'edm_v' ? ' / EDM V-pred' : '';
      applyBtn.textContent = matched
        ? '推奨値を使用中'
        : '推奨 ' + guide.steps + ' / CFG ' + formatNumber(guide.cfg) + predTag;
      applyBtn.disabled = matched;
    }
  }
  const flowGroup = $('flowShiftGroup');
  if (flowGroup) {
    const model = activeImageModel();
    const isFlowFmt = !!(model && flowFormatIds.has(model.imageFormat));
    const isFlowPred = o.prediction === 'flow' || o.prediction === 'flux_flow';
    flowGroup.hidden = !(isFlowFmt || isFlowPred || o.flowShift > 0 || o.distilledGuidance > 0);
  }
  const tags = [];
  if (o.prediction && o.prediction !== 'auto') tags.push(predictionShort[o.prediction] || o.prediction);
  if (o.ztsnr && o.ztsnr !== 'auto') tags.push(o.ztsnr === 'on' ? 'ZTSNR' : 'ZTSNRオフ');
  if (o.cfgRescale > 0) tags.push('Rescale ' + o.cfgRescale.toFixed(2));
  if (o.rngType && o.rngType !== 'auto') tags.push(o.rngType === 'std_default' ? 'RNG: std' : 'RNG: ' + o.rngType.toUpperCase());
  if (o.samplerRngType && o.samplerRngType !== 'auto') tags.push('SRNG: ' + (o.samplerRngType === 'std_default' ? 'std' : o.samplerRngType.toUpperCase()));
  if (o.eta > 0) tags.push('ETA ' + o.eta.toFixed(1));
  if (o.flowShift > 0) tags.push('Shift ' + formatNumber(o.flowShift));
  if (o.distilledGuidance > 0) tags.push('DG ' + formatNumber(o.distilledGuidance));
  if (o.cache && o.cache !== 'off') tags.push(o.cache === 'spectrum' ? 'Spectrum' : '高速キャッシュ');
  if (o.weightType && o.weightType !== 'auto') tags.push(o.weightType === 'none' ? '無量子化' : o.weightType.toUpperCase());
  const otherChanged = o.negative || o.sampler !== 'auto' || o.schedule !== 'auto' || o.clipSkip;
  if (!tags.length && otherChanged) tags.push('調整あり');
  $('tuneInfo').textContent =
    (stepsValid ? o.steps + 'ステップ　' : 'ステップ未確認　') +
    'CFG ' +
    o.cfg +
    '　' +
    (o.seed === null ? 'シード自動' : 'シード固定') +
    (tags.length ? '　' + tags.join(' · ') : '');
  const effSteps = stepsValid ? o.steps : 1;
  const area = Math.ceil(o.width / 64) * Math.ceil(o.height / 64);
  const load = area * effSteps * (twoStepSamplers.has(o.sampler) ? 2 : 1);
  const grade = !dimValid || !stepsValid
    ? 'invalid'
    : area > 96 || load > 2400
      ? 'high'
      : area > 64 || load > 1200
        ? 'medium'
        : 'normal';
  const info = $('effort');
  info.className = grade;
  const tips = {
    invalid: !dimValid
      ? '幅と高さを256〜2,048の整数にしてください。'
      : 'ステップ数を1〜100の整数にしてください。',
    high:
      o.width * o.height > 1024 * 1024
        ? '非常に高解像度です。空きメモリやVRAMが十分にある環境でお使いください。'
        : '負荷が高めです。メモリ不足のときは512 px以下でお試しください。',
    medium: '生成に時間がかかります。小さくすると負荷が下がります。',
    normal:
      load <= 600
        ? '端末への負荷を抑えた設定です。'
        : 'サイズやステップ数に応じて生成時間が延びます。',
  };
  const minGoodSteps = Math.min(8, guide.stepsMin);
  if (dimValid && stepsValid && (Math.min(o.width, o.height) < 384 || o.steps < minGoodSteps)) {
    tips.normal = '形が崩れるときは384 × 384 px・「標準」をお試しください。';
  }
  info.querySelector('span').textContent = tips[grade];
}
function tune(open, scroll) {
  $('fineTune').hidden = !open;
  $('moreTuning').setAttribute('aria-expanded', String(open));
  if (scroll) $('moreTuning').scrollIntoView({ block: open ? 'start' : 'nearest' });
}
function focusField(id) {
  settingsSection(true);
  if (id === 'seed' || id === 'stepsInput') tune(true, false);
  else manualSize(true);
  $(id).focus();
  $(id).scrollIntoView({ block: 'center' });
}
async function saveStudio() {
  const o = readStudio();
  if (!validSize(o.width, o.height)) {
    focusField(!validDimension(o.width) ? 'widthPx' : 'heightPx');
    toast('幅と高さは256〜2,048の整数で入力してください');
    return;
  }
  if (!validSteps(o.steps)) {
    focusField('stepsInput');
    toast('ステップ数は1〜100の整数で入力してください');
    return;
  }
  if (o.seed !== null && (o.seed < 0 || o.seed > 2147483647)) {
    focusField('seed');
    toast('シードは0〜2,147,483,647の整数で入力してください');
    return;
  }
  const model = activeImageModel();
  const perModel = !!(model && (model.imageSettings || ($('savePerModel') && $('savePerModel').checked)));
  locked = true;
  try {
    const payload = {
      compute: $('compute').dataset.choice,
      highPerformance: $('highPerformance').checked,
      thinking: $('thinking').checked,
      budget: +$('budget').value,
      imageSettings: o,
    };
    if (perModel) payload.modelId = model.id;
    const v = await call('settings', payload);
    const source = reuseEntry;
    locked = false;
    close();
    draw(v, false);
    if (source && isImage() && !input.value) {
      input.value = source.text;
      resize();
      toast(perModel ? 'このモデル専用の設定とプロンプトを戻しました' : '設定とプロンプトを入力欄に戻しました');
    } else toast(perModel ? '画像設定をこのモデル専用に保存しました' : '設定を保存しました');
  } finally {
    locked = false;
  }
}
function photoNavigation(id) {
  const images = state.chat.entries.filter(e => e.file);
  const index = images.findIndex(e => e.id === id);
  if (images.length < 2 || index < 0) return '';
  return '<div class="photoNav">' +
    button('previousPhoto','back','前の画像', images[(index + images.length - 1) % images.length].id) +
    '<span role="status">' + (index + 1) + ' / ' + images.length + '</span>' +
    button('nextPhoto','next','次の画像', images[(index + 1) % images.length].id) + '</div>';
}
function viewPhoto(id, focusAct) {
  const image = state.chat.entries.find(e => e.id === id && e.file);
  if (!image) return;
  sheet('viewer', '画像を表示',
    '<div id="photoStage" data-id="' + esc(id) + '" tabindex="0" role="region" aria-label="画像">' +
    '<button data-act="zoomPhoto" aria-label="拡大" aria-pressed="false"><img src="' + esc(id) + '.img" alt="' +
    esc(image.text.slice(0, 120)) + '"></button></div>' +
    '<div class="viewerTools">' + button('zoomPhoto','zoom','拡大') + photoNavigation(id) +
    button('export','save','PNGで保存',id) + '</div>', false, 'cancel');
  const focusEl = panel.querySelector('[data-act="' + (focusAct || 'zoomPhoto') + '"]');
  if (focusEl) focusEl.focus({ preventScroll: true });
}
function zoomPhoto() {
  const stage = $('photoStage');
  if (!stage) return;
  const zoom = stage.classList.toggle('zoomed');
  const label = zoom ? '全体を表示' : '拡大';
  panel.querySelectorAll('[data-act="zoomPhoto"]').forEach(el => {
    el.setAttribute('aria-label', label);
    el.setAttribute('aria-pressed', String(zoom));
    el.title = label;
    if (!stage.contains(el)) el.innerHTML = icon(zoom ? 'shrink' : 'zoom');
  });
  stage.scrollLeft = (stage.scrollWidth - stage.clientWidth) / 2;
  stage.scrollTop = (stage.scrollHeight - stage.clientHeight) / 2;
  if (zoom) stage.focus({preventScroll:true});
}
function previewImage(id, focusAct) {
  const entry = state.chat && state.chat.entries && state.chat.entries.find((e) => e.id === id);
  if (!entry || !entry.file) return;
  const o = entry.imageSettings;
  let details = '';
  if (o) {
    const meta = (key, value) => '<div><dt>' + key + '</dt><dd>' + esc(value) + '</dd></div>';
    details =
      '<div class="photoSpecs"><strong>' +
      esc(summaryText(o)) +
      '</strong><dl>' +
      meta('モデル', messageModelName(entry)) +
      meta('シード', o.seed) +
      meta('CFG', o.cfg) +
      meta('サンプラー', samplers[o.sampler] || o.sampler) +
      meta('スケジューラー', schedules[o.schedule] || o.schedule) +
      (o.clipSkip || !entry.modelId || (() => { const m = state.models.find((x) => x.id === entry.modelId); const f = m && imageFormat(m.imageFormat); return !f || f.clip; })()
        ? meta('CLIPスキップ', clipSkips[o.clipSkip] ?? String(o.clipSkip))
        : '') +
      (o.prediction && o.prediction !== 'auto' ? meta('予測方式', predictionShort[o.prediction] || o.prediction) : '') +
      (o.ztsnr && o.ztsnr !== 'auto' ? meta('Zero Terminal SNR', ztsnrModes[o.ztsnr] || o.ztsnr) : '') +
      (o.cfgRescale > 0 ? meta('CFG Rescale', Number(o.cfgRescale).toFixed(2)) : '') +
      (o.rngType && o.rngType !== 'auto' ? meta('RNG', rngTypes[o.rngType] || o.rngType) : '') +
      (o.samplerRngType && o.samplerRngType !== 'auto' ? meta('サンプラーRNG', rngTypes[o.samplerRngType] || o.samplerRngType) : '') +
      (o.eta > 0 ? meta('ETA', o.eta.toFixed(1)) : '') +
      (o.flowShift > 0 ? meta('Flow Shift', formatNumber(+o.flowShift)) : '') +
      (o.distilledGuidance > 0 ? meta('Distilled Guidance', formatNumber(+o.distilledGuidance)) : '') +
      (o.cache && o.cache !== 'off' ? meta('高速化キャッシュ', cacheModes[o.cache] || o.cache) : '') +
      (o.weightType && o.weightType !== 'auto' ? meta('重みの軽量化', weightTypes[o.weightType] || o.weightType) : '') +
      (entry.loras || []).map((a) => meta('LoRA', a.name + ' × ' + a.weight)).join('') +
      (o.negative ? meta('除外', o.negative) : '') +
      '</dl></div>' +
      (entry.modelId === state.active &&
      JSON.stringify(entry.loras || []) === JSON.stringify(active().loras || [])
        ? ''
        : '<p class="hint">モデルとLoRAは現在の選択を使います。</p>') +
      button('reuseSettings', 'settings', 'この設定を使う', id, 'line');
  }
  sheet(
    'preview',
    '生成画像',
    '<div class="scroll photoLayout"><div class="previewMedia">' +
      '<button class="previewOpen" data-act="viewPhoto" data-id="' + esc(id) + '" aria-label="画像を大きく表示">' +
      '<img class="preview" alt="生成画像" src="' + esc(id) + '.img"><i>' + icon('expand') + '</i></button>' +
      photoNavigation(id) + '</div><div class="previewDetails stack">' +
      button('export', 'save', 'PNGで保存', id, 'primary') +
      '<div class="photoPrompt"><div><strong>プロンプト</strong>' +
      button('copyPrompt','copy','プロンプトをコピー',id) +
      '</div><p tabindex="0">' + esc(entry.text) + '</p></div>' + details +
      '</div></div>',
  );
  const focusBtn = focusAct && panel.querySelector('[data-act="' + focusAct + '"]');
  if (focusBtn) focusBtn.focus({ preventScroll: true });
}

async function studioAction(act, id) {
  switch (act) {
    case 'settings':
      settings();
      break;
    case 'picture':
      settings('image');
      break;
    case 'tabImage':
      settingsSection(true);
      break;
    case 'tabChat':
      settingsSection(false);
      break;
    case 'quality':
    case 'stepChip':
      setSteps(id);
      break;
    case 'flowShiftChip':
      $('flowShift').value = id;
      refreshStudio();
      break;
    case 'stepDown': {
      const cur = num('stepsInput');
      setSteps(validSteps(cur) ? cur - 1 : currentSettingsGuide.steps);
      break;
    }
    case 'stepUp': {
      const cur = num('stepsInput');
      setSteps(validSteps(cur) ? cur + 1 : currentSettingsGuide.steps);
      break;
    }
    case 'applyGuide':
      $('steps').value = currentSettingsGuide.steps;
      $('stepsInput').value = currentSettingsGuide.steps;
      $('cfg').value = currentSettingsGuide.cfg;
      if (currentSettingsGuide.prediction && currentSettingsGuide.prediction !== 'auto') {
        $('prediction').value = currentSettingsGuide.prediction;
      }
      refreshStudio();
      toast('推奨設定を反映しました。保存すると確定します');
      break;
    case 'fastDistilled':
      $('steps').value = 4;
      $('stepsInput').value = 4;
      $('cfg').value = 1.5;
      refreshStudio();
      toast('蒸留・高速設定（4ステップ / CFG 1.5）を反映しました');
      break;
    case 'clearModelSettings': {
      const model = activeImageModel();
      if (!model) break;
      locked = true;
      let v;
      try {
        v = await call('settings', {
          modelId: model.id,
          clearModelSettings: true,
        });
      } finally {
        locked = false;
      }
      draw(v, false);
      const scope = $('modelScope');
      if (scope) scope.outerHTML = modelScopeHtml(activeImageModel());
      populateImage(state.imageSettings);
      toast('共通設定に戻しました');
      break;
    }
    case 'ratio':
      chooseRatio(+id);
      break;
    case 'editSize':
      manualSize($('manualSize').hidden);
      if (!$('manualSize').hidden) $('manualSize').scrollIntoView({ block: 'nearest' });
      break;
    case 'swap':
      setDimensions($('heightPx').value, $('widthPx').value);
      break;
    case 'tuning':
      tune($('fineTune').hidden, true);
      break;
    case 'randomSeed': {
      const values = new Uint32Array(1);
      window.crypto.getRandomValues(values);
      $('seed').value = values[0] & 0x7fffffff;
      refreshStudio();
      break;
    }
    case 'clearSeed':
      $('seed').value = '';
      refreshStudio();
      break;
    case 'resetSettings':
      $('highPerformance').checked = false;
      $('compute').querySelector('input[value="auto"]').click();
      if ($('imagePanel').hidden) {
        $('budget').value = '512';
        $('budget').onchange();
        $('thinking').checked = false;
      } else {
        populateImage(imageDefaults);
        tune(false, false);
        reuseEntry = null;
        const callout = panel.querySelector('.callout');
        if (callout) callout.hidden = true;
      }
      $('settingsScroll').scrollTop = 0;
      toast('初期値に戻しました。保存すると反映されます');
      break;
    case 'saveSettings':
      await saveStudio();
      break;
    case 'previousPhoto':
    case 'nextPhoto':
      if (mode === 'viewer') viewPhoto(id,act);
      else previewImage(id,act);
      break;
    case 'viewPhoto':
      viewPhoto(id);
      break;
    case 'zoomPhoto':
      zoomPhoto();
      break;
    case 'preview':
      previewImage(id);
      break;
    case 'reuseSettings':
      settings(
        'image',
        state.chat.entries.find((e) => e.id === id),
      );
      break;
    case 'licenses': {
      const about = $('about');
      about.hidden = !about.hidden;
      if (about.hidden) break;
      about.scrollIntoView({ block: 'start' });
      const text = await fetch('licenses.txt').then((r) => r.text());
      if ($('license')) $('license').textContent = text;
      break;
    }
    case 'storage':
      await showStorage();
      break;
    case 'renameModel':
      renameModel(id);
      break;
    case 'saveModelName':
      await saveModelName(id);
      break;
    case 'forget':
      confirmForget(id);
      break;
    case 'eraseModel':
      await adjustModels(id === 'qwen' ? 'disableBuiltin' : 'forget', id);
      break;
    case 'bringBack':
      await adjustModels('restoreBuiltin', 'qwen');
      break;
    default:
      await loraAction(act, id);
  }
}

let storageInfo;
function messageModelName(entry) {
  const model = state.models.find((m) => m.id === entry.modelId);
  return model ? model.name : entry.name;
}
function originalNames(model) {
  const format = model.type === 'image' && imageFormat(model.imageFormat);
  if (format && model.files) {
    return format.parts
      .filter((part) => !part.optional || model.files[part.role])
      .map((part) => {
        const file = model.files[part.role];
        return '<p class="hint originalName"><b>' + esc(part.title) + '</b>　' +
          (file ? esc(file.fileName) + ' · ' + modelSpace(file.size) : '未登録') + '</p>';
      })
      .join('');
  }
  return model.fileName
    ? '<p class="hint originalName">元ファイル　' + esc(model.fileName) + '</p>'
    : '';
}
function renameModel(id) {
  const m = storageInfo.models.find((v) => v.id === id);
  if (!m) return;
  sheet(
    'renameModel',
    '表示名を変更',
    '<div class="scroll stack"><label for="modelLabel">新しい表示名</label>' +
      '<input id="modelLabel" autocomplete="off" value="' + esc(m.name) + '">' +
      '<div class="transferError" role="alert" id="labelError" hidden></div>' +
      '<p class="hint">元のファイルと会話の履歴はそのまま残ります。</p>' +
      originalNames(m) +
      button('saveModelName', 'check', '変更を保存', id, 'primary') +
      button('storage', '', 'キャンセル', '', 'line') + '</div>',
    false,
    'storage',
  );
  const field = $('modelLabel');
  field.oninput = () => ($('labelError').hidden = true);
  field.onkeydown = (e) => {
    if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
      e.preventDefault();
      action('saveModelName', id).catch(report);
    }
  };
  field.focus();
  field.select();
}
async function saveModelName(id) {
  const field = $('modelLabel');
  locked = true;
  try {
    const result = await call('renameModel', { id, name: field.value.trim() });
    state.models = result.models;
  } catch (e) {
    $('labelError').textContent = e.message;
    $('labelError').hidden = false;
    field.focus();
    return;
  } finally {
    locked = false;
  }
  draw(state, false);
  await showStorage();
  toast('表示名を変更しました');
}
function modelSpace(n) {
  if (!n) return '0 MB';
  return n < 1000000 ? '1 MB未満' : size(n);
}
function storageItem(m) {
  const warning = m.fileProblems && m.fileProblems.length
    ? '<small class="fileIssue">' + esc(m.fileProblems.join('・')) + 'が不足または不完全です。再登録してください。</small>'
    : '';
  const caption = isBundled(m)
    ? '内蔵 · ' + (m.used ? '展開済み ' + modelSpace(m.used) : '未展開')
    : (m.type === 'image' ? imageLabel(m) : 'GGUF') +
      ' · ' +
      (m.used ? modelSpace(m.used) : 'ファイルなし');
  return (
    '<div class="diskRow">' +
    glyph(m.type) +
    '<span class="diskName"><strong>' +
    esc(m.name) +
    '</strong><small>' +
    (m.id === state.active ? '<b>選択中</b>' : '') +
    caption +
    '</small>' + warning + '<button class="modelRename" data-act="renameModel" data-id="' +
    esc(m.id) + '" aria-label="' + esc(m.name) + 'の表示名を変更">' +
    icon('pen') + '表示名を変更</button></span><button class="erase" data-act="forget" data-id="' +
    esc(m.id) +
    '" aria-label="' +
    esc(m.name) +
    'を削除">' +
    icon('trash') +
    '<span>削除</span></button></div>'
  );
}
let storageBackToModels = false;
async function showStorage() {
  if (busy || locked) return;
  if (mode === 'models') storageBackToModels = true;
  else if (!['storage', 'renameModel', 'forget', 'lora', 'loraImport', 'forgetLora', 'four'].includes(mode)) {
    storageBackToModels = false;
  }
  locked = true;
  try {
    storageInfo = await call('storage');
    setupInfo = storageInfo.setup;
  } finally {
    locked = false;
  }
  const s = storageInfo,
    used = s.used;
  if (s.imageComponents) state.imageComponents = s.imageComponents;
  if (s.componentState) state.componentState = s.componentState;
  const cachedComponents = isFourEdition()
    ? (state.imageComponents || [])
        .map((c) => ({ c, info: componentInfo(c.id) }))
        .filter((x) => x.info.ready || x.info.partBytes > 0)
    : [];
  const componentSection = cachedComponents.length
    ? '<h3>共有部品（VAE・エンコーダ）</h3>' +
      cachedComponents
        .map(
          ({ c, info }) =>
            '<div class="restoreBox"><div><strong>' +
            esc(c.label) +
            '</strong><p>' +
            (info.ready
              ? '保存済み · ' + modelSpace(info.bytes)
              : '途中まで · ' + modelSpace(info.partBytes) + ' / ' + modelSpace(c.bytes)) +
            ' · 別集計</p></div>' +
            button('discardComponent', 'trash', '削除', c.id, 'line') +
            '</div>',
        )
        .join('')
    : '';
  const picture = s.models.filter((m) => m.type === 'image').reduce((sum, m) => sum + m.used, 0);
  const models = s.models.map(storageItem).join('');
  const restore = s.canRestore
    ? '<div class="restoreBox"><div><strong>Qwen3 0.6B</strong><p>内蔵モデル · 初回使用時に397 MB展開</p></div>' +
      button('bringBack', 'retry', '戻す', '', 'line') +
      '</div>'
    : '';
  const free = typeof s.free === 'number' ? '<span>端末の空き ' + modelSpace(s.free) + '</span>' : '';
  const bar = used
    ? '<div class="spaceBar"><div style="width:' + ((used - picture) / used) * 100 + '%"></div></div>'
    : '';
  sheet(
    'storage',
    'モデル管理',
    `
    <div class="scroll diskScroll">
    <div class="choices storageTabs"><button class="active" aria-pressed="true">${icon('layers')}モデル</button><button data-act="lora">LoRA（${s.loras.length}）</button></div>
    <div class="diskCard">
      <div>モデルの使用容量</div>
      <div class="spaceValue"><strong>${modelSpace(used)}</strong>${free}</div>
      ${bar}
      <div class="spaceSplit"><span>チャット ${modelSpace(used - picture)}</span><span>画像生成 ${modelSpace(picture)}</span></div>
    </div>
    ${s.loraBytes ? '<button class="diskExtra" data-act="lora">LoRAの使用容量<span>' + modelSpace(s.loraBytes) + '</span>' + icon('next') + '</button>' : ''}
    ${setupInfo && setupInfo.bytes ? '<div class="restoreBox"><div><strong>4Bの一時データ</strong><p>' + modelSpace(setupInfo.bytes) + ' · 別集計</p></div>' +
      button('discardFour','trash','削除','','line') + '</div>' : ''}
    <h3>登録済み（${s.models.length}）</h3>
    ${models || '<p class="hint">登録済みのモデルはありません。</p>'}
    ${componentSection}
    ${restore}
    <p class="hint diskHelp">削除しても、元ファイル・会話・お気に入り・生成画像は残ります。${s.canRestore || s.models.some(isBundled) ? '容量にはAPK内の内蔵モデルを含みません。' : ''}</p>
    ${button('register', 'plus', 'モデルを登録', '', 'primary')}
    ${Native.desktop ? '<h3>バックグラウンド実行</h3><div class="restoreBox"><div><strong>常駐モード</strong><p>ウィンドウを閉じても生成・取得を続けます。再起動すると元の画面を開き直せます。</p></div>' + button('quitApp', 'close', 'Nagiを終了', '', 'line') + '</div>' : ''}
    ${Native.version ? '<p class="versionFoot">Nagi v' + versionLabel() + '</p>' : ''}
    </div>`,
    false,
    storageBackToModels ? 'registered' : '',
  );
}
function confirmForget(id) {
  const m = storageInfo.models.find((v) => v.id === id);
  if (!m) return;
  const freed = m.used ? '約' + modelSpace(m.used) + 'の空きが増えます。' : '';
  const note = isBundled(m)
    ? '一覧から外し、展開済みのデータを削除します。APK内の本体は残るので、あとから「戻す」で再登録できます。'
    : m.downloaded ? '端末内のモデルを削除します。もう一度使うには、再ダウンロードが必要です。'
    : m.builtin ? '旧版から引き継いだモデルを削除します。この版には内蔵されていないため、戻すにはGGUFファイルが必要です。'
    : m.files && Object.keys(m.files).length > 1
      ? 'アプリ内の' + Object.keys(m.files).length + 'ファイルをまとめて削除します。再利用にはセットの再登録が必要です。'
      : 'アプリにコピーしたモデルを削除します。使うには元ファイルの再登録が必要です。';
  sheet(
    'forget',
    'モデルを削除しますか？',
    '<div class="scroll stack"><div class="confirmName">' +
      glyph(m.type) +
      '<strong>' +
      esc(m.name) +
      '</strong></div><div class="hint">' +
      note +
      freed +
      '</div><p class="hint">元ファイル・会話・お気に入り・生成画像・登録済みのLoRAは残ります。</p>' +
      button('eraseModel', 'trash', '削除する', id, 'danger') +
      button('cancel', '', 'キャンセル', '', 'line') +
      '</div>',
  );
}
async function adjustModels(op, id) {
  locked = true;
  let v;
  try {
    v = await call(op, { id });
  } finally {
    locked = false;
  }
  const restore = op === 'restoreBuiltin';
  if (!restore) drafts.delete('new:' + id);
  draw(v, false);
  await showStorage();
  toast(restore ? '内蔵モデルを戻しました' :
    !v.active && !inMenu() ? 'モデルを削除しました。続けるにはモデルを選んでください' :
    'モデルを削除しました');
}
