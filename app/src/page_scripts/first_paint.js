;(() => {
  // Says when the page has first painted something, to the app. A new tab's
  // page is kept out of sight until then: before it, a browser shows blank
  // white, which flashes in a dark window ahead of a dark site. Only the
  // page itself, not the frames in it.
  if (window !== window.top) return;
  try {
    const debug = console.debug.bind(console);
    let said = false;
    const watcher = new PerformanceObserver(list => {
      if (said || !list.getEntries().length) return;
      said = true;
      watcher.disconnect();
      debug('gpui-cef:message:first-paint');
    });
    watcher.observe({ type: 'paint', buffered: true });
    // Shown again after being hidden, the page draws anew and is kept out
    // of sight until it has: say so once a frame is out. Hidden, Chromium
    // either says so or shrinks the page to nothing, so it is either.
    const drawn = () =>
      requestAnimationFrame(() =>
        requestAnimationFrame(() => debug('gpui-cef:message:first-paint')),
      );
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') drawn();
    });
    addEventListener('resize', drawn);
  } catch {}
})();
