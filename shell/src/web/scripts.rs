//! The scripts pages run, and the console prefixes they answer with.

/// How a page's console line carries its media report.
pub(super) const MEDIA_PREFIX: &str = "\u{1}perseus-media:";

/// Put in each page's main frame as it loads: finds the audio or video playing (or paused part-way, and audible),
/// reports it on the console when what plays changes or it is played, paused or sought, and takes commands from
/// [`Web::media`]. Its title and artist come from the Media Session when the site sets one.
pub const MEDIA_SCRIPT: &str = r#"(() => {
if (window.__perseusMedia) return; window.__perseusMedia = 1;
// The page's own previous and next track, as it set them for the media keys (`ACTIONS_HOOK`).
pub(super) const actions = window.__perseusActions || {};
pub(super) const audible = m => !m.muted && m.volume > 0;
// Players outside the page (Spotify's): a media element played that isn't in the document, kept as it plays.
pub(super) const loose = new Set();
pub(super) const play = HTMLMediaElement.prototype.play;
HTMLMediaElement.prototype.play = function () { if (!this.isConnected && !loose.has(this)) { loose.add(this); watch(this); }
  return play.apply(this, arguments); };
pub(super) const pick = () => { const all = [...document.querySelectorAll('video,audio'), ...loose].filter(audible);
  return all.find(m => !m.paused && !m.ended) || all.find(m => m.currentTime > 0 && !m.ended); };
let last = '';
pub(super) const state = () => { const m = pick(); const md = navigator.mediaSession && navigator.mediaSession.metadata;
  // No element found (one played before this script came): the Media Session the site keeps up says what plays.
  if (!m) { const ps = navigator.mediaSession && navigator.mediaSession.playbackState;
    return md && (ps === 'playing' || ps === 'paused') ? { playing: ps === 'playing', title: md.title || document.title,
      artist: md.artist || '', duration: 0, position: 0, prev: !!actions.previoustrack, next: !!actions.nexttrack } : null; }
  return { playing: !m.paused && !m.ended, title: (md && md.title) || document.title, artist: (md && md.artist) || '',
    duration: isFinite(m.duration) ? m.duration : 0, position: m.currentTime || 0,
    prev: !!actions.previoustrack, next: !!actions.nexttrack }; };
pub(super) const send = force => { const s = state();
  const k = s ? JSON.stringify([s.playing, s.title, s.artist, Math.round(s.duration), s.prev, s.next]) : 'none';
  if (force || k !== last) { last = k; console.log('\u0001perseus-media:' + JSON.stringify(s)); } };
pub(super) const EVENTS = ['play', 'pause', 'seeked', 'ended', 'loadedmetadata', 'emptied', 'volumechange'];
function watch(m) { EVENTS.forEach(e => m.addEventListener(e, () => send(true))); }
EVENTS.forEach(e => document.addEventListener(e, () => send(true), true));
setInterval(() => send(false), 1000);
pub(super) const button = q => document.querySelector(q);
window.__perseusMediaDo = (c, x) => { const own = actions[{ prev: 'previoustrack', next: 'nexttrack' }[c]];
  if (own) { try { own({ action: c === 'prev' ? 'previoustrack' : 'nexttrack' }); } catch (e) {} return; }
  const m = pick() || document.querySelector('video,audio');
  // Only the Media Session knows it: the site's own buttons (Spotify's) play and pause.
  if (!m) { const q = { toggle: '[data-testid=control-button-playpause]', prev: '[data-testid=control-button-skip-back]',
    next: '[data-testid=control-button-skip-forward]' }[c]; const b = q && button(q); if (b) b.click(); return; }
  if (c === 'toggle') { m.paused ? m.play() : m.pause(); }
  else if (c === 'seek') { m.currentTime = x; }
  else if (c === 'prev') { const b = m.currentTime > 3 ? null : button('.ytp-prev-button,[data-testid=control-button-skip-back],[aria-label^="Previous"]'); b ? b.click() : (m.currentTime = 0); }
  else if (c === 'next') { const b = button('.ytp-next-button,[data-testid=control-button-skip-forward],[aria-label^="Next"]'); if (b) b.click(); else if (isFinite(m.duration)) m.currentTime = m.duration; } };
send(true);
})()"#;

/// Put in each web page's frames as their context is made, before the page's own scripts: keeps the handlers it
/// sets for the media keys, so the player can offer its previous and next track (`MEDIA_SCRIPT`).
pub(super) const ACTIONS_HOOK: &str = r#"(() => { try {
pub(super) const actions = {}, ms = navigator.mediaSession, set = ms.setActionHandler;
Object.defineProperty(window, '__perseusActions', { value: actions });
ms.setActionHandler = function (a, h) { actions[a] = h; return Reflect.apply(set, this, arguments); };
} catch (e) {} })()"#;

/// How a code field (`mailcodes::FIELD_SCRIPT`) and a mailbox's rows (`mailcodes::SCRAPER`) reach the shell.
pub(super) const CODE_PREFIX: &str = "\u{1}perseus-code:";
pub const MAIL_PREFIX: &str = "\u{1}perseus-mail:";


/// Put in each web page's main frame before its scripts (they may silence `console.log` later): as a form goes off
/// (submitted, its button pressed, Enter in a field) with a password typed in it, it reports the account and password.
/// A sign-in that asks for the account on one page and the password on the next keeps the account in the tab's
/// sessionStorage between them. The first time a new password's field is gone into, it says so (`signup`).
pub(super) const LOGIN_SCRIPT: &str = r#"((say, signup) => { try {
pub(super) const KEY = '__perseusUser';
let last = '';
pub(super) const shown = (i) => i.getClientRects().length > 0;
pub(super) const named = (i) => /^(text|email|tel)$/.test(i.type) && shown(i) && i.value;
pub(super) const userish = (i) => named(i) && (i.type === 'email' || /user|mail|login|account|ident/i.test(i.name + ' ' + i.id + ' ' + i.autocomplete));
pub(super) const send = (root) => {
  root = root || document;
  const pw = [...root.querySelectorAll('input[type=password]')].find((i) => i.value && shown(i));
  const fields = [...root.querySelectorAll('input')];
  if (!pw) {
    const u = fields.find(userish);
    if (u) try { sessionStorage.setItem(KEY, u.value); } catch (e) {}
    return;
  }
  const before = fields.filter((i) => named(i) && (i.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING));
  let user = before.length ? before[before.length - 1].value : '';
  if (!user) try { user = sessionStorage.getItem(KEY) || ''; } catch (e) {}
  const said = user + '\n' + pw.value;
  if (said === last) return;
  last = said;
  say(user, pw.value);
};
let asked = false;
addEventListener('focusin', (e) => {
  const i = e.target;
  if (asked || !(i instanceof HTMLInputElement) || i.type !== 'password' || i.value) return;
  const all = [...(i.form || document).querySelectorAll('input[type=password]')].filter(shown);
  if (i.autocomplete === 'new-password' || (all.length > 1 && i.autocomplete !== 'current-password')) { asked = true; signup(); }
}, true);
addEventListener('perseus-made', (e) => send(e.target.form), true);
addEventListener('submit', (e) => send(e.target), true);
addEventListener('click', (e) => {
  const b = e.target instanceof Element && e.target.closest('button,input[type=submit],input[type=image],[role=button]');
  if (b) send(b.closest('form'));
}, true);
addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target instanceof HTMLInputElement) send(e.target.form); }, true);
} catch (e) {} })"#;
/// CEF's own print opens nothing for these tabs (print.rs).
pub(super) const PRINT_SCRIPT: &str = "((say) => { window.print = () => say(); })";

/// How the Web Store page tells us its "Add to Chrome" was pressed.
pub(super) const INSTALL_PREFIX: &str = "\u{1}perseus-install:";

/// Put in Web Store pages: Chrome's store talks to the browser through `chrome.webstorePrivate`, which CEF doesn't
/// have, so its button does nothing. This stands in for the calls it makes, says the extension can be installed, and
/// hands the install to the shell (its cards, the Add question) through the console.
/// The mouse's back and forward buttons, said to the shell (`Event::MouseNav`) rather than done by Chromium.
pub(super) const MOUSE_NAV_SCRIPT: &str = r#"(() => { if (window.__perseusNav) return; window.__perseusNav = 1;
addEventListener('mouseup', e => { if (e.button !== 3 && e.button !== 4) return; e.preventDefault();
console.log('\u0001perseus-nav:' + (e.button === 3 ? 'back' : 'forward')); }, true); })()"#;

/// A page's ask for a device (WebHID, WebUSB, Web Serial) goes to the shell's chooser (devices.rs), as CEF has none.
/// The pick comes back through `__perseusDevice`: `getDevices()` has it by then, and nothing the shell didn't allow.
pub(super) const DEVICE_SCRIPT: &str = r#"(() => { const waiting = new Map(), say = console.log.bind(console);
Object.defineProperty(window, '__perseusDevice', { value: (id, ids) => { const w = waiting.get(id); waiting.delete(id); if (w) w(ids); } });
// Chromium adds `HID` and the rest after this runs, but before the page's first element, and so its scripts.
new MutationObserver((_, seen) => { seen.disconnect();
for (const [type, api, ask, list] of [['HID', 'hid', 'requestDevice', 'getDevices'], ['USB', 'usb', 'requestDevice', 'getDevices'], ['Serial', 'serial', 'requestPort', 'getPorts']]) {
  const proto = window[type] && window[type].prototype, own = proto && proto[ask]; if (!own) continue;
  const granted = proto[list];
  // Without a press, asked wrong, or in a frame its page doesn't let reach devices, it fails as Chromium has it.
  proto[ask] = function (options) {
    const o = options || {};
    const policy = document.featurePolicy;
    if (!navigator.userActivation.isActive || (policy && !policy.allowsFeature(api)) || (api !== 'serial' && !Array.isArray(o.filters))) return own.apply(this, arguments);
    const id = Math.random().toString(36).slice(2);
    const picked = new Promise(done => waiting.set(id, done));
    say('\u0001perseus-device:' + JSON.stringify({ id, frame: 'FRAME', api, filters: o.filters || [], not: o.exclusionFilters || [] }));
    return picked.then(async ids => {
      const got = ids ? (await granted.call(this)).filter(d => { const i = api === 'serial' ? d.getInfo() : d;
        return (i.vendorId ?? i.usbVendorId) === ids[0] && (i.productId ?? i.usbProductId) === ids[1]; }) : [];
      if (api === 'hid') return got;
      if (!got.length) throw new DOMException(api === 'usb' ? 'No device selected.' : 'No port selected by the user.', 'NotFoundError');
      return got[0];
    });
  };
} }).observe(document, { childList: true }); })()"#;

pub(super) const STORE_SCRIPT: &str = r#"(() => {
if (window.__perseusStore) return; window.__perseusStore = 1;
pub(super) const INSTALLED = __INSTALLED__;
pub(super) const reply = v => (...a) => { const cb = a.find(x => typeof x === 'function'); if (cb) setTimeout(() => cb(v)); return Promise.resolve(v); };
pub(super) const say = (what, id) => { if (id) console.log('\u0001perseus-' + what + ':' + id); };
pub(super) const install = (d, ...a) => { say('install', (d && (d.id || d.extensionId)) || (location.pathname.match(/[a-p]{32}/) || [])[0]); return reply('success')(...a); };
pub(super) const status = (id, ...a) => reply(INSTALLED.includes(id) ? 'enabled' : 'installable')(...a);
pub(super) const enumOf = (...v) => Object.fromEntries(v.map(x => [x.toUpperCase(), x]));
window.chrome = window.chrome || {};
// Chromium's own API, as it reads, with the shell's install: Chromium's installer shows a dialog that crashes CEF.
pub(super) const wp = {
  getExtensionStatus: status, getBrowserLogin: reply({ login: '' }), getStoreLogin: reply(''), setStoreLogin: reply(''),
  isInIncognitoMode: reply(false), getReferrerChain: reply(''), getMV2DeprecationStatus: reply('inactive'), getIsLauncherEnabled: reply(false),
  isPendingCustodianApproval: reply(false), getEphemeralAppsEnabled: reply(false), enableAppLauncher: reply(undefined),
  getWebGLStatus: reply('webgl_allowed'), logEnterprisePromoShown: reply(undefined), onEnterprisePromoClick: reply(undefined),
  shouldShowEnterprisePromotionBanner: reply('PROMOTION_TYPE_UNSPECIFIED'),
  getFullChromeVersion: reply({ version_number: (navigator.userAgent.match(/Chrome\/([\d.]+)/) || [])[1] || '' }),
  beginInstallWithManifest3: install, install: install, completeInstall: reply('success'),
  ExtensionInstallStatus: enumOf('blacklisted', 'blocked_by_policy', 'can_request', 'corrupted', 'custodian_approval_required', 'custodian_approval_required_for_installation', 'deprecated_manifest_version', 'disabled', 'enabled', 'force_installed', 'installable', 'request_pending', 'terminated'),
  MV2DeprecationStatus: enumOf('hard_disable', 'inactive', 'soft_disable', 'warning'),
  PromotionType: { CHROME_ENTERPRISE_CORE: 'CHROME_ENTERPRISE_CORE', CHROME_ENTERPRISE_PREMIUM: 'CHROME_ENTERPRISE_PREMIUM', PROMOTION_TYPE_UNSPECIFIED: 'PROMOTION_TYPE_UNSPECIFIED' },
  Result: Object.assign({ '': '' }, enumOf('already_installed', 'blacklisted', 'blocked_by_policy', 'blocked_for_child_account', 'feature_disabled', 'icon_error', 'install_error', 'install_in_progress', 'invalid_icon_url', 'invalid_id', 'launch_in_progress', 'manifest_error', 'missing_dependencies', 'success', 'unknown_error', 'unsupported_extension_type', 'user_cancelled', 'user_gesture_required')),
  WebGlStatus: enumOf('webgl_allowed', 'webgl_blocked'),
};
pub(super) const ev = { addListener() {}, removeListener() {}, hasListener() { return false; } };
pub(super) const info = id => ({ id, enabled: true, name: '', type: 'extension', installType: 'normal', mayDisable: true });
pub(super) const mgmt = {
  getAll: reply(INSTALLED.map(info)), get: (id, ...a) => reply(INSTALLED.includes(id) ? info(id) : undefined)(...a),
  uninstall: (id, ...a) => { say('uninstall', id); return reply(undefined)(...a); }, setEnabled: reply(undefined),
  getPermissionWarningsById: reply([]), onInstalled: ev, onUninstalled: ev, onEnabled: ev, onDisabled: ev,
};
// Fixed in place as the page's context is made, before the store's code and Chromium's own bindings: nothing puts
// Chromium's installer (or uninstaller) back.
for (const [k, v] of [['webstorePrivate', wp], ['management', mgmt]]) {
  try { Object.defineProperty(window.chrome, k, { value: v, configurable: false, writable: false }); } catch (e) {}
}
})()"#;

