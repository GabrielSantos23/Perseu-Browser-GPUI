// The demo on the front page: Perseus's window drawn in HTML, to click around
// in. The window is a drawing, and what is in its tabs is not: each tab is the
// site itself, in an iframe, loaded when the tab is first shown.
//
// It imitates the browser and shares no code with it, so what it shows has to
// be kept true by hand: the sidebar's order (address, favorites, pins, the
// Today divider, New Tab, Today's tabs, spaces) is `render_sidebar` in
// app/src/browser.rs, and a space's colors are `SpaceTheme` in app/src/style.rs.
import { ICONS } from '../data/icons';
import { t } from '../i18n';

const el = (tag, cls, ...kids) => {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  node.append(...kids.filter((kid) => kid != null));
  return node;
};

const svg = (name, size) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" ` +
  `stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name] || ''}</svg>`;

const ico = (name, size = 16) => {
  const span = el('span', 'ob-ico');
  span.innerHTML = svg(name, size);
  return span;
};

const root = document.getElementById('demo');
const LANG = root.dataset.lang || 'en';
const tr = (key, vars) => t(LANG, key, vars);

// A space's colors, as the browser makes them in dark mode.
const hsl = (h, s, l, a = 1) =>
  `hsla(${h}, ${(Math.min(s, 1) * 100).toFixed(1)}%, ${(l * 100).toFixed(1)}%, ${a})`;
const shade = ([hue, sat], vivid, depth, alpha) =>
  hsl(hue, sat * (0.5 + 0.7 * vivid), (0.12 + 0.12 * vivid) * (1 - 0.4 * depth), alpha);
const colorsOf = ({ colors, vivid }) => {
  const [first, second, third] = colors;
  const top = second ? shade(first, vivid, 0.2) : shade(first, vivid, 0);
  const bottom = second ? shade(second, vivid, 0.8) : shade(first, vivid, 1);
  const glow = third
    ? `radial-gradient(circle at 0% 95%, ${shade(third, vivid, 0.1, 0.7)}, transparent 45%)`
    : second
      ? `radial-gradient(circle at 5% 0%, ${shade(first, vivid, -0.3, 0.3)}, transparent 35%)`
      : `radial-gradient(circle at 10% 5%, ${shade(first, vivid, -0.6, 0.4)}, transparent 40%)`;
  return {
    top,
    bottom,
    backdrop: `${glow}, linear-gradient(150deg, ${top}, ${bottom})`,
    accent: first[1] < 0.2 ? '#ededed' : hsl(first[0], Math.min(first[1] * 1.3, 0.9), 0.78),
  };
};

const THEMES = {
  mono: { colors: [[0, 0]], vivid: 0.5 },
  indigo: { colors: [[228, 0.62], [256, 0.55]], vivid: 0.6 },
  sunset: { colors: [[22, 0.82], [340, 0.7]], vivid: 0.65 },
  aurora: { colors: [[160, 0.62], [206, 0.6], [272, 0.5]], vivid: 0.6 },
  forest: { colors: [[140, 0.5], [172, 0.45]], vivid: 0.55 },
  amber: { colors: [[44, 0.82], [24, 0.75]], vivid: 0.6 },
};
const NEW_SPACES = [
  ['forest', 'plant'],
  ['amber', 'coffee'],
  ['indigo', 'star'],
];

// A tab is a title, what the address field says, an icon and the address its
// page is loaded from. An address starting with a slash is a page of this site.
let nextId = 1;
const tab = (title, host, icon, url, more) => ({ title, host, icon, url, ...more, id: nextId++ });

// Only a site that lets itself be shown inside another page can be a tab
// here: most send a header that forbids it. Each of these was looked at in
// the demo before it was added, and one that starts refusing has to go.
const makeState = () => {
  const welcome = tab(tr('demo.tab.welcome'), 'browsewithorbit.com', 'perseus', null, { pinned: true, page: 'welcome' });
  return {
    current: 0,
    sidebar: true,
    bar: null,
    peek: null,
    spaces: [
      {
        name: tr('demo.space.work'),
        icon: 'briefcase',
        theme: THEMES.mono,
        favorites: [
          tab('Excalidraw', 'excalidraw.com', 'pencil', 'https://excalidraw.com/'),
          tab('Wikipedia', 'en.wikipedia.org', 'book', 'https://en.wikipedia.org/wiki/Main_Page'),
          tab('Lobsters', 'lobste.rs', 'message-circle', 'https://lobste.rs/'),
          tab('Are.na', 'are.na', 'palette', 'https://www.are.na/'),
        ],
        tabs: [
          welcome,
          tab('The Rust Book: Ownership', 'doc.rust-lang.org/book', 'book', 'https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html', { pinned: true }),
          tab('GPUI', 'gpui.rs', 'code', 'https://www.gpui.rs/', { pinned: true }),
          tab('Astro Docs', 'docs.astro.build', 'rocket', 'https://docs.astro.build/en/getting-started/', { pinned: true }),
          tab('Practical Typography', 'practicaltypography.com', 'pencil', 'https://practicaltypography.com/'),
          tab('Perseus · Wikipedia', 'en.wikipedia.org/wiki/Perseus', 'world', 'https://en.wikipedia.org/wiki/Perseus'),
        ],
        active: welcome.id,
        split: null,
      },
      {
        name: tr('demo.space.home'),
        icon: 'home',
        theme: THEMES.sunset,
        favorites: [
          tab('xkcd', 'xkcd.com', 'star', 'https://xkcd.com/'),
          tab('Stripe Press', 'stripe.press', 'book', 'https://stripe.press/'),
          tab('Desmos', 'desmos.com/calculator', 'chart-bar', 'https://www.desmos.com/calculator'),
        ],
        tabs: [
          tab('Lisbon · Wikivoyage', 'en.wikivoyage.org/wiki/Lisbon', 'world', 'https://en.wikivoyage.org/wiki/Lisbon', { pinned: true }),
          tab('Sourdough · Wikipedia', 'en.wikipedia.org/wiki/Sourdough', 'coffee', 'https://en.wikipedia.org/wiki/Sourdough', { pinned: true }),
          tab('Lisbon on the map', 'openstreetmap.org', 'search', 'https://www.openstreetmap.org/export/embed.html?bbox=-9.23,38.69,-9.09,38.78&layer=mapnik'),
          tab('tldraw', 'tldraw.com', 'palette', 'https://www.tldraw.com/'),
        ],
        active: null,
        split: null,
      },
      {
        name: tr('demo.space.project'),
        icon: 'rocket',
        theme: THEMES.aurora,
        favorites: [],
        tabs: [
          tab(tr('demo.tab.privacy'), 'browsewithorbit.com/privacy', 'perseus', '/privacy', { pinned: true }),
          tab('Vite', 'vite.dev', 'code', 'https://vite.dev/', { pinned: true }),
          tab('A Complete Guide to CSS Grid', 'css-tricks.com', 'star', 'https://css-tricks.com/snippets/css/complete-guide-grid/', { pinned: true }),
          tab('Grid Garden', 'cssgridgarden.com', 'plant', 'https://cssgridgarden.com/'),
          tab('Vertical Bar Chart · Chart.js', 'chartjs.org', 'chart-bar', 'https://www.chartjs.org/docs/latest/samples/bar/vertical.html'),
        ],
        active: null,
        split: null,
      },
    ],
  };
};

let state = makeState();
let closed = [];
for (const space of state.spaces) space.active ??= space.tabs[0].id;

const space = () => state.spaces[state.current];
const everyTab = (s) => [...s.favorites, ...s.tabs];
const findTab = (id, s = space()) => everyTab(s).find((t) => t.id === id);
const activeTab = () => findTab(space().active);
const inPair = (id, s = space()) => !!s.split && (s.split.left === id || s.split.right === id);

// The sites known to let themselves be framed: the ones the demo opens with,
// and a few more to type into the command bar.
const bare = (hostname) => hostname.replace(/^www\./, '');
const FRAMED = new Set([
  ...state.spaces.flatMap(everyTab).filter((t) => t.url && !t.url.startsWith('/')).map((t) => bare(new URL(t.url).hostname)),
  ...['example.com', 'docs.rs', 'rust-lang.org', 'astro.build', 'ladybird.org', 'servo.org', 'ziglang.org', 'htmx.org', 'svelte.dev', 'sqlite.org', 'danluu.com', 'paulgraham.com'],
]);
const OWN = 'browsewithorbit.com';
const frames = (url) => {
  if (url.startsWith('/')) return true;
  const hostname = bare(new URL(url).hostname);
  return FRAMED.has(hostname) || /\.(wikipedia|wikivoyage)\.org$/.test(hostname);
};
// What someone typed, as an address a page can be loaded from.
const addressOf = (typed) => {
  const url = new URL(/^https?:\/\//i.test(typed) ? typed : `https://${typed}`);
  return bare(url.hostname) === OWN ? url.pathname + url.search : url.href;
};

// What the demo can do

const activate = (id) => {
  space().active = id;
  render();
};

const switchSpace = (index) => {
  if (index === state.current || !state.spaces[index]) return;
  const direction = index > state.current ? 'from-right' : 'from-left';
  state.current = index;
  state.peek = null;
  render(direction);
};

const nextSpace = (step = 1) => {
  const count = state.spaces.length;
  switchSpace((state.current + step + count) % count);
};

const addSpace = () => {
  const made = state.spaces.length - 3;
  if (made >= NEW_SPACES.length) return nextSpace();
  const [theme, icon] = NEW_SPACES[made];
  state.spaces.push({
    name: tr('demo.space.name', { number: state.spaces.length + 1 }),
    icon,
    theme: THEMES[theme],
    favorites: [],
    tabs: [],
    active: null,
    split: null,
  });
  buildBackdrops();
  switchSpace(state.spaces.length - 1);
};

const openTab = (props) => {
  const s = space();
  const made = tab(props.title, props.host, props.icon || 'world', props.url, props);
  made.pinned = false;
  const pins = s.tabs.filter((t) => t.pinned).length;
  s.tabs.splice(pins, 0, made);
  s.active = made.id;
  state.peek = null;
  render();
};

const closeTab = (id = space().active) => {
  const s = space();
  const index = s.tabs.findIndex((t) => t.id === id);
  if (index < 0) return;
  const [gone] = s.tabs.splice(index, 1);
  closed.push({ in: s, at: index, tab: gone });
  if (inPair(id, s)) s.split = null;
  if (s.active === id) {
    const neighbor = s.tabs[index] || s.tabs[index - 1] || s.favorites[0];
    s.active = neighbor ? neighbor.id : null;
  }
  render();
};

const reopenTab = () => {
  const last = closed.pop();
  if (!last || !state.spaces.includes(last.in)) return;
  // Its page went when it closed, so it is a new tab to the demo.
  const again = { ...last.tab, id: nextId++ };
  last.in.tabs.splice(Math.min(last.at, last.in.tabs.length), 0, again);
  state.current = state.spaces.indexOf(last.in);
  last.in.active = again.id;
  render();
};

// Up and down the sidebar, around at the ends.
const stepTab = (step) => {
  const s = space();
  const all = everyTab(s);
  if (!all.length) return;
  const at = all.findIndex((t) => t.id === s.active);
  activate(all[(at + step + all.length) % all.length].id);
};

// The tab showing stays, as in the browser.
const clearToday = () => {
  const s = space();
  s.tabs = s.tabs.filter((t) => t.pinned || t.id === s.active || inPair(t.id, s));
  render();
};

const togglePin = () => {
  const s = space();
  const current = s.tabs.find((t) => t.id === s.active);
  if (!current) return;
  current.pinned = !current.pinned;
  s.tabs = [...s.tabs.filter((t) => t.pinned), ...s.tabs.filter((t) => !t.pinned)];
  render();
};

const duplicateTab = () => {
  const current = activeTab();
  if (current) openTab({ ...current, unread: 0 });
};

// Hidden, the sidebar slides out as it is, and only once it is out of sight
// becomes the card that floats back in from the edge.
const toggleSidebar = () => {
  state.sidebar = !state.sidebar;
  win.classList.remove('float');
  if (!state.sidebar) setTimeout(() => win.classList.toggle('float', !state.sidebar), 420);
  render();
};

const toggleSplit = () => {
  const s = space();
  if (s.split) {
    s.split = null;
    return render();
  }
  const current = activeTab();
  const others = s.tabs.filter((t) => t.id !== s.active);
  if (!current || !others.length) return;
  const at = s.tabs.findIndex((t) => t.id === s.active);
  const partner = s.tabs[at + 1] || s.tabs[at - 1] || others[0];
  s.split = { left: current.id, right: partner.id, share: 0.5 };
  render();
};

// The links in the Welcome page. They lead to pages of this site.
const LINKS = {
  privacy: { title: tr('demo.tab.privacy'), host: 'browsewithorbit.com/privacy', icon: 'perseus', url: '/privacy' },
};

const openPeek = (link = LINKS.privacy) => {
  if (!activeTab()) return;
  state.peek = link;
  render();
};

const closePeek = () => {
  state.peek = null;
  render();
};

// The command bar's commands: a few of app/src/actions.rs. The fourth of
// each is its key in Perseus, left empty: the keys are not bound in the demo.
const COMMANDS = [
  [tr('demo.command.split'), tr('demo.command.split.hint'), 'layout-columns', '', toggleSplit],
  [tr('demo.command.sidebar'), tr('demo.command.sidebar.hint'), 'layout-sidebar-left-collapse', '', toggleSidebar],
  [tr('demo.command.nextSpace'), '', 'arrow-right', '', () => nextSpace(1)],
  [tr('demo.command.previousSpace'), '', 'arrow-left', '', () => nextSpace(-1)],
  [tr('demo.command.newSpace'), '', 'plus', '', addSpace],
  [tr('demo.command.pin'), tr('demo.command.pin.hint'), 'pin', '', togglePin],
  [tr('demo.command.duplicate'), tr('demo.command.duplicate.hint'), 'copy', '', duplicateTab],
  [tr('demo.command.close'), '', 'x', '', () => closeTab()],
  [tr('demo.command.reopen'), tr('demo.command.reopen.hint'), 'refresh', '', () => reopenTab()],
  [tr('demo.command.reload'), tr('demo.command.reload.hint'), 'refresh', '', () => reload()],
  [tr('demo.command.nextTab'), '', 'arrow-right', '', () => stepTab(1)],
  [tr('demo.command.previousTab'), '', 'arrow-left', '', () => stepTab(-1)],
  [tr('demo.command.clearToday'), tr('demo.command.clearToday.hint'), 'trash', '', clearToday],
];

// Sums, as the command bar answers them: `2 * (3 + 4)` is 14.
const sum = (input) => {
  const text = input.replace(/\s+/g, '');
  if (!text || text.length > 60 || !/^[\d.+\-*/()]+$/.test(text) || !/\d[+\-*/(]/.test(text)) return null;
  let at = 0;
  const factor = () => {
    if (text[at] === '-') { at++; return -factor(); }
    if (text[at] === '(') {
      at++;
      const value = expression();
      if (text[at++] !== ')') throw new Error('bracket');
      return value;
    }
    const number = /^(\d+\.?\d*|\.\d+)/.exec(text.slice(at));
    if (!number) throw new Error('number');
    at += number[0].length;
    return parseFloat(number[0]);
  };
  const term = () => {
    let value = factor();
    while (text[at] === '*' || text[at] === '/') {
      const divide = text[at++] === '/';
      const right = factor();
      value = divide ? value / right : value * right;
    }
    return value;
  };
  const expression = () => {
    let value = term();
    while (text[at] === '+' || text[at] === '-') {
      const minus = text[at++] === '-';
      const right = term();
      value = minus ? value - right : value + right;
    }
    return value;
  };
  try {
    const value = expression();
    if (at !== text.length || !Number.isFinite(value)) return null;
    return String(+value.toPrecision(12));
  } catch {
    return null;
  }
};

const resultsFor = (typed) => {
  const query = typed.trim();
  const lower = query.toLowerCase();
  const rows = [];
  const switchTo = (index, t) => ({
    icon: t.icon,
    label: t.title,
    hint: tr('demo.result.switch'),
    run: () => {
      state.current = index;
      state.spaces[index].active = t.id;
      render();
    },
  });
  if (!query) {
    for (const t of everyTab(space())) {
      if (t.id !== space().active && rows.length < 5) rows.push(switchTo(state.current, t));
    }
    return rows;
  }
  const answer = sum(query);
  if (answer !== null) rows.push({ icon: 'chart-bar', label: `= ${answer}`, hint: tr('demo.result.answer'), run: () => {} });
  state.spaces.forEach((s, index) => {
    for (const t of everyTab(s)) {
      if (rows.length < 4 && `${t.title} ${t.host}`.toLowerCase().includes(lower)) rows.push(switchTo(index, t));
    }
  });
  for (const [name, also, icon, keys, run] of COMMANDS) {
    if (rows.length < 7 && `${name} ${also}`.toLowerCase().includes(lower)) rows.push({ icon, label: name, hint: keys, run });
  }
  if (/^(https?:\/\/)?[^\s/]+\.[a-z]{2,}(\/\S*)?$/i.test(query)) {
    const host = query.replace(/^https?:\/\//i, '').replace(/\/$/, '');
    rows.push({ icon: 'world', label: host, hint: tr('demo.result.open'), run: () => openTab({ title: host, host, url: addressOf(query) }) });
  }
  // A search engine will not be framed, and Wikipedia will.
  if (answer === null) {
    rows.push({
      icon: 'search',
      label: query,
      hint: tr('demo.result.searchWikipedia'),
      run: () =>
        openTab({
          title: query,
          host: 'en.wikipedia.org',
          icon: 'search',
          url: `https://en.wikipedia.org/w/index.php?search=${encodeURIComponent(query)}`,
        }),
    });
  }
  return rows;
};

// The pages

const heading = (text) => el('h2', '', text);
const link = (text, to) => {
  const a = el('a', '', text);
  a.dataset.link = to;
  a.title = tr('demo.peek.hint');
  return a;
};

// The one page that is drawn here and not loaded: there is no site to load
// it from before Perseus is the browser showing it. The sky behind it is the
// same landscape the app's onboarding draws, still: `demo.css` has it.
const welcome = () => {
  const row = (name, ...text) => el('li', '', el('b', '', name), el('span', '', ...text));
  const key = (text) => el('kbd', '', text);
  const logo = el('img');
  Object.assign(logo, { src: '/perseus.png', width: 44, height: 48, alt: '' });
  return el(
    'div',
    'pg pg-welcome',
    el(
      'div',
      'pg-body',
      logo,
      heading(tr('demo.welcome.title')),
      el('p', '', tr('demo.welcome.lead')),
      el(
        'ul',
        '',
        row(tr('feature.spaces.title'), tr('demo.welcome.spaces')),
        row(tr('demo.welcome.row.commandBar'), tr('demo.welcome.commandBar'), key('128 * 12'), '.'),
        row(tr('feature.peek.title'), tr('demo.welcome.peek.before'), link(tr('demo.welcome.peek.link'), 'privacy'), tr('demo.welcome.peek.after')),
        row(tr('feature.split.title'), tr('demo.welcome.split')),
        row(tr('demo.welcome.row.sidebar'), tr('demo.welcome.sidebar')),
      ),
    ),
  );
};

// A site, in an iframe. It may run its scripts and open links in new tabs of
// the browser you are in, and it may not take this page somewhere else.
const SANDBOX = 'allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox allow-presentation';
const site = (t, page) => {
  const frame = el('iframe');
  frame.title = t.title;
  if (!t.url.startsWith('/')) frame.setAttribute('sandbox', SANDBOX);
  frame.allow = 'fullscreen; picture-in-picture';
  frame.dataset.tab = t.id;
  frame.addEventListener('load', () => page.classList.remove('loading'));
  frame.src = t.url;
  page.classList.add('loading');
  page.replaceChildren(el('div', 'ob-loading', t.host.split('/')[0]), frame);
};

// Most sites refuse to be framed, and a page cannot ask one whether it does.
// So an address the demo does not know is not loaded until asked for twice.
const unknown = (t, page) => {
  const host = t.host.split('/')[0];
  const go = el('button', 'pg-button', tr('demo.unknown.try'));
  go.type = 'button';
  go.addEventListener('click', () => site(t, page));
  const out = el('a', 'pg-button quiet', tr('demo.unknown.open'));
  Object.assign(out, { href: t.url, target: '_blank', rel: 'noopener' });
  page.replaceChildren(
    el(
      'div',
      'pg pg-note',
      el(
        'div',
        'pg-body',
        heading(tr('demo.unknown.title', { host })),
        el('p', '', tr('demo.unknown.body')),
        el('div', 'pg-actions', go, out),
      ),
    ),
  );
};

const fill = (t, page) => {
  if (t.page === 'welcome') page.replaceChildren(welcome());
  else if (frames(t.url)) site(t, page);
  else unknown(t, page);
  return page;
};

// Drawing

const tabIcon = (t, size = 16) => {
  if (t.icon !== 'perseus') return ico(t.icon, size);
  const image = el('img');
  Object.assign(image, { src: '/icon.png', width: size + 2, height: size + 2, alt: '' });
  return image;
};

const button = (cls, label, child, action) => {
  const node = el('button', cls, child);
  node.type = 'button';
  node.setAttribute('aria-label', label);
  node.title = label;
  node.addEventListener('click', (event) => {
    event.stopPropagation();
    action(event);
  });
  return node;
};

const win = el('div', 'ob-win');
const backdrops = el('div');
const edge = el('div', 'ob-edge');
const sidebar = el('div', 'ob-sidebar');
const main = el('div', 'ob-main');
const overlay = el('div');
win.append(backdrops, edge, sidebar, main, overlay);

function buildBackdrops() {
  backdrops.replaceChildren(
    ...state.spaces.map((s) => {
      const layer = el('div', 'ob-backdrop');
      layer.style.background = colorsOf(s.theme).backdrop;
      return layer;
    }),
  );
}

const tabRow = (t) => {
  const s = space();
  const row = el('div', `ob-tab ${s.active === t.id ? 'on' : ''}`, tabIcon(t), el('span', 'title', t.title));
  if (t.unread) row.append(el('span', 'ob-badge', String(t.unread)));
  if (!t.pinned) row.append(button('ob-btn ob-x', tr('demo.button.closeTab'), ico('x', 14), () => closeTab(t.id)));
  row.addEventListener('click', () => activate(t.id));
  return row;
};

const pairRow = () => {
  const s = space();
  const half = (id) => {
    const t = findTab(id);
    const node = el('div', `ob-half ${s.active === id ? 'on' : ''}`, tabIcon(t, 15), el('span', 'title', t.title));
    node.addEventListener('click', (event) => {
      event.stopPropagation();
      activate(id);
    });
    return node;
  };
  return el('div', 'ob-tab ob-pair', half(s.split.left), half(s.split.right));
};

let listed = { in: null, ids: new Set() };
const renderSidebar = (direction) => {
  const s = space();
  const current = activeTab();

  const titlebar = el(
    'div',
    'ob-titlebar',
    el('div', 'ob-lights', el('i'), el('i'), el('i')),
    button('ob-btn', tr('demo.button.toggleSidebar'), ico('layout-sidebar-left-collapse', 17), toggleSidebar),
    button('ob-btn', tr('demo.button.back'), ico('arrow-left', 17), () => {}),
    button('ob-btn', tr('demo.button.forward'), ico('arrow-right', 17), () => {}),
    button('ob-btn', tr('demo.button.reload'), ico('refresh', 16), reload),
  );

  const address = el('div', `ob-address ${current ? '' : 'empty'}`);
  if (!current) address.append(ico('search', 15));
  address.append(el('span', 'host', current ? current.host : tr('demo.address.placeholder')), button('ob-btn', tr('demo.button.extensions'), ico('puzzle', 16), () => {}));
  address.addEventListener('click', openBar);

  const parts = [titlebar, address];

  if (s.favorites.length) {
    const favorites = el(
      'div',
      `ob-favs ${direction || ''}`,
      ...s.favorites.map((t) => {
        const tile = el('div', `ob-fav ${s.active === t.id ? 'on' : ''}`, tabIcon(t, 19));
        tile.title = t.title;
        if (t.unread) tile.append(el('span', 'ob-badge', String(t.unread)));
        tile.addEventListener('click', () => activate(t.id));
        return tile;
      }),
    );
    favorites.style.gridTemplateColumns = `repeat(${Math.min(s.favorites.length, 4)}, 1fr)`;
    parts.push(favorites);
  } else {
    parts.push(el('div', 'ob-favs'));
  }

  const tabs = el('div', `ob-tabs ${direction || ''}`);
  let pairShown = false;
  // A tab that was not in the list a moment ago opens into it.
  const fresh = (t) => listed.in === s && !direction && !listed.ids.has(t.id);
  const rowFor = (t) => {
    if (inPair(t.id)) {
      if (pairShown) return null;
      pairShown = true;
      return pairRow();
    }
    const row = tabRow(t);
    if (fresh(t)) row.classList.add('enter');
    return row;
  };
  const today = s.tabs.filter((t) => !t.pinned);
  const divider = el('div', 'ob-divider');
  if (today.some((t) => t.id !== s.active)) divider.append(button('', tr('demo.clearToday.title'), tr('demo.clearToday'), clearToday));
  const newTab = el('div', 'ob-tab ob-newtab', ico('plus', 16), el('span', 'title', tr('demo.newTab')));
  newTab.addEventListener('click', openBar);
  tabs.append(
    ...s.tabs.filter((t) => t.pinned).map(rowFor).filter(Boolean),
    divider,
    newTab,
    ...today.map(rowFor).filter(Boolean),
  );
  parts.push(tabs);
  listed = { in: s, ids: new Set(s.tabs.map((t) => t.id)) };

  const spaces = el(
    'div',
    'ob-spaces',
    ...state.spaces.map((each, index) =>
      button(`ob-space ${index === state.current ? 'on' : ''}`, each.name, ico(each.icon, 17), () => switchSpace(index)),
    ),
    button('ob-space', tr('demo.space.new'), ico('plus', 16), addSpace),
  );
  parts.push(spaces);

  sidebar.replaceChildren(...parts);
};

// A page is made when its tab is first shown and kept for as long as the tab
// is open, hidden when another is showing: an iframe that is taken out of the
// page, or moved in it, loads again. So the pages stay where they are in
// `main`, and which are showing, and in what order, is CSS.
const pages = new Map();
const gap = el('div', 'ob-gap');
const empty = el('div', 'ob-empty', tr('demo.empty'));
const peekLayer = el('div', 'ob-peek-layer');
main.append(gap, empty, peekLayer);

const pageOf = (t) => {
  let page = pages.get(t.id);
  if (!page) {
    page = fill(t, el('div', 'ob-page'));
    page.dataset.tab = t.id;
    pages.set(t.id, page);
    main.insertBefore(page, gap);
  }
  return page;
};

const reload = () => {
  const t = activeTab();
  const page = t && pages.get(t.id);
  if (page?.querySelector('iframe')) site(t, page);
};

const share = (split) => {
  pages.get(split.left).style.flexGrow = split.share;
  pages.get(split.right).style.flexGrow = 1 - split.share;
};

gap.addEventListener('pointerdown', (down) => {
  const { split } = space();
  if (!split) return;
  down.preventDefault();
  gap.setPointerCapture(down.pointerId);
  // The pointer would otherwise be lost to a page as soon as it is over one.
  win.classList.add('dragging');
  const move = (event) => {
    const box = main.getBoundingClientRect();
    split.share = Math.min(0.8, Math.max(0.2, (event.clientX - box.left) / box.width));
    share(split);
  };
  const done = () => {
    gap.removeEventListener('pointermove', move);
    win.classList.remove('dragging');
  };
  gap.addEventListener('pointermove', move);
  gap.addEventListener('pointerup', done, { once: true });
  gap.addEventListener('pointercancel', done, { once: true });
});

// What is over the window goes as it came: its children get `out`, which
// plays their way in backwards, and are taken away when that is done.
const leave = (layer) => {
  const going = [...layer.children];
  for (const node of going) node.classList.add('out');
  setTimeout(() => going.forEach((node) => node.remove()), 150);
};

let peeking = null;
const renderPeek = () => {
  if (state.peek === peeking) return;
  peeking = state.peek;
  if (!peeking) return leave(peekLayer);
  const peek = peeking;
  const scrim = el('div', 'ob-peek-scrim');
  scrim.addEventListener('click', closePeek);
  const little = el(
    'div',
    'ob-peek',
    el(
      'div',
      'ob-peek-top',
      el('span', 'host', peek.host),
      button('ob-btn', tr('demo.button.openAsTab'), ico('external-link', 15), () => openTab(peek)),
      button('ob-btn', tr('demo.button.close'), ico('x', 15), closePeek),
    ),
    fill(peek, el('div', 'ob-page')),
  );
  peekLayer.replaceChildren(scrim, little);
};

// Which pages were showing at the last render, to tell what is arriving.
let shownBefore = [];
const renderMain = (direction) => {
  const s = space();
  const current = activeTab();
  const open = new Set(state.spaces.flatMap(everyTab).map((t) => t.id));
  for (const [id, page] of pages) {
    if (open.has(id)) continue;
    page.remove();
    pages.delete(id);
  }
  const split = current && s.split && inPair(current.id) ? s.split : null;
  const showing = split ? [split.left, split.right] : current ? [current.id] : [];
  for (const id of showing) pageOf(findTab(id));
  // A Split View opens and closes like a door: one page stays and the other
  // grows from nothing beside it, or shrinks to nothing. Anything else is a
  // new page arriving: from the side when the space changed, in place if not.
  const stayed = !direction && showing.some((id) => shownBefore.includes(id));
  for (const [id, page] of pages) {
    const at = showing.indexOf(id);
    const was = shownBefore.includes(id);
    page.classList.remove('in', 'from-left', 'from-right', 'closing');
    if (at < 0) {
      if (was && stayed && shownBefore.length === 2) {
        page.classList.add('closing');
        page.style.flexGrow = 0;
        setTimeout(() => {
          if (!page.classList.contains('closing')) return;
          page.classList.remove('closing');
          page.hidden = true;
        }, 420);
      } else {
        page.hidden = true;
      }
      continue;
    }
    page.hidden = false;
    // The gap is second, between the two of a Split View.
    page.style.order = at * 2 + 1;
    if (was) continue;
    if (split && stayed) {
      page.style.flexGrow = 0;
      void page.offsetWidth;
    } else {
      page.classList.add(direction || 'in');
    }
  }
  for (const id of showing) pages.get(id).style.flexGrow = '';
  if (split) share(split);
  gap.hidden = !split;
  empty.hidden = !!current;
  shownBefore = showing;
  renderPeek();
};

function render(direction) {
  const colors = colorsOf(space().theme);
  win.style.setProperty('--tint-top', colors.top);
  win.style.setProperty('--tint-bottom', colors.bottom);
  win.style.setProperty('--accent', colors.accent);
  win.classList.toggle('nosb', !state.sidebar);
  [...backdrops.children].forEach((layer, index) => layer.classList.toggle('on', index === state.current));
  renderSidebar(direction);
  renderMain(direction);
}

// The command bar

function closeBar() {
  state.bar = null;
  leave(overlay);
}

function openBar() {
  if (state.bar) return;
  const input = el('input');
  Object.assign(input, { type: 'text', placeholder: tr('demo.command.placeholder'), spellcheck: false, autocomplete: 'off' });
  input.setAttribute('aria-label', tr('demo.command.aria'));
  const list = el('div', 'ob-results');
  const card = el('div', 'ob-bar', input, list);
  const scrim = el('div', 'ob-scrim');
  scrim.addEventListener('click', closeBar);
  state.bar = { chosen: 0, rows: [] };

  const draw = () => {
    const { rows, chosen } = state.bar;
    list.replaceChildren(
      ...rows.map((row, index) => {
        const node = el('div', `ob-row ${index === chosen ? 'on' : ''}`, row.icon === 'perseus' ? tabIcon(row) : ico(row.icon, 17), el('span', 'label', row.label), el('span', 'hint', row.hint));
        node.addEventListener('mousemove', () => {
          if (state.bar.chosen !== index) {
            state.bar.chosen = index;
            draw();
          }
        });
        node.addEventListener('click', () => run(row));
        return node;
      }),
    );
  };
  const run = (row) => {
    closeBar();
    row.run();
  };
  const search = () => {
    state.bar.rows = resultsFor(input.value);
    state.bar.chosen = 0;
    draw();
  };
  input.addEventListener('input', search);
  input.addEventListener('keydown', (event) => {
    const { rows, chosen } = state.bar;
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key] || (event.ctrlKey && { n: 1, p: -1 }[event.key]) || 0;
    if (step && rows.length) {
      event.preventDefault();
      state.bar.chosen = (chosen + step + rows.length) % rows.length;
      draw();
    } else if (event.key === 'Enter' && rows[chosen]) {
      event.preventDefault();
      run(rows[chosen]);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      closeBar();
    }
    event.stopPropagation();
  });
  overlay.replaceChildren(scrim, card);
  search();
  input.focus({ preventScroll: true });
}

// Links in a page: a click opens a tab, a shift-click peeks.
main.addEventListener('click', (event) => {
  const a = event.target.closest('a[data-link]');
  if (!a) return;
  event.preventDefault();
  const target = LINKS[a.dataset.link];
  if (event.shiftKey) openPeek(target);
  else openTab(target);
});

// A shift-click would otherwise select the text up to the link.
main.addEventListener('mousedown', (event) => {
  if (event.shiftKey && event.target.closest('a[data-link]')) event.preventDefault();
});

// In Split View the side last clicked in is the active one. A click in a
// site's page never gets here, but the window losing focus to its iframe does.
const focusPage = (node) => {
  const id = Number(node?.dataset.tab);
  if (id && inPair(id) && space().active !== id) activate(id);
};
main.addEventListener('mousedown', (event) => focusPage(event.target.closest('.ob-page')));
window.addEventListener('blur', () => {
  setTimeout(() => {
    const frame = document.activeElement;
    if (frame?.tagName === 'IFRAME' && main.contains(frame)) focusPage(frame);
  });
});

// The demo is worked with the pointer. Perseus's shortcuts are not bound here:
// the browser the page is in keeps most of them, and Arc and Perseus all of
// them, so they could not be relied on. Escape still closes what is open.
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && state.peek && !state.bar) closePeek();
});

// Narrower than the window can be, the whole of it is scaled down.
const NARROWEST = 920;
const HEIGHT = 720;
const fit = () => {
  const width = root.clientWidth;
  const scale = Math.min(1, width / NARROWEST);
  win.style.width = `${scale < 1 ? NARROWEST : width}px`;
  win.style.transform = scale < 1 ? `scale(${scale})` : '';
  root.style.height = `${HEIGHT * scale}px`;
};

root.replaceChildren(win);
buildBackdrops();
render();
fit();
new ResizeObserver(fit).observe(root);
