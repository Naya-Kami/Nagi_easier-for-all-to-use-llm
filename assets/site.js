'use strict';

(() => {
  const byId = (id) => document.getElementById(id);
  const all = (selector) => Array.from(document.querySelectorAll(selector));
  const theme = byId('theme');
  const system = matchMedia('(prefers-color-scheme: dark)');
  let chosen;
  try {
    chosen = localStorage.getItem('nagi-site-theme');
  } catch {}
  function applyTheme() {
    const dark = chosen === 'dark' || (chosen !== 'light' && system.matches);
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
    const label = dark ? 'ライトテーマに切り替え' : 'ダークテーマに切り替え';
    theme.setAttribute('aria-label', label);
    theme.title = label;
  }
  applyTheme();
  theme.hidden = false;
  theme.addEventListener('click', () => {
    chosen = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
    try {
      localStorage.setItem('nagi-site-theme', chosen);
    } catch {}
    applyTheme();
  });
  system.addEventListener?.('change', applyTheme);

  // Keep ordinary section links and all four downloads available without scripts.
  const ua = navigator.userAgent.toLowerCase();
  const ios = /iphone|ipad|ipod/.test(ua) || (ua.includes('mac') && navigator.maxTouchPoints > 0);
  const os = ios
    ? ''
    : ua.includes('android')
      ? 'android'
      : ua.includes('windows')
        ? 'windows'
        : ua.includes('mac')
          ? 'macos'
          : ua.includes('linux') && !ua.includes('cros')
            ? 'linux'
            : '';
  const tabs = all('.osTab');
  const tablist = document.querySelector('.osTabs');
  const isPlatform = (name) => tabs.some((tab) => tab.dataset.tab === name);
  if (os) {
    const card = byId(os);
    card.classList.add('recommended');
    card.querySelector('[data-badge]').hidden = false;
    document.querySelector('.grid').prepend(card);
    const label = byId('tab-' + os).textContent.trim();
    byId('jumpText').textContent = label + '版を選ぶ';
    byId('jumpText').parentElement.href = '#' + os;
  } else if (ios) {
    byId('osHint').textContent =
      'iPhone・iPad用のアプリはありません。利用する端末のOSを選んでください。';
    byId('osHint').hidden = false;
  }
  tablist.setAttribute('role', 'tablist');
  tablist.setAttribute('aria-label', 'ダウンロードするOS');
  function select(name) {
    for (const tab of tabs) {
      const active = tab.dataset.tab === name;
      tab.setAttribute('aria-selected', String(active));
      tab.tabIndex = active ? 0 : -1;
      byId(tab.dataset.tab).hidden = !active;
    }
  }
  function activate(tab) {
    const name = tab.dataset.tab;
    select(name);
    tab.focus({ preventScroll: true });
    if (location.hash !== tab.hash) {
      try {
        history.replaceState(null, '', '#' + name);
      } catch {
        location.hash = name;
      }
    }
  }
  tabs.forEach((tab, index) => {
    const name = tab.dataset.tab;
    const panel = byId(name);
    tab.setAttribute('role', 'tab');
    tab.setAttribute('aria-controls', name);
    panel.setAttribute('role', 'tabpanel');
    panel.setAttribute('aria-labelledby', tab.id);
    panel.tabIndex = 0;
    tab.addEventListener('click', (event) => {
      if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      activate(tab);
    });
    tab.addEventListener('keydown', (event) => {
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      let pos = index;
      switch (event.key) {
        case 'ArrowRight':
        case 'ArrowDown':
          pos++;
          break;
        case 'ArrowLeft':
        case 'ArrowUp':
          pos--;
          break;
        case 'Home':
          pos = 0;
          break;
        case 'End':
          pos = tabs.length - 1;
          break;
        case ' ':
          break;
        default:
          return;
      }
      event.preventDefault();
      activate(tabs[(pos + tabs.length) % tabs.length]);
    });
  });
  select(os || 'android');
  function followHash() {
    const id = location.hash.slice(1);
    const el = byId(id);
    if (!el) return;
    if (isPlatform(id)) {
      select(id);
      byId('downloads').scrollIntoView({ behavior: 'instant' });
    } else if (el.matches('details')) {
      el.open = true;
      el.scrollIntoView({ behavior: 'instant' });
    }
  }
  followHash();
  window.addEventListener('hashchange', followHash);
  document.addEventListener('click', (e) => {
    const link = e.target.closest('a[href^="#"]');
    if (!link || e.defaultPrevented || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    if (link.hash === location.hash) {
      e.preventDefault();
      const target = byId(link.hash.slice(1));
      if (target && !isPlatform(target.id) && !target.matches('details')) target.scrollIntoView();
      else followHash();
    }
  });

  const examples = all('.feature');
  const sample = document.querySelector('.phone img');
  const caption = document.querySelector('.activeText');
  const zoom = byId('zoomShot');
  const desktop = byId('desktopShot');
  const viewer = byId('viewer');
  const full = byId('fullShot');
  const shotLoading = byId('shotLoading');
  let revision = 0;
  let shownExample = examples[0];
  function markExample(button) {
    for (const other of examples) other.setAttribute('aria-pressed', String(other === button));
    caption.textContent = button.querySelector('.featureText').textContent;
    zoom.href = 'assets/' + button.dataset.picture + '.png';
    desktop.href = 'assets/pc-' + button.dataset.picture + '.png';
  }
  function showExample(button) {
    markExample(button);
    const current = ++revision;
    const next = new Image();
    next.onload = () => {
      if (current !== revision) return;
      sample.alt = button.dataset.alt;
      sample.src = next.src;
      shownExample = button;
    };
    next.onerror = () => {
      if (current !== revision) return;
      markExample(shownExample);
      notice('画面を読み込めませんでした。接続を確認してください。');
    };
    next.src = 'assets/' + button.dataset.picture + '.png';
  }
  document.querySelector('.showcase').classList.add('interactive');
  caption.textContent = examples[0].querySelector('.featureText').textContent;
  examples.forEach((button) => {
    button.disabled = false;
    button.addEventListener('click', () => showExample(button));
  });

  // Load full-width examples on demand. Direct image links remain available in older browsers.
  if (typeof viewer.showModal === 'function') {
    let index = 0,
      wide = false,
      request = 0;
    const render = () => {
      const button = examples[index];
      const title = button.querySelector('strong').textContent;
      const label = wide ? 'PC版' : 'スマホ版';
      const src = 'assets/' + (wide ? 'pc-' : '') + button.dataset.picture + '.png';
      const next = new Image();
      const id = ++request;
      byId('viewerName').textContent =
        label + ' · ' + title + '　' + (index + 1) + ' / ' + examples.length;
      byId('rawShot').href = src;
      byId('switchShot').textContent = wide ? 'スマホ版を見る' : 'PC版を見る';
      viewer.classList.toggle('wide', wide);
      full.hidden = true;
      shotLoading.textContent = '読み込み中…';
      next.onload = () => {
        if (id !== request) return;
        full.src = next.src;
        full.alt = label + 'の' + button.dataset.alt;
        full.hidden = false;
        shotLoading.textContent = '';
      };
      next.onerror = () => {
        if (id === request) shotLoading.textContent = '画面を読み込めませんでした。';
      };
      next.src = src;
    };
    for (const link of [zoom, desktop]) {
      link.setAttribute('aria-haspopup', 'dialog');
      link.addEventListener('click', (e) => {
        if (e.ctrlKey || e.shiftKey || e.metaKey || e.altKey) return;
        e.preventDefault();
        index = examples.findIndex((button) => button.getAttribute('aria-pressed') === 'true');
        wide = link === desktop;
        render();
        viewer.showModal();
        document.documentElement.classList.add('viewing');
      });
    }
    function step(delta) {
      index = (index + delta + examples.length) % examples.length;
      render();
    }
    byId('backShot').addEventListener('click', () => step(-1));
    byId('nextShot').addEventListener('click', () => step(1));
    byId('switchShot').addEventListener('click', () => {
      wide = !wide;
      render();
    });
    byId('dismiss').addEventListener('click', () => viewer.close());
    viewer.addEventListener('close', () => {
      request++;
      document.documentElement.classList.remove('viewing');
      if (examples[index].getAttribute('aria-pressed') !== 'true') showExample(examples[index]);
    });
    viewer.addEventListener('click', (e) => {
      if (e.target !== viewer) return;
      const box = viewer.getBoundingClientRect();
      if (
        e.clientX < box.left ||
        e.clientX > box.right ||
        e.clientY < box.top ||
        e.clientY > box.bottom
      )
        viewer.close();
    });
    viewer.addEventListener('keydown', (e) => {
      if (e.altKey || e.metaKey || e.ctrlKey) return;
      if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
        e.preventDefault();
        step(e.key === 'ArrowRight' ? 1 : -1);
      }
    });
    let touch;
    full.addEventListener(
      'touchstart',
      (e) => {
        touch = e.touches.length === 1 ? e.touches[0] : null;
      },
      { passive: true },
    );
    full.addEventListener(
      'touchend',
      (e) => {
        if (!touch) return;
        const dx = e.changedTouches[0].clientX - touch.clientX;
        const dy = e.changedTouches[0].clientY - touch.clientY;
        touch = null;
        if (
          Math.abs(dx) > 50 &&
          Math.abs(dx) > Math.abs(dy) * 1.6 &&
          (window.visualViewport?.scale || 1) === 1
        )
          step(dx < 0 ? 1 : -1);
      },
      { passive: true },
    );
  }

  let timer;
  function notice(message) {
    clearTimeout(timer);
    byId('status').textContent = message;
    timer = setTimeout(() => {
      byId('status').textContent = '';
    }, 3000);
  }
  const hashes = all('.copyBtn');
  hashes.forEach((button) => {
    button.hidden = false;
    button.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(button.dataset.copy);
        notice('SHA-256をコピーしました。');
      } catch {
        const selection = getSelection();
        selection.removeAllRanges();
        selection.selectAllChildren(button.closest('li').querySelector('.hashVal'));
        notice('SHA-256を選択しました。端末のコピー操作を使ってください。');
      }
    });
  });

  // File contents never leave this page. Check the size before allocating the buffer.
  const fileInput = byId('file');
  const choose = byId('choose');
  const result = byId('result');
  if (globalThis.crypto?.subtle && typeof File.prototype.arrayBuffer === 'function') {
    const panel = byId('verify');
    panel.hidden = false;
    choose.addEventListener('click', () => fileInput.click());
    fileInput.addEventListener('change', () => {
      const file = fileInput.files[0];
      fileInput.value = '';
      if (file) verify(file);
    });
    panel.addEventListener('dragover', (e) => {
      if (!Array.from(e.dataTransfer.types).includes('Files')) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = choose.disabled ? 'none' : 'copy';
      panel.classList.toggle('dragging', !choose.disabled);
    });
    panel.addEventListener('dragleave', (e) => {
      if (!panel.contains(e.relatedTarget)) panel.classList.remove('dragging');
    });
    panel.addEventListener('drop', (e) => {
      e.preventDefault();
      panel.classList.remove('dragging');
      if (choose.disabled) return;
      const files = e.dataTransfer.files;
      if (files.length === 1) verify(files[0]);
      else {
        result.dataset.kind = 'error';
        result.textContent = 'ファイルを1つずつ選んでください。';
      }
    });
    async function verify(file) {
      if (choose.disabled) return;
      result.dataset.kind = 'error';
      if (!hashes.some((button) => Number(button.dataset.bytes) === file.size)) {
        result.textContent = 'ファイルの大きさが一致しません。2.0.1の配布ファイルを選んでください。';
        return;
      }
      result.dataset.kind = 'working';
      result.textContent = 'SHA-256を計算中…';
      choose.disabled = true;
      try {
        const bytes = await file.arrayBuffer();
        const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
        const hex = Array.from(digest, (n) => n.toString(16).padStart(2, '0')).join('');
        const found = hashes.find((button) => button.dataset.copy === hex);
        if (found) {
          result.dataset.kind = 'ok';
          result.textContent =
            '一致しました。' + found.closest('li').querySelector('.hashFile').textContent + '（2.0.1）';
        } else {
          result.dataset.kind = 'error';
          result.textContent =
            'この版の配布ファイルと一致しません。署名や展開をする前のファイルを選び直すか、再度ダウンロードしてください。';
        }
      } catch {
        result.dataset.kind = 'error';
        result.textContent = 'ファイルを読み込めませんでした。下の一覧からSHA-256を確認してください。';
      } finally {
        choose.disabled = false;
      }
    }
  }
})();
