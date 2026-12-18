// Translates the page in place, on this computer: Chromium's own Translator, whose model for the two languages comes
// down once. `FROM` is the page's language ('' to work it out); `TO` is the one wanted, '' to put the page's words back,
// or null to only say which language the page is in.
(async () => {
  const note = (what) => console.log('\u0001perseus-note:' + what);
  const FROM = __FROM__, TO = __TO__;
  // Translated, its words no longer say what it was written in.
  if (TO === null && globalThis.__perseusTranslate) return;
  globalThis.__perseusTranslate?.(TO === '');
  if (TO === '') return;
  const SKIPPED = 'script,style,noscript,code,pre,kbd,samp,textarea,svg,math,[translate="no"],.notranslate,[contenteditable=""],[contenteditable="true"]';

  // Chromium's language detector never answers here, so: the page's commonest words where they leave no doubt (many
  // pages say "en" whatever they're in), else what it says it is.
  const guess = () => {
    const words = document.body.innerText.slice(0, 20000).toLowerCase().match(/\p{L}+/gu) ?? [];
    const common = { en: 'the and of to is that for with', es: 'el los las una por con para del', fr: 'le les des est une dans pour qui',
      de: 'der die und das ist nicht mit ein', it: 'il che di per una sono della con', pt: 'que não uma para com os das são' };
    let best = '', most = 4, second = 0;
    for (const [language, list] of Object.entries(common)) {
      const set = new Set(list.split(' '));
      const count = words.filter((word) => set.has(word)).length;
      if (count > most) [best, most, second] = [language, count, best ? most : 0];
      else second = Math.max(second, count);
    }
    const said = document.documentElement.lang.trim();
    return (best && most >= 20 && most >= second * 2) || !said ? best : said;
  };
  const from = FROM || guess().toLowerCase().replace(/^zh-(hant|tw|hk).*$/, 'zh-Hant').replace(/^([a-z]{2,3})(?!-Hant)(-.*)?$/, '$1').replace(/^iw$/, 'he').replace(/^n[bn]$/, 'no');
  if (TO === null) return note('lang=' + from);
  if (!('Translator' in globalThis)) return note('translate-unsupported');
  if (!from) return note('translate-unknown');
  if (from === TO) return note('translate-same');

  let stopped = false;
  const before = new Map();
  let watch = null;
  globalThis.__perseusTranslate = (say) => {
    stopped = true;
    watch?.disconnect();
    for (const [text, [words, ours]] of before) if (text.data === ours) text.data = words;
    delete globalThis.__perseusTranslate;
    if (say) note('translate-undone');
  };
  const fail = (what) => {
    if (stopped) return;
    stopped = true;
    delete globalThis.__perseusTranslate;
    note(what);
  };

  let translator;
  try {
    const pair = { sourceLanguage: from, targetLanguage: TO };
    const has = await Translator.availability(pair);
    if (stopped) return;
    if (has === 'unavailable') return fail('translate-unsupported');
    note(has === 'available' ? 'translating' : 'translate-download');
    translator = await Translator.create(pair);
  } catch {
    return fail('translate-failed');
  }

  const queue = new Set();
  const take = (root) => {
    const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let text = root.nodeType === Node.TEXT_NODE ? root : walk.nextNode(); text; text = walk.nextNode()) {
      if (/\p{L}/u.test(text.data) && !before.has(text) && !text.parentElement?.closest(SKIPPED)) queue.add(text);
    }
  };
  const onScreen = (text) => {
    const box = text.parentElement?.getBoundingClientRect();
    return box !== undefined && box.bottom > 0 && box.top < innerHeight;
  };
  let working = false;
  const work = async () => {
    if (working) return;
    working = true;
    while (queue.size > 0 && !stopped) {
      // What's being looked at first.
      const list = [...queue];
      const text = list.slice(0, 400).find(onScreen) ?? list[0];
      queue.delete(text);
      const words = text.data;
      const [, start, middle, end] = words.match(/^(\s*)([\s\S]*?)(\s*)$/);
      let ours;
      try {
        ours = start + (await translator.translate(middle)) + end;
      } catch {
        continue;
      }
      // Changed or gone while it was worked out: the page's own words win.
      if (stopped || text.data !== words) continue;
      before.set(text, [words, ours]);
      text.data = ours;
    }
    working = false;
  };

  take(document.body);
  await work();
  if (stopped) return;
  if (before.size === 0) return fail('translate-failed');
  note('translated');
  // What the page adds later (an endless list, an opened panel).
  watch = new MutationObserver((changes) => {
    for (const change of changes) for (const added of change.addedNodes) take(added);
    work();
  });
  watch.observe(document.body, { childList: true, subtree: true });
})();
