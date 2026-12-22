// Reader mode: finds the article in the page, the way Readability does, and shows it alone over the page in plain
// type. Run again it goes away, as Esc and its button do. `LOOK` is the shell's colours (zgx_host.rs `page_reader`), or
// null to only say whether there's an article.
(() => {
  const LOOK = __LOOK__;
  if (globalThis.__perseusReader) return LOOK && (LOOK.listen ? globalThis.__perseusReader.listen() : globalThis.__perseusReader());
  const note = (what) => console.log('\u0001perseus-note:' + what);
  const NOISE = /comment|sidebar|footer|masthead|menu|share|social|promo|advert|sponsor|cookie|banner|related|subscribe|newsletter|popup|modal|breadcrumb/i;
  const LIKELY = /article|body|content|main|post|entry|story|text|prose/i;
  const SKIPPED = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'IFRAME', 'FORM', 'NAV', 'ASIDE', 'FOOTER', 'BUTTON', 'SVG', 'CANVAS', 'INPUT', 'SELECT', 'TEXTAREA', 'OBJECT', 'EMBED', 'TEMPLATE']);
  const HEADINGS = { H1: 'h2', H2: 'h2', H3: 'h3', H4: 'h3', H5: 'h4', H6: 'h4' };
  const SHORTEST_PARAGRAPH = 25;
  // How close to the best candidate a sibling has to come to be part of it.
  const SIBLING_SHARE = 0.2;
  const SMALLEST_IMAGE = 64;

  const label = (node) => `${node.id} ${typeof node.className === 'string' ? node.className : ''}`;
  const isNoise = (node) => {
    const name = label(node);
    return NOISE.test(name) && !LIKELY.test(name);
  };
  const isHidden = (node) => {
    const style = getComputedStyle(node);
    return style.display === 'none' || style.visibility === 'hidden';
  };
  const insideNoise = (node) => {
    for (let at = node; at && at !== document.body; at = at.parentElement) {
      if (SKIPPED.has(at.tagName.toUpperCase()) || isNoise(at) || isHidden(at)) return true;
    }
    return false;
  };
  const linkDensity = (node) => {
    const total = node.textContent.length || 1;
    let linked = 0;
    for (const link of node.querySelectorAll('a')) linked += link.textContent.length;
    return linked / total;
  };

  const findArticle = () => {
    const scores = new Map();
    const add = (node, amount) => {
      if (!node || node === document.documentElement) return;
      const start = LIKELY.test(label(node)) ? 25 : 0;
      scores.set(node, (scores.get(node) ?? start) + amount);
    };
    for (const paragraph of document.body.querySelectorAll('p, pre, blockquote, td')) {
      const text = paragraph.textContent.trim();
      if (text.length < SHORTEST_PARAGRAPH || insideNoise(paragraph)) continue;
      const score = 1 + text.split(',').length + Math.min(text.length / 100, 3);
      add(paragraph.parentElement, score);
      add(paragraph.parentElement?.parentElement, score / 2);
      add(paragraph.parentElement?.parentElement?.parentElement, score / 3);
    }
    let best = null;
    let bestScore = 0;
    for (const [node, score] of scores) {
      const adjusted = score * (1 - linkDensity(node));
      scores.set(node, adjusted);
      if (adjusted > bestScore) {
        best = node;
        bestScore = adjusted;
      }
    }
    if (!best) return [];
    // An article split across siblings stays in one piece.
    const kept = [];
    for (const sibling of best.parentElement?.children ?? [best]) {
      if (sibling === best || (scores.get(sibling) ?? 0) >= bestScore * SIBLING_SHARE) {
        kept.push(sibling);
      }
    }
    return kept;
  };

  const absolute = (address) => {
    try {
      return new URL(address, document.baseURI).href;
    } catch {
      return '';
    }
  };

  const inline = (node, style, runs) => {
    for (const child of node.childNodes) {
      if (child.nodeType === Node.TEXT_NODE) {
        const text = child.textContent.replace(/\s+/g, ' ');
        if (text) runs.push({ ...style, t: text });
      } else if (child.nodeType === Node.ELEMENT_NODE && !SKIPPED.has(child.tagName.toUpperCase()) && !isHidden(child)) {
        const next = { ...style };
        if (child.tagName === 'BR') runs.push({ t: '\n' });
        else if (child.tagName === 'A' && child.href) next.h = child.href;
        else if (child.tagName === 'B' || child.tagName === 'STRONG') next.b = true;
        else if (child.tagName === 'I' || child.tagName === 'EM') next.i = true;
        else if (child.tagName === 'CODE') next.c = true;
        inline(child, next, runs);
      }
    }
    return runs;
  };

  const image = (node) => {
    const source = absolute(node.currentSrc || node.src);
    const small = node.naturalWidth > 0 && node.naturalWidth < SMALLEST_IMAGE;
    return source && !small ? { k: 'img', src: source, alt: node.alt ?? '' } : null;
  };

  const hasBlocks = (node) =>
    node.querySelector('p, div, ul, ol, pre, blockquote, table, section, article, figure, h1, h2, h3, h4, h5, h6') !== null;

  const blocks = (node, found) => {
    for (const child of node.children) {
      const tag = child.tagName;
      if (SKIPPED.has(tag) || isNoise(child) || isHidden(child)) continue;
      if (HEADINGS[tag]) found.push({ k: HEADINGS[tag], c: inline(child, {}, []) });
      else if (tag === 'P') {
        for (const picture of child.querySelectorAll('img')) {
          const block = image(picture);
          if (block) found.push(block);
        }
        found.push({ k: 'p', c: inline(child, {}, []) });
      } else if (tag === 'IMG') {
        const block = image(child);
        if (block) found.push(block);
      } else if (tag === 'PRE') found.push({ k: 'pre', t: child.textContent });
      else if (tag === 'BLOCKQUOTE') found.push({ k: 'quote', c: inline(child, {}, []) });
      else if (tag === 'UL' || tag === 'OL') {
        const items = [...child.children].filter((item) => item.tagName === 'LI');
        found.push({ k: tag.toLowerCase(), items: items.map((item) => inline(item, {}, [])) });
      } else if (hasBlocks(child)) blocks(child, found);
      else if (child.textContent.trim()) found.push({ k: 'p', c: inline(child, {}, []) });
      else {
        const picture = child.querySelector('img');
        const block = picture && image(picture);
        if (block) found.push(block);
      }
    }
    return found;
  };

  const meta = (selector) => document.querySelector(selector)?.content ?? '';
  const article = {
    title: meta('meta[property="og:title"]') || document.title,
    byline: meta('meta[name="author"]'),
    site: meta('meta[property="og:site_name"]'),
    blocks: findArticle().flatMap((node) => blocks(node, [])),
  };

  // Most articles open with their own title, which the reader already shows.
  const said = (block) => (block.c ?? []).map((run) => run.t).join('').trim();
  if (article.blocks[0]?.k === 'h2' && said(article.blocks[0]) === article.title.trim()) article.blocks.shift();
  const length = article.blocks.reduce((sum, block) => sum + (block.t ?? (block.items?.flat() ?? block.c ?? []).map((run) => run.t).join('')).trim().length, 0);
  // A button offers it only where there's plenty to read; asked for, it tries harder.
  if (!LOOK) return note('article=' + (length >= 900 && article.blocks.filter((block) => block.k === 'p').length >= 3 ? 1 : 0));
  if (length < 200) return note('no-article');

  const node = (tag, text) => {
    const made = document.createElement(tag);
    if (text) made.textContent = text;
    return made;
  };
  const isWeb = (address) => /^https?:/i.test(address ?? '');
  const run = (part) => {
    if (part.t === '\n') return node('br');
    let made = document.createTextNode(part.t);
    for (const [style, tag] of [['c', 'code'], ['i', 'em'], ['b', 'strong']]) {
      if (!part[style]) continue;
      const around = node(tag);
      around.append(made);
      made = around;
    }
    if (isWeb(part.h)) {
      const link = node('a');
      link.href = part.h;
      link.append(made);
      made = link;
    }
    return made;
  };
  const show = (part) => {
    if (part.k === 'img') {
      const image = node('img');
      image.src = part.src;
      image.alt = part.alt;
      return image;
    }
    if (part.k === 'pre') return node('pre', part.t);
    const made = node(part.k === 'quote' ? 'blockquote' : part.k);
    if (part.items) made.append(...part.items.map((item) => {
      const entry = node('li');
      entry.append(...item.map(run));
      return entry;
    }));
    else made.append(...part.c.map(run));
    return made;
  };

  const host = node('div');
  host.style.cssText = 'all:initial!important;position:fixed!important;inset:0!important;z-index:2147483647!important;display:block!important';
  const root = host.attachShadow({ mode: 'closed' });
  // A constructed sheet: a page's content security policy can refuse a <style>.
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`
    main { position: absolute; inset: 0; overflow: auto; scrollbar-color: ${LOOK.muted} transparent; outline: none; background: ${LOOK.page}; color: ${LOOK.text};
      font: 19px/1.65 Charter, Georgia, 'Times New Roman', serif; }
    article { max-width: 38em; margin: 0 auto; padding: 72px 24px 120px; overflow-wrap: break-word; }
    h1 { font: 600 34px/1.2 Inter, 'Segoe UI', sans-serif; letter-spacing: -0.02em; margin: 0 0 12px; text-wrap: balance; }
    h2, h3, h4 { font-family: Inter, 'Segoe UI', sans-serif; line-height: 1.3; margin: 1.8em 0 0.5em; }
    h2 { font-size: 24px; } h3 { font-size: 20px; } h4 { font-size: 18px; }
    header { margin-bottom: 36px; } header p { margin: 0; font: 14px/1.5 Inter, 'Segoe UI', sans-serif; color: ${LOOK.muted}; }
    p, ul, ol, blockquote, pre, img { margin: 0 0 1.1em; }
    img { display: block; max-width: 100%; height: auto; border-radius: 8px; }
    a { color: inherit; text-decoration-color: ${LOOK.muted}; text-underline-offset: 3px; } a:hover { text-decoration-color: currentColor; }
    blockquote { padding-left: 18px; border-left: 2px solid ${LOOK.line}; color: ${LOOK.muted}; }
    code, pre { font: 15px/1.5 Consolas, monospace; } pre { padding: 14px 16px; overflow: auto; background: ${LOOK.raised}; border-radius: 8px; }
    nav { position: fixed; top: 16px; right: 24px; display: flex; gap: 8px; }
    .now { background: ${LOOK.raised}; box-shadow: 0 0 0 8px ${LOOK.raised}; border-radius: 2px; }
    button { height: 32px; padding: 0 14px; border: 0; border-radius: 16px; cursor: pointer;
      background: ${LOOK.raised}; color: ${LOOK.text}; font: 500 13px Inter, 'Segoe UI', sans-serif; }
    button:hover { background: ${LOOK.hover}; } :focus-visible { outline: 2px solid ${LOOK.text}; outline-offset: 2px; } main:focus-visible { outline: none; }
  `);
  root.adoptedStyleSheets = [sheet];
  const main = node('main');
  main.tabIndex = -1;
  const read = node('article');
  const head = node('header');
  head.append(node('h1', article.title), node('p', [article.byline, article.site || location.host].filter(Boolean).join(' · ')));
  read.append(head, ...article.blocks.map(show));
  const leave = node('button', LOOK.close);
  const play = node('button', LOOK.play);
  const pace = node('button', '1×');
  pace.hidden = true;
  const bar = node('nav');
  bar.append(play, pace, leave);
  main.append(bar, read);
  root.append(main);

  // Listening: a part of the article at a time, which the shell says in a voice of Windows' own (speech.rs) and
  // answers through `spoken`.
  const PACES = [1, 1.25, 1.5, 2, 0.75];
  // What the text looks like, then what the page says: the first with a voice reads it.
  const langs = [LOOK.lang, document.documentElement.lang].filter(Boolean);
  if (!langs.length) langs.push(navigator.language);
  const parts = [head.firstChild, ...read.children].filter((it) => it !== head && !['PRE', 'IMG'].includes(it.tagName) && it.textContent.trim());
  // `turn` tells one asking from the next: an answer to an old one is dropped.
  let part = -1, turn = 0, paused = false, rate = 1;
  const inView = (it) => {
    const box = it.getBoundingClientRect();
    return box.bottom > 64 && box.top < innerHeight - 40;
  };
  const say = (next) => {
    // Someone who scrolled away to look at something is left there.
    const follow = !parts[part] || inView(parts[part]);
    parts[part]?.classList.remove('now');
    part = next < parts.length ? next : -1;
    turn++;
    paused = false;
    pace.hidden = part < 0;
    play.textContent = part < 0 ? LOOK.play : LOOK.pause;
    if (part < 0) return note('speak-stop');
    const now = parts[part];
    now.classList.add('now');
    if (follow && !inView(now)) now.scrollIntoView({ block: 'center', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth' });
    note('speak=' + JSON.stringify({ part: turn, langs, rate, text: now.innerText }));
  };
  const spoken = (which, how) => {
    if (which !== turn || part < 0) return;
    say(how === 1 ? part + 1 : -1);
    if (how === 2 || how === 3) note(how === 2 ? 'no-voice' : 'listen-failed');
  };
  const listen = () => {
    if (part < 0) return say(0);
    paused = !paused;
    play.textContent = paused ? LOOK.resume : LOOK.pause;
    note(paused ? 'speak-pause' : 'speak-resume');
  };
  play.onclick = listen;
  pace.setAttribute('aria-label', LOOK.pace);
  pace.onclick = () => {
    rate = PACES[(PACES.indexOf(rate) + 1) % PACES.length];
    pace.textContent = `${rate}×`;
    if (part >= 0) say(part);
  };

  // The page itself is put away, so find in page and Tab stay in the article.
  const at = [scrollX, scrollY];
  const before = document.body.style.cssText;
  const close = () => {
    if (part >= 0) say(-1);
    host.remove();
    document.body.style.cssText = before;
    scrollTo(...at);
    removeEventListener('keydown', escape, true);
    delete globalThis.__perseusReader;
  };
  const escape = (event) => {
    if (event.key !== 'Escape') return;
    event.stopImmediatePropagation();
    close();
  };
  leave.onclick = close;
  addEventListener('keydown', escape, true);
  // A link followed inside the same page (a site that swaps its content) leaves the article too.
  globalThis.navigation?.addEventListener('navigatesuccess', () => globalThis.__perseusReader?.(), { once: true });
  globalThis.__perseusReader = Object.assign(close, { listen, spoken });
  document.body.style.setProperty('display', 'none', 'important');
  document.documentElement.append(host);
  main.focus();
  if (LOOK.listen) listen();
})();
