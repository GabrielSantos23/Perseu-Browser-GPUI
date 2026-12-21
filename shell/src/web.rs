//! The pages: each web tab is a CEF browser, a child window of the egui window kept on the page card's rect.
//! CEF runs its own UI thread (`multi_threaded_message_loop`), so its callbacks land there; they write a tab's
//! [`PageState`] or queue an [`Event`] and wake egui. Menus and popovers egui draws over the card are cut out of the
//! page's window region, since a child window always paints above its parent.
use cef::{rc::Rc as _, *};
use egui::Rect;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF, RGN_OR};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindow, SetParent, SetWindowPos, ShowWindow, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE,
};

const EVENTFLAG_SHIFT_DOWN: u32 = 1 << 1;
const EVENTFLAG_CONTROL_DOWN: u32 = 1 << 2;
const EVENTFLAG_ALT_DOWN: u32 = 1 << 3;

/// CEF's objects are reference counted with atomics, and the browser methods used here may be called on any thread
/// of the browser process (cef_browser_capi.h); the cef crate just doesn't mark them `Send`.
#[derive(Clone)]
struct AnyThread<T>(T);
unsafe impl<T> Send for AnyThread<T> {}

/// A site icon, decoded: straight-alpha RGBA rows.
#[derive(Clone)]
pub struct Icon {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

/// What a page plays, as its media script reports it (`MEDIA_SCRIPT`).
#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub playing: bool,
    pub title: String,
    pub artist: String,
    /// Seconds; 0 for a live stream.
    pub duration: f32,
    /// Seconds in, when the report came (`at`): while playing it moves on from there.
    pub position: f32,
    pub at: std::time::Instant,
    /// The page set its own previous and next track (for the media keys): the player offers them.
    pub prev: bool,
    pub next: bool,
}

impl Media {
    pub fn now(&self) -> f32 {
        let moved = if self.playing { self.at.elapsed().as_secs_f32() } else { 0.0 };
        let pos = self.position + moved;
        if self.duration > 0.0 { pos.min(self.duration) } else { pos }
    }
}

/// How a page's console line carries its media report.
const MEDIA_PREFIX: &str = "\u{1}perseus-media:";

/// Put in each page's main frame as it loads: finds the audio or video playing (or paused part-way, and audible),
/// reports it on the console when what plays changes or it is played, paused or sought, and takes commands from
/// [`Web::media`]. Its title and artist come from the Media Session when the site sets one.
pub const MEDIA_SCRIPT: &str = r#"(() => {
if (window.__perseusMedia) return; window.__perseusMedia = 1;
// The page's own previous and next track, as it set them for the media keys (`ACTIONS_HOOK`).
const actions = window.__perseusActions || {};
const audible = m => !m.muted && m.volume > 0;
// Players outside the page (Spotify's): a media element played that isn't in the document, kept as it plays.
const loose = new Set();
const play = HTMLMediaElement.prototype.play;
HTMLMediaElement.prototype.play = function () { if (!this.isConnected && !loose.has(this)) { loose.add(this); watch(this); }
  return play.apply(this, arguments); };
const pick = () => { const all = [...document.querySelectorAll('video,audio'), ...loose].filter(audible);
  return all.find(m => !m.paused && !m.ended) || all.find(m => m.currentTime > 0 && !m.ended); };
let last = '';
const state = () => { const m = pick(); const md = navigator.mediaSession && navigator.mediaSession.metadata;
  // No element found (one played before this script came): the Media Session the site keeps up says what plays.
  if (!m) { const ps = navigator.mediaSession && navigator.mediaSession.playbackState;
    return md && (ps === 'playing' || ps === 'paused') ? { playing: ps === 'playing', title: md.title || document.title,
      artist: md.artist || '', duration: 0, position: 0, prev: !!actions.previoustrack, next: !!actions.nexttrack } : null; }
  return { playing: !m.paused && !m.ended, title: (md && md.title) || document.title, artist: (md && md.artist) || '',
    duration: isFinite(m.duration) ? m.duration : 0, position: m.currentTime || 0,
    prev: !!actions.previoustrack, next: !!actions.nexttrack }; };
const send = force => { const s = state();
  const k = s ? JSON.stringify([s.playing, s.title, s.artist, Math.round(s.duration), s.prev, s.next]) : 'none';
  if (force || k !== last) { last = k; console.log('\u0001perseus-media:' + JSON.stringify(s)); } };
const EVENTS = ['play', 'pause', 'seeked', 'ended', 'loadedmetadata', 'emptied', 'volumechange'];
function watch(m) { EVENTS.forEach(e => m.addEventListener(e, () => send(true))); }
EVENTS.forEach(e => document.addEventListener(e, () => send(true), true));
setInterval(() => send(false), 1000);
const button = q => document.querySelector(q);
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
const ACTIONS_HOOK: &str = r#"(() => { try {
const actions = {}, ms = navigator.mediaSession, set = ms.setActionHandler;
Object.defineProperty(window, '__perseusActions', { value: actions });
ms.setActionHandler = function (a, h) { actions[a] = h; return Reflect.apply(set, this, arguments); };
} catch (e) {} })()"#;

/// How a code field (`mailcodes::FIELD_SCRIPT`) and a mailbox's rows (`mailcodes::SCRAPER`) reach the shell.
const CODE_PREFIX: &str = "\u{1}perseus-code:";
pub const MAIL_PREFIX: &str = "\u{1}perseus-mail:";


/// Put in each web page's main frame before its scripts (they may silence `console.log` later): as a form goes off
/// (submitted, its button pressed, Enter in a field) with a password typed in it, it reports the account and password.
/// A sign-in that asks for the account on one page and the password on the next keeps the account in the tab's
/// sessionStorage between them. The first time a new password's field is gone into, it says so (`signup`).
const LOGIN_SCRIPT: &str = r#"((say, signup) => { try {
const KEY = '__perseusUser';
let last = '';
const shown = (i) => i.getClientRects().length > 0;
const named = (i) => /^(text|email|tel)$/.test(i.type) && shown(i) && i.value;
const userish = (i) => named(i) && (i.type === 'email' || /user|mail|login|account|ident/i.test(i.name + ' ' + i.id + ' ' + i.autocomplete));
const send = (root) => {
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
const PRINT_SCRIPT: &str = "((say) => { window.print = () => say(); })";

/// How the Web Store page tells us its "Add to Chrome" was pressed.
const INSTALL_PREFIX: &str = "\u{1}perseus-install:";

/// Put in Web Store pages: Chrome's store talks to the browser through `chrome.webstorePrivate`, which CEF doesn't
/// have, so its button does nothing. This stands in for the calls it makes, says the extension can be installed, and
/// hands the install to the shell (its cards, the Add question) through the console.
/// The mouse's back and forward buttons, said to the shell (`Event::MouseNav`) rather than done by Chromium.
const MOUSE_NAV_SCRIPT: &str = r#"(() => { if (window.__perseusNav) return; window.__perseusNav = 1;
addEventListener('mouseup', e => { if (e.button !== 3 && e.button !== 4) return; e.preventDefault();
console.log('\u0001perseus-nav:' + (e.button === 3 ? 'back' : 'forward')); }, true); })()"#;

/// A page's ask for a device (WebHID, WebUSB, Web Serial) goes to the shell's chooser (devices.rs), as CEF has none.
/// The pick comes back through `__perseusDevice`: `getDevices()` has it by then, and nothing the shell didn't allow.
const DEVICE_SCRIPT: &str = r#"(() => { const waiting = new Map(), say = console.log.bind(console);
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

const STORE_SCRIPT: &str = r#"(() => {
if (window.__perseusStore) return; window.__perseusStore = 1;
const INSTALLED = __INSTALLED__;
const reply = v => (...a) => { const cb = a.find(x => typeof x === 'function'); if (cb) setTimeout(() => cb(v)); return Promise.resolve(v); };
const say = (what, id) => { if (id) console.log('\u0001perseus-' + what + ':' + id); };
const install = (d, ...a) => { say('install', (d && (d.id || d.extensionId)) || (location.pathname.match(/[a-p]{32}/) || [])[0]); return reply('success')(...a); };
const status = (id, ...a) => reply(INSTALLED.includes(id) ? 'enabled' : 'installable')(...a);
const enumOf = (...v) => Object.fromEntries(v.map(x => [x.toUpperCase(), x]));
window.chrome = window.chrome || {};
// Chromium's own API, as it reads, with the shell's install: Chromium's installer shows a dialog that crashes CEF.
const wp = {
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
const ev = { addListener() {}, removeListener() {}, hasListener() { return false; } };
const info = id => ({ id, enabled: true, name: '', type: 'extension', installType: 'normal', mayDisable: true });
const mgmt = {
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

/// A media report from the page's console, or `None` when it isn't one. `Some(None)`: nothing plays.
fn parse_media(line: &str) -> Option<Option<Media>> {
    let json: serde_json::Value = serde_json::from_str(line.strip_prefix(MEDIA_PREFIX)?).ok()?;
    if json.is_null() {
        return Some(None);
    }
    let text = |k: &str| json.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let num = |k: &str| json.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as f32;
    Some(Some(Media {
        playing: json.get("playing").and_then(|v| v.as_bool()).unwrap_or(false),
        title: text("title"),
        artist: text("artist"),
        duration: num("duration"),
        position: num("position"),
        at: std::time::Instant::now(),
        prev: json.get("prev").and_then(|v| v.as_bool()).unwrap_or(false),
        next: json.get("next").and_then(|v| v.as_bool()).unwrap_or(false),
    }))
}

/// What a page has told us, written on CEF's thread and read each frame.
#[derive(Default)]
pub struct PageState {
    pub url: String,
    pub title: String,
    pub loading: bool,
    /// Its connection is encrypted, with a certificate Chromium took (`connection`); `failed`: it didn't load.
    pub secure: bool,
    failed: bool,
    /// Why there is no page to show: Chromium's network error (net_error_list.h), `CRASHED`, `INSECURE` or `DANGEROUS`.
    /// 0 while there is one.
    pub broke: i32,
    /// Where it was going when `INSECURE` or `DANGEROUS` stopped it, and the http address that went as https (guard.rs).
    pub stopped: String,
    upgraded: Option<String>,
    /// The origins of the frames loaded in it, for their saved sign-ins.
    pub frames: Vec<String>,
    /// The processes its frames have been in, some gone by now or left for another page.
    pids: Vec<u32>,
    /// A form in it asks for a new password: which such form this is, counted (0: none).
    pub signup: u32,
    /// The form gone into last that takes an address or a card (autofill.rs).
    pub form: Option<Form>,
    /// What the looks at it found (page_scripts): its language's code, and whether it's an article to read. And how its
    /// translation goes: "", "working" or "done".
    pub lang: String,
    pub article: bool,
    pub translated: &'static str,
    pub back: bool,
    /// The address the tab showed in the other engine before it switched here (drm.rs): Back with no history of
    /// this engine's own goes there. `own_back` is the engine's own; `back` counts both.
    came_from: Option<String>,
    own_back: bool,
    /// The same for Forward: the page Back left in the other engine, and this engine's own.
    forward_to: Option<String>,
    own_forward: bool,
    /// Back is taking the tab to `came_from`: the page it opens goes forward to this one, not back.
    leaving_back: bool,
    pub forward: bool,
    /// The site's icon, and a count that moves each time it changes.
    pub icon: Option<Icon>,
    pub icon_gen: u64,
    /// The page closed itself (`window.close()`, as a sign-in popup does when it's done).
    pub closed: bool,
    /// Find in page: matches, and which one is selected (1-based).
    pub found: (i32, i32),
    /// Sized to its content (an extension's popup), and the size it asked for, in points.
    fit: bool,
    pub fitted: Option<(f32, f32)>,
    /// What it plays, if anything.
    pub media: Option<Media>,
    /// The page asked for the whole screen (a video's fullscreen button).
    pub fullscreen: bool,
    /// Muted from the start, as its tab was.
    muted: bool,
    /// The last web address its main frame went for, redirects too: who a link to another app comes from. And whether
    /// it asked to open one since the last click: one ask each, or a script could bring the question back for good.
    going: String,
    asked_app: bool,
    /// The window it's in.
    parent: isize,
    /// A private window's: nothing of it is kept.
    private: bool,
    browser: Option<AnyThread<Browser>>,
    /// Keeps the page's DevTools observer (its snapshots' replies) for as long as the page lives.
    devtools: Option<AnyThread<Registration>>,
    /// Its DevTools target id, which an extension's grant for it names (pipe.rs `grant`).
    pub target: Option<String>,
}

impl PageState {
    /// Keeps what a script's note says of the page; true when that's all it was for.
    fn noted(&mut self, what: &str) -> bool {
        if let Some(lang) = what.strip_prefix("lang=") {
            // The page can write one of these too: only what a code is made of.
            self.lang = lang.chars().filter(|c| c.is_ascii_alphabetic() || *c == '-').take(8).collect();
            return true;
        }
        if let Some(article) = what.strip_prefix("article=") {
            self.article = article == "1";
            return true;
        }
        match what {
            "translating" | "translate-download" => self.translated = "working",
            "translated" => self.translated = "done",
            w if w.starts_with("translate-") => self.translated = "",
            _ => {}
        }
        false
    }
}

/// `PageState::broke` for a page whose process ended.
const CRASHED: i32 = 1;
/// For a site with no https, and for one on the lists of dangerous ones (guard.rs).
pub const INSECURE: i32 = 2;
pub const DANGEROUS: i32 = 3;

pub type Shared = Arc<Mutex<PageState>>;

/// What a page asks of the shell.
pub enum Event {
    /// A link meant for a new tab (from the context menu, or a window that couldn't be a popup).
    OpenTab(String),
    /// A link opened behind the current tab (a middle click or Ctrl+click on it).
    OpenTabBehind(String),
    /// A window the page opened with an opener (a sign-in, say): CEF made its browser; it wants a tab.
    Popup(Shared),
    /// A shell shortcut pressed while the page had the keyboard: virtual key, Ctrl, Shift.
    Key { vk: i32, ctrl: bool, shift: bool },
    /// Alt+Left or Alt+Right pressed in a page.
    History { state: Shared, back: bool },
    /// A site asks for a device or a power: answer with [`answer_permission`].
    Permission { ticket: u64, origin: String, what: String, devices: Vec<String> },
    /// A download started (for the toast and the downloads button).
    DownloadStarted(String),
    /// A page took the keyboard (a click in it): in split view, its side becomes the active tab.
    Focused(Shared),
    /// The Web Store's own "Add to Chrome" was pressed, for this extension id (`STORE_SCRIPT`).
    StoreInstall(String),
    /// The Web Store's "Remove from Chrome", for this extension id.
    StoreUninstall(String),
    /// The browser was started again while running (Chromium handed us the launch).
    Relaunched(Vec<String>),
    /// A right click in a page, for the shell's page menu.
    ContextMenu(Shared, PageMenu),
    /// A sign-in went off in a page (`LOGIN_SCRIPT`): its page, the account and the password.
    /// With the address of the frame it was in, as the browser process knows it.
    Login(Shared, String, String, String),
    /// The page called `window.print()`.
    Print(Shared),
    /// A saved sign-in to fill in a tab, after Windows Hello.
    Fill(u32, crate::passwords::Login),
    /// Something to say in a toast.
    /// A card to fill in a tab's form, after Windows Hello.
    FillForm(u32, Form, serde_json::Map<String, serde_json::Value>),
    /// Whether Windows Hello let saved passwords sync.
    SyncPasswords(bool),
    Said(String),
    /// A code field took the focus: its page, and where it is in the page (left, top, width, height).
    CodeField(Shared, [f32; 4]),
    /// A mailbox's page read its inbox (`mailcodes::SCRAPER`), as JSON.
    Mail(Shared, String),
    /// A password manager's bridge said something, on the page `EXT_HOST` keeps (the shell checks it's that page).
    ExtBridge(Shared, String),
    /// A page's main frame is going where the other engine should show it (drm.rs): its tab reopens `url` there.
    SwitchEngine(Shared, String),
    /// One of the shell's scripts in a page (page_scripts/) says how it went.
    Note(Shared, String),
    /// The mouse's back (`true`) or forward button in a page that crossed engines (`MOUSE_NAV_SCRIPT`).
    MouseNav(Shared, bool),
}

/// What WebView2's pages (ui/edge.luau) are told to do: tab id, a command (`open`, `load`, `back`, `forward`,
/// `reload`, `stop`, `zoom`, `close`) and its argument. The host hands them to the interface each frame.
type EdgeCommand = (u32, &'static str, String);

/// What wakes the shell's window for a new frame (egui's repaint, or the zgx host's): set once, by `Web::new`.
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
/// What pages ask, with the window each is in (0: no page of ours asked, the window in front takes it).
static EVENTS: Mutex<Vec<(isize, Event)>> = Mutex::new(Vec::new());
/// Hide My Location (Ask's private windows): no location, UTC and US English in every page of a private window.
static HIDE_LOCATION: AtomicBool = AtomicBool::new(false);

/// Whether private windows' pages hide where you are: the setting.
fn hiding_location() -> bool { HIDE_LOCATION.load(Ordering::Relaxed) }

/// What private windows opened beside normal ones share while any is open: cookies, cache and the rest in memory
/// alone, gone with the last of them (`end_private`).
static PRIVATE: Mutex<Option<AnyThread<RequestContext>>> = Mutex::new(None);

/// Where pages keep their data: the private windows' (with `private`), else the profile's. In a process started
/// `--private` the profile's is in memory already.
pub fn context(private: bool) -> Option<RequestContext> {
    if !private || crate::store::all_private() { return request_context_get_global_context() }
    PRIVATE.lock().unwrap().as_ref().map(|c| c.0.clone())
}

fn start_private() {
    let mut context = PRIVATE.lock().unwrap();
    if context.is_some() || crate::store::all_private() { return }
    let settings = RequestContextSettings {
        // Hide My Location's US English reaches the Accept-Language header from the start (the rest follows live).
        accept_language_list: if hiding_location() { "en-US".into() } else { Default::default() },
        ..Default::default()
    };
    *context = request_context_create_context(Some(&settings), None).map(AnyThread);
    // Chromium keeps extensions out of it, the ad blocker too, until it's loaded again with leave to be there.
    if let Some(ubol) = crate::ext::installed().into_iter().find(|i| i.enabled && crate::ext::is_bundled(i)) {
        std::thread::spawn(move || if let Err(e) = crate::pipe::load(&ubol.dir) { eprintln!("no ad blocker in private windows: {e}") });
    }
}

/// The last private window has closed: what its pages kept goes.
pub fn end_private() {
    if PRIVATE.lock().unwrap().take().is_none() { return }
    crate::devices::forget_private();
    DOWNLOADS.lock().unwrap().retain(|d| !d.private || d.state == DlState::Going);
    apply_devices();
}

/// What Hide My Location tells a page's DevTools session, on or off. The overrides last for the page's life,
/// across its navigations.
fn cloak_messages(on: bool) -> [String; 3] {
    let msg = |id: u32, method: &str, params: &str| format!(r#"{{"id":{id},"method":"{method}","params":{params}}}"#);
    if on {
        [
            msg(9001, "Emulation.setTimezoneOverride", r#"{"timezoneId":"UTC"}"#),
            msg(9002, "Emulation.setLocaleOverride", r#"{"locale":"en-US"}"#),
            // No coordinates: the page is told its position is unavailable.
            msg(9003, "Emulation.setGeolocationOverride", "{}"),
        ]
    } else {
        [
            msg(9001, "Emulation.setTimezoneOverride", r#"{"timezoneId":""}"#),
            msg(9002, "Emulation.setLocaleOverride", "{}"),
            msg(9003, "Emulation.clearGeolocationOverride", "{}"),
        ]
    }
}

/// Sends them; on CEF's UI thread, the only one that may.
fn cloak(host: &BrowserHost, on: bool) {
    for m in cloak_messages(on) {
        host.send_dev_tools_message(Some(m.as_bytes()));
    }
}

/// Asks for a frame, from any thread.
pub fn wake_ui() { wake() }

// ---------------------------------------------------------------- presses in a page

/// Where the last press in a page was: its window and the place in screen pixels, until that window takes it.
static PRESS: Mutex<Option<(isize, i32, i32)>> = Mutex::new(None);

/// The top window a page's is in.
fn root_of(hwnd: HWND) -> HWND { unsafe { windows::Win32::UI::WindowsAndMessaging::GetAncestor(hwnd, windows::Win32::UI::WindowsAndMessaging::GA_ROOT) } }

/// A press in any page, seen by a mouse hook on CEF's UI thread: the pages are windows of their own, so a click in one
/// never reaches egui, and the menus and popovers floating over the page wouldn't know to close.
unsafe extern "system" fn page_mouse(code: i32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, GetClientRect, MOUSEHOOKSTRUCT, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_NCLBUTTONDOWN};
    // Not the right button: it opens the page's own menu, which closes the others itself, and a press counted with it
    // could close that menu as it opens.
    if code >= 0 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN) {
        let info = unsafe { &*(l.0 as *const MOUSEHOOKSTRUCT) };
        *PRESS.lock().unwrap() = Some((root_of(info.hwnd).0 as isize, info.pt.x, info.pt.y));
        wake();
    }
    // The pointer coming to (or leaving) the window's sides over a page: the shell, which hears nothing while it is
    // over a page, draws a frame to see whether the hidden sidebar should come out.
    if code >= 0 && w.0 as u32 == WM_MOUSEMOVE {
        static NEAR: AtomicBool = AtomicBool::new(false);
        let info = unsafe { &*(l.0 as *const MOUSEHOOKSTRUCT) };
        let parent = root_of(info.hwnd);
        let mut pt = info.pt;
        let mut rc = windows::Win32::Foundation::RECT::default();
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(parent, &mut pt);
            let _ = GetClientRect(parent, &mut rc);
        }
        // The top too, for the hidden top bar.
        let near = pt.x < 48 || pt.x > rc.right - 48 || pt.y < 24;
        if near || NEAR.load(Ordering::Relaxed) {
            NEAR.store(near, Ordering::Relaxed);
            wake();
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Once, on CEF's UI thread (where the pages' windows live).
fn hook_page_presses() {
    static HOOKED: AtomicBool = AtomicBool::new(false);
    if HOOKED.swap(true, Ordering::Relaxed) {
        return;
    }
    unsafe {
        let thread = windows::Win32::System::Threading::GetCurrentThreadId();
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowsHookExW(windows::Win32::UI::WindowsAndMessaging::WH_MOUSE, Some(page_mouse), None, thread);
    }
}

/// A press in one of window `parent`'s pages since the last frame, in its client pixels.
pub fn take_page_press(parent: isize) -> Option<(i32, i32)> {
    let mut press = PRESS.lock().unwrap();
    if press.is_none_or(|p| p.0 != parent) { return None }
    let (_, x, y) = press.take()?;
    let mut pt = windows::Win32::Foundation::POINT { x, y };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(HWND(parent as _), &mut pt);
    }
    Some((pt.x, pt.y))
}

// ---------------------------------------------------------------- snapshots

/// Snapshots asked for and not yet answered: the DevTools call's id, and where the picture goes.
static SNAPS: Mutex<Vec<(i32, std::path::PathBuf)>> = Mutex::new(Vec::new());
static NEXT_SNAP: AtomicI32 = AtomicI32::new(20000);
/// The id of the DevTools call asking a page for its target id.
const TARGET_INFO: i32 = 9100;
/// And `clear_site`'s.
const CLEAR_SITE: i32 = 9101;
/// And `act`'s.
const ACT: i32 = 9102;

/// The picture a DevTools screenshot answer carries: `{"data": base64}`.
fn snapshot_bytes(result: &[u8]) -> Option<Vec<u8>> {
    use base64::Engine as _;
    let v: serde_json::Value = serde_json::from_slice(result).ok()?;
    base64::engine::general_purpose::STANDARD.decode(v.get("data")?.as_str()?).ok()
}

fn wake() {
    if let Some(wake) = WAKE.get() {
        wake();
    }
}

fn push(event: Event) { push_to(0, event) }
pub fn say(parent: isize, event: Event) { push_to(parent, event) }
/// For the window `state`'s page is in.
fn push_from(state: &Shared, event: Event) { push_to(state.lock().unwrap().parent, event) }
fn push_to(parent: isize, event: Event) {
    EVENTS.lock().unwrap().push((parent, event));
    wake();
}

/// Whether a display adapter is AMD's (PCI vendor 1002), from Windows' list of them.
fn amd_gpu() -> bool {
    use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
    (0..32)
        .map_while(|i| {
            let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            unsafe { EnumDisplayDevicesW(windows::core::PCWSTR::null(), i, &mut d, 0) }.as_bool().then_some(d)
        })
        .any(|d| String::from_utf16_lossy(&d.DeviceID).to_uppercase().contains("VEN_1002"))
}

fn string(value: Option<&CefString>) -> String { value.map(|v| v.to_string()).unwrap_or_default() }
fn userfree(value: &CefStringUserfree) -> String { CefStringUtf16::from(value).to_string() }

/// Top of `main`: CEF's child processes are this executable again, and leave here. Then CEF starts.
/// `None` in the browser process when CEF could not start (no libcef beside the executable, or another copy
/// already running on the same profile).
pub fn boot(sandbox: *mut std::ffi::c_void) -> Option<()> {
    // The first launch only hands Chromium its DevTools pipe and waits, so it goes first: with libcef delay-loaded
    // (build.rs), that process never loads it. Not in CEF's helpers (this executable with a --type), nor in a private
    // window, which has no extensions to load.
    if !crate::store::private() && !std::env::args().any(|a| a.starts_with("--type=")) {
        crate::pipe::open();
    }
    let _ = cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
    let args = cef::args::Args::new();
    // A page's process reads these as frames start, and in the sandbox it can't open a file any more.
    if std::env::args().any(|a| a == "--type=renderer") {
        crate::store::hold(&["adblock/off", "adblock/off_sites", "adblock/engine_cosmetic.dat", "adblock/resources.json", STORE_IDS]);
    }
    let code = execute_process(Some(args.as_main_args()), Some(&mut HelperApp::new()), sandbox.cast());
    if code >= 0 {
        std::process::exit(code);
    }
    // There from the start, for a page's process to hold before the store is ever opened.
    let _ = std::fs::create_dir_all(crate::store::profile());
    let _ = std::fs::File::options().create(true).append(true).open(crate::store::profile().join(STORE_IDS));
    // A restart waits for the copy it replaces to be gone: while it runs, Chromium hands this launch to it.
    if let Some(pid) = std::env::args().find_map(|a| a.strip_prefix("--wait-pid=").and_then(|p| p.parse::<u32>().ok())) {
        use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                WaitForSingleObject(h, 15_000);
                let _ = windows::Win32::Foundation::CloseHandle(h);
            }
        }
    }
    // A private window keeps its data in memory (an empty cache path), in a folder of its own: two browsers can't
    // share one, and the main window may be running.
    let private = crate::store::private();
    if private {
        remove_when_gone(&private_dir());
    }
    STARTED.get_or_init(std::time::Instant::now);
    SANDBOXED.store(!sandbox.is_null(), Ordering::Relaxed);
    let root = if private { private_dir() } else { crate::store::profile() };
    let root = root.to_string_lossy();
    let settings = Settings {
        no_sandbox: sandbox.is_null() as i32,
        multi_threaded_message_loop: 1,
        root_cache_path: root.as_ref().into(),
        cache_path: if private { "".into() } else { root.as_ref().into() },
        // Hide My Location's US English reaches the Accept-Language header from the start (the rest follows live).
        accept_language_list: if private && hide_location_saved() { "en-US".into() } else { Default::default() },
        ..Default::default()
    };
    HIDE_LOCATION.store(hide_location_saved(), Ordering::Relaxed);
    // A private window loads them only when Settings › Extensions allows it.
    // A private window without its own extensions still blocks ads: the bundled uBO Lite comes along (ext.rs).
    BUNDLED_ONLY.store(private && !private_extensions_saved(), Ordering::Relaxed);
    let dirs = if bundled_only() {
        crate::ext::installed().into_iter().filter(|i| i.enabled && crate::ext::is_bundled(i)).map(|i| i.dir).collect()
    } else {
        crate::ext::enabled_dirs()
    };
    let extensions: Vec<String> = dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect();
    // The pages in WebView2 have them too (zgx-desktop's webview2.rs), by id and folder.
    let edge = crate::ext::installed().into_iter().filter(|i| dirs.contains(&i.dir)).map(|i| format!("{}={}", i.id, i.dir.display()));
    std::env::set_var("PERSEUS_EDGE_EXTENSIONS", edge.collect::<Vec<_>>().join("|"));
    let mut app = ShellApp::new(extensions);
    (initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), sandbox.cast()) == 1).then_some(())
}

static SANDBOXED: AtomicBool = AtomicBool::new(false);
static BUNDLED_ONLY: AtomicBool = AtomicBool::new(false);
/// A private window that Settings › Extensions keeps them out of: only the bundled uBO Lite loaded.
pub fn bundled_only() -> bool { BUNDLED_ONLY.load(Ordering::Relaxed) }

fn private_extensions_saved() -> bool { crate::store::load_settings().iter().any(|(k, v)| k == "private_extensions" && v == "1") }

fn hide_location_saved() -> bool { crate::store::load_settings().iter().any(|(k, v)| k == "hide_location" && v == "1") }

/// A private window's folder, removed once it closes.
pub fn private_dir() -> std::path::PathBuf { std::env::temp_dir().join(format!("Perseus Private {}", std::process::id())) }

/// Has a hidden PowerShell remove `dir` once this process has ended. Started before CEF: libcef keeps files there open
/// to the end, and a process started later would inherit those handles and hold the files itself.
fn remove_when_gone(dir: &std::path::Path) {
    use std::os::windows::process::CommandExt as _;
    let dir = dir.display().to_string().replace('\'', "''");
    let script = format!("Wait-Process -Id {}; for ($i = 0; $i -lt 30; $i++) {{ Remove-Item -LiteralPath '{dir}' -Recurse -Force -ErrorAction SilentlyContinue; if (-not (Test-Path -LiteralPath '{dir}')) {{ break }}; Start-Sleep 1 }}", std::process::id());
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn();
}

/// The installed extensions' ids, as JSON: written as a tab goes to the Web Store, for the store's page process.
const STORE_IDS: &str = "store_ids.json";

/// The renderer's popup browsers (`Web::open_fitted`).
static POPUPS: Mutex<std::collections::BTreeSet<i32>> = Mutex::new(std::collections::BTreeSet::new());
/// Chromium installs `chrome` after the context is made, so this waits for its `tabs` (a timer tick, before the
/// popup's own scripts run) and then says the popup is in no tab.
const EXT_SHIM: &str = include_str!("ext_bridge/shim.js");
const EXT_TABS: &str = include_str!("ext_bridge/tabs.js");
const POPUP_SCRIPT: &str = "(()=>{let n=0;const fix=()=>{const t=globalThis.chrome&&chrome.tabs;if(t){t.getCurrent=function(cb){if(cb){cb(undefined);return}return Promise.resolve(undefined)};return}if(++n<200)setTimeout(fix,0)};fix()})()";

wrap_render_process_handler! {
    struct StoreRenderer;

    impl RenderProcessHandler {
        fn on_browser_created(&self, browser: Option<&mut Browser>, extra_info: Option<&mut DictionaryValue>) {
            if let (Some(b), Some(d)) = (browser, extra_info) {
                if d.bool(Some(&"popup".into())) != 0 {
                    POPUPS.lock().unwrap().insert(b.identifier());
                }
            }
        }

        /// The Web Store's stand-in goes in as each of its pages' script context is made, before the store's own code
        /// keeps hold of Chromium's installer (put in at load end it came too late, and the store's button crashed).
        /// The ad blocker's part in a page goes in there too, before the page's scripts: uBO's scriptlets for the site,
        /// then the script that hides what's left of the ads.
        fn on_context_created(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            let (Some(frame), Some(context)) = (frame, context) else { return };
            let url = userfree(&frame.url());
            let top = _browser.as_ref().and_then(|b| b.main_frame()).map(|f| userfree(&f.url())).filter(|u| !u.is_empty()).unwrap_or_else(|| url.clone());
            // The process the frame is in, for its tab's memory (`Web::memory`).
            if let Some(mut m) = process_message_create(Some(&"pid".into())) {
                if let Some(l) = m.argument_list() { l.set_int(0, std::process::id() as i32); }
                frame.send_process_message(ProcessId::BROWSER, Some(&mut m));
            }
            if url.starts_with("chrome-extension://") && _browser.is_some_and(|b| POPUPS.lock().unwrap().contains(&b.identifier())) {
                // Chrome's popup isn't in a tab: extensions (Bitwarden) size themselves only when `tabs.getCurrent` says so.
                let (mut value, mut exception) = (None, None);
                context.eval(Some(&POPUP_SCRIPT.into()), Some(&"perseus:popup".into()), 1, Some(&mut value), Some(&mut exception));
            }
            if url.starts_with("chrome-extension://") && frame.is_main() != 0 {
                // An extension's page here is in no Chrome window: "the current window" failed, and Bitwarden's popup
                // stopped starting on it (a spinner for good). The bridge's script answers for one, before the page's own.
                let script = format!("(()=>{{let n=0;const go=()=>{{if(globalThis.chrome&&chrome.windows&&chrome.windows.create&&chrome.runtime&&chrome.runtime.getURL){{{EXT_TABS}\n{EXT_SHIM}}}else if(++n<200)setTimeout(go,0)}};go()}})()");
                let (mut value, mut exception) = (None, None);
                context.eval(Some(&script.as_str().into()), Some(&"perseus:bridge".into()), 1, Some(&mut value), Some(&mut exception));
            }
            if url.starts_with("http") {
                let (mut value, mut exception) = (None, None);
                context.eval(Some(&ACTIONS_HOOK.into()), Some(&"perseus:media".into()), 1, Some(&mut value), Some(&mut exception));
                // In frames too: a maker's page may have its configurator in one. The answer goes back to the frame named.
                let script = DEVICE_SCRIPT.replace("FRAME", &userfree(&frame.identifier()));
                let (mut value, mut exception) = (None, None);
                context.eval(Some(&script.as_str().into()), Some(&"perseus:devices".into()), 1, Some(&mut value), Some(&mut exception));
                tell(context, &["login", "signup"], LOGIN_SCRIPT);
                tell(context, &["form"], &crate::autofill::detect());
                if frame.is_main() != 0 {
                    // shortcut: a frame's own print() still does nothing, as only whole pages are made a PDF.
                    tell(context, &["print"], PRINT_SCRIPT);
                    let script = crate::mailcodes::FIELD_SCRIPT.replace("PREFIX", &CODE_PREFIX.escape_unicode().to_string());
                    let (mut value, mut exception) = (None, None);
                    context.eval(Some(&script.as_str().into()), Some(&"perseus:codes".into()), 1, Some(&mut value), Some(&mut exception));
                }
            }
            if let Some((scriptlets, page, exceptions)) = crate::blocker::frame_rules(&url, &top) {
                let (mut value, mut exception) = (None, None);
                if !scriptlets.is_empty() {
                    context.eval(Some(&scriptlets.as_str().into()), Some(&"perseus:scriptlets".into()), 1, Some(&mut value), Some(&mut exception));
                }
                let (mut cosmetic, mut exception) = (None, None);
                context.eval(Some(&crate::blocker::COSMETIC.into()), Some(&"perseus:cosmetic".into()), 1, Some(&mut cosmetic), Some(&mut exception));
                if let Some(cosmetic) = cosmetic.filter(|f| f.is_function() != 0) {
                    let names = v8_value_create_function(Some(&"names".into()), Some(&mut GenericNames::new(exceptions)));
                    let page = v8_value_create_string(Some(&page.as_str().into()));
                    cosmetic.execute_function_with_context(Some(context), None, Some(&[names, page]));
                }
            }
            if !url.starts_with("https://chromewebstore.google.com/") {
                return;
            }
            let ids = crate::store::held(STORE_IDS).and_then(|b| String::from_utf8(b).ok()).filter(|s| !s.is_empty());
            let script = STORE_SCRIPT.replace("__INSTALLED__", &ids.unwrap_or_else(|| "[]".into()));
            let (mut value, mut exception) = (None, None);
            context.eval(Some(&script.as_str().into()), Some(&"perseus:store".into()), 1, Some(&mut value), Some(&mut exception));
        }
    }
}

/// A form that takes an address or a card: a number of its own, which kind, its site and its frame.
#[derive(Clone, PartialEq, Debug)]
pub struct Form { pub n: u32, pub kind: String, pub origin: String, pub frame: String }

/// Runs `script`, a function, with one for each of `names` that sends it and what it's called with to the browser process. A page can't
/// reach it, and the browser process knows itself which frame a message is from.
fn tell(context: &mut V8Context, names: &[&str], script: &str) {
    let (mut run, mut exception) = (None, None);
    context.eval(Some(&script.into()), Some(&"perseus:tell".into()), 1, Some(&mut run), Some(&mut exception));
    let Some(run) = run.filter(|f| f.is_function() != 0) else { return };
    let told: Vec<_> = names.iter().map(|n| v8_value_create_function(Some(&(*n).into()), Some(&mut Tell::new()))).collect();
    run.execute_function_with_context(Some(context), None, Some(&told));
}
wrap_v8_handler! {
    struct Tell;

    impl V8Handler {
        fn execute(&self, name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, _retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> ::std::os::raw::c_int {
            let (Some(frame), Some(mut message)) = (v8_context_get_current_context().and_then(|c| c.frame()), process_message_create(name)) else { return 1 };
            if let Some(list) = message.argument_list() {
                for (i, v) in arguments.unwrap_or_default().iter().flatten().enumerate() {
                    if v.is_string() != 0 { list.set_string(i, Some(&userfree(&v.string_value()).as_str().into())); }
                }
            }
            frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
            1
        }
    }
}

// The cosmetic script's `names`: the generic rules' selectors for the class and id names a frame shows.
wrap_v8_handler! {
    struct GenericNames {
        exceptions: std::collections::HashSet<String>,
    }

    impl V8Handler {
        fn execute(&self, _name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> ::std::os::raw::c_int {
            let names = arguments.and_then(|a| a.first().cloned().flatten()).map(|v| userfree(&v.string_value())).unwrap_or_default();
            if let Some(r) = retval {
                *r = v8_value_create_string(Some(&crate::blocker::generic_selectors(&names, &self.exceptions).as_str().into()));
            }
            1
        }
    }
}

wrap_app! {
    struct HelperApp;

    impl App {
        fn render_process_handler(&self) -> Option<RenderProcessHandler> { Some(StoreRenderer::new()) }
    }
}

wrap_app! {
    struct ShellApp {
        extensions: Vec<String>,
    }

    impl App {
        /// Hands Chromium the installed extensions (it forgets them between runs), in the browser process only.
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let Some(line) = command_line else { return };
            if process_type.is_some_and(|k| !k.to_string().is_empty()) {
                return;
            }
            crate::pipe::add_switches(line);
            // For development: PERSEUS_DEBUG_PORT=9333 opens DevTools on that local port, to watch pages and extensions.
            if let Some(port) = std::env::var("PERSEUS_DEBUG_PORT").ok().filter(|p| p.parse::<u16>().is_ok()) {
                line.append_switch_with_value(Some(&"remote-debugging-port".into()), Some(&port.as_str().into()));
            }
            // Outside the sandbox (main.rs) CEF 158's GPU process dies at start with DirectComposition on AMD, 6 times, and
            // Chromium then renders everything on the CPU; so it's off there only. In it, it doesn't.
            // PERSEUS_DCOMP=1 keeps it on anyway.
            if !SANDBOXED.load(Ordering::Relaxed) && amd_gpu() && std::env::var_os("PERSEUS_DCOMP").is_none_or(|v| v != "1") {
                line.append_switch(Some(&"disable-direct-composition".into()));
            }
            let name: CefString = "disable-features".into();
            let mut off = CefString::from(&line.switch_value(Some(&name))).to_string();
            // Google's one-tap sign-in (FedCM) crashed the browser on a click: Chrome's dialog for it hangs off a
            // Chrome window these tabs don't have (the gpui build found the same; so does CEF 158 in the sandbox, as the
            // dialog opens). Sites fall back to their own sign-in.
            off = with_feature(&off, "FedCm");
            // Chromium's own move to https: where a site has none it cancels the load (-20) to show a warning these tabs
            // can't. guard.rs does it, with a warning of ours.
            for feature in ["HttpsUpgrades", "HttpsFirstBalancedMode", "HttpsFirstBalancedModeAutoEnable"] { off = with_feature(&off, feature); }
            // Settings › Performance › Instant back and forward, off.
            if saved_setting("instant_back") == "0" {
                off = with_feature(&off, "BackForwardCache");
            }
            if !self.extensions.is_empty() {
                line.append_switch_with_value(Some(&"load-extension".into()), Some(&self.extensions.join(",").as_str().into()));
                // Chromium 137 on turns `--load-extension` off unless this feature is.
                off = with_feature(&off, "DisableLoadExtensionCommandLineSwitch");
            }
            line.append_switch_with_value(Some(&name), Some(&off.as_str().into()));
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> { Some(ShellProcess::new()) }
    }
}

wrap_browser_process_handler! {
    struct ShellProcess;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) { crate::devices::apply() }

        /// The browser started again while running (another launch, or a restart that came too soon): Chromium hands
        /// us its command line and, left to its default, opens a Chrome window of its own. The window comes forward.
        fn on_already_running_app_relaunch(&self, command_line: Option<&mut CommandLine>, _current_directory: Option<&CefString>) -> ::std::os::raw::c_int {
            let mut list = CefStringList::default();
            if let Some(c) = command_line {
                c.arguments(Some(&mut list));
            }
            push(Event::Relaunched(crate::default_browser::links(strings(&list))));
            1
        }

        /// The client of a browser Chromium makes by itself, as an extension's `chrome.tabs.create` (a welcome page on
        /// install) or the store's install: without one it is a Chrome window. Its page becomes a tab instead.
        fn default_client(&self) -> Option<Client> { Some(StrayClient::new(StrayRequests::new())) }
    }
}

wrap_client! {
    struct StrayClient {
        requests: RequestHandler,
    }

    impl Client {
        fn request_handler(&self) -> Option<RequestHandler> { Some(self.requests.clone()) }
    }
}

wrap_request_handler! {
    struct StrayRequests {}

    impl RequestHandler {
        fn on_before_browse(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, _user_gesture: ::std::os::raw::c_int, _is_redirect: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            if !frame.is_some_and(|f| f.is_main() != 0) {
                return 0;
            }
            let url = request.map(|r| userfree(&r.url())).unwrap_or_default();
            // DevTools opens in a window of its own, as it should.
            if url.starts_with("devtools://") {
                return 0;
            }
            if stray_url_is_a_page(&url) && !startup_page_seen(&url) {
                push(Event::OpenTab(url));
            }
            if let Some(h) = browser.and_then(|b| b.host()) {
                h.close_browser(1);
            }
            1
        }
    }
}

/// Whether a page Chromium opened by itself is worth a tab: not its blank new tab.
static STARTED: OnceLock<std::time::Instant> = OnceLock::new();
/// Chromium forgets the extensions between runs (ext.rs), so each start tells them they were just installed, and
/// some (1Password) open their welcome page every time. A page an extension opens in the first seconds after start
/// opens the first time only: the next starts it's known (startup_pages.txt, its address without query or fragment).
fn startup_page_seen(url: &str) -> bool {
    if STARTED.get().is_none_or(|t| t.elapsed().as_secs() > 20) {
        return false;
    }
    let key = url.split(['?', '#']).next().unwrap_or(url);
    let known = crate::store::read_pref("startup_pages.txt");
    if known.lines().any(|l| l == key) {
        return true;
    }
    crate::store::write_pref("startup_pages.txt", &format!("{known}{key}\n"));
    false
}

fn stray_url_is_a_page(url: &str) -> bool { !(url.is_empty() || url.starts_with("chrome://newtab") || url.starts_with("chrome-search://") || url == "about:blank") }

/// A comma-separated feature list with one more on it, once: CEF puts features of its own in `disable-features`
/// (from 158, `AperitifHelpers`, without which no helper process starts), and they have to stay.
fn with_feature(already: &str, feature: &str) -> String {
    let mut features: Vec<&str> = already.split(',').map(str::trim).filter(|f| !f.is_empty()).collect();
    if !features.contains(&feature) {
        features.push(feature);
    }
    features.join(",")
}

// ---------------------------------------------------------------- downloads

#[derive(Clone, Debug, PartialEq)]
pub enum DlState {
    Going,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct Download {
    pub id: u32,
    pub name: String,
    pub path: String,
    pub received: u64,
    pub total: u64,
    pub state: DlState,
    /// Where it came from.
    pub url: String,
    /// From a private window: shown in those alone.
    pub private: bool,
    /// When it started, and when it ended (0 while it runs), in seconds since 1970.
    pub start: f64,
    pub end: f64,
    /// Bytes a second, as CEF last measured.
    pub speed: u64,
    pub paused: bool,
}

pub fn unix_now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// Pause, resume or cancel one under way.
pub fn download_op(id: u32, op: &str) {
    if let Some((_, cb)) = DL_CALLBACKS.lock().unwrap().iter().find(|(i, _)| *i == id) {
        match op {
            "pause" => cb.0.pause(),
            "resume" => cb.0.resume(),
            _ => cb.0.cancel(),
        }
    }
}

/// Takes one off the list (the file stays).
pub fn remove_download(id: u32) { DOWNLOADS.lock().unwrap().retain(|d| d.id != id) }

/// Takes every one that isn't running off the list (`downloads`' own).
pub fn clear_downloads() {
    let private = crate::store::private();
    DOWNLOADS.lock().unwrap().retain(|d| d.state == DlState::Going || d.private != private)
}

static DOWNLOADS: Mutex<Vec<Download>> = Mutex::new(Vec::new());
static DL_CALLBACKS: Mutex<Vec<(u32, AnyThread<DownloadItemCallback>)>> = Mutex::new(Vec::new());

/// This run's downloads, newest first: the private windows' in one, the others' in the rest.
pub fn downloads() -> Vec<Download> {
    let private = crate::store::private();
    DOWNLOADS.lock().unwrap().iter().rev().filter(|d| d.private == private).cloned().collect()
}

/// The downloads folder, `%USERPROFILE%\Downloads`.
/// Where downloads go: the folder Settings › General › Downloads picked (`download_dir`) while it's there, else Downloads.
pub fn download_dir() -> std::path::PathBuf {
    let picked = saved_setting("download_dir");
    if !picked.is_empty() && std::path::Path::new(&picked).is_dir() {
        return picked.into();
    }
    std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_default().join("Downloads")
}
/// Settings › Appearance › Zoom (a percent) as CEF's zoom level (1.2 to the level is the scale).
fn default_zoom() -> f64 {
    let pct: f64 = saved_setting("zoom").parse().unwrap_or(100.0);
    if (pct - 100.0).abs() < 0.5 { 0.0 } else { (pct / 100.0).ln() / 1.2f64.ln() }
}

fn saved_setting(key: &str) -> String { crate::store::load_settings().into_iter().find(|(k, _)| k == key).map(|(_, v)| v).unwrap_or_default() }

/// `name` in `dir`, numbered " (2)", " (3)"… past files already there.
fn unique_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let name = if name.trim().is_empty() { "download" } else { name };
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    let mut path = dir.join(name);
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    path
}

// ---------------------------------------------------------------- permissions

enum Answer {
    /// With the site and what it asked for that is kept (permits.rs).
    Media(MediaAccessCallback, u32, String, Vec<&'static str>),
    Prompt(PermissionPromptCallback, String, Vec<&'static str>),
    /// The frame that asked for a device, its page's origin (Chromium lets devices through by it), the ask, and what fits it (none to pick: the answer is none).
    Device(Frame, String, crate::devices::Ask, Vec<crate::devices::Device>),
    /// The link another app opens (apps.rs).
    App(String),
}
static PENDING: Mutex<Vec<(u64, AnyThread<Answer>)>> = Mutex::new(Vec::new());
static NEXT_TICKET: AtomicU64 = AtomicU64::new(1);

/// The device picked, the `at`th of those a [`Event::Permission`] named: the list to save in `device_sites`, if any.
pub fn pick_device(ticket: u64, at: usize) -> Option<String> {
    let mut pending = PENDING.lock().unwrap();
    let i = pending.iter().position(|(t, _)| *t == ticket)?;
    let Answer::Device(frame, origin, ask, devices) = pending.remove(i).1.0 else { return None };
    let Some(d) = devices.get(at) else { answer_device(frame, &ask.id, None); return None };
    let list = crate::devices::allow(&origin, &ask.api, d);
    if let Some(l) = &list { crate::zgx_host::save_setting("device_sites", l) }
    answer_device(frame, &ask.id, Some((d.vid, d.pid)));
    list
}

/// Tells a page the device it asked for, once Chromium lets it through.
fn answer_device(frame: Frame, id: &str, ids: Option<(u16, u16)>) {
    let script = format!("__perseusDevice({}, {})", serde_json::Value::from(id), ids.map_or("null".into(), |(v, p)| format!("[{v},{p}]")));
    post_task(ThreadId::UI, Some(&mut AnswerDevice::new(Some(AnyThread(frame)), script)));
}

/// `device_sites` changed in Settings: Chromium is told.
pub fn apply_devices() { post_task(ThreadId::UI, Some(&mut AnswerDevice::new(None, String::new()))); }

wrap_task! {
    struct AnswerDevice {
        frame: Option<AnyThread<Frame>>,
        script: String,
    }

    impl Task {
        fn execute(&self) {
            crate::devices::apply();
            if let Some(AnyThread(f)) = &self.frame {
                f.execute_java_script(Some(&self.script.as_str().into()), None, 0);
            }
        }
    }
}

/// Answers a [`Event::Permission`], and keeps the answer for its site: which one, if it kept any.
pub fn answer_permission(ticket: u64, allow: bool) -> Option<String> {
    let mut pending = PENDING.lock().unwrap();
    let at = pending.iter().position(|(t, _)| *t == ticket)?;
    let (_, answer) = pending.remove(at);
    let (origin, kinds) = match answer.0 {
        Answer::Media(cb, wanted, origin, kinds) => { cb.cont(if allow { wanted } else { 0 }); (origin, kinds) }
        Answer::Prompt(cb, origin, kinds) => { cb.cont(if allow { PermissionRequestResult::ACCEPT } else { PermissionRequestResult::DENY }); (origin, kinds) }
        Answer::Device(frame, _, ask, _) => { answer_device(frame, &ask.id, None); return None }
        Answer::App(url) => { if allow { crate::apps::open(url) } return None }
    };
    if kinds.is_empty() || origin.is_empty() { return None }
    crate::permits::run(crate::store::private(), kinds.iter().map(|k| (origin.clone(), k.to_string(), Some(allow))).collect(), vec![]);
    Some(origin)
}

fn ask(state: &Shared, origin: Option<&CefString>, what: String, answer: Answer) {
    let devices = if let Answer::Device(.., found) = &answer { found.iter().map(|d| d.name.clone()).collect() } else { vec![] };
    let ticket = NEXT_TICKET.fetch_add(1, Ordering::Relaxed);
    PENDING.lock().unwrap().push((ticket, AnyThread(answer)));
    push_from(state, Event::Permission { ticket, origin: string(origin), what, devices });
}

/// Whether `url`, asked for by the page at `by`, is another app's: the person is asked to open it there.
fn app_link(state: &Shared, url: &str, by: &str, clicked: bool) -> bool {
    let Some(app) = crate::apps::opens(url) else { return false };
    {
        let mut s = state.lock().unwrap();
        if s.asked_app && !clicked { return true }
        s.asked_app = true;
    }
    let site = origin_of(by).map_or_else(|| by.to_string(), |(o, _)| o);
    ask(state, Some(&site.as_str().into()), format!("open {app}"), Answer::App(url.to_string()));
    true
}

/// What a permission prompt's bits ask for, in words (cef_permission_request_types_t).
fn prompt_words(bits: u32) -> String {
    let names = [(4, "use your camera"), (4096, "use your microphone"), (256, "know your location"), (32768, "show notifications"), (16, "read the clipboard"), (8192, "use MIDI devices"), (16384, "download several files"), (131072, "lock your pointer"), (8388608, "place windows on your screens"), (33554432 | 67108864, "reach devices on your network"), (134217728, "reach apps on this computer")];
    let words: Vec<&str> = names.iter().filter(|(b, _)| bits & b != 0).map(|(_, w)| *w).collect();
    if words.is_empty() { "use a device".into() } else { words.join(" and ") }
}

// ---------------------------------------------------------------- the pages

#[derive(PartialEq)]
struct Placed {
    rect: RECT,
    /// Cut-outs in the window's own pixels, each with its corner radius.
    cuts: Vec<(RECT, i32)>,
    radius: i32,
    round_top: bool,
}

pub struct Page {
    state: Shared,
    /// Shown by WebView2 (ui/edge.luau) rather than a CEF browser: `state` is what the interface reports of it.
    edge: bool,
    /// What the window was last given: shown rect, cut-outs and rounding, or hidden.
    placed: Option<Placed>,
}

fn client(state: &Shared) -> Client {
    PageClient::new(
        state.clone(),
        PageDisplay::new(state.clone()),
        PageLoad::new(state.clone()),
        PageLife::new(state.clone()),
        PageKeys::new(state.clone()),
        PageMenuHandler::new(state.clone()),
        PageDownloads::new(state.clone()),
        PagePermissions::new(state.clone()),
        PageFind::new(state.clone()),
        PageFocus::new(state.clone()),
        PageRequests::new(BlockRequests::new(), state.clone()),
    )
}

wrap_request_handler! {
    struct PageRequests {
        block: ResourceRequestHandler,
        state: Shared,
    }

    impl RequestHandler {
        /// Another app's link (apps.rs) is asked about, and the page stays; a frame in it needs a click to be heard.
        /// A DRM site (drm.rs) goes to WebView2: CEF's page stays put, and its tab reopens the site there.
        fn on_before_browse(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, user_gesture: ::std::os::raw::c_int, is_redirect: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            let Some(frame) = frame else { return 0 };
            let main = frame.is_main() != 0;
            let url = request.map(|r| userfree(&r.url())).unwrap_or_default();
            // shortcut: in split view the page just stays, with no warning drawn; needs broken.luau in each half.
            if crate::guard::dangerous(&url) {
                if main {
                    let mut s = self.state.lock().unwrap();
                    // A tab opened on it has no page to go back to: it is this address.
                    if matches!(userfree(&frame.url()).as_str(), "" | "about:blank") { s.url = url.clone() }
                    (s.broke, s.stopped, s.loading) = (DANGEROUS, url, false);
                    drop(s);
                    wake();
                }
                return 1;
            }
            if main && is_redirect == 0 { self.state.lock().unwrap().upgraded = None }
            if main && url.starts_with("https://chromewebstore.google.com/") {
                let ids: Vec<String> = crate::ext::installed().into_iter().map(|i| i.id).collect();
                let _ = std::fs::write(crate::store::profile().join(STORE_IDS), serde_json::json!(ids).to_string());
            }
            if main || user_gesture != 0 {
                let shown = userfree(&frame.url());
                let by = if main && (is_redirect != 0 || origin_of(&shown).is_none()) { self.state.lock().unwrap().going.clone() } else { shown };
                if app_link(&self.state, &url, &by, user_gesture != 0) { return 1 }
            }
            if main && origin_of(&url).is_some() { self.state.lock().unwrap().going = url.clone() }
            if !main || self.state.lock().unwrap().fit {
                return 0;
            }
            if !crate::drm::wants_edge(&url) {
                return 0;
            }
            push_from(&self.state, Event::SwitchEngine(self.state.clone(), url));
            1
        }

        /// A middle click or Ctrl+click on a link: a new tab, behind this one or (with Shift) in front, as Chrome does.
        fn on_open_urlfrom_tab(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, target_url: Option<&CefString>, target_disposition: WindowOpenDisposition, user_gesture: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            let url = string(target_url);
            if url.is_empty() {
                return 0;
            }
            if user_gesture != 0 && app_link(&self.state, &url, &frame.map(|f| userfree(&f.url())).unwrap_or_default(), true) {
                return 1;
            }
            if target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB {
                push_from(&self.state, Event::OpenTabBehind(url));
            } else if target_disposition == WindowOpenDisposition::NEW_FOREGROUND_TAB || target_disposition == WindowOpenDisposition::NEW_WINDOW {
                push_from(&self.state, Event::OpenTab(url));
            } else {
                return 0;
            }
            1
        }

        /// The page's process died (a crash, no memory left): the shell says so over it (ui/broken.luau).
        fn on_render_process_terminated(&self, _browser: Option<&mut Browser>, _status: TerminationStatus, error_code: ::std::os::raw::c_int, _error_string: Option<&CefString>) {
            eprintln!("a page's process ended: {error_code}");
            let mut s = self.state.lock().unwrap();
            (s.broke, s.loading) = (CRASHED, false);
            drop(s);
            wake();
        }

        fn resource_request_handler(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _request: Option<&mut Request>, is_navigation: ::std::os::raw::c_int, is_download: ::std::os::raw::c_int, _request_initiator: Option<&CefString>, _disable_default_handling: Option<&mut ::std::os::raw::c_int>) -> Option<ResourceRequestHandler> {
            if is_navigation != 0 || is_download != 0 { return Some(SecureNavigation::new(self.state.clone())) }
            Some(self.block.clone())
        }
    }
}

wrap_resource_request_handler! {
    struct SecureNavigation {
        state: Shared,
    }

    impl ResourceRequestHandler {
        /// A page's address goes as https (on CEF's IO thread): changing it here is a redirect to Chromium, a server's
        /// redirect back to http included. A form being sent keeps its address, as a redirect would lose what's in it.
        fn on_before_resource_load(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, _callback: Option<&mut Callback>) -> ReturnValue {
            let Some(request) = request.filter(|r| r.resource_type() == ResourceType::MAIN_FRAME && userfree(&r.method()) != "POST") else { return ReturnValue::CONTINUE };
            let url = userfree(&request.url());
            if let Some(https) = crate::guard::upgrade(&url) {
                self.state.lock().unwrap().upgraded = Some(url);
                request.set_url(Some(&https.as_str().into()));
            }
            ReturnValue::CONTINUE
        }
    }
}

wrap_resource_request_handler! {
    struct BlockRequests {}

    impl ResourceRequestHandler {
        /// The ad blocker's say on each of a page's requests (on CEF's IO thread).
        fn on_before_resource_load(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, _callback: Option<&mut Callback>) -> ReturnValue {
            let Some(request) = request else { return ReturnValue::CONTINUE };
            let kind = match request.resource_type() {
                ResourceType::MAIN_FRAME => return ReturnValue::CONTINUE,
                ResourceType::SUB_FRAME => "sub_frame",
                ResourceType::STYLESHEET => "stylesheet",
                ResourceType::SCRIPT => "script",
                ResourceType::IMAGE | ResourceType::FAVICON => "image",
                ResourceType::FONT_RESOURCE => "font",
                ResourceType::OBJECT | ResourceType::PLUGIN_RESOURCE => "object",
                ResourceType::MEDIA => "media",
                ResourceType::XHR => "xmlhttprequest",
                ResourceType::PING => "ping",
                ResourceType::CSP_REPORT => "csp_report",
                _ => "other",
            };
            if _browser.and_then(|b| b.main_frame()).is_some_and(|f| crate::blocker::off_for(&userfree(&f.url()))) {
                return ReturnValue::CONTINUE;
            }
            let source = frame.map(|f| userfree(&f.url())).filter(|u| !u.is_empty()).unwrap_or_else(|| userfree(&request.referrer_url()));
            if crate::blocker::should_block(&userfree(&request.url()), &source, kind) { ReturnValue::CANCEL } else { ReturnValue::CONTINUE }
        }
    }
}

/// Where the last page was shown (left, top, width, height in pixels): new pages start there, at that size.
static PAGE_BOUNDS: Mutex<(i32, i32, i32, i32)> = Mutex::new((0, 0, 0, 0));

/// A new page's window: hidden until `Web::layout` places it, at the size pages have, so it loads at its own size;
/// made at 0×0 and sized after, a site (X) laid itself out twice and the window seemed to resize as it opened.
fn child_of(parent: isize) -> WindowInfo {
    let (x, y, width, height) = *PAGE_BOUNDS.lock().unwrap();
    let mut info = WindowInfo { runtime_style: RuntimeStyle::ALLOY, ..Default::default() }
        .set_as_child(cef::sys::HWND(parent as _), &cef::Rect { x, y, width, height });
    info.style &= !0x1000_0000; // WS_VISIBLE
    info
}

pub struct Web {
    parent: HWND,
    pages: HashMap<u32, Page>,
    /// Whether egui had the keyboard last frame.
    shell_typing: bool,
    /// Tabs muted: their page starts muted each time it opens (a sleeping or restored tab's too).
    muted: std::collections::HashSet<u32>,
    private: bool,
    /// What its WebView2 pages are to do, until the host takes it.
    told: std::cell::RefCell<Vec<EdgeCommand>>,
}

impl Web {

    /// For a host other than egui (the zgx shell): `wake` asks its window for a frame.
    pub fn with_wake(wake: Box<dyn Fn() + Send + Sync>, parent: Option<isize>, private: bool) -> Web {
        let _ = WAKE.set(wake);
        if private { start_private() }
        Web { parent: HWND(parent.unwrap_or(0) as _), pages: HashMap::new(), shell_typing: false, muted: Default::default(), private, told: Default::default() }
    }

    fn edge(&self, id: u32, command: &'static str, arg: impl Into<String>) {
        self.told.borrow_mut().push((id, command, arg.into()));
        wake();
    }
    /// WebView2's own mute for tab `id`: zgx-desktop's webview2.rs takes this script as `SetIsMuted`, not as script.
    fn edge_mute(&self, id: u32, muted: bool) { self.edge(id, "run", format!("/*zgx:mute*/{muted}")) }
    pub fn edge_commands(&self) -> Vec<EdgeCommand> { std::mem::take(&mut *self.told.borrow_mut()) }

    /// Lets tab `id`'s page go to another window's (`take_in`), as it is. None for one that can't: WebView2's, or one
    /// still being made; it's closed, and its tab opens it again there.
    pub fn give(&mut self, id: u32) -> Option<Page> {
        let made = self.pages.get(&id).is_some_and(|p| !p.edge && p.state.lock().unwrap().browser.is_some());
        if !made {
            self.close(id);
            return None;
        }
        self.pages.remove(&id)
    }

    pub fn take_in(&mut self, id: u32, page: Page) {
        let hwnd = page.state.lock().unwrap().browser.as_ref().and_then(|b| b.0.host()).map(|h| HWND(h.window_handle().0 as _));
        page.state.lock().unwrap().parent = self.parent.0 as isize;
        if let Some(h) = hwnd {
            unsafe {
                // Out of sight until it's placed here.
                let _ = ShowWindow(h, SW_HIDE);
                let _ = SetParent(h, Some(self.parent));
            }
        }
        self.pages.insert(id, Page { placed: None, ..page });
    }

    /// Shows `url` in tab `id`, making its browser if it has none.
    pub fn open(&mut self, id: u32, url: &str) { self.open_with(id, url, false) }

    /// `url` in a page that sizes itself to its content (an extension's popup), between 120×60 and 800×600.
    pub fn open_fitted(&mut self, id: u32, url: &str) { self.open_with(id, url, true) }

    fn open_with(&mut self, id: u32, url: &str, fit: bool) {
        let on_edge = !fit && crate::drm::wants_edge(url);
        // Going to the other engine's site: this one's page goes, the other's comes. Its history can't follow, so
        // the new page remembers the address it left: for Back (`came_from`), or for Forward when Back brought it.
        let (mut came_from, mut forward_to) = (None, None);
        if let Some(p) = self.pages.get(&id).filter(|p| p.edge != on_edge) {
            let s = p.state.lock().unwrap();
            let left = (!s.url.is_empty()).then(|| s.url.clone());
            if s.leaving_back { forward_to = left } else { came_from = left }
            drop(s);
            self.close(id);
        }
        let (back, forward) = (came_from.is_some(), forward_to.is_some());
        if on_edge {
            match self.pages.get(&id) {
                Some(_) => self.edge(id, "load", url),
                None => {
                    let state: Shared = Arc::new(Mutex::new(PageState { url: url.into(), parent: self.parent.0 as isize, private: self.private, loading: true, came_from, back, forward_to, forward, ..Default::default() }));
                    self.pages.insert(id, Page { state, placed: None, edge: true });
                    self.edge(id, "open", url);
                    if self.muted.contains(&id) { self.edge_mute(id, true) }
                }
            }
            return;
        }
        if let Some(page) = self.pages.get(&id) {
            if let Some(frame) = self.browser(page).and_then(|b| b.main_frame()) {
                frame.load_url(Some(&url.into()));
            }
            return;
        }
        let state: Shared = Arc::new(Mutex::new(PageState { url: url.into(), parent: self.parent.0 as isize, private: self.private, loading: true, fit, muted: self.muted.contains(&id), came_from, back, forward_to, forward, ..Default::default() }));
        let settings = BrowserSettings { background_color: 0xFF_FF_FF_FF, ..Default::default() };
        // A popup is told so in its renderer (`POPUPS`), where it is shown as Chrome shows one.
        let mut extra = fit.then(dictionary_value_create).flatten();
        if let Some(d) = &extra {
            d.set_bool(Some(&"popup".into()), 1);
        }
        browser_host_create_browser(Some(&child_of(self.parent.0 as isize)), Some(&mut client(&state)), Some(&url.into()), Some(&settings), extra.as_mut(), context(self.private).as_mut());
        self.pages.insert(id, Page { state, placed: None, edge: false });
    }

    /// Gives tab `id` the browser CEF made for a page's popup.
    pub fn adopt(&mut self, id: u32, state: Shared) { self.pages.insert(id, Page { state, placed: None, edge: false }); }

    fn browser(&self, page: &Page) -> Option<Browser> { page.state.lock().unwrap().browser.as_ref().map(|b| b.0.clone()) }

    fn with(&self, id: u32, f: impl FnOnce(&Browser)) {
        if let Some(b) = self.pages.get(&id).and_then(|p| self.browser(p)) {
            f(&b);
        }
    }

    fn host(&self, id: u32, f: impl FnOnce(&BrowserHost)) { self.with(id, |b| if let Some(h) = b.host() { f(&h) }) }

    /// Takes a picture of tab `id`'s page as it shows (DevTools' screenshot, a JPEG) and keeps it at `path`.
    pub fn snapshot(&self, id: u32, path: std::path::PathBuf) { self.shoot(id, path, r#"{"format":"jpeg","quality":70}"#) }

    /// The same at full quality, a PNG: the screenshot a person takes.
    pub fn capture(&self, id: u32, path: std::path::PathBuf) { self.shoot(id, path, r#"{"format":"png"}"#) }

    fn shoot(&self, id: u32, path: std::path::PathBuf, params: &str) {
        let Some(b) = self.pages.get(&id).and_then(|p| self.browser(p)) else { return };
        let mid = NEXT_SNAP.fetch_add(1, Ordering::Relaxed);
        SNAPS.lock().unwrap().push((mid, path));
        let json = format!(r#"{{"id":{mid},"method":"Page.captureScreenshot","params":{params}}}"#);
        post_task(ThreadId::UI, Some(&mut SendDevTools::new(AnyThread(b), json)));
    }

    /// Turns Hide My Location on or off for the pages to come, and in every open one of a private window.
    pub fn set_hide_location(&self, on: bool) {
        HIDE_LOCATION.store(on, Ordering::Relaxed);
        if !self.private { return }
        for p in self.pages.values() {
            if let Some(b) = self.browser(p) {
                post_task(ThreadId::UI, Some(&mut Cloak::new(AnyThread(b), on)));
            }
        }
    }

    pub fn back(&self, id: u32) {
        // No history of this engine's own: back to the other's page it came from (`came_from`).
        if let Some(p) = self.pages.get(&id) {
            let mut s = p.state.lock().unwrap();
            if let Some(url) = s.came_from.clone().filter(|_| !s.own_back) {
                s.leaving_back = true;
                drop(s);
                return push_from(&p.state, Event::SwitchEngine(p.state.clone(), url));
            }
        }
        if self.on_edge(id) { self.edge(id, "back", "") } else { self.with(id, |b| b.go_back()) }
    }
    pub fn forward(&self, id: u32) {
        // No history of this engine's own: forward to the other's page Back left (`forward_to`).
        if let Some(p) = self.pages.get(&id) {
            let s = p.state.lock().unwrap();
            if let Some(url) = s.forward_to.clone().filter(|_| !s.own_forward) {
                drop(s);
                return push_from(&p.state, Event::SwitchEngine(p.state.clone(), url));
            }
        }
        if self.on_edge(id) { self.edge(id, "forward", "") } else { self.with(id, |b| b.go_forward()) }
    }
    pub fn reload(&self, id: u32) { if self.on_edge(id) { self.edge(id, "reload", "") } else { self.with(id, |b| b.reload()) } }
    /// "Open anyway" on a warning (guard.rs): the site is let through and opened.
    pub fn proceed(&mut self, id: u32) {
        let Some((why, url)) = self.read(id, |s| (s.broke, s.stopped.clone())).filter(|(why, _)| [INSECURE, DANGEROUS].contains(why)) else { return };
        crate::guard::allow(why, &url);
        self.open(id, &url);
    }
    /// "Go back" on a warning that stopped the page from leaving: it's still there, and shows again.
    pub fn leave(&self, id: u32) {
        if let Some(p) = self.pages.get(&id) { p.state.lock().unwrap().broke = 0 }
        wake();
    }
    pub fn stop(&self, id: u32) { if self.on_edge(id) { self.edge(id, "stop", "") } else { self.with(id, |b| b.stop_load()) } }

    /// Whether tab `id` is shown by WebView2.
    pub fn on_edge(&self, id: u32) -> bool { self.pages.get(&id).is_some_and(|p| p.edge) }

    /// What ui/edge.luau saw of tab `id`'s WebView2 page (`url`, `title`, `loading`, `back`, `forward`). Its own
    /// navigations keep it in WebView2, off the DRM sites too: a sign-in's redirects (accounts.spotify.com,
    /// amazon.com/ap/signin) would land in CEF, signed in there and not here. Typing an address moves it (`open`).
    pub fn edge_report(&mut self, id: u32, report: &serde_json::Value) {
        let Some(page) = self.pages.get(&id).filter(|p| p.edge) else { return };
        let mut s = page.state.lock().unwrap();
        let text = |k: &str| report.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let flag = |k: &str| report.get(k).and_then(|v| v.as_bool());
        if let Some(t) = text("title") { s.title = t }
        if let Some(b) = flag("loading") { s.loading = b }
        if let Some(b) = flag("back") { s.own_back = b; s.back = b || s.came_from.is_some() }
        // What MEDIA_SCRIPT said there (its console line, which ui/edge.luau forwards): the player and the tab's sound.
        if let Some(media) = text("console").as_deref().and_then(parse_media) { s.media = media }
        if let Some(b) = flag("forward") { s.own_forward = b; s.forward = b || s.forward_to.is_some() }
        if let Some(url) = text("url").filter(|u| u.starts_with("http")) { (s.secure, s.url) = (url.starts_with("https://"), url) }
    }
    pub fn print(&self, id: u32) {
        let Some((owner, title)) = self.pages.get(&id).map(|p| { let s = p.state.lock().unwrap(); (s.parent, s.title.clone()) }) else { return };
        self.host(id, |h| crate::print::page(h.clone(), owner, title))
    }
    pub fn download(&self, id: u32, url: &str) { self.host(id, |h| h.start_download(Some(&url.into()))) }
    /// DevTools, open on the element at `x, y` (page points).
    pub fn inspect(&self, id: u32, x: i32, y: i32) { self.host(id, |h| h.show_dev_tools(Some(&WindowInfo::default()), None, None, Some(&Point { x, y }))) }
    /// Copies the picture at `src`: fetched by the page's browser (its cookies, its cache) and put on the clipboard
    /// here. Asked of the page itself, the clipboard refused: the page isn't focused while the shell's menu is.
    pub fn copy_image(&self, id: u32, src: &str) {
        self.host(id, |h| h.download_image(Some(&src.into()), 0, 0, 0, Some(&mut ImageCopy::new())));
    }
    /// Runs `js` in tab `id`'s page.
    /// Runs `js` as if the person had just pressed something in the page: what Chromium keeps for that (the translator's
    /// download) works, and the page's content security policy doesn't apply.
    pub fn act(&self, id: u32, js: &str) {
        let Some(b) = self.pages.get(&id).and_then(|p| self.browser(p)) else { return };
        let json = serde_json::json!({"id": ACT, "method": "Runtime.evaluate", "params": {"expression": js, "userGesture": true}}).to_string();
        post_task(ThreadId::UI, Some(&mut SendDevTools::new(AnyThread(b), json)));
    }

    pub fn run_js(&self, id: u32, js: &str) { self.with(id, |b| if let Some(f) = b.main_frame() { f.execute_java_script(Some(&js.into()), None, 0) }) }

    /// Fills a saved sign-in into tab `id`'s page, in the frames of its own site: the account into the field before its password field (or the one
    /// named for an account, on a page that asks for it alone), as if typed.
    pub fn fill_login(&self, id: u32, login: &crate::passwords::Login) {
        let js = format!(r#"(() => {{
if (location.origin !== {}) return;
const u = {}, p = {}, shown = (i) => i.getClientRects().length > 0;
const set = (el, v) => {{ Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v); el.dispatchEvent(new Event('input', {{ bubbles: true }})); el.dispatchEvent(new Event('change', {{ bubbles: true }})); }};
const pw = [...document.querySelectorAll('input[type=password]')].find(shown);
const texts = [...document.querySelectorAll('input')].filter((i) => /^(text|email|tel)$/.test(i.type) && shown(i) && !i.readOnly);
const acct = pw ? texts.filter((i) => i.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING).pop() : texts.find((i) => i.type === 'email' || /user|mail|login|account|ident/i.test(i.name + ' ' + i.id + ' ' + i.autocomplete));
if (acct && u) set(acct, u);
if (pw) set(pw, p);
(pw || acct) && (pw || acct).focus();
}})()"#, serde_json::json!(login.origin), serde_json::json!(login.user), serde_json::json!(login.pass));
        self.with(id, |b| {
            let mut ids = CefStringList::default();
            b.frame_identifiers(Some(&mut ids));
            for f in strings(&ids).iter().filter_map(|i| b.frame_by_identifier(Some(&i.as_str().into()))) {
                if crate::passwords::origin(&userfree(&f.url())).as_ref() == Some(&login.origin) { f.execute_java_script(Some(&js.as_str().into()), None, 0) }
            }
        });
    }

    /// Fills a password just made into the empty new-password fields of tab `id`'s page, and says it back (LOGIN_SCRIPT).
    pub fn fill_new_password(&self, id: u32, pass: &str) {
        let js = format!(r#"(() => {{
const shown = (i) => i.getClientRects().length > 0, all = [...document.querySelectorAll('input[type=password]')].filter(shown);
const fresh = all.filter((i) => i.autocomplete === 'new-password'), into = fresh.length ? fresh : all.filter((i) => i.autocomplete !== 'current-password' && !i.value);
for (const el of into) {{ Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, {}); el.dispatchEvent(new Event('input', {{ bubbles: true }})); el.dispatchEvent(new Event('change', {{ bubbles: true }})); }}
if (into[0]) into[0].dispatchEvent(new CustomEvent('perseus-made', {{ bubbles: true }}));
}})()"#, serde_json::json!(pass));
        self.with(id, |b| if let Some(f) = b.focused_frame().or_else(|| b.main_frame()) { f.execute_java_script(Some(&js.as_str().into()), None, 0) });
    }

    /// The memory each open tab's processes hold, in bytes. A process several tabs share is split between them.
    /// shortcut: a process it left but that lives on for other tabs still counts for it; needs Chromium's own list.
    pub fn memory(&self) -> Vec<(u32, u64)> {
        let mut users: HashMap<u32, u64> = HashMap::new();
        let tabs: Vec<(u32, Vec<u32>)> = self.pages.iter().map(|(id, p)| {
            let mut s = p.state.lock().unwrap();
            s.pids.retain(|pid| crate::telemetry::process_memory(*pid) > 0);
            (*id, s.pids.clone())
        }).collect();
        for pid in tabs.iter().flat_map(|t| &t.1) { *users.entry(*pid).or_default() += 1 }
        tabs.into_iter().map(|(id, pids)| (id, pids.iter().map(|p| crate::telemetry::process_memory(*p) / users[p]).sum())).collect()
    }

    /// The form in tab `id`'s page that takes an address or a card.
    pub fn form(&self, id: u32) -> Option<Form> { self.pages.get(&id).and_then(|p| p.state.lock().unwrap().form.clone()) }
    /// Fills `entry` into `form`, in the frame it was in, while that's still a page of the same site.
    pub fn fill_form(&self, id: u32, form: &Form, entry: &serde_json::Map<String, serde_json::Value>) {
        self.with(id, |b| if let Some(f) = b.frame_by_identifier(Some(&form.frame.as_str().into())) {
            if crate::passwords::origin(&userfree(&f.url())).as_ref() == Some(&form.origin) {
                f.execute_java_script(Some(&crate::autofill::fill(&form.origin, entry).as_str().into()), None, 0)
            }
        });
    }

    /// Which sign-up form tab `id`'s page has (`PageState::signup`).
    pub fn signup(&self, id: u32) -> u32 { self.pages.get(&id).map(|p| p.state.lock().unwrap().signup).unwrap_or(0) }

    /// The origins of the frames in tab `id`'s page.
    pub fn frames(&self, id: u32) -> Vec<String> { self.pages.get(&id).map(|p| p.state.lock().unwrap().frames.clone()).unwrap_or_default() }

    pub fn devtools(&self, id: u32) { self.host(id, |h| h.show_dev_tools(Some(&WindowInfo::default()), None, None, None)) }

    /// Mutes tab `id`'s sound, or lets it be heard again.
    pub fn set_muted(&mut self, id: u32, muted: bool) {
        if muted { self.muted.insert(id); } else { self.muted.remove(&id); }
        if let Some(p) = self.pages.get(&id) {
            p.state.lock().unwrap().muted = muted;
        }
        if self.on_edge(id) { self.edge_mute(id, muted) }
        self.host(id, |h| h.set_audio_muted(muted as i32))
    }

    /// Tells tab `id`'s media to `toggle`, go to `prev` or `next`, or `seek` to `at` seconds (`MEDIA_SCRIPT`).
    pub fn media(&self, id: u32, command: &str, at: f32) {
        let js = format!("window.__perseusMediaDo && window.__perseusMediaDo({}, {at})", serde_json::to_string(command).unwrap_or_default());
        if self.on_edge(id) { self.edge(id, "run", js) } else { self.with(id, |b| if let Some(f) = b.main_frame() { f.execute_java_script(Some(&js.as_str().into()), None, 0) }) }
        // Seen at once, before the page's answer comes.
        if let Some(p) = self.pages.get(&id) {
            if let Some(m) = p.state.lock().unwrap().media.as_mut() {
                match command {
                    "toggle" => {
                        m.position = m.now();
                        m.at = std::time::Instant::now();
                        m.playing = !m.playing;
                    }
                    "seek" => {
                        m.position = at;
                        m.at = std::time::Instant::now();
                    }
                    _ => {}
                }
            }
        }
    }

    /// Ctrl+Plus, Ctrl+Minus, Ctrl+0: +1, -1, 0. Returns nothing; CEF keeps the level per site.
    /// Settings › Tabs › Picture in picture: the video playing in tab `id` goes into its own window; `at`, the page
    /// menu's Picture in Picture: the video under that point. `toggle` (the menu, the shortcut): a video already in its
    /// window comes back. DevTools' evaluate counts as a gesture, which the page's own request would need.
    pub fn picture_in_picture(&self, id: u32, at: Option<(i32, i32)>, toggle: bool) {
        let Some(b) = self.pages.get(&id).and_then(|p| self.browser(p)) else { return };
        let pick = match at {
            Some((x, y)) => format!("document.elementsFromPoint({x},{y}).find(e=>e.tagName==='VIDEO')||[...document.querySelectorAll('video')].find(v=>!v.paused)"),
            None if toggle => "[...document.querySelectorAll('video')].find(v=>!v.paused&&!v.ended)||document.querySelector('video')".into(),
            None => "[...document.querySelectorAll('video')].find(v=>!v.paused&&!v.ended&&v.readyState>2)".into(),
        };
        let toggle = if toggle { "if(document.pictureInPictureElement){document.exitPictureInPicture().catch(()=>{});return}" } else { "" };
        let js = format!("(()=>{{const v={pick};{toggle}if(v&&!document.pictureInPictureElement&&!v.disablePictureInPicture)v.requestPictureInPicture().catch(()=>{{}})}})()");
        // Chromium makes the window but leaves it hidden unless the page itself was just pressed (DevTools' gesture lets
        // the request through, not the window): a new one shows here, without the keyboard.
        show_new_pip_window();
        let mid = NEXT_SNAP.fetch_add(1, Ordering::Relaxed);
        let json = serde_json::json!({"id": mid, "method": "Runtime.evaluate", "params": {"expression": js, "userGesture": true}}).to_string();
        post_task(ThreadId::UI, Some(&mut SendDevTools::new(AnyThread(b), json)));
    }

    /// Ctrl+0 (`step` 0) goes back to Settings › Appearance › Zoom's size.
    /// What it came to, in percent, and whether Ctrl+0 would change it; None for a WebView2 page (ui/edge.luau says).
    pub fn zoom(&self, id: u32, step: i32) -> Option<(u32, bool)> {
        if self.on_edge(id) { self.edge(id, "zoom", step.to_string()); return None }
        let mut now = None;
        self.host(id, |h| {
            // Chromium's own ends, 25% and 500%.
            let level = if step == 0 { default_zoom() } else { (h.zoom_level() + 0.5 * step as f64).clamp(0.25f64.log(1.2), 5f64.log(1.2)) };
            h.set_zoom_level(level);
            now = Some(((1.2f64.powf(level) * 100.0).round() as u32, (level - default_zoom()).abs() > 0.01));
        });
        now
    }

    /// Highlights `text` and moves to its next (or previous) match; an empty text stops.
    pub fn find(&self, id: u32, text: &str, forward: bool) {
        self.host(id, |h| if text.is_empty() { h.stop_finding(1) } else { h.find(Some(&text.into()), forward as _, 0, 1) });
    }
    /// Gives tab `id`'s page the keyboard.
    pub fn focus(&self, id: u32) { self.host(id, |h| h.set_focus(1)) }
    pub fn stop_finding(&self, id: u32) {
        self.host(id, |h| h.stop_finding(1));
        if let Some(p) = self.pages.get(&id) {
            p.state.lock().unwrap().found = (0, 0);
        }
    }

    /// Closes tab `id`'s browser (a closed or sleeping tab).
    pub fn close(&mut self, id: u32) {
        if self.on_edge(id) { self.edge(id, "close", "") }
        self.host(id, |h| h.close_browser(1));
        self.pages.remove(&id);
    }

    pub fn has(&self, id: u32) -> bool { self.pages.contains_key(&id) }

    /// The tab whose page `state` is.
    pub fn id_of(&self, state: &Shared) -> Option<u32> { self.pages.iter().find(|(_, p)| Arc::ptr_eq(&p.state, state)).map(|(id, _)| *id) }

    /// Reads what tab `id`'s page has reported.
    pub fn read<T>(&self, id: u32, f: impl FnOnce(&PageState) -> T) -> Option<T> { self.pages.get(&id).map(|p| f(&p.state.lock().unwrap())) }

    /// What this window's pages asked, and with `front` what no window's did (or one's that has closed).
    pub fn events(&self, front: bool) -> Vec<Event> {
        let here = |p: isize| p == self.parent.0 as isize || front && (p == 0 || !unsafe { IsWindow(Some(HWND(p as _))) }.as_bool());
        EVENTS.lock().unwrap().extract_if(.., |(p, _)| here(*p)).map(|(_, e)| e).collect()
    }

    /// Clears cookies and the cache's site data (Clear browsing data).
    pub fn clear_cookies(&self) {
        if let Some(m) = context(self.private).and_then(|c| c.cookie_manager(None)) {
            m.delete_cookies(None, None, None);
        }
    }

    /// Deletes what the site on tab `id` keeps: its cookies, its subdomains' and those it shares with the sites above it
    /// (a sign-in's), then the rest by Chromium's own (storage, service workers, caches).
    pub fn clear_site(&self, id: u32) {
        let url = self.read(id, |s| s.url.clone()).unwrap_or_default();
        let Some((origin, host)) = origin_of(&url) else { return };
        let Some(b) = self.pages.get(&id).and_then(|p| self.browser(p)) else { return };
        if let Some(m) = context(self.private).and_then(|c| c.cookie_manager(None)) {
            m.visit_all_cookies(Some(&mut ForgetSite::new(host)));
        }
        let json = serde_json::json!({"id": CLEAR_SITE, "method": "Storage.clearDataForOrigin",
            "params": {"origin": origin, "storageTypes": "all"}}).to_string();
        post_task(ThreadId::UI, Some(&mut SendDevTools::new(AnyThread(b), json)));
    }

    /// `layout` for any host: `ppp` its pixels per point, `typing` whether the shell has the keyboard.
    pub fn place(&mut self, ppp: f32, typing: bool, shown: &[(u32, Rect, f32, bool)], over: &[(Rect, f32)]) {
        let px = |r: Rect| RECT {
            left: (r.left() * ppp).round() as i32,
            top: (r.top() * ppp).round() as i32,
            right: (r.right() * ppp).round() as i32,
            bottom: (r.bottom() * ppp).round() as i32,
        };
        for (id, page) in self.pages.iter_mut() {
            let Some(hwnd) = page.state.lock().unwrap().browser.as_ref().and_then(|b| b.0.host()).map(|h| HWND(h.window_handle().0 as _)) else {
                continue; // not created yet: placed on the frame after it is
            };
            let want = shown.iter().find(|s| s.0 == *id).map(|&(_, r, radius, round_top)| {
                let r = px(r);
                // The cut-outs in the page window's own coordinates.
                // An extension's popup sits over the page under it: cut out of every other page, and nothing cut from it.
                let floating = |i: u32| i == crate::EXT_POPUP || i == crate::EXT_WINDOW;
                let popup = shown.iter().filter(|s| floating(s.0) && !floating(*id)).map(|s| (s.1, s.2)).collect::<Vec<_>>();
                let over: Vec<(Rect, f32)> = if floating(*id) { vec![] } else { over.iter().copied().chain(popup).collect() };
                let cuts = over.iter().map(|&(o, rad)| (px(o), (rad * ppp).round() as i32)).filter(|(o, _)| o.left < r.right && o.right > r.left && o.top < r.bottom && o.bottom > r.top)
                    .map(|(o, rad)| (RECT { left: o.left - r.left, top: o.top - r.top, right: o.right - r.left, bottom: o.bottom - r.top }, rad)).collect::<Vec<_>>();
                Placed { rect: r, cuts, radius: (radius * ppp).round() as i32, round_top }
            });
            if want == page.placed {
                continue;
            }
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            unsafe {
                match &want {
                    Some(Placed { rect: r, cuts, radius, round_top }) => {
                        let (w, h, d) = (r.right - r.left, r.bottom - r.top, radius * 2);
                        let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d);
                        if !round_top {
                            // The bar heads the card: only its foot is round.
                            let top = CreateRectRgn(0, 0, w, h / 2);
                            CombineRgn(Some(rgn), Some(rgn), Some(top), RGN_OR);
                            let _ = DeleteObject(top.into());
                        }
                        for (c, rad) in cuts {
                            let cut = CreateRoundRectRgn(c.left, c.top, c.right + 1, c.bottom + 1, rad * 2, rad * 2);
                            CombineRgn(Some(rgn), Some(rgn), Some(cut), RGN_DIFF);
                            let _ = DeleteObject(cut.into());
                        }
                        // The window owns the region from here.
                        SetWindowRgn(hwnd, Some(rgn), true);
                        let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags | SWP_SHOWWINDOW);
                    }
                    None => {
                        // Hidden at its size: shrunk to nothing, a page laid itself out again on its return (X did).
                        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags | SWP_NOMOVE | SWP_NOSIZE | SWP_HIDEWINDOW);
                    }
                }
            }
            if let (Some(p), false) = (&want, *id == crate::EXT_POPUP || *id == crate::EXT_WINDOW) {
                *PAGE_BOUNDS.lock().unwrap() = (p.rect.left, p.rect.top, p.rect.right - p.rect.left, p.rect.bottom - p.rect.top);
            }
            page.placed = want;
        }
        // Typing in the shell (the omnibox, a dialog's field) takes the keyboard back from the page.
        if typing && !self.shell_typing {
            unsafe {
                let _ = SetFocus(Some(self.parent));
            }
        }
        self.shell_typing = typing;
    }
}

/// The app is dropped as its window closes, before `main` calls [`cef::shutdown`], which wants no browser left.
impl Drop for Web {
    fn drop(&mut self) {
        let ids: Vec<u32> = self.pages.keys().copied().collect();
        for id in ids {
            self.close(id);
        }
    }
}

// ---------------------------------------------------------------- handlers

wrap_display_handler! {
    struct PageDisplay {
        state: Shared,
    }

    impl DisplayHandler {
        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(title) = title {
                self.state.lock().unwrap().title = title.to_string();
                wake();
            }
        }

        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            // Every frame reports here; only the main frame's address is the page's.
            if frame.is_some_and(|f| f.is_main() != 0) {
                if let Some(url) = url {
                    let secure = encrypted(browser.as_deref());
                    let mut s = self.state.lock().unwrap();
                    s.url = url.to_string();
                    s.secure = secure && !s.failed;
                    drop(s);
                    wake();
                }
            }
        }

        /// The media script's reports come as console lines, kept off the console.
        fn on_console_message(&self, browser: Option<&mut Browser>, _level: LogSeverity, message: Option<&CefString>, _source: Option<&CefString>, _line: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            let line = string(message);
            if let Some(id) = line.strip_prefix(INSTALL_PREFIX).filter(|id| crate::ext::is_extension_id(id)) {
                push_from(&self.state, Event::StoreInstall(id.to_string()));
                return 1;
            }
            if let Some(id) = line.strip_prefix("\u{1}perseus-uninstall:").filter(|id| crate::ext::is_extension_id(id)) {
                push_from(&self.state, Event::StoreUninstall(id.to_string()));
                return 1;
            }
            if let Some(what) = line.strip_prefix("\u{1}perseus-note:") {
                if self.state.lock().unwrap().noted(what) { wake() } else { push_from(&self.state, Event::Note(self.state.clone(), what.to_string())) }
                return 1;
            }
            if let Some(way) = line.strip_prefix("\u{1}perseus-nav:") {
                push_from(&self.state, Event::MouseNav(self.state.clone(), way == "back"));
                return 1;
            }
            if let Some(json) = line.strip_prefix("\u{1}perseus-device:") {
                let Some(browser) = browser else { return 1 };
                let url = browser.main_frame().map(|f| userfree(&f.url())).unwrap_or_default();
                let (Some(wanted), Some((scheme, _))) = (crate::devices::Ask::parse(json), url.split_once("://")) else { return 1 };
                let Some(frame) = browser.frame_by_identifier(Some(&wanted.frame.as_str().into())) else { return 1 };
                let origin = format!("{scheme}://{}", host(&url));
                let (frame, state) = (AnyThread(frame), self.state.clone());
                // Off CEF's thread: a device slow to answer would hold every page.
                std::thread::spawn(move || {
                    let frame = { frame }.0;
                    let found = wanted.devices();
                    ask(&state, Some(&origin.as_str().into()), "connect to a device".into(), Answer::Device(frame, origin.clone(), wanted, found));
                });
                return 1;
            }
            if let Some(json) = line.strip_prefix(MAIL_PREFIX) {
                push_from(&self.state, Event::Mail(self.state.clone(), json.to_string()));
                return 1;
            }
            if let Some(json) = line.strip_prefix("\u{1}perseus-ext:") {
                push_from(&self.state, Event::ExtBridge(self.state.clone(), json.to_string()));
                return 1;
            }
            if let Some(json) = line.strip_prefix(CODE_PREFIX) {
                let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
                let n = |k: &str| v[k].as_f64().unwrap_or(0.0) as f32;
                push_from(&self.state, Event::CodeField(self.state.clone(), [n("x"), n("y"), n("w"), n("h")]));
                return 1;
            }
            let Some(media) = parse_media(&line) else { return 0 };
            self.state.lock().unwrap().media = media;
            wake();
            1
        }

        /// A video (or any element) went fullscreen, or left it (Esc, its button): the shell gives it the screen.
        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: ::std::os::raw::c_int) {
            self.state.lock().unwrap().fullscreen = fullscreen != 0;
            wake();
        }

        /// A popup sized to its content asks for a size (device-independent pixels).
        fn on_auto_resize(&self, _browser: Option<&mut Browser>, new_size: Option<&Size>) -> ::std::os::raw::c_int {
            let Some(size) = new_size else { return 0 };
            self.state.lock().unwrap().fitted = Some((size.width as f32, size.height as f32));
            wake();
            1
        }

        /// The page's icons changed: download the first, sized for a tab (Chromium adds /favicon.ico if none).
        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let first = icon_urls.and_then(|l| strings(l).into_iter().next());
            let (Some(url), Some(host)) = (first, browser.and_then(|b| b.host())) else { return };
            host.download_image(Some(&url.as_str().into()), 1, 32, 0, Some(&mut IconDownload::new(self.state.clone())));
        }
    }
}

/// A string list's entries, read through the C API: cef-rs's clone of a borrowed list reads as empty.
fn strings(list: &CefStringList) -> Vec<String> {
    let raw: *const cef::sys::_cef_string_list_t = list.into();
    if raw.is_null() {
        return vec![];
    }
    let raw = raw.cast_mut();
    unsafe {
        (0..cef::sys::cef_string_list_size(raw)).filter_map(|i| {
            let mut value = std::mem::zeroed();
            if cef::sys::cef_string_list_value(raw, i, &mut value) == 0 {
                return None;
            }
            let text = CefStringUtf16::from(std::ptr::from_ref(&value)).to_string();
            cef::sys::cef_string_utf16_clear(&mut value);
            Some(text)
        }).collect()
    }
}

wrap_download_image_callback! {
    struct IconDownload {
        state: Shared,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _status: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let Some(image) = image else { return };
            let (mut w, mut h) = (0, 0);
            let Some(bitmap) = image.as_bitmap(2., ColorType::RGBA_8888, AlphaType::POSTMULTIPLIED, Some(&mut w), Some(&mut h)) else { return };
            if w <= 0 || h <= 0 {
                return;
            }
            let mut rgba = vec![0u8; bitmap.size()];
            bitmap.data(Some(&mut rgba), 0);
            if rgba.len() != (w * h * 4) as usize {
                return;
            }
            let mut s = self.state.lock().unwrap();
            s.icon = Some(Icon { size: [w as usize, h as usize], rgba });
            s.icon_gen += 1;
            drop(s);
            wake();
        }
    }
}

wrap_download_image_callback! {
    struct ImageCopy {}

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, image_url: Option<&CefString>, status: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let (mut w, mut h) = (0, 0);
            let bitmap = image.and_then(|i| i.as_bitmap(1., ColorType::RGBA_8888, AlphaType::POSTMULTIPLIED, Some(&mut w), Some(&mut h)));
            let rgba = bitmap.filter(|_| w > 0 && h > 0).map(|b| {
                let mut rgba = vec![0u8; b.size()];
                b.data(Some(&mut rgba), 0);
                rgba
            });
            match rgba.filter(|p| p.len() == (w * h * 4) as usize) {
                Some(p) if crate::win::copy_rgba(w as u32, h as u32, &p) => {}
                _ => eprintln!("image not copied ({status}): {}", string(image_url)),
            }
        }
    }
}

wrap_load_handler! {
    struct PageLoad {
        state: Shared,
    }

    impl LoadHandler {
        /// A new document: whatever played went with the old one.
        fn on_load_start(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            if frame.is_some_and(|f| f.is_main() != 0) {
                let mut s = self.state.lock().unwrap();
                // A page came in. Not as the loading starts: Chromium starts and drops loads of its own on its error page.
                (s.media, s.failed, s.broke) = (None, false, 0);
                (s.lang, s.article, s.translated) = (String::new(), false, "");
                s.frames.clear();
                s.signup = 0;
                s.form = None;
                drop(s);
                wake();
            }
        }

        fn on_load_end(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _http_status_code: ::std::os::raw::c_int) {
            if let Some(origin) = frame.as_ref().filter(|f| f.is_main() == 0).and_then(|f| crate::passwords::origin(&userfree(&f.url()))) {
                let mut s = self.state.lock().unwrap();
                if !s.frames.contains(&origin) { s.frames.push(origin) }
            }
            if let Some(f) = frame.filter(|f| f.is_main() != 0) {
                // A site at 100% opens at Settings › Appearance › Zoom's size; one zoomed by hand keeps its own.
                if let Some(h) = browser.and_then(|b| b.host()) {
                    let z = default_zoom();
                    if z != 0.0 && h.zoom_level() == 0.0 { h.set_zoom_level(z); }
                }
                f.execute_java_script(Some(&MEDIA_SCRIPT.into()), None, 0);
                // A tab that crossed from WebView2 (drm.rs): the mouse's back and forward go to the shell's, which can
                // cross back (`Web::back`); Chromium's own stop at this engine's first page.
                if { let s = self.state.lock().unwrap(); s.came_from.is_some() || s.forward_to.is_some() } {
                    f.execute_java_script(Some(&MOUSE_NAV_SCRIPT.into()), None, 0);
                }
                for boost in crate::boost::scripts(&userfree(&f.url())) {
                    f.execute_java_script(Some(&boost.as_str().into()), None, 0);
                }
                if userfree(&f.url()).starts_with("https://chromewebstore.google.com/") {
                    // Only for a page the renderer missed: the script fixes itself in place there first.
                    let ids: Vec<String> = crate::ext::installed().into_iter().map(|i| i.id).collect();
                    let script = STORE_SCRIPT.replace("__INSTALLED__", &serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into()));
                    f.execute_java_script(Some(&script.as_str().into()), None, 0);
                }
            }
        }

        /// A bad certificate, no network: Chromium's error page keeps the address, but nothing came from the site.
        fn on_load_error(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, error_code: Errorcode, _error_text: Option<&CefString>, _failed_url: Option<&CefString>) {
            // One stopped (a download, Esc) leaves the page that was there.
            if frame.is_some_and(|f| f.is_main() != 0) && error_code != Errorcode::ABORTED {
                let mut s = self.state.lock().unwrap();
                (s.failed, s.secure) = (true, false);
                // Not a bad certificate (-200 to -299): Chromium's own page has the way past it.
                let code = error_code.get_raw() as i32;
                // No https where http was asked for, a bad certificate included: the way past it is http. Not when the
                // site isn't found or this computer is offline.
                match s.upgraded.clone().filter(|_| ![-105, -137, -106].contains(&code)) {
                    Some(http) => (s.broke, s.stopped) = (INSECURE, http),
                    None if !(-299..=-200).contains(&code) => s.broke = code,
                    None => {}
                }
                drop(s);
                wake();
            }
        }

        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
            let secure = encrypted(browser.as_deref());
            let mut s = self.state.lock().unwrap();
            if is_loading == 0 { s.secure = secure && !s.failed }
            (s.loading, s.own_back, s.own_forward) = (is_loading != 0, can_go_back != 0, can_go_forward != 0);
            s.back = s.own_back || s.came_from.is_some();
            s.forward = s.own_forward || s.forward_to.is_some();
            drop(s);
            wake();
        }
    }
}

wrap_life_span_handler! {
    struct PageLife {
        state: Shared,
    }

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                let mut s = self.state.lock().unwrap();
                if let Some(h) = browser.host() {
                    if s.fit {
                        h.set_auto_resize_enabled(1, Some(&Size { width: 120, height: 60 }), Some(&Size { width: 800, height: 600 }));
                    }
                    if s.private && hiding_location() {
                        cloak(&h, true);
                    }
                    if s.muted {
                        h.set_audio_muted(1);
                    }
                    s.devtools = h.add_dev_tools_message_observer(Some(&mut SnapReplies::new(self.state.clone()))).map(AnyThread);
                }
                hook_page_presses();
                s.browser = Some(AnyThread(browser.clone()));
                drop(s);
                // Once the state is let go: CEF may answer at once, and the answer takes the state (`SnapReplies`).
                if let Some(h) = browser.host() {
                    h.send_dev_tools_message(Some(format!(r#"{{"id":{TARGET_INFO},"method":"Target.getTargetInfo"}}"#).as_bytes()));
                }
                wake();
            }
        }

        /// A closing page takes only its own window with it. Left to the default (0), CEF closes a windowed browser
        /// by sending WM_CLOSE to its top-level window, which here is the whole browser: closing an extension's
        /// popup quit the app. 1 says the app finishes the close, which it does by destroying the page's window,
        /// a moment later on this thread (CEF's UI thread, which made it).
        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            let Some(host) = browser.and_then(|b| b.host()) else { return 0 };
            let hwnd = host.window_handle().0 as isize;
            if hwnd == 0 {
                return 0;
            }
            post_task(ThreadId::UI, Some(&mut DestroyPage::new(hwnd)));
            1
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            let mut s = self.state.lock().unwrap();
            s.browser = None;
            s.closed = true;
            drop(s);
            wake();
        }

        /// A window the page opens is a real popup — CEF's own browser, so `window.opener` works, as sign-in windows
        /// need — made a child of our window with a client of ours, and given a tab once it exists. A window nobody
        /// clicked for is refused, as Chrome does.
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client_out: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let url = string(target_url);
            let web = url.starts_with("http://") || url.starts_with("https://") || url.starts_with("chrome-extension://") || url == "about:blank" || url.is_empty();
            if user_gesture == 0 || !web {
                if user_gesture != 0 { app_link(&self.state, &url, &frame.map(|f| userfree(&f.url())).unwrap_or_default(), true); }
                return 1;
            }
            let (parent, private) = { let s = self.state.lock().unwrap(); (s.parent, s.private) };
            let (Some(info), Some(client_out)) = (window_info, client_out) else {
                push_from(&self.state, Event::OpenTab(url));
                return 1;
            };
            let state: Shared = Arc::new(Mutex::new(PageState { url, parent, private, loading: true, ..Default::default() }));
            *info = child_of(parent);
            *client_out = Some(client(&state));
            push_from(&self.state, Event::Popup(state));
            0
        }
    }
}

/// The shell's shortcuts (`App::keys`), caught before the page sees them.
/// The keys Settings › Keyboard shortcuts gave commands, as `key_name` names them: a page lets them through too.
pub static SHELL_KEYS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A key the shell answers, as ui/app.luau names it ("ctrl+shift+t", "f5"); None for one it has no name for.
pub fn key_name(vk: i32, ctrl: bool, shift: bool) -> Option<String> {
    let key = match vk as u8 {
        k @ (b'A'..=b'Z' | b'0'..=b'9') => (k as char).to_ascii_lowercase().to_string(),
        k @ 0x60..=0x69 => ((k - 0x60 + b'0') as char).to_string(),
        0x09 => "tab".into(),
        k @ 0x70..=0x7B => format!("f{}", k - 0x6F),
        0xBB | 0x6B => "=".into(),
        0xBD | 0x6D => "-".into(),
        0xBC => ",".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        _ => return None,
    };
    Some(format!("{}{}{key}", if ctrl { "ctrl+" } else { "" }, if shift { "shift+" } else { "" }))
}

#[test]
fn page_keys_are_named_as_the_commands() {
    assert_eq!(key_name(b'T' as i32, true, true).as_deref(), Some("ctrl+shift+t"));
    assert_eq!(key_name(0x63, true, false).as_deref(), Some("ctrl+3"));
    assert_eq!(key_name(0x74, false, false).as_deref(), Some("f5"));
    assert_eq!(key_name(0x20, true, false), None);
}


fn is_shell_shortcut(vk: i32, ctrl: bool, shift: bool) -> bool {
    if key_name(vk, ctrl, shift).is_some_and(|k| SHELL_KEYS.lock().unwrap().contains(&k)) {
        return true;
    }
    let vk = vk as u8;
    match (ctrl, shift) {
        // T, W, L, K, R, S, F, J, Tab, comma, = + - 0 (main row and keypad), 1…9 for the tabs
        (true, _) => matches!(vk, b'T' | b'W' | b'L' | b'K' | b'R' | b'S' | b'F' | b'U' | b'J' | b'D' | b'H' | b'Y' | 0x09 | 0xBC | 0xBB | 0xBD | b'0' | 0x6B | 0x6D | 0x60) || shift && matches!(vk, b'I' | b'N' | b'C') || !shift && matches!(vk, b'1'..=b'9' | 0x61..=0x69),
        // F5, F12, Escape (find bar), Alt is the page's
        (false, _) => matches!(vk, 0x74 | 0x7B),
    }
}

wrap_keyboard_handler! {
    struct PageKeys {
        state: Shared,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut cef::sys::MSG>,
            _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(e) = event else { return 0 };
            // Esc leaves a page's fullscreen, as in Chrome (Alloy leaves that to its embedder).
            if e.type_ == KeyEventType::RAWKEYDOWN && e.windows_key_code == 0x1B && self.state.lock().unwrap().fullscreen {
                if let Some(h) = browser.and_then(|b| b.host()) {
                    h.exit_fullscreen(1);
                    return 1;
                }
            }
            let (ctrl, shift) = (e.modifiers & EVENTFLAG_CONTROL_DOWN != 0, e.modifiers & EVENTFLAG_SHIFT_DOWN != 0);
            // Alt+Left and Alt+Right, which Alloy leaves to its embedder too.
            if e.type_ == KeyEventType::RAWKEYDOWN && e.modifiers & EVENTFLAG_ALT_DOWN != 0 && !ctrl && !shift && matches!(e.windows_key_code, 0x25 | 0x27) {
                push_from(&self.state, Event::History { state: self.state.clone(), back: e.windows_key_code == 0x25 });
                return 1;
            }
            if e.type_ != KeyEventType::RAWKEYDOWN || !is_shell_shortcut(e.windows_key_code, ctrl, shift) {
                return 0;
            }
            push_from(&self.state, Event::Key { vk: e.windows_key_code, ctrl, shift });
            1
        }
    }
}

wrap_context_menu_handler! {
    struct PageMenuHandler {
        state: Shared,
    }

    impl ContextMenuHandler {
        /// Ask's page menu (features/menus.luau), drawn by the shell: Chromium's own isn't shown, save in a text field
        /// (cut, copy, paste and spelling stay its). Editing Chromium's model instead crashed CEF 158.
        fn run_context_menu(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, params: Option<&mut ContextMenuParams>, _model: Option<&mut MenuModel>, callback: Option<&mut RunContextMenuCallback>) -> ::std::os::raw::c_int {
            let (Some(params), Some(callback)) = (params, callback) else { return 0 };
            if params.is_editable() == 1 {
                return 0;
            }
            let image = params.has_image_contents() == 1;
            push_from(&self.state, Event::ContextMenu(self.state.clone(), PageMenu {
                video: params.media_type() == ContextMenuMediaType::VIDEO,
                link: userfree(&params.link_url()),
                src: if image { userfree(&params.source_url()) } else { String::new() },
                selection: userfree(&params.selection_text()),
                title: userfree(&params.title_text()),
                x: params.xcoord(),
                y: params.ycoord(),
            }));
            wake();
            callback.cancel();
            1
        }
    }
}

/// Our windows of Chromium's class now (`show_new_pip_window` tells a new one from them).
fn chromium_windows() -> Vec<isize> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowThreadProcessId};
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let out = &mut *(l.0 as *mut Vec<isize>);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let mut name = [0u16; 32];
        let n = GetClassNameW(h, &mut name) as usize;
        if pid == std::process::id() && String::from_utf16_lossy(&name[..n]) == "Chrome_WidgetWin_1" { out.push(h.0 as isize) }
        true.into()
    }
    let mut out = Vec::new();
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out
}

/// Each picture-in-picture request: a newer one ends the last one's watch (`show_new_pip_window`).
static PIP_ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A picture-in-picture window Chromium makes (always on top, not there before) kept shown for 5 s: it shows it and
/// hides it again unless the page itself was just pressed. A window that was there (a video brought back) isn't new,
/// so it isn't shown again, and the next request ends this watch.
fn show_new_pip_window() {
    let before = chromium_windows();
    let asked = PIP_ASKED.fetch_add(1, Ordering::Relaxed) + 1;
    std::thread::spawn(move || {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongW, IsWindow, IsWindowVisible, ShowWindowAsync, GWL_EXSTYLE, SW_SHOWNOACTIVATE, WS_EX_TOPMOST};
        let mut pip: Option<isize> = None;
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if PIP_ASKED.load(Ordering::Relaxed) != asked { return }
            if pip.is_none() {
                pip = chromium_windows().into_iter().filter(|h| !before.contains(h))
                    .find(|&h| unsafe { GetWindowLongW(HWND(h as _), GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0);
            }
            let Some(h) = pip else { continue };
            let hwnd = HWND(h as _);
            unsafe {
                if !IsWindow(Some(hwnd)).as_bool() { return } // closed
                if !IsWindowVisible(hwnd).as_bool() { let _ = ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE); }
            }
        }
    });
}

/// Where a page was right-clicked and on what (the shell's page menu).
#[derive(Clone, Debug, Default)]
pub struct PageMenu {
    /// On a video: the menu offers Picture in Picture (Chromium's own menu, which had it, isn't shown).
    pub video: bool,
    pub link: String,
    pub src: String,
    pub selection: String,
    pub title: String,
    /// In the page's own points.
    pub x: i32,
    pub y: i32,
}

/// A link without its trackers (utm_*, fbclid, gclid and the like): Copy Clean Link.
pub fn clean_link(url: &str) -> String {
    let (base, frag) = url.split_once('#').map(|(b, f)| (b, Some(f))).unwrap_or((url, None));
    let Some((path, query)) = base.split_once('?') else { return url.to_string() };
    const TRACKERS: [&str; 12] = ["fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "mc_eid", "mc_cid", "igshid", "yclid", "_hsenc", "_hsmi"];
    let kept: Vec<&str> = query.split('&').filter(|kv| {
        let k = kv.split('=').next().unwrap_or("").to_ascii_lowercase();
        !k.is_empty() && !k.starts_with("utm_") && !TRACKERS.contains(&k.as_str()) && k != "ref_src" && k != "si"
    }).collect();
    let mut out = path.to_string();
    if !kept.is_empty() {
        out = format!("{out}?{}", kept.join("&"));
    }
    if let Some(f) = frag {
        out = format!("{out}#{f}");
    }
    out
}

wrap_download_handler! {
    struct PageDownloads {
        state: Shared,
    }

    impl DownloadHandler {
        /// cef-rs's default here says no; CEF's says yes.
        fn can_download(&self, _browser: Option<&mut Browser>, _url: Option<&CefString>, _method: Option<&CefString>) -> ::std::os::raw::c_int { 1 }

        /// Straight into the downloads folder, as browsers do now, unless Settings asks where each one goes.
        fn on_before_download(&self, _browser: Option<&mut Browser>, item: Option<&mut DownloadItem>, suggested_name: Option<&CefString>, callback: Option<&mut BeforeDownloadCallback>) -> ::std::os::raw::c_int {
            let (Some(item), Some(callback)) = (item, callback) else { return 0 };
            let dir = download_dir();
            let _ = std::fs::create_dir_all(&dir);
            let path = unique_path(&dir, &string(suggested_name));
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let url = userfree(&item.url());
            DOWNLOADS.lock().unwrap().push(Download { id: item.id(), name: name.clone(), path: path.to_string_lossy().into(), received: 0, total: 0, state: DlState::Going, url, private: self.state.lock().unwrap().private, start: unix_now(), end: 0.0, speed: 0, paused: false });
            // Settings › General › Ask where to save each file: Windows' Save As, starting there.
            callback.cont(Some(&path.to_string_lossy().as_ref().into()), (saved_setting("ask_download") == "1") as i32);
            push_from(&self.state, Event::DownloadStarted(name));
            1
        }

        fn on_download_updated(&self, _browser: Option<&mut Browser>, item: Option<&mut DownloadItem>, callback: Option<&mut DownloadItemCallback>) {
            let Some(item) = item else { return };
            let id = item.id();
            let state = if item.is_complete() != 0 { DlState::Done } else if item.is_canceled() != 0 { DlState::Cancelled } else if item.is_interrupted() != 0 { DlState::Failed } else { DlState::Going };
            {
                let mut cbs = DL_CALLBACKS.lock().unwrap();
                cbs.retain(|(i, _)| *i != id);
                if let (DlState::Going, Some(cb)) = (&state, callback) {
                    cbs.push((id, AnyThread(cb.clone())));
                }
            }
            if let Some(d) = DOWNLOADS.lock().unwrap().iter_mut().find(|d| d.id == id) {
                d.received = item.received_bytes().max(0) as u64;
                d.total = item.total_bytes().max(0) as u64;
                let path = userfree(&item.full_path());
                if !path.is_empty() {
                    d.path = path;
                }
                d.speed = item.current_speed().max(0) as u64;
                d.paused = item.is_paused() != 0;
                if state != DlState::Going && d.end == 0.0 {
                    d.end = unix_now();
                }
                d.state = state;
            }
            wake();
        }
    }
}

wrap_permission_handler! {
    struct PagePermissions {
        state: Shared,
    }

    impl PermissionHandler {
        fn on_request_media_access_permission(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, origin: Option<&CefString>, requested: u32, callback: Option<&mut MediaAccessCallback>) -> ::std::os::raw::c_int {
            let _ = &self.state;
            let Some(cb) = callback else { return 0 };
            if requested == 0 {
                cb.cont(0);
                return 1;
            }
            // cef_media_access_permission_types_t: mic 1, camera 2, screen audio 4, screen video 8.
            let site = origin_of(&string(origin)).map(|(o, _)| o).unwrap_or_default();
            let kinds = crate::permits::media_kinds(requested);
            // The screen is asked for every time: what's on it changes.
            if requested & 12 == 0 {
                if let Some(yes) = crate::permits::settled(self.state.lock().unwrap().private, &site, &kinds) {
                    cb.cont(if yes { requested } else { 0 });
                    return 1;
                }
            }
            let mut what = vec![];
            if requested & 2 != 0 { what.push("use your camera"); }
            if requested & 1 != 0 { what.push("use your microphone"); }
            if requested & 12 != 0 { what.push("share your screen"); }
            ask(&self.state, origin, what.join(" and "), Answer::Media(cb.clone(), requested, site, kinds));
            1
        }

        fn on_show_permission_prompt(&self, _browser: Option<&mut Browser>, _prompt_id: u64, origin: Option<&CefString>, requested: u32, callback: Option<&mut PermissionPromptCallback>) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            // Hide My Location: a site asking where you are is told no, without asking you (cef_permission_request_types_t: 256).
            if self.state.lock().unwrap().private && hiding_location() && requested & 256 != 0 {
                cb.cont(PermissionRequestResult::DENY);
                return 1;
            }
            let site = origin_of(&string(origin)).map(|(o, _)| o).unwrap_or_default();
            ask(&self.state, origin, prompt_words(requested), Answer::Prompt(cb.clone(), site, crate::permits::prompt_kinds(requested)));
            1
        }
    }
}

wrap_find_handler! {
    struct PageFind {
        state: Shared,
    }

    impl FindHandler {
        fn on_find_result(&self, browser: Option<&mut Browser>, _identifier: ::std::os::raw::c_int, count: ::std::os::raw::c_int, selection_rect: Option<&cef::Rect>, active: ::std::os::raw::c_int, final_update: ::std::os::raw::c_int) {
            // Alloy marks the match but leaves it where it is, often below the fold: the page is scrolled to it.
            // `rect` is in the view's DIPs; a CSS pixel is devicePixelRatio / scale of them.
            // shortcut: scrolls the window only; a match inside a scrolling box of the page stays hidden in it.
            if let (true, Some(r), Some(b)) = (final_update != 0 && active > 0, selection_rect, browser) {
                let scale = b.host().map_or(96, |h| unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(HWND(h.window_handle().0 as _)) }).max(96) as f32 / 96.0;
                let js = format!("(()=>{{const k={scale}/devicePixelRatio,t={}*k,b={}*k;if(t<0||b>innerHeight)scrollBy(0,t-innerHeight/3)}})()", r.y, r.y + r.height);
                if let Some(f) = b.main_frame() { f.execute_java_script(Some(&js.as_str().into()), None, 0) }
            }
            self.state.lock().unwrap().found = (count.max(0), active.max(0));
            wake();
        }
    }
}

/// Whether the page shown came over an encrypted connection with a good certificate (a bad one's warning can be passed
/// by); on CEF's UI thread.
fn encrypted(browser: Option<&Browser>) -> bool {
    /// Chromium's net::CERT_STATUS_ALL_ERRORS; the other bits only describe the certificate.
    const ERRORS: u32 = 0xFF00_FFFF;
    let Some(status) = browser.and_then(|b| b.host()).and_then(|h| h.visible_navigation_entry()).and_then(|e| e.sslstatus()) else { return false };
    // Read as a number: several bits can be set, which the bindings' enum can't hold.
    let cert = unsafe {
        let raw = status.get_raw();
        let Some(read) = (*raw).get_cert_status else { return false };
        std::mem::transmute::<_, unsafe extern "C" fn(*mut cef::sys::_cef_sslstatus_t) -> u32>(read)(raw)
    };
    status.is_secure_connection() != 0 && cert & ERRORS == 0
}

/// A web page's origin ("https://example.com:8080") and its host alone.
pub fn origin_of(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://").filter(|(s, _)| matches!(*s, "http" | "https"))?;
    let at = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    let host = at.rsplit_once(':').filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit())).map_or(at, |(h, _)| h);
    (!host.is_empty()).then(|| (format!("{scheme}://{at}"), host.to_string()))
}

/// Whether the cookies of `domain` (".example.com") are `host`'s: its own, a subdomain's, or a parent's it gets too.
fn cookie_of(domain: &str, host: &str) -> bool {
    let (d, h) = (domain.trim_start_matches('.'), host.strip_prefix("www.").unwrap_or(host));
    let under = |a: &str, b: &str| a.strip_suffix(b).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'));
    !d.is_empty() && (under(d, h) || domain.starts_with('.') && under(h, d))
}

wrap_cookie_visitor! {
    struct ForgetSite {
        host: String,
    }

    impl CookieVisitor {
        fn visit(&self, cookie: Option<&Cookie>, _count: ::std::os::raw::c_int, _total: ::std::os::raw::c_int, delete_cookie: Option<&mut ::std::os::raw::c_int>) -> ::std::os::raw::c_int {
            if let (Some(c), Some(delete)) = (cookie, delete_cookie) {
                *delete = cookie_of(&c.domain.to_string(), &self.host) as _;
            }
            1
        }
    }
}

wrap_task! {
    struct SendDevTools {
        browser: AnyThread<Browser>,
        json: String,
    }

    impl Task {
        fn execute(&self) {
            if let Some(h) = self.browser.0.host() {
                h.send_dev_tools_message(Some(self.json.as_bytes()));
            }
        }
    }
}

wrap_dev_tools_message_observer! {
    struct SnapReplies {
        state: Shared,
    }

    impl DevToolsMessageObserver {
        /// A snapshot's answer: the picture is written off this thread. Or the page's target id.
        fn on_dev_tools_method_result(&self, _browser: Option<&mut Browser>, message_id: ::std::os::raw::c_int, success: ::std::os::raw::c_int, result: Option<&[u8]>) {
            if message_id == TARGET_INFO {
                let v: serde_json::Value = result.filter(|_| success != 0).and_then(|r| serde_json::from_slice(r).ok()).unwrap_or_default();
                self.state.lock().unwrap().target = v["targetInfo"]["targetId"].as_str().map(str::to_string);
                return;
            }
            let path = {
                let mut snaps = SNAPS.lock().unwrap();
                let Some(at) = snaps.iter().position(|(id, _)| *id == message_id) else { return };
                snaps.remove(at).1
            };
            let Some(bytes) = result.filter(|_| success != 0).and_then(snapshot_bytes) else { return };
            std::thread::spawn(move || {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let tmp = path.with_extension("tmp");
                if std::fs::write(&tmp, bytes).is_ok() {
                    let _ = std::fs::rename(&tmp, &path);
                }
            });
        }
    }
}

wrap_task! {
    struct Cloak {
        browser: AnyThread<Browser>,
        on: bool,
    }

    impl Task {
        fn execute(&self) {
            if let Some(h) = self.browser.0.host() {
                cloak(&h, self.on);
            }
        }
    }
}

wrap_task! {
    struct DestroyPage {
        hwnd: isize,
    }

    impl Task {
        fn execute(&self) {
            // Destroying one already gone fails harmlessly.
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(HWND(self.hwnd as _));
            }
        }
    }
}

wrap_focus_handler! {
    struct PageFocus {
        state: Shared,
    }

    impl FocusHandler {
        fn on_got_focus(&self, _browser: Option<&mut Browser>) { push_from(&self.state, Event::Focused(self.state.clone())) }
    }
}

wrap_client! {
    struct PageClient {
        state: Shared,
        display: DisplayHandler,
        load: LoadHandler,
        life_span: LifeSpanHandler,
        keyboard: KeyboardHandler,
        menu: ContextMenuHandler,
        download: DownloadHandler,
        permission: PermissionHandler,
        find: FindHandler,
        focus: FocusHandler,
        requests: RequestHandler,
    }

    impl Client {
        /// A page's scripts told something (`tell`): `frame` is the one it came from, whatever the page says.
        fn on_process_message_received(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _source: ProcessId, message: Option<&mut ProcessMessage>) -> ::std::os::raw::c_int {
            let (Some(frame), Some(message)) = (frame, message) else { return 0 };
            match userfree(&message.name()).as_str() {
                "login" => {
                    let Some(list) = message.argument_list() else { return 1 };
                    push_from(&self.state, Event::Login(self.state.clone(), userfree(&frame.url()), userfree(&list.string(0)), userfree(&list.string(1))));
                    wake();
                }
                "pid" => if let Some(list) = message.argument_list() {
                    let mut s = self.state.lock().unwrap();
                    let pid = list.int(0) as u32;
                    if !s.pids.contains(&pid) { s.pids.push(pid) }
                },
                "signup" => {
                    static ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    self.state.lock().unwrap().signup = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
                    wake();
                }
                "form" => {
                    let kind = message.argument_list().map(|l| userfree(&l.string(0))).unwrap_or_default();
                    let Some(origin) = crate::passwords::origin(&userfree(&frame.url())) else { return 1 };
                    // A card goes only over https, or to this computer.
                    let safe = origin.starts_with("https://") || matches!(host(&origin).split(':').next(), Some("localhost" | "127.0.0.1"));
                    if kind != "address" && (kind != "card" || !safe) { return 1 }
                    static ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    let mut s = self.state.lock().unwrap();
                    let form = Form { n: 0, kind, origin, frame: userfree(&frame.identifier()) };
                    // The same form again keeps its number: it's offered once.
                    if s.form.as_ref().is_some_and(|f| Form { n: 0, ..f.clone() } == form) { return 1 }
                    s.form = Some(Form { n: ASKED.fetch_add(1, Ordering::Relaxed) + 1, ..form });
                    drop(s);
                    wake();
                }
                "print" if frame.is_main() != 0 => push_from(&self.state, Event::Print(self.state.clone())),
                _ => return 0,
            }
            1
        }
        fn request_handler(&self) -> Option<RequestHandler> { Some(self.requests.clone()) }
        fn display_handler(&self) -> Option<DisplayHandler> { Some(self.display.clone()) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(self.load.clone()) }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(self.life_span.clone()) }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> { Some(self.keyboard.clone()) }
        fn context_menu_handler(&self) -> Option<ContextMenuHandler> { Some(self.menu.clone()) }
        fn download_handler(&self) -> Option<DownloadHandler> { Some(self.download.clone()) }
        fn permission_handler(&self) -> Option<PermissionHandler> { Some(self.permission.clone()) }
        fn find_handler(&self) -> Option<FindHandler> { Some(self.find.clone()) }
        fn focus_handler(&self) -> Option<FocusHandler> { Some(self.focus.clone()) }
    }
}

/// The host part of a URL, for the tab's subtitle.
pub fn host(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_is_the_authority() {
        assert_eq!(host("https://docs.rs/egui/latest?x=1"), "docs.rs");
    }

    #[test]
    fn downloads_never_overwrite() {
        let dir = std::env::temp_dir().join(format!("shell-dl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.pdf"), b"").unwrap();
        assert_eq!(unique_path(&dir, "a.pdf"), dir.join("a (2).pdf"));
        assert_eq!(unique_path(&dir, "b.pdf"), dir.join("b.pdf"));
        assert_eq!(unique_path(&dir, ""), dir.join("download"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_sites_cookies_are_its_own() {
        assert_eq!(origin_of("http://u:p@localhost:8080/a?b:1"), Some(("http://localhost:8080".into(), "localhost".into())));
        assert_eq!(origin_of("https://example.com"), Some(("https://example.com".into(), "example.com".into())));
        assert_eq!(origin_of("file:///C:/a.html"), None);
        for d in ["mail.example.com", ".example.com", "www.example.com", "a.mail.example.com"] {
            assert!(cookie_of(d, "mail.example.com") == (d != "www.example.com"), "{d}");
        }
        assert!(cookie_of("www.example.com", "www.example.com") && cookie_of("example.com", "www.example.com"));
        assert!(!cookie_of("example.com", "mail.example.com"), "the parent's own isn't sent to a subdomain");
        assert!(!cookie_of("notexample.com", "example.com") && !cookie_of("example.com", "notexample.com") && !cookie_of("", "example.com"));
    }

    #[test]
    fn shell_keys_are_caught() {
        assert!(is_shell_shortcut(b'T' as i32, true, false));
        assert!(is_shell_shortcut(b'I' as i32, true, true));
        assert!(!is_shell_shortcut(b'I' as i32, true, false));
        assert!(is_shell_shortcut(0x7B, false, false)); // F12
        assert!(!is_shell_shortcut(b'A' as i32, false, false));
        assert!(is_shell_shortcut(b'N' as i32, true, true));
    }

    #[test]
    fn a_screenshot_answer_gives_its_picture() {
        assert_eq!(snapshot_bytes(br#"{"data":"aGVsbG8="}"#), Some(b"hello".to_vec()));
        assert_eq!(snapshot_bytes(b"{}"), None);
        assert!(!stray_url_is_a_page("chrome://newtab/"));
        assert!(stray_url_is_a_page("https://sponsor.ajay.app/welcome"));
    }

    #[test]
    fn a_clean_link_keeps_what_the_page_needs() {
        assert_eq!(super::clean_link("https://a.com/p?id=4&utm_source=x&fbclid=y#top"), "https://a.com/p?id=4#top");
        assert_eq!(super::clean_link("https://a.com/p?utm_medium=m"), "https://a.com/p");
        assert_eq!(super::clean_link("https://a.com/p"), "https://a.com/p");
    }

    #[test]
    fn hide_location_overrides_are_valid_devtools_calls() {
        for on in [true, false] {
            for m in cloak_messages(on) {
                let v: serde_json::Value = serde_json::from_str(&m).unwrap();
                assert!(v["id"].is_u64() && v["method"].as_str().unwrap().starts_with("Emulation.") && v["params"].is_object());
            }
        }
        assert!(cloak_messages(true)[0].contains("UTC"));
    }

    #[test]
    fn media_reports_are_read_from_the_console() {
        let m = parse_media(&format!("{MEDIA_PREFIX}{{\"playing\":true,\"title\":\" Song \",\"artist\":\"Band\",\"duration\":200.5,\"position\":12}}")).unwrap().unwrap();
        assert_eq!((m.playing, m.title.as_str(), m.artist.as_str(), m.duration, m.position), (true, "Song", "Band", 200.5, 12.0));
        assert_eq!(parse_media(&format!("{MEDIA_PREFIX}null")), Some(None));
        assert_eq!(parse_media("hello"), None);
    }

    #[test]
    fn cefs_disabled_features_stay() {
        assert_eq!(with_feature("AperitifHelpers", "X"), "AperitifHelpers,X");
        assert_eq!(with_feature("X, ,", "X"), "X");
    }
}
