// First in every extension's service worker and page. Perseus' tabs aren't in a Chrome window, so `chrome.tabs.create`
// with no window given fails ("No current window") and nothing opens: Claude's sign-in, a welcome page. A new window
// does open, and the shell turns its page into a tab (`StrayClient`), so the tab is opened that way instead.
(() => {
  const T = globalThis.chrome?.tabs, W = globalThis.chrome?.windows;
  if (globalThis.__perseusTabs || !T?.create || !W?.create) return;
  globalThis.__perseusTabs = true;
  const create = T.create.bind(T), open = W.create.bind(W);
  const tab = async (opts = {}) => {
    try {
      return await create(opts);
    } catch (e) {
      if (!/no current window/i.test(String(e?.message ?? e))) throw e;
      const w = await open({ url: opts.url, focused: opts.active !== false });
      return w?.tabs?.[0];
    }
  };
  const value = function (opts, done) {
    const p = tab(opts);
    if (typeof done !== 'function') return p;
    p.then((t) => done(t), () => done(undefined));
  };
  try { Object.defineProperty(T, 'create', { value, configurable: true, writable: true }); } catch { T.create = value; }
})();
