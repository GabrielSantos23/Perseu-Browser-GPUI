// The ad blocker in a page, as Ask's (engine/request_block.rs): run by the renderer as each http(s) frame's script
// context is made, before the page's own scripts. `names(json)` asks the engine which generic rules hang off the class
// and id names given ({c, i}) and answers their selectors; `page` is the site's own rules as JSON: `hide` selectors,
// `procedural` filters, and `generic` (false where the site turns the generic rules off).
(function (names, page) {
  'use strict';
  // The browser's own, whatever the page later does to its globals.
  const later = setTimeout, Observer = MutationObserver, Sheet = CSSStyleSheet, stringify = JSON.stringify,
    parse = JSON.parse, adopted = Object.getOwnPropertyDescriptor(Document.prototype, 'adoptedStyleSheets');
  const HIDE = '{display:none!important}';
  const rules = parse(page);
  let sheet = null;
  // One stylesheet of the frame's own, adopted so the page's markup can't remove it, and put back if the page
  // replaces its adopted sheets.
  const attach = () => {
    if (!sheet || !adopted) return;
    try {
      const list = adopted.get.call(document);
      if (!list.includes(sheet)) adopted.set.call(document, [...list, sheet]);
    } catch (e) {}
  };
  const hide = (selectors) => {
    if (!selectors.length) return;
    if (!sheet) sheet = new Sheet();
    // A rule the browser can't parse is dropped alone.
    for (const s of selectors) {
      try { sheet.insertRule(s + HIDE, sheet.cssRules.length); } catch (e) {}
    }
    attach();
  };
  hide(rules.hide);

  // Generic rules hang off class and id names: the names the frame shows are asked about, each once, in batches.
  const MAX_NAMES = 20000;
  const seen = new Set();
  let classes = [], ids = [];
  const note = (el) => {
    if (seen.size >= MAX_NAMES) return;
    const id = el.id;
    if (id && typeof id === 'string' && !seen.has('#' + id)) { seen.add('#' + id); ids.push(id); }
    const list = el.classList;
    if (list) for (const c of list) if (!seen.has('.' + c)) { seen.add('.' + c); classes.push(c); }
  };
  const scan = (root) => {
    if (root.nodeType !== 1) return;
    note(root);
    for (const el of root.querySelectorAll('[class],[id]')) note(el);
  };

  // Procedural filters (uBO's :has-text, :upward, :remove() ...), as adblock-rust describes them.
  const pattern = (arg) => {
    const m = /^\/(.*)\/([imsu]*)$/.exec(arg);
    if (!m) return null;
    try { return new RegExp(m[1], m[2]); } catch (e) { return null; }
  };
  const textTest = (arg) => { const re = pattern(arg); return re ? (s) => re.test(s) : (s) => s.includes(arg); };
  const exactTest = (arg) => {
    const unquoted = arg.replace(/^"(.*)"$/, '$1');
    const re = pattern(unquoted);
    return re ? (s) => re.test(s) : (s) => s === unquoted;
  };
  const cssTest = (pseudo) => (nodes, arg) => {
    const at = arg.indexOf(':');
    if (at < 0) return [];
    const prop = arg.slice(0, at).trim(), test = exactTest(arg.slice(at + 1).trim());
    return nodes.filter((n) => test(getComputedStyle(n, pseudo).getPropertyValue(prop)));
  };
  const OPS = {
    'css-selector': (nodes, arg) => {
      if (nodes === null) return [...document.querySelectorAll(arg)];
      const out = [];
      for (const n of nodes) {
        if (arg[0] === '+' || arg[0] === '~') {
          const sel = arg.slice(1).trim();
          for (let s = n.nextElementSibling; s; s = s.nextElementSibling) {
            if (s.matches(sel)) out.push(s);
            if (arg[0] === '+') break;
          }
        } else {
          out.push(...n.querySelectorAll(':scope ' + arg));
        }
      }
      return out;
    },
    'has-text': (nodes, arg) => { const t = textTest(arg); return nodes.filter((n) => t(n.textContent || '')); },
    'min-text-length': (nodes, arg) => nodes.filter((n) => (n.textContent || '').length >= +arg),
    'matches-attr': (nodes, arg) => {
      const at = arg.indexOf('=');
      const name = exactTest(at < 0 ? arg : arg.slice(0, at)), value = at < 0 ? null : exactTest(arg.slice(at + 1));
      return nodes.filter((n) => [...n.attributes].some((a) => name(a.name) && (!value || value(a.value))));
    },
    'matches-css': cssTest(null),
    'matches-css-before': cssTest('::before'),
    'matches-css-after': cssTest('::after'),
    'matches-path': (nodes, arg) => (textTest(arg)(location.pathname + location.search) ? nodes : []),
    'upward': (nodes, arg) => {
      const out = [];
      for (const n of nodes) {
        let up = null;
        if (/^\d+$/.test(arg)) { up = n; for (let i = +arg; up && i > 0; i--) up = up.parentElement; }
        else up = n.parentElement && n.parentElement.closest(arg);
        if (up) out.push(up);
      }
      return out;
    },
    'xpath': (nodes, arg) => {
      const out = [];
      for (const ctx of nodes === null ? [document] : nodes) {
        const r = document.evaluate(arg, ctx, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
        for (let i = 0; i < r.snapshotLength; i++) if (r.snapshotItem(i).nodeType === 1) out.push(r.snapshotItem(i));
      }
      return out;
    },
  };
  const procedural = [];
  for (const json of rules.procedural) {
    try { procedural.push(parse(json)); } catch (e) {}
  }
  const select = (filter) => {
    let nodes = null;
    for (const op of filter.selector) {
      const f = OPS[op.type];
      if (!f) return [];
      // Every operator but a first css-selector works on the nodes so far: with none yet, they start from all.
      if (nodes === null && op.type !== 'css-selector' && op.type !== 'xpath') nodes = [...document.querySelectorAll('*')];
      try { nodes = f(nodes, op.arg); } catch (e) { return []; }
      if (!nodes.length) return [];
    }
    return nodes || [];
  };
  const runProcedural = () => {
    for (const filter of procedural) {
      const action = filter.action;
      for (const n of select(filter)) {
        if (!action) n.style.setProperty('display', 'none', 'important');
        else if (action.type === 'remove') n.remove();
        else if (action.type === 'style') n.style.cssText += ';' + action.arg;
        else if (action.type === 'remove-attr') n.removeAttribute(action.arg);
        else if (action.type === 'remove-class') n.classList.remove(action.arg);
      }
    }
  };

  // Elements added since the last pass, scanned when it runs rather than in the mutation callback; at most every
  // 100 ms while the frame's DOM changes.
  let added = new Set(), timer = 0;
  const pass = () => {
    timer = 0;
    attach();
    if (rules.generic) {
      const roots = added;
      added = new Set();
      for (const n of roots) if (n.isConnected) scan(n);
      if (classes.length || ids.length) {
        try { hide(parse(names(stringify({ c: classes.splice(0), i: ids.splice(0) })))); } catch (e) {}
      }
    }
    if (procedural.length) runProcedural();
  };
  const soon = () => { if (!timer) timer = later(pass, 100); };
  new Observer((records) => {
    for (const r of records) for (const n of r.addedNodes) if (n.nodeType === 1) added.add(n);
    soon();
  }).observe(document, { childList: true, subtree: true });
  if (document.documentElement) added.add(document.documentElement);
  soon();
})
