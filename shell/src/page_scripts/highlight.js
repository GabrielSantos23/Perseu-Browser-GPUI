// Marks in a page (highlights.rs): painted over its text without changing it (CSS Custom Highlight), or what's selected
// said back, to be kept. Text is compared without its spaces, which a page may lay out differently each time.
// shortcut: text in frames and shadow roots, and a site that changes page in place, aren't covered.
(() => {
  const what = __WHAT__;
  const read = (each) => {
    const skip = /^(SCRIPT|STYLE|NOSCRIPT|TEXTAREA|TEMPLATE)$/;
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, (n) => skip.test(n.parentElement?.tagName ?? '') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT);
    const nodes = [], starts = [];
    let text = '';
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      const bare = n.data.replace(/\s+/g, '');
      if (!bare) continue;
      each?.(n, text.length);
      nodes.push(n); starts.push(text.length);
      text += bare;
    }
    return { text, nodes, starts };
  };
  const bareTo = (node, offset) => node.data.slice(0, offset).replace(/\s+/g, '').length;
  const say = (note) => console.log('\u0001perseus-note:' + note);

  if (what.add) {
    const sel = getSelection();
    if (!sel?.rangeCount || sel.isCollapsed) return say('mark-none');
    const range = sel.getRangeAt(0);
    let from = -1, to = -1;
    const { text } = read((n, at) => {
      if (!range.intersectsNode(n)) return;
      const a = at + (n === range.startContainer ? bareTo(n, range.startOffset) : 0);
      const b = at + bareTo(n, n === range.endContainer ? range.endOffset : n.data.length);
      if (b <= a) return;
      if (from < 0) from = a;
      to = b;
    });
    if (from < 0) return say('mark-none');
    if (to - from > 5000) return say('mark-long');
    const find = text.slice(from, to);
    let n = 0;
    for (let at = text.indexOf(find); at >= 0 && at < from; at = text.indexOf(find, at + 1)) n++;
    sel.removeAllRanges();
    return say('mark=' + JSON.stringify({ text: range.toString().replace(/\s+/g, ' ').trim(), find, n }));
  }

  if (!window.CSS?.highlights) return;
  const paint = () => {
    const { text, nodes, starts } = read();
    // The node and offset of the bare text's `at`th character; `end`: just past the one before it.
    const place = (at, end) => {
      let lo = 0, hi = nodes.length - 1;
      const c = end ? at - 1 : at;
      while (lo < hi) { const mid = (lo + hi + 1) >> 1; if (starts[mid] <= c) lo = mid; else hi = mid - 1; }
      let left = c - starts[lo], i = 0;
      for (; i < nodes[lo].data.length; i++) if (!/\s/.test(nodes[lo].data[i]) && left-- === 0) break;
      return [nodes[lo], end ? i + 1 : i];
    };
    const plain = new Highlight(), noted = new Highlight();
    let missing = 0, shown = null;
    for (const m of what.marks) {
      let at = text.indexOf(m.find);
      for (let n = 0; n < m.n; n++) { const next = text.indexOf(m.find, at + 1); if (next < 0) break; at = next; }
      if (at < 0) { missing++; continue; }
      const r = new Range();
      r.setStart(...place(at, false)); r.setEnd(...place(at + m.find.length, true));
      (m.note ? noted : plain).add(r);
      if (m.id === what.show) shown = r;
    }
    CSS.highlights.set('perseus', plain); CSS.highlights.set('perseus-note', noted);
    if (shown) { shown.startContainer.parentElement?.scrollIntoView({ block: 'center' }); what.show = 0; }
    return missing;
  };
  if (![...document.adoptedStyleSheets].some((s) => s.cssRules[0]?.selectorText?.includes('perseus'))) {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync('::highlight(perseus),::highlight(perseus-note){background-color:#ffe27a;color:#1a1a18}::highlight(perseus-note){text-decoration:underline 2px #c07a00}');
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  }
  // Text that comes in after the page does is looked for again, for ten seconds.
  let looks = 0;
  const look = () => { if (paint() && ++looks < 5) setTimeout(look, 2000); };
  look();
})();
