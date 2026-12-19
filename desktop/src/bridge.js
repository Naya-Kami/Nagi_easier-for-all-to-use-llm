'use strict';

window.Native = {
  desktop: true,
  setup4B: () => true,
  version: () => '1.5.1',
  images: () => true,
  cancelTransfer: () => {
    fetch('/api/cancel-transfer', { method: 'POST', credentials: 'same-origin' }).catch(() => {});
  },
  perform: (n, raw) => {
    let op = '';
    let obj = null;
    try {
      obj = JSON.parse(raw);
      op = obj && obj.op ? obj.op : '';
    } catch (_) {}
    if (op === 'copy' && obj && typeof obj.text === 'string' && navigator.clipboard) {
      navigator.clipboard
        .writeText(obj.text)
        .then(() => window.receive(n, '{}'))
        .catch(() => {
          fetch('/api/perform', {
            method: 'POST',
            credentials: 'same-origin',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ n, raw }),
          })
            .then((r) => r.text())
            .then((body) => window.receive(n, body))
            .catch(() =>
              window.receive(
                n,
                JSON.stringify({ failure: 'アプリとの通信が切れました。再起動してください。' }),
              ),
            );
        });
      return;
    }
    fetch('/api/perform', {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ n, raw }),
    })
      .then((r) => r.text())
      .then((body) => window.receive(n, body))
      .catch(() =>
        window.receive(
          n,
          JSON.stringify({ failure: 'アプリとの通信が切れました。再起動してください。' }),
        ),
      );
  },
};

(() => {
  const es = new EventSource('/api/events');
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
})();
