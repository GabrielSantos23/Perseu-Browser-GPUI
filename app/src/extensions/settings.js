// The Settings page. The browser owns the settings and checks every change;
// this shows what it sends back. Clearing data is the exception, since only an
// extension page can ask Chromium for it.
const element = (id) => document.getElementById(id);
const CHOICE_LABELS = {
  today_archive_hours: (hours) => (hours < 48 ? `${hours} hours` : `${hours / 24} days`),
  tab_sleep_minutes: (minutes) => (minutes < 120 ? `${minutes} minutes` : `${minutes / 60} hours`),
};
let current;

const set = (key, value) => orbit.send('set', { key, value });

const option = (value, label) => {
  const choice = orbit.node('option', '', label);
  choice.value = value;
  return choice;
};

// Leaves a field alone while it is being typed in.
const fill = (field, value) => {
  if (document.activeElement !== field) field.value = value;
};

// The site an address is on, as the engine list shows it: "duckduckgo.com".
const site = (address) => {
  try {
    return new URL(address).host.replace(/^www\./, '');
  } catch {
    return '';
  }
};

// Where an engine's icon is: /favicon.ico on its own site. Brave's search
// site has none there, so its main site's stands in.
const ICON_SITES = { brave: 'https://brave.com/' };
const iconOf = (id, address) => {
  try {
    return new URL('/favicon.ico', ICON_SITES[id] ?? address).href;
  } catch {
    return '';
  }
};

// One row of the engine list: its icon, its name, and its site. The icon
// comes from the engine's own site, only once the list is open (the chosen
// one's at once, in the button); its initial shows if it fails.
const engineOption = (id, name, address, letter = name.slice(0, 1).toUpperCase()) => {
  const choice = option(id, '');
  const tile = orbit.node('span', 'tile');
  tile.dataset.letter = letter;
  const icon = id === 'add' ? '' : iconOf(id, address);
  if (icon) {
    const logo = orbit.node('img');
    logo.alt = '';
    logo.loading = 'lazy';
    logo.referrerPolicy = 'no-referrer';
    // The button's copy of the chosen row goes with it.
    logo.onerror = () => {
      for (const copy of document.querySelectorAll('selectedcontent img')) {
        if (copy.src === logo.src) copy.remove();
      }
      logo.remove();
    };
    logo.src = icon;
    tile.append(logo);
  }
  choice.append(tile, name);
  choice.dataset.site = site(address);
  return choice;
};

const showEngines = (settings, engines) => {
  const custom = settings.custom_engine_template;
  const names = engines.map(({ id, name, home }) => engineOption(id, name, home));
  if (custom) names.push(engineOption('custom', settings.custom_engine_name || 'Custom', custom));
  const list = element('engine');
  // The button that shows the chosen engine stays; the rows are new.
  const shown = list.querySelector(':scope > button') ?? '';
  const add = engineOption('add', 'Add search engine…', '', '+');
  list.replaceChildren(shown, ...names, orbit.node('hr'), add);
  list.value = settings.search_engine;
  fill(element('custom-name'), settings.custom_engine_name);
  fill(element('custom-template'), custom);
};

const showKeywords = ({ keywords }) => {
  element('keywords').replaceChildren(...keywords.map((keyword, index) => {
    const row = orbit.node('p', 'note', `${keyword.keyword}: ${keyword.name} `);
    const remove = orbit.node('button', '', 'Remove');
    remove.onclick = () => set('keywords', keywords.filter((_, other) => other !== index));
    row.append(remove);
    return row;
  }));
};

// Links from other apps: which site opens in which space.
const showRoutes = ({ link_routes: routes }, spaces) => {
  const names = new Map(spaces.map(({ id, name }) => [id, name || 'Untitled']));
  element('routes').replaceChildren(...routes.map((route, index) => {
    const space = names.get(route.space) ?? 'a space that is gone';
    const row = orbit.node('p', 'note', `${route.site}: ${space} `);
    const remove = orbit.node('button', '', 'Remove');
    remove.onclick = () => set('link_routes', routes.filter((_, other) => other !== index));
    row.append(remove);
    return row;
  }));
  const select = element('route-space');
  const chosen = select.value;
  select.replaceChildren(...spaces.map(({ id }) => option(id, names.get(id))));
  if (names.has(Number(chosen))) select.value = chosen;
};

// "Português (Brasil) — Portuguese (Brazil)": its own name, then English's.
const languageName = (code) => {
  const own = new Intl.DisplayNames([code], { type: 'language', languageDisplay: 'standard' }).of(code);
  const english = new Intl.DisplayNames(['en'], { type: 'language', languageDisplay: 'standard' }).of(code);
  const capital = own.charAt(0).toLocaleUpperCase(code) + own.slice(1);
  return capital === english ? english : `${capital} — ${english}`;
};

// Spell check's languages: the chosen ones to remove, the others to add.
const showSpelling = ({ spellcheck: on, spellcheck_languages: chosen }, supported) => {
  element('spell-languages').replaceChildren(...chosen.map((code) => {
    const row = orbit.node('p', 'note', `${languageName(code)} `);
    const remove = orbit.node('button', '', 'Remove');
    remove.setAttribute('aria-label', `Remove ${languageName(code)}`);
    remove.onclick = () => set('spellcheck_languages', chosen.filter((other) => other !== code));
    row.append(remove);
    return row;
  }));
  if (!chosen.length) element('spell-languages').replaceChildren(orbit.node('p', 'note', 'None yet.'));
  const others = supported
    .filter((code) => !chosen.includes(code))
    .map((code) => [code, languageName(code)])
    .sort(([, a], [, b]) => a.localeCompare(b));
  element('spell-language').replaceChildren(...others.map(([code, name]) => option(code, name)));
  for (const id of ['spell-languages-row', 'spell-add-row']) element(id).classList.toggle('off', !on);
  element('spell-language').disabled = !on || !others.length;
  element('spell-add').disabled = !on || !others.length;
};

const showChoices = (settings, choices) => {
  for (const select of document.querySelectorAll('[data-choice]')) {
    const key = select.dataset.choice;
    const list = [option('', 'Never')];
    for (const value of choices[key]) list.push(option(value, CHOICE_LABELS[key](value)));
    select.replaceChildren(...list);
    select.value = settings[key] ?? '';
  }
};

const showSites = (sites) => {
  element('sites-section').hidden = sites.length === 0;
  element('sites').replaceChildren(...sites.map(({ host, kind, permission, allowed }) => {
    const row = orbit.node('div', 'row');
    const about = orbit.node('div', '', host);
    about.append(orbit.node('p', 'note', `${permission}: ${allowed ? 'allowed' : 'blocked'}`));
    const forget = orbit.node('button', '', 'Forget');
    forget.onclick = () => orbit.send('site-forget', { host, kind });
    row.append(about, forget);
    return row;
  }));
};

// Agents: how to connect one, and which spaces they may use.
const AGENT_LEVELS = [['none', 'No access'], ['ask', 'Ask first'], ['allowed', 'Allowed']];
// How to tell an agent of it, given where `orbit` is. It is the same program
// for all of them, an MCP server run with the one word `mcp`. The config is
// the form nearly every agent reads; two have a command that writes it.
const AGENT_SETUPS = {
  config: {
    how: 'The standard form: Cursor, Claude Desktop, VS Code, Windsurf and most other agents take this in their MCP settings or config file. If there are servers there already, add orbit beside them.',
    text: (tool) => `{
  "mcpServers": {
    "orbit": {
      "command": ${JSON.stringify(tool)},
      "args": ["mcp"]
    }
  }
}`,
  },
  claude: {
    how: 'Run this once in Terminal.',
    text: (tool) => `claude mcp add orbit -- "${tool}" mcp`,
  },
  codex: {
    how: 'Run this once in Terminal.',
    text: (tool) => `codex mcp add orbit -- "${tool}" mcp`,
  },
};
let agentTool;
const showAgentSetup = () => {
  const setup = AGENT_SETUPS[element('agent-kind').value] ?? AGENT_SETUPS.config;
  element('agent-how').textContent = setup.how;
  element('agent-command').textContent = agentTool ? setup.text(agentTool) : '';
};
// The Agents tab is there only while the switch under Experimental is on.
const showAgents = ({ agents: on }, spaces, tool) => {
  agentTool = tool;
  showAgentSetup();
  showTabButton('agents', on);
  element('agent-setup').hidden = !tool;
  element('agent-spaces').replaceChildren(...spaces.map(({ id, name, level }) => {
    const row = orbit.node('div', 'row');
    const select = orbit.node('select');
    select.setAttribute('aria-label', `What agents may do in ${name || 'Untitled'}`);
    select.replaceChildren(...AGENT_LEVELS.map(([value, label]) => option(value, label)));
    select.value = level;
    select.onchange = () => orbit.send('agent-access', { space: id, level: select.value });
    row.append(orbit.node('div', '', name || 'Untitled'), select);
    return row;
  }));
};

// The About section. Updates are checked only when asked, by the browser: it
// says checking, then current, available or error.
const UPDATE_STATUS = {
  checking: () => 'Checking GitHub for a newer release…',
  current: () => 'You have the newest version.',
  available: ({ version }) => `Version ${version} is out.`,
  error: ({ error }) => `Update check failed: ${error}. Try again in a moment.`,
};
let releaseUrl;
const showUpdate = (update) => {
  element('update-status').textContent = UPDATE_STATUS[update.state]?.(update) ?? '';
  element('update-check').disabled = update.state === 'checking';
  releaseUrl = update.state === 'available' ? update.url : undefined;
  element('update-download').hidden = !releaseUrl;
};
element('update-check').onclick = () => orbit.send('check-update');
// The release page opens in this tab, in place of the settings.
element('update-download').onclick = () => { location.href = releaseUrl; };
element('about-copy').onclick = async () => {
  const rows = [...element('build-info').querySelectorAll('.row')].filter((row) => row.querySelector('span'));
  const text = rows.map((row) => `${row.firstElementChild.textContent}: ${row.querySelector('span').textContent}`);
  const button = element('about-copy');
  try {
    await navigator.clipboard.writeText(['{{name}}', ...text].join('\n'));
    button.textContent = 'Copied';
  } catch {
    button.textContent = 'Copy failed';
  }
  setTimeout(() => { button.textContent = 'Copy'; }, 1600);
};
element('notices').onclick = () => orbit.send('notices', { which: 'third-party' });
element('credits').onclick = () => orbit.send('notices', { which: 'chromium' });

// The space's own colors: its ground under the page, and its color on
// what is chosen and switched on.
orbit.listen(({ theme }) => {
  if (!theme) return;
  document.documentElement.style.setProperty('--page', theme.ground);
  document.documentElement.style.setProperty('--accent', theme.accent);
});

orbit.listen(({ tab, update }) => {
  if (tab) showTab(tab);
  if (update) showUpdate(update);
});

orbit.listen(({ settings, choices, defaultBrowser, openAtLogin, savesPasswords, usageCounts, error, sites, spaces, agentSpaces, agentTool: tool }) => {
  // Word for the About tab alone, heard above.
  if (!settings && !spaces && !error) return;
  // Word of the spaces alone: one was added, renamed or removed.
  if (!settings && spaces) {
    if (current) showRoutes(current, spaces);
    return;
  }
  const message = element('error');
  message.hidden = !error;
  message.textContent = error ?? '';
  if (!settings) return;
  current = settings;
  showEngines(settings, choices.engines);
  showKeywords(settings);
  showRoutes(settings, spaces ?? []);
  showChoices(settings, choices);
  showSpelling(settings, choices.spellcheck_languages);
  showLayout(settings);
  showSites(sites ?? []);
  showAgents(settings, agentSpaces ?? [], tool);
  for (const toggle of document.querySelectorAll('[data-setting]')) {
    toggle.checked = settings[toggle.dataset.setting];
  }
  fill(element('languages'), settings.languages.join(', '));
  element('downloads-dir').textContent = settings.downloads_dir ?? '~/Downloads';
  element('default-note').textContent = defaultBrowser
    ? '{{short_name}} is your default browser.'
    : 'Links from other apps open somewhere else.';
  element('default-browser').disabled = defaultBrowser;
  element('passwords-row').hidden = !savesPasswords;
  // Only an official release can send them; elsewhere there is nothing to turn on.
  element('usage-row').hidden = !usageCounts;
  // Asked of macOS each time, since System Settings can change it too.
  element('open-at-login').checked = openAtLogin;
  if (filter.value.trim()) runFilter();
});

// Where the tabs go, with a picture of the window as each choice lays it
// out. The address bar has a place of its own to choose only beside a sidebar.
const layoutChoices = document.querySelectorAll('input[name="tab_layout"]');
const showLayout = ({ tab_layout: layout, address_in_top_bar: onTop }) => {
  for (const choice of layoutChoices) choice.checked = choice.value === layout;
  const preview = element('layout-preview');
  preview.dataset.layout = layout;
  preview.dataset.address = onTop || layout !== 'sidebar' ? 'top' : 'side';
  const addressSwitch = document.querySelector('[data-setting="address_in_top_bar"]');
  addressSwitch.disabled = layout !== 'sidebar';
  element('address-row').classList.toggle('off', layout !== 'sidebar');
  // Something to hide only once the address is on top.
  const hasTopBar = onTop || layout !== 'sidebar';
  document.querySelector('[data-setting="auto_hide_top_bar"]').disabled = !hasTopBar;
  element('auto-hide-row').classList.toggle('off', !hasTopBar);
};
for (const choice of layoutChoices) {
  choice.onchange = () => set('tab_layout', choice.value);
}
for (const toggle of document.querySelectorAll('[data-setting]')) {
  toggle.onchange = () => set(toggle.dataset.setting, toggle.checked);
}
for (const select of document.querySelectorAll('[data-choice]')) {
  select.onchange = () => set(select.dataset.choice, select.value ? Number(select.value) : null);
}
// "Add search engine…" is no engine: it goes to the custom engine's fields.
element('engine').onchange = () => {
  const list = element('engine');
  if (list.value === 'add') {
    list.value = current.search_engine;
    // After the closing list has given focus back to itself.
    setTimeout(() => element('custom-name').focus());
    return;
  }
  set('search_engine', list.value);
};
element('custom-save').onclick = () => set('custom_engine', {
  name: element('custom-name').value,
  template: element('custom-template').value,
});
element('keyword-add').onclick = () => {
  const added = {
    keyword: element('keyword-word').value,
    name: element('keyword-name').value,
    template: element('keyword-template').value,
  };
  set('keywords', [...current.keywords, added]);
  for (const id of ['keyword-word', 'keyword-name', 'keyword-template']) element(id).value = '';
};
element('route-add').onclick = () => {
  const added = { site: element('route-site').value, space: Number(element('route-space').value) };
  set('link_routes', [...current.link_routes, added]);
  element('route-site').value = '';
};
element('spell-add').onclick = () => {
  set('spellcheck_languages', [...current.spellcheck_languages, element('spell-language').value]);
};
element('languages').onchange = () => {
  const tags = element('languages').value.split(',').map((tag) => tag.trim());
  set('languages', tags.filter(Boolean));
};
element('open-at-login').onchange = () => {
  orbit.send('open-at-login', { on: element('open-at-login').checked });
};
element('agent-kind').onchange = showAgentSetup;
element('agent-copy').onclick = async () => {
  await navigator.clipboard.writeText(element('agent-command').textContent);
  element('agent-copy').textContent = 'Copied';
  setTimeout(() => { element('agent-copy').textContent = 'Copy'; }, 1500);
};
element('default-browser').onclick = () => orbit.send('default-browser');
element('downloads-pick').onclick = () => orbit.send('pick-downloads');
element('passwords').onclick = () => orbit.send('passwords');
element('export').onclick = () => orbit.send('export');
element('import').onclick = () => orbit.send('import');

const whatToClear = () => {
  const on = (name) => document.querySelector(`[data-clear="${name}"]`).checked;
  const site = on('site');
  return {
    history: on('history'),
    downloads: on('history'),
    cookies: on('cookies'),
    cache: on('cache'),
    cacheStorage: site,
    fileSystems: site,
    indexedDB: site,
    localStorage: site,
    serviceWorkers: site,
    webSQL: site,
  };
};

orbit.confirmed(element('clear'), 'Really clear?', async () => {
  const hours = Number(element('clear-range').value);
  const since = hours ? Date.now() - hours * 3600000 : 0;
  const note = element('clear-note');
  try {
    await chrome.browsingData.remove({ since }, whatToClear());
    note.textContent = 'Cleared from the Main profile.';
    if (whatToClear().history) orbit.send('history-cleared', { hours });
    orbit.send('history-changed');
  } catch (error) {
    note.textContent = `Could not clear: ${error.message}`;
  }
});

// The sections down the side: one pane shows at a time, and the address
// keeps which, so a reload comes back to it. A section that is hidden, such
// as Agents while agents are off, can't be the one.
const tabs = [...document.querySelectorAll('.tabs [data-tab]')];
const shownTabs = () => tabs.filter((tab) => !tab.hidden);
const filter = element('filter');
// The tab the address asked for, while it is still hidden: the settings
// that show it are on their way.
let wantedTab = location.hash.slice(1);
const showTab = (name, remember = true) => {
  // Choosing a section ends a search.
  if (filter.value) {
    filter.value = '';
    runFilter();
  }
  const tab = shownTabs().find((each) => each.dataset.tab === name) ?? tabs[0];
  for (const each of tabs) {
    const chosen = each === tab;
    each.setAttribute('aria-selected', String(chosen));
    each.tabIndex = chosen ? 0 : -1;
    element(`pane-${each.dataset.tab}`).hidden = !chosen;
  }
  scrollTo(0, 0);
  if (remember) history.replaceState(null, '', `#${tab.dataset.tab}`);
};
// Shows or hides a tab's button. The Agents tab, hidden while it is showing,
// gives way to Experimental, where its switch is. The address's tab is
// shown once, when the first settings come.
function showTabButton(name, shown) {
  const tab = element(`tab-${name}`);
  const wasShown = !tab.hidden;
  tab.hidden = !shown;
  if (shown && wantedTab === name) {
    showTab(name, false);
  } else if (!shown && wasShown && tab.getAttribute('aria-selected') === 'true') {
    showTab('experimental');
  }
  wantedTab = null;
}

// The search at the top of the side: every row that holds the words, or
// whose section or group is named by them, from all the sections at once.
function runFilter() {
  const query = filter.value.trim().toLowerCase();
  const searching = query !== '';
  document.body.classList.toggle('searching', searching);
  let any = false;
  for (const tab of tabs) {
    const pane = element(`pane-${tab.dataset.tab}`);
    const title = pane.querySelector('h1').textContent.toLowerCase();
    let found = false;
    for (const card of pane.querySelectorAll('.card')) {
      const heading = card.previousElementSibling?.matches('h2.group') ? card.previousElementSibling : null;
      const named = `${title} ${heading?.textContent.toLowerCase() ?? ''}`.includes(query);
      let above = false;
      let shown = false;
      for (const row of card.querySelectorAll('.row')) {
        const words = row.textContent.trim().toLowerCase();
        // A row of fields alone goes with the row above it.
        const match = !searching || named || (words ? words.includes(query) : above);
        above = match;
        row.classList.toggle('unmatched', !match);
        shown ||= match && !row.hidden;
      }
      // A card of one action, such as clearing data, shows whole or not at all.
      if (card.classList.contains('whole') && shown) {
        for (const row of card.querySelectorAll('.row')) row.classList.remove('unmatched');
      }
      card.classList.toggle('unmatched', searching && !shown);
      heading?.classList.toggle('unmatched', searching && !shown);
      found ||= shown;
    }
    found &&= !tab.hidden;
    tab.classList.toggle('unmatched', searching && !found);
    if (searching) pane.hidden = !found;
    any ||= found;
  }
  const none = element('no-match');
  none.hidden = !searching || any;
  none.textContent = none.hidden ? '' : `No settings match “${filter.value.trim()}”.`;
}
filter.oninput = () => {
  runFilter();
  if (!filter.value.trim()) showTab(tabs.find((tab) => tab.getAttribute('aria-selected') === 'true')?.dataset.tab, false);
};
// "/" goes to the search from anywhere but a field.
document.addEventListener('keydown', (event) => {
  if (event.key !== '/' || event.ctrlKey || event.metaKey || event.altKey) return;
  if (event.target.closest('input, select, textarea, [contenteditable]')) return;
  event.preventDefault();
  filter.focus();
});

tabs.forEach((tab) => {
  tab.onclick = () => {
    wantedTab = null;
    showTab(tab.dataset.tab);
  };
  tab.onkeydown = (event) => {
    const shown = shownTabs().filter((each) => !each.classList.contains('unmatched'));
    const at = shown.indexOf(tab);
    const next = {
      ArrowDown: shown[(at + 1) % shown.length],
      ArrowUp: shown[(at - 1 + shown.length) % shown.length],
      Home: shown[0],
      End: shown[shown.length - 1],
    }[event.key];
    if (!next) return;
    event.preventDefault();
    wantedTab = null;
    showTab(next.dataset.tab);
    next.focus();
  };
});
showTab(wantedTab, false);

orbit.send('load');
