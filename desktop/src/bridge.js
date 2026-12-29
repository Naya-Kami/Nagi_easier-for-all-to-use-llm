'use strict';

window.Native = {
  desktop: true,
  setup4B: () => true,
  version: () => '2.1.1',
  buildNumber: () => 26,
  images: () => true,
  cancelTransfer: () => {
    fetch('/api/cancel-transfer', { method: 'POST', credentials: 'same-origin' }).catch(() => {});
  },
  quit: () =>
    fetch('/api/quit', { method: 'POST', credentials: 'same-origin' }).then((r) => {
      if (!r.ok) throw new Error('終了できませんでした。');
      return r.json();
    }),
  perform: (n, raw) => {
    let op = '';
    let obj = null;
    try {
      obj = JSON.parse(raw);
      op = obj && obj.op ? obj.op : '';
    } catch (_) {}
    const postPerform = () =>
      fetch('/api/perform', {
        method: 'POST',
        credentials: 'same-origin',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ n, raw }),
      })
        .then((r) =>
          r.text().then((body) => {
            if (!r.ok) {
              try {
                const parsed = JSON.parse(body);
                if (parsed && parsed.failure) return body;
              } catch (_) {}
              return JSON.stringify({ failure: 'リクエストを処理できませんでした（HTTP ' + r.status + '）。' });
            }
            return body;
          }),
        )
        .then((body) => window.receive(n, body))
        .catch(() =>
          window.receive(
            n,
            JSON.stringify({ failure: 'アプリとの通信が切れました。再起動してください。' }),
          ),
        );
    if (op === 'copy' && obj && typeof obj.text === 'string' && navigator.clipboard) {
      navigator.clipboard
        .writeText(obj.text)
        .then(() => window.receive(n, '{}'))
        .catch(postPerform);
      return;
    }
    postPerform();
  },
};

(() => {
  let openedOnce = false;
  const es = new EventSource('/api/events');
  es.addEventListener('open', () => {
    if (openedOnce) {
      if (window.syncBackground) window.syncBackground();
      if (window.syncWifiBackground) window.syncWifiBackground();
    } else {
      openedOnce = true;
    }
  });
  es.addEventListener('stream', (e) => {
    try {
      const d = JSON.parse(e.data);
      if (window.stream) window.stream(d.id, d.code, d.text);
    } catch (_) {}
  });
  es.addEventListener('done', (e) => {
    try {
      const d = JSON.parse(e.data);
      if (window.done) window.done(d.raw);
    } catch (_) {}
  });
  es.addEventListener('progress', (e) => {
    try {
      const d = JSON.parse(e.data);
      if (window.transferProgress) window.transferProgress(d.done, d.total, d.verifying);
    } catch (_) {}
  });
  es.addEventListener('transferDone', (e) => {
    try {
      const d = JSON.parse(e.data);
      if (window.transferFinished) window.transferFinished(d.raw);
    } catch (_) {}
  });
})();
