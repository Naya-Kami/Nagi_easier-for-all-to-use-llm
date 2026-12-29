'use strict';

// Built-in examples are local text. Opening a prompt only stages a draft.
const promptExamples = {
  chat: [
    ['要約する', '次の文章の要点を3つにまとめ、最後に一文で結論を書いてください。\n\n'],
    [
      '自然な英語に翻訳',
      '次の日本語を自然な英語に訳し、丁寧な表現とカジュアルな表現を1つずつ示してください。\n\n',
    ],
    [
      'メールを整える',
      '内容は変えずに、以下の文を読みやすいビジネスメールに整えてください。件名も提案してください。\n\n',
    ],
    [
      '議事録を作る',
      '以下のメモを、決まったこと、未決事項、次の作業に分けて整理してください。担当者や期限は明記されているものだけを使ってください。\n\n',
    ],
    [
      'アイデアを出す',
      '次のテーマで、異なる視点からアイデアを5つ挙げてください。それぞれ、すぐに試せる最初の一歩も書いてください。\n\n',
    ],
    [
      'コードを説明する',
      '以下のコードが何をしているか、処理の順番に沿って初学者にもわかるように説明してください。\n\n',
    ],
    [
      '二つの案を比較',
      '次の二つの案について、利点、気をつける点、必要な準備を表にまとめてください。\n\n案A：\n案B：',
    ],
    [
      '学習クイズを作る',
      '次の内容を復習できるクイズを3問作ってください。問題をすべて出した後に、答えと解説をまとめてください。\n\n',
    ],
  ],
  image: [
    [
      '湖畔の朝',
      'a still lake with pine-covered islands at dawn, paper crane in flight, misty layered mountains, translucent watercolor on textured paper, warm sunrise',
    ],
    [
      '小さな街角',
      'a cozy Japanese bakery on a quiet street in spring, flowering trees, afternoon light, fine ink outlines, delicate pastel wash',
    ],
    [
      '森の光',
      'sunlight filtering through a lush cedar forest, soft rays illuminating moss, shallow depth of field, natural colors, film photography',
    ],
    [
      '静物画',
      'a handcrafted ceramic teapot and a single pear on linen, natural window light, painterly brushstrokes, muted earth tones',
    ],
    [
      '雨の夜',
      'a small train station after rain at night, amber lamps reflected on the platform, deep indigo, cinematic wide shot',
    ],
    [
      '紙の風景',
      'layered paper cut landscape, turquoise rolling hills, tiny sailboat and orange sun, soft directional shadows, handmade diorama',
    ],
  ],
};
let library = null,
  libraryTab = 'examples',
  libraryQuery = '',
  editIndex = null;

function searchKey(value) {
  return value.normalize('NFKC').toLowerCase().trim();
}
async function openLibrary() {
  locked = true;
  try {
    library = await call('prompts');
  } finally {
    locked = false;
  }
  libraryQuery = '';
  libraryTab = library.items.length ? 'saved' : 'examples';
  renderLibrary();
}
function renderLibrary() {
  sheet(
    'prompts',
    'プロンプト集',
    '<div class="pad"><div class="choices" id="libraryTabs">' +
      '<button data-act="libraryTab" data-id="examples">例文</button>' +
      '<button data-act="libraryTab" data-id="saved">' +
      icon('book') +
      '保存済み ' +
      library.items.length +
      '</button></div>' +
      '<div class="search">' +
      icon('search') +
      '<input type="search" aria-label="プロンプトを検索" id="promptSearch" placeholder="名前と本文を検索" autocomplete="off"></div></div>' +
      '<div class="scroll" id="libraryList"></div><div class="sheetFoot">' +
      button(
        'editPrompt',
        'plus',
        input.value.trim() ? '入力中の文章を保存' : 'プロンプトを作成',
        '',
        'primary',
      ) +
      '</div>',
  );
  $('promptSearch').value = libraryQuery;
  $('promptSearch').oninput = () => {
    libraryQuery = $('promptSearch').value;
    listPrompts();
  };
  listPrompts();
}
function listPrompts() {
  const saved = libraryTab === 'saved';
  const key = searchKey(libraryQuery);
  const items = saved
    ? library.items
    : promptExamples[active().type].map(([title, text]) => ({ title, text, type: active().type }));
  $('libraryTabs')
    .querySelectorAll('button')
    .forEach((el) => el.setAttribute('aria-pressed', String(el.dataset.id === libraryTab)));
  $('libraryList').innerHTML =
    items
      .map((p, i) => {
        if (key && !searchKey(p.title + ' ' + p.text).includes(key)) return '';
        return (
          '<div class="promptItem"><button data-act="usePrompt" data-id="' +
          i +
          '">' +
          glyph(p.type === 'image' ? 'image' : 'chat') +
          '<span><b>' +
          esc(p.title) +
          '</b><small>' +
          esc(p.text) +
          '</small></span></button>' +
          (saved ? button('editPrompt', 'pen', p.title + 'を編集', String(i)) : icon('arrow')) +
          '</div>'
        );
      })
      .join('') ||
    '<div class="empty">' +
      glyph('book') +
      (key
        ? '一致するプロンプトがありません'
        : 'よく使う文章をここに保存できます。<br>保存先はこの端末です。') +
      '</div>';
  $('libraryList').scrollTop = 0;
}
function editPrompt(id) {
  const parsed = id === '' ? null : Number(id);
  const items = (library && library.items) || [];
  editIndex = parsed !== null && Number.isInteger(parsed) && parsed >= 0 && parsed < items.length ? parsed : null;
  const existing = editIndex === null ? null : items[editIndex];
  const kind = existing ? existing.type : active().type;
  sheet(
    'editPrompt',
    existing ? 'プロンプトを編集' : 'プロンプトを作成',
    '<div class="scroll" id="promptEditor">' +
      '<label for="promptTitle">名前</label><input id="promptTitle" maxlength="60" placeholder="例　メールの下書き">' +
      '<label for="promptKind">用途</label><select id="promptKind"><option value="chat">チャット</option><option value="image">画像生成</option></select>' +
      '<label for="promptText">本文</label><textarea rows="5" id="promptText" placeholder="よく使う文章を入力"></textarea>' +
      '<small id="promptCount"></small><p class="hint">この端末に保存します。会話を削除しても、ここに保存した文章は残ります。</p>' +
      (existing ? button('askDeletePrompt', 'trash', 'このプロンプトを削除', '', 'danger') : '') +
      '</div><div class="sheetFoot">' +
      button('savePrompt', 'check', '保存', '', 'primary') +
      '</div>',
    false,
    'cancel',
  );
  $('promptTitle').value = existing ? existing.title : '';
  $('promptText').value = existing ? existing.text : input.value;
  $('promptKind').value = kind;
  const count = () => {
    const meter = promptMeter($('promptText').value, $('promptKind').value === 'image');
    $('promptCount').textContent = meter.label;
    $('promptCount').classList.toggle('invalid', meter.invalid);
    panel.querySelector('[data-act="savePrompt"]').disabled = meter.invalid;
  };
  $('promptText').oninput = $('promptKind').onchange = count;
  count();
  if (Native.desktop) $('promptTitle').focus();
}
function leavePromptEditor(exit) {
  if (panel.querySelector('[data-act="deletePrompt"],[data-act="discardPrompt"]')) {
    stopDeletePrompt();
    return;
  }
  const existing = editIndex === null || !library ? null : library.items[editIndex];
  if (
    $('promptTitle').value !== (existing ? existing.title : '') ||
    $('promptText').value !== (existing ? existing.text : input.value) ||
    $('promptKind').value !== (existing ? existing.type : active().type)
  ) {
    const bar = panel.querySelector('.sheetFoot');
    bar.innerHTML =
      '<p>保存せずに編集を終了しますか？</p><div>' +
      button('stopDeletePrompt', '', '編集を続ける', '', 'line') +
      button('discardPrompt', '', '破棄する', exit ? 'close' : 'back', 'danger') +
      '</div>';
    bar.querySelector('button').focus();
    $('promptEditor').inert = true;
    return;
  }
  if (exit) close();
  else renderLibrary();
}
function askDeletePrompt() {
  const bar = panel.querySelector('.sheetFoot');
  bar.innerHTML =
    '<p>保存済みのプロンプトを削除しますか？</p><div>' +
    button('stopDeletePrompt', '', 'キャンセル', '', 'line') +
    button('deletePrompt', 'trash', '削除する', '', 'danger') +
    '</div>';
  bar.querySelector('button').focus();
  panel.querySelector('[data-act="askDeletePrompt"]').hidden = true;
  $('promptEditor').inert = true;
}
function stopDeletePrompt() {
  $('promptEditor').inert = false;
  panel.querySelector('.sheetFoot').innerHTML = button(
    'savePrompt',
    'check',
    '保存',
    '',
    'primary',
  );
  const remove = panel.querySelector('[data-act="askDeletePrompt"]');
  if (remove && remove.hidden) {
    remove.hidden = false;
    remove.focus();
  } else $('promptTitle').focus();
  $('promptText').oninput();
}
async function updatePrompt(act) {
  const cmd = { revision: library.revision };
  if (editIndex !== null) cmd.index = editIndex;
  if (act === 'savePrompt') {
    cmd.title = $('promptTitle').value.trim();
    cmd.text = $('promptText').value.trim();
    cmd.type = $('promptKind').value;
    if (!cmd.title || !cmd.text) {
      $(cmd.title ? 'promptText' : 'promptTitle').focus();
      toast(cmd.title ? '本文を入力してください' : '名前を入力してください');
      return;
    }
  }
  locked = true;
  try {
    library = await call(act, cmd);
  } finally {
    locked = false;
  }
  libraryTab = 'saved';
  libraryQuery = '';
  renderLibrary();
  toast(act === 'savePrompt' ? 'プロンプトを保存しました' : 'プロンプトを削除しました');
}
function usePrompt(index) {
  const text =
    libraryTab === 'saved'
      ? library && library.items && library.items[index] && library.items[index].text
      : promptExamples[active().type] && promptExamples[active().type][index] && promptExamples[active().type][index][1];
  if (!text) return;
  close();
  offerText(text);
}
