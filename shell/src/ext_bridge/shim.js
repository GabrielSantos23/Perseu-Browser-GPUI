// Perseus' bridge, first in a password manager's service worker (and in every extension page Perseus shows, for the
// window questions only: those pages aren't in a Chrome window either). Its windows (Bitwarden's unlock and passkey ones)
// open in Perseus' window for extensions instead of a bare Chrome window, and asking for the window a page is in
// (which Perseus' tabs aren't in) gets an answer instead of an error, so a passkey request reaches the manager
// instead of falling back to Windows'. Everything else goes to Chromium untouched.
(() => {
  const chrome = globalThis.chrome;
  if (globalThis.__perseusBridge || !chrome?.windows?.create || !chrome?.runtime?.getURL) return;
  globalThis.__perseusBridge = true;
  const setTimeout = globalThis.setTimeout.bind(globalThis);
  const setInterval = globalThis.setInterval.bind(globalThis);
  const clearInterval = globalThis.clearInterval.bind(globalThis);
  const W = chrome.windows, T = chrome.tabs;
  const real = {
    create: W.create.bind(W), get: W.get.bind(W), update: W.update.bind(W), remove: W.remove.bind(W),
    getCurrent: W.getCurrent.bind(W), getLastFocused: W.getLastFocused.bind(W),
    query: T.query.bind(T), tget: T.get.bind(T), tremove: T.remove.bind(T),
  };
  const own = chrome.runtime.getURL('');
  const channel = new BroadcastChannel('perseus-bridge');
  const ours = new Map(); // window id → { id, tab, url, width, height }
  let next = 1;
  const acks = new Map();
  const removed = new Set();

  const tabOf = (w) => ({ id: w.tab, windowId: w.id, index: 0, url: w.url, pendingUrl: undefined, title: '', active: true, highlighted: true, pinned: false, audible: false, discarded: false, autoDiscardable: false, incognito: false, selected: true, status: 'complete', groupId: -1, width: w.width, height: w.height });
  const windowOf = (w) => ({ id: w.id, focused: true, top: 80, left: 80, width: w.width, height: w.height, incognito: false, type: 'popup', state: 'normal', alwaysOnTop: false, tabs: [tabOf(w)] });
  // The browser's window for a page in a Perseus tab, which Chromium knows of no window for.
  const home = { id: -1, focused: true, top: 0, left: 0, width: 1280, height: 800, incognito: false, type: 'normal', state: 'normal', alwaysOnTop: false };
  const fired = (id) => { for (const f of removed) { try { f(id); } catch {} } };

  channel.onmessage = ({ data }) => {
    if (!data || typeof data !== 'object') return;
    if (data.kind === 'ack') acks.get(data.id)?.();
    if (data.kind === 'closed' && ours.has(data.id)) { ours.delete(data.id); fired(data.id); }
  };
  // Until the shell's page for the extension answers; without one in time, Chromium's own window.
  const ask = (message) => new Promise((resolve) => {
    let tries = 0;
    const resend = setInterval(() => {
      if (++tries > 15) { clearInterval(resend); acks.delete(message.id); resolve(false); return; }
      channel.postMessage(message);
    }, 200);
    acks.set(message.id, () => { clearInterval(resend); acks.delete(message.id); resolve(true); });
    channel.postMessage(message);
  });
  // Both ways of calling: a promise, or a callback last.
  const api = (fn) => function (...args) {
    const done = typeof args[args.length - 1] === 'function' ? args.pop() : null;
    const p = fn(...args);
    if (!done) return p;
    p.then((v) => done(v), () => done(undefined));
  };
  const define = (object, name, value) => { try { Object.defineProperty(object, name, { value, configurable: true, writable: true }); } catch { object[name] = value; } };
  const pageOf = (url) => { try { const u = new URL(url, own).href; return u.startsWith(own) ? u : null; } catch { return null; } };

  define(W, 'create', api(async (opts = {}) => {
    const url = pageOf(Array.isArray(opts.url) ? opts.url[0] : opts.url || '');
    if (!url || (opts.type && opts.type !== 'popup' && opts.type !== 'normal')) return real.create(opts);
    const id = 1900000000 + next, tab = id + 1;
    next += 2;
    const w = { id, tab, url, width: Math.round(opts.width || 400), height: Math.round(opts.height || 630) };
    for (const old of [...ours.keys()]) { ours.delete(old); fired(old); }
    if (!(await ask({ kind: 'open', id, url, width: w.width, height: w.height }))) return real.create(opts);
    ours.set(id, w);
    return windowOf(w);
  }));
  define(W, 'get', api(async (id, info) => {
    if (ours.has(id)) return windowOf(ours.get(id));
    try { return await real.get(id, info); } catch (e) { if (id === -1 || id === -2) return { ...home }; throw e; }
  }));
  for (const name of ['getCurrent', 'getLastFocused']) {
    define(W, name, api(async (info) => { try { return await real[name](info); } catch { return { ...home }; } }));
  }
  define(W, 'update', api(async (id, info) => {
    if (ours.has(id)) return windowOf(ours.get(id));
    try { return await real.update(id, info); } catch (e) { if (id === -1 || id === -2) return { ...home }; throw e; }
  }));
  define(W, 'remove', api(async (id) => {
    if (!ours.has(id)) return real.remove(id);
    ours.delete(id);
    channel.postMessage({ kind: 'close', id });
    fired(id);
  }));
  const ev = W.onRemoved;
  const add = ev.addListener.bind(ev), drop = ev.removeListener.bind(ev);
  define(ev, 'addListener', (f) => { removed.add(f); add(f); });
  define(ev, 'removeListener', (f) => { removed.delete(f); drop(f); });

  const glob = (pattern, url) => {
    const list = Array.isArray(pattern) ? pattern : [pattern];
    // A match pattern's * is any run of characters; the rest is literal.
    return list.some((p) => new RegExp('^' + String(p).split('*').map((part) => part.replace(/[.+?^${}()|[\]\\/]/g, (c) => '\\' + c)).join('.*') + '$').test(url));
  };
  define(T, 'query', api(async (q = {}) => {
    // "The current window" is none here: an error that stopped Bitwarden's popup starting becomes no tabs.
    let found;
    try { found = await real.query(q); } catch { found = []; }
    if (!(q.url || q.windowType === 'popup' || q.windowId > 1900000000)) return found;
    for (const w of ours.values()) {
      if ((q.url && !glob(q.url, w.url)) || (q.windowId && q.windowId !== w.id)) continue;
      found.push(tabOf(w));
    }
    return found;
  }));
  const byTab = (tab) => [...ours.values()].find((w) => w.tab === tab);
  define(T, 'get', api(async (tab) => byTab(tab) ? tabOf(byTab(tab)) : real.tget(tab)));
  define(T, 'remove', api(async (tabs) => {
    const list = Array.isArray(tabs) ? tabs : [tabs];
    const mine = list.map(byTab).filter(Boolean);
    for (const w of mine) await W.remove(w.id);
    const rest = list.filter((t) => !byTab(t));
    if (rest.length) return real.tremove(rest);
  }));
})();
