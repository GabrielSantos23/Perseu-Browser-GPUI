// First in the popup of an extension that captures a tab's sound (Shazam). Chromium's `tabCapture.capture` looks for
// "the current tab" in its own windows, which Perseus' pages aren't in: the tab Perseus names in the popup's address
// (`perseusTab`, granted to the extension as a click on its toolbar button would) is captured by its id instead.
(() => {
  const capturer = globalThis.chrome?.tabCapture;
  const tab = Number(new URLSearchParams(location.search).get('perseusTab'));
  if (!capturer?.getMediaStreamId || !tab) return;
  const capture = (options = {}, done) => {
    const stream = capturer.getMediaStreamId({ targetTabId: tab }).then((id) => {
      const source = (wanted, extra = {}) =>
        wanted && { ...extra, mandatory: { ...extra.mandatory, chromeMediaSource: 'tab', chromeMediaSourceId: id } };
      return navigator.mediaDevices.getUserMedia({
        audio: source(options.audio, options.audioConstraints),
        video: source(options.video, options.videoConstraints),
      });
    });
    if (typeof done !== 'function') return stream;
    // Chromium's own answers a failure with no stream.
    stream.then((s) => done(s), (e) => { console.error('tabCapture', e); done(null); });
  };
  try { Object.defineProperty(capturer, 'capture', { value: capture, configurable: true, writable: true }); } catch { capturer.capture = capture; }
})();
