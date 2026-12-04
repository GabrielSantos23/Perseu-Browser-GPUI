;(() => {
  // Orbit has no word from Chromium about sound: CEF's audio handler takes the
  // sound away from the speakers to hand it over. So each frame reports for
  // itself. Media events do not bubble, but they do pass through the window on
  // their way down, whichever element they are for. The window rather than the
  // document, because a frame's first document can be swapped under it.
  const report = console.debug.bind(console);
  const setTimer = setTimeout.bind(window);
  const clearTimer = clearTimeout.bind(window);
  const frame = Math.random().toString(36).slice(2, 12);
  // An element taken out of the page stops without a word to anyone, so what
  // is playing is looked at again now and then for as long as anything is.
  // That also keeps the sidebar's clock and the song's name current.
  const RECHECK_MS = 3000;
  const EVENTS = ['play', 'pause', 'ended', 'volumechange', 'emptied', 'seeked', 'ratechange', 'durationchange'];
  // What the sidebar shows of a name; the browser cuts it again.
  const NAME_LENGTH = 100;
  let said = '';
  let timer = 0;
  // `new Audio(url).play()` never joins the document, and its events never
  // pass through the window: such elements are found by their play() instead.
  const loose = new Set();
  const changed = () => check();
  const watch = media => {
    loose.add(media);
    for (const name of EVENTS) media.addEventListener(name, changed);
  };

  // The page's own previous and next track, for the sidebar's buttons. Pages
  // set them for the media keys, and only the page knows what they do.
  const session = navigator.mediaSession;
  const actions = {};
  const setActionHandler = session?.setActionHandler;
  if (setActionHandler) {
    session.setActionHandler = function (action, handler) {
      actions[action] = handler;
      return Reflect.apply(setActionHandler, this, arguments);
    };
  }
  const name = text => (typeof text === 'string' ? text.trim().slice(0, NAME_LENGTH) : '');

  // The one element a frame speaks for: the longest of those playing, which
  // is the song rather than a click sound or an advert's countdown.
  const describe = playing => {
    const main = playing.reduce(
      (best, media) => ((media.duration || 0) > (best?.duration || 0) ? media : best),
      playing[0],
    );
    if (!main) return undefined;
    const metadata = session?.metadata;
    const finite = value => (Number.isFinite(value) ? Math.round(value * 10) / 10 : 0);
    return {
      title: name(metadata?.title),
      artist: name(metadata?.artist),
      time: finite(main.currentTime),
      duration: finite(main.duration),
      rate: finite(main.playbackRate),
      prev: typeof actions.previoustrack === 'function',
      next: typeof actions.nexttrack === 'function',
    };
  };

  const check = gone => {
    const playing = [];
    let audible = false;
    if (gone !== true) {
      for (const media of [...document.querySelectorAll('video, audio'), ...loose]) {
        if (media.paused || media.ended) {
          loose.delete(media);
          continue;
        }
        playing.push(media);
        audible = audible || (!media.muted && media.volume > 0);
      }
    }
    const state = JSON.stringify({ frame, playing: playing.length > 0, audible, media: describe(playing) });
    if (state !== said) {
      said = state;
      report('gpui-cef:message:orbit-audio:' + state);
    }
    clearTimer(timer);
    if (playing.length) timer = setTimer(check, RECHECK_MS);
  };

  for (const name of EVENTS) addEventListener(name, changed, true);
  const media = window.HTMLMediaElement?.prototype;
  const play = media?.play;
  if (play) {
    media.play = function () {
      watch(this);
      return Reflect.apply(play, this, arguments);
    };
  }
  addEventListener('pagehide', () => check(true), true);
  // A window a tab moves to has not heard what was already said. Anything in
  // the page can fire this, but it could post the report itself anyway.
  addEventListener('orbit-audio-again', () => {
    said = '';
    check();
  }, true);
  // The sidebar's previous and next. The page could fire this too, and so
  // reach only its own handlers.
  addEventListener('orbit-media-action', event => {
    const handler = actions[event.detail];
    if (typeof handler === 'function') handler({ action: event.detail });
  }, true);
})();
