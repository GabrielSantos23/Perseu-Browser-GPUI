// Picks an element of the page for its site's Boost: what the pointer is on is outlined, a click holds it and a small
// panel hides it or changes its colours and type, seen at once. Save says the rule to the shell (zgx_host.rs, note
// `boost-pick=`); Esc and Cancel put the page back. `WORDS` is the panel's words, in the shell's language.
(() => {
  if (globalThis.__perseusPick) return globalThis.__perseusPick();
  const WORDS = __WORDS__;
  const css = (s) => CSS.escape(s);
  // This element and no other: its id, its classes, or its place under one that has them, up to the page itself. Never a
  // bare "div > h2" that is alone here: the Boost runs on the site's other pages, and would take theirs.
  const one = (sel) => { try { return document.querySelectorAll(sel).length === 1; } catch { return false; } };
  const selector = (el) => {
    if (el === document.body || el === document.documentElement) return el.localName;
    let below = '';
    for (let at = el; at && at !== document.documentElement; at = at.parentElement) {
      const tag = css(at.localName);
      if (at.id && !/\d{3}/.test(at.id) && one(`#${css(at.id)}${below}`)) return `#${css(at.id)}${below}`;
      // Not the ones a build names anew ("css-1x2y3z", "sc-aBcDe").
      const named = [...at.classList].filter((c) => /^[a-z][a-z-]{2,}$/i.test(c)).slice(0, 3).map((c) => '.' + css(c)).join('');
      if (named && one(`${tag}${named}${below}`)) return `${tag}${named}${below}`;
      const same = at.parentElement ? [...at.parentElement.children].filter((c) => c.localName === at.localName) : [];
      below = ` > ${tag}${same.length > 1 ? `:nth-of-type(${same.indexOf(at) + 1})` : ''}${below}`;
    }
    return 'html' + below;
  };

  const host = document.createElement('div');
  host.style.cssText = 'all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none';
  const root = host.attachShadow({ mode: 'closed' });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`
    *{box-sizing:border-box;font:500 13px/1.3 system-ui,sans-serif}
    #box{position:fixed;border:2px solid #4c8dff;background:#4c8dff26;border-radius:4px;display:none}
    #hint,#panel{position:fixed;background:#1c1c1a;color:#edebe5;border:1px solid #3a3934;border-radius:14px;box-shadow:0 12px 32px #0008}
    #hint{left:50%;top:16px;transform:translateX(-50%);padding:9px 14px;white-space:nowrap}
    #panel{display:none;width:264px;padding:14px;pointer-events:auto;flex-direction:column;gap:12px}
    .row{display:flex;align-items:center;justify-content:space-between;gap:8px;min-height:28px}
    button,select{height:30px;padding:0 12px;border-radius:8px;border:0;background:#33332f;color:inherit;cursor:pointer}
    button:hover,select:hover{background:#403f3a} button.on{background:#edebe5;color:#121211}
    :focus-visible{outline:2px solid #4c8dff;outline-offset:2px}
    input{width:44px;height:28px;padding:2px;border:0;border-radius:8px;background:#33332f;cursor:pointer}
    .end{justify-content:flex-end}.main{background:#edebe5;color:#121211}.main:hover{background:#fff}
    output{min-width:44px;text-align:center}.size{display:flex;align-items:center;gap:4px}.size button{width:30px;padding:0}`);
  root.adoptedStyleSheets = [sheet];
  const make = (tag, props = {}, ...inside) => { const el = Object.assign(document.createElement(tag), props); el.append(...inside); return el; };
  const box = make('div', { id: 'box' });
  const hint = make('div', { id: 'hint', textContent: WORDS.hint });
  hint.setAttribute('role', 'status');
  const panel = make('div', { id: 'panel' });
  panel.setAttribute('role', 'dialog'); panel.setAttribute('aria-label', WORDS.title);
  root.append(box, hint, panel);
  document.documentElement.append(host);
  // What's changed, on the page while the panel is up. Adopted, so a page that allows no style of its own shows it too.
  const live = new CSSStyleSheet();
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, live];

  let held = null, sel = '', rules = {};
  const rule = () => { const all = Object.entries(rules); return all.length ? `${sel} { ${all.map(([k, v]) => `${k}: ${v} !important;`).join(' ')} }` : ''; };
  const outline = (el) => {
    const r = el.getBoundingClientRect();
    Object.assign(box.style, { display: rules.display ? 'none' : 'block', left: `${r.left - 2}px`, top: `${r.top - 2}px`, width: `${r.width + 4}px`, height: `${r.height + 4}px` });
  };
  const change = (k, v) => { if (v) rules[k] = v; else delete rules[k]; live.replaceSync(rule()); outline(held); };
  const hex = (rgb) => { const n = (rgb.match(/[\d.]+/g) || []).map(Number); return n.length < 3 || n[3] === 0 ? '#ffffff' : '#' + n.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join(''); };

  const done = (save) => {
    const css = rule();
    globalThis.__perseusPick = undefined;
    for (const [type, f] of LISTENERS) window.removeEventListener(type, f, true);
    host.remove();
    // Kept, the shell's own style takes over as it is saved: the page doesn't blink back.
    if (!save || !css) document.adoptedStyleSheets = document.adoptedStyleSheets.filter((s) => s !== live);
    console.log('\u0001perseus-note:boost-pick=' + (save ? css : ''));
  };

  const show = (el) => {
    held = el; sel = selector(el); rules = {};
    const now = getComputedStyle(el);
    const color = (words, key) => { const i = make('input', { type: 'color', value: hex(now[key === 'color' ? 'color' : 'backgroundColor']) });
      i.addEventListener('input', () => change(key, i.value)); return make('label', { className: 'row' }, words, i); };
    const hide = make('button', { type: 'button', textContent: WORDS.hide });
    hide.addEventListener('click', () => { change('display', rules.display ? '' : 'none'); hide.classList.toggle('on', !!rules.display); hide.setAttribute('aria-pressed', String(!!rules.display)); });
    const font = make('select', {}, ...[[WORDS.same, ''], ['Sans', 'system-ui, sans-serif'], ['Serif', 'Georgia, serif'], ['Mono', 'Consolas, monospace']].map(([t, value]) => make('option', { textContent: t, value })));
    font.addEventListener('change', () => change('font-family', font.value));
    let size = Math.round(parseFloat(now.fontSize)) || 16;
    const said = make('output', { textContent: `${size}` });
    const step = (by, name) => { const b = make('button', { type: 'button', textContent: by > 0 ? '+' : '−', ariaLabel: name });
      b.addEventListener('click', () => { size = Math.max(6, Math.min(120, size + by)); said.textContent = `${size}`; change('font-size', `${size}px`); }); return b; };
    const cancel = make('button', { type: 'button', textContent: WORDS.cancel }), save = make('button', { type: 'button', className: 'main', textContent: WORDS.save });
    cancel.addEventListener('click', () => done(false)); save.addEventListener('click', () => done(true));
    panel.replaceChildren(make('div', { className: 'row' }, WORDS.title, hide), color(WORDS.color, 'color'), color(WORDS.back, 'background-color'),
      make('label', { className: 'row' }, WORDS.font, font), make('div', { className: 'row' }, WORDS.size, make('div', { className: 'size' }, step(-1, WORDS.smaller), said, step(1, WORDS.larger))),
      make('div', { className: 'row end' }, cancel, save));
    panel.style.display = 'flex';
    hint.style.display = 'none';
    outline(el);
    // Beside it, inside the page.
    const r = el.getBoundingClientRect(), p = panel.getBoundingClientRect();
    const left = r.right + 12 + p.width < innerWidth ? r.right + 12 : r.left - 12 - p.width > 0 ? r.left - 12 - p.width : innerWidth - p.width - 16;
    Object.assign(panel.style, { left: `${left}px`, top: `${Math.max(16, Math.min(r.top, innerHeight - p.height - 16))}px` });
    hide.focus();
  };

  const at = (e) => { const el = document.elementFromPoint(e.clientX, e.clientY); return el && el !== host && el !== document.documentElement ? el : null; };
  const own = (e) => e.composedPath().includes(host);
  const stop = (e) => { if (!own(e)) { e.preventDefault(); e.stopImmediatePropagation(); } };
  const LISTENERS = [
    ['pointermove', (e) => { if (held || own(e)) return; const el = at(e); if (el) outline(el); }],
    ['click', (e) => { if (own(e)) return; stop(e); const el = at(e); if (el) { live.replaceSync(''); show(el); } }],
    ...['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'auxclick'].map((t) => [t, stop]),
    ['keydown', (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); done(false); } }],
    ['scroll', () => { if (held) outline(held); }],
  ];
  for (const [type, f] of LISTENERS) window.addEventListener(type, f, true);
  globalThis.__perseusPick = () => done(false);
})();
