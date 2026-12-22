// What can be used on the page, a line each with its ref (tools.rs `controls`). Kept in this script's own world, which
// the page can't reach. shortcut: what sits in frames isn't listed; go through each frame's session if sites need it.
(() => {
  const KINDS = 'a[href],button,input:not([type=hidden]),textarea,select,summary,[contenteditable=""],[contenteditable=true],[role=button],[role=link],[role=checkbox],[role=radio],[role=tab],[role=menuitem],[role=option],[role=switch],[role=combobox],[role=textbox]';
  const all = [];
  const walk = (root) => {
    for (const e of root.querySelectorAll('*')) {
      if (e.matches(KINDS)) all.push(e);
      if (e.shadowRoot) walk(e.shadowRoot);
    }
  };
  walk(document);
  globalThis.__named = (e) => (e.getAttribute('aria-label') || e.labels?.[0]?.innerText || (e.matches('input,textarea,select') ? '' : e.innerText) || e.placeholder || e.title ||
    e.querySelector?.('img[alt]')?.alt || (/^(submit|button)$/.test(e.type) ? e.value : '') || e.name || '').replace(/\s+/g, ' ').trim().slice(0, 100);
  globalThis.__controls = {};
  const seen = (e) => {
    const b = e.getBoundingClientRect();
    return b.width > 1 && b.height > 1 && e.checkVisibility({ visibilityProperty: true, opacityProperty: true }) && !e.closest('[inert],[aria-hidden=true]');
  };
  const near = (e) => { const b = e.getBoundingClientRect(); return b.bottom > 0 && b.top < innerHeight ? 0 : 1; };
  const shown = all.filter(seen).map((e) => [near(e), e]).sort((a, b) => a[0] - b[0]);
  const lines = [];
  for (const [far, e] of shown) {
    if (lines.length >= 220) { lines.push(`… ${shown.length - 220} more: scroll to reach them`); break; }
    const name = globalThis.__named(e), kind = e.getAttribute('role') || (e.tagName === 'A' ? 'link' : e.tagName === 'INPUT' ? `input ${e.type}` : e.tagName.toLowerCase());
    if (!name && kind === 'link') continue;
    const ref = `e${lines.length + 1}`;
    globalThis.__controls[ref] = e;
    let more = '';
    if (e.type === 'checkbox' || e.type === 'radio') more = e.checked ? ' (on)' : ' (off)';
    else if (e.tagName === 'SELECT') more = ` = "${e.selectedOptions[0]?.text.trim() ?? ''}"`;
    else if (e.matches('input,textarea') && e.type !== 'password' && e.value) more = ` = "${e.value.slice(0, 60)}"`;
    lines.push(`${ref} ${kind} "${name}"${more}${e.disabled ? ' (disabled)' : ''}${far ? ' (further down)' : ''}`);
  }
  return { url: location.href, title: document.title, list: lines.join('\n') || '(nothing to click or type in)' };
})()
