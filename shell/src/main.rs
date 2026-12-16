#![windows_subsystem = "windows"]
//! Perseus with the egui shell: its sidebar, tab strip, bars, layouts, menus, dialogs and settings, with web pages
//! drawn by CEF (`web`). Values come from MECHANICS.md.
mod anim;
mod blocker;
mod boost;
mod downloads;
mod draw;
mod default_browser;
mod links;
mod feedback;
mod ext;
mod extwin;
mod pipe;
mod relayout;
mod swoop;
mod icons_data;
mod import;
mod l10n;
mod mailcodes;
mod onboarding;
mod overlay;
mod passwords;
mod page;
mod pages;
mod settings;
mod sky;
mod shell;
mod theme;
mod updates;
mod site;
mod song_id;
mod tray;
mod telemetry;
mod search;
mod store;
mod swipe;
mod switcher;
mod web;
mod bridge;
mod zgx_codes;
mod zgx_extwin;
mod zgx_host;
mod zgx_onboarding;
mod win;

use anim::{Anims, Ease, OUT};
use eframe::egui::{self, Color32, Id, Pos2, Rect, Response, Sense, Ui, Vec2};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use theme::{motion, Palette, C};

/// The page id of an extension's popup, which is no tab.
pub const EXT_POPUP: u32 = u32::MAX;
/// A password manager's own window (`extwin`), and the hidden page its bridge speaks through.
pub const EXT_WINDOW: u32 = u32::MAX - 5;
pub const EXT_HOST: u32 = u32::MAX - 6;
/// Perseus' own extension's hidden page, where a page's tab id is asked for (ext.rs `core_page`).
pub const EXT_CORE: u32 = u32::MAX - 7;
/// Set by Restart: `main` starts the browser again once CEF has shut down.
static RESTART: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Web,
    NewTab,
    Settings,
    /// The browser's own pages (pages.rs).
    History,
    Extensions,
}

/// What a browser page's tab shows where an address goes; none for a web page or a new tab.
pub fn page_name(k: Kind) -> Option<&'static str> {
    match k {
        Kind::Settings => Some("settings"),
        Kind::History => Some("history"),
        Kind::Extensions => Some("extensions"),
        Kind::Web | Kind::NewTab => None,
    }
}

#[derive(Clone)]
pub struct Tab {
    pub id: u32,
    pub title: String,
    pub host: String,
    pub fav: Color32,
    pub pinned: bool,
    pub group: Option<u32>,
    pub asleep: bool,
    pub audio: bool,
    /// Muted from its menu (CEF's own mute; it goes when the page is closed, as a sleeping tab's is).
    pub muted: bool,
    pub kind: Kind,
    pub space: usize,
    pub born: f64,
    /// When it was last in front, in `a.now` seconds: Memory saver puts it to sleep after `sleep_after` minutes.
    pub used: f64,
    /// A web tab's address, as its page last reported it.
    pub url: String,
    /// The AI conversation it holds: kept through the site's sign-in redirect, so the tab stays in the Chats folder.
    pub chat: Option<String>,
    pub loading: bool,
    /// The site's icon once its page has sent one, and which of its icons that was.
    pub icon: Option<egui::TextureHandle>,
    pub icon_gen: u64,
    /// What its page plays, if anything (the sidebar's player).
    pub media: Option<web::Media>,
    /// When its page last began and finished loading (the address's load wash), in `a.now` seconds; -1 for never.
    pub load_at: f64,
    pub done_at: f64,
    /// When its page's snapshot was last taken.
    pub snap_at: f64,
    /// Brought back from the last run and waking: its picture shows until the page is in (`Veil`).
    pub veil_pending: bool,
    pub veil: Option<Veil>,
}

/// A region screenshot: the page as it was when asked, frozen over it while an area of it is dragged out.
pub struct Grab {
    pub path: std::path::PathBuf,
    pub asked: f64,
    /// The page's place in the window, in points.
    pub rect: Rect,
    pub host: String,
    pub img: Option<image::RgbaImage>,
    pub tex: Option<egui::TextureHandle>,
    /// Where the drag began.
    pub from: Option<Pos2>,
}

/// A reopened tab's picture while its page loads behind it (features/page_wake.luau): blurred and greyed, then, as the
/// page is ready, focusing (blur to sharp, grey to colour, 1.04 to 1) over 600 ms, when the page shows over it.
#[derive(Clone)]
pub struct Veil {
    pub sharp: egui::TextureHandle,
    /// Blurred and greyed.
    pub soft: egui::TextureHandle,
    pub since: f64,
    pub focus_at: Option<f64>,
}

/// page_wake.luau FOCUS: half of tokens' `resolve` (1200 ms).
pub const VEIL_FOCUS: f64 = 0.6;
/// A page still loading after this long shows anyway: some never stop.
const VEIL_LONGEST: f64 = 8.0;

impl Veil {
    /// How far it has focused, 0 to 1.
    pub fn focus(&self, now: f64) -> f32 { self.focus_at.map(|f| ((now - f) / VEIL_FOCUS).clamp(0.0, 1.0) as f32).unwrap_or(0.0) }
}

/// Where a page's snapshot is kept: by its address, in the profile.
fn snapshot_path(url: &str) -> std::path::PathBuf {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    store::profile().join("Snapshots").join(format!("{h:016x}.jpg"))
}

/// Snapshots of pages not seen in 30 days go, on a thread: the folder kept one per address ever opened.
fn prune_snapshots() {
    std::thread::spawn(|| {
        let Ok(dir) = std::fs::read_dir(store::profile().join("Snapshots")) else { return };
        let month = std::time::Duration::from_secs(30 * 24 * 3600);
        for e in dir.flatten() {
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > month);
            if old {
                let _ = std::fs::remove_file(e.path());
            }
        }
    });
}

/// The picture and its blurred, greyed copy: made small, blurred, and drawn at the page's size, which blurs it more.
fn veil_textures(ctx: &egui::Context, id: u32, url: &str) -> Option<(egui::TextureHandle, egui::TextureHandle)> {
    let img = image::open(snapshot_path(url)).ok()?.to_rgba8();
    let to_color = |i: &image::RgbaImage| egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw());
    let small_w = 240u32;
    let small_h = (img.height() as f32 * small_w as f32 / img.width().max(1) as f32).round().max(1.0) as u32;
    let mut soft = image::imageops::blur(&image::imageops::resize(&img, small_w, small_h, image::imageops::FilterType::Triangle), 3.5);
    // Greyed to 40 % of its colour (GREY).
    for px in soft.pixels_mut() {
        let [r, g, b, a] = px.0;
        let l = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
        let mix = |c: u8| (l + (c as f32 - l) * 0.4).round().clamp(0.0, 255.0) as u8;
        px.0 = [mix(r), mix(g), mix(b), a];
    }
    let opts = egui::TextureOptions::LINEAR;
    Some((ctx.load_texture(format!("veil{id}"), to_color(&img), opts), ctx.load_texture(format!("veil_soft{id}"), to_color(&soft), opts)))
}

impl App {
    /// The last picture taken of `url`'s page, for a tab's hover card.
    pub fn preview(&mut self, ctx: &egui::Context, url: &str) -> Option<egui::TextureHandle> {
        for (path, at, tex) in self.previews_in.lock().unwrap().drain(..) {
            self.previews.insert(path, (at, tex));
        }
        let path = snapshot_path(url);
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let old = match self.previews.get(&path) {
            Some((at, tex)) if *at == modified => return tex.clone(),
            Some((_, tex)) => tex.clone(),
            None => None,
        };
        // Decoded on a thread; the older picture, if any, shows meanwhile.
        self.previews.insert(path.clone(), (modified, old.clone()));
        let (inbox, ctx) = (self.previews_in.clone(), ctx.clone());
        std::thread::spawn(move || {
            let tex = modified.and_then(|_| image::open(&path).ok()).map(|img| {
                let img = img.resize(576, 1200, image::imageops::FilterType::Triangle).to_rgba8();
                let c = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                ctx.load_texture(format!("preview:{}", path.display()), c, egui::TextureOptions::LINEAR)
            });
            inbox.lock().unwrap().push((path, modified, tex));
            ctx.request_repaint();
        });
        old
    }
}

/// A sign-in a page reported that isn't saved yet: its tab and site, the account (which the offer may edit) and the
/// password, and whether it changes a saved account's password.
pub struct LoginOffer {
    pub tab: u32,
    pub origin: String,
    pub user: String,
    pub pass: String,
    pub update: bool,
}

#[derive(Clone)]
pub struct Group {
    pub id: u32,
    pub name: String,
    pub color: usize,
    pub open: bool,
    pub space: usize,
}

/// An install from the Web Store: the job a thread fills in, and its card.
pub struct Install {
    pub job: Arc<Mutex<ext::Progress>>,
    pub opened: f64,
    pub closing: Option<f64>,
    /// Hidden while it downloads; it comes back when it has a question or is done.
    pub hidden: bool,
    pub seen: ext::Stage,
    /// "Pin to toolbar", ticked on the done card.
    pub pin: bool,
}

pub struct Space {
    pub name: String,
    pub icon: &'static str,
    /// Its colour, an index into `theme::SPACE_COLORS`.
    pub color: usize,
}

impl Space {
    /// A space as it was saved; an icon no longer offered becomes a sparkle.
    fn from_saved((name, icon, color): (String, String, usize)) -> Space {
        Space { name, icon: theme::SPACE_ICONS.iter().find(|i| **i == icon).copied().unwrap_or("sparkle"), color: color % theme::SPACE_COLORS.len() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// A screenshot of an area of the page the person drags out.
    Screenshot,
    None,
    Activate(u32),
    Close(u32),
    NewTab,
    Duplicate(u32),
    Pin(u32, bool),
    Sleep(u32),
    /// Mutes a tab, or unmutes it.
    Mute(u32),
    SleepOthers(u32),
    CloseOthers(u32),
    CloseBelow(u32),
    CloseAbove(u32),
    ToggleGroup(u32),
    NewGroup(u32),
    ToggleSidebar,
    Settings(&'static str),
    Set(&'static str, String),
    Back,
    Forward,
    Reload,
    Minimize,
    Maximize,
    AskQuit,
    Quit,
    SwitchSpace(usize),
    NewSpace,
    CloseDialog,
    Bookmark,
    /// Takes a bookmark off by its address (the bookmarks bar's Delete).
    Unbookmark(String),
    /// A link opened in a new tab behind the current one.
    OpenTabBehind(String),
    /// The bookmarks bar's folders: `new` (name, the bookmark to put in it), `rename` (old name, Some(new)), `delete`
    /// (its bookmarks go back on the bar), `move` (folder to move bookmark `url` into; "" for the bar itself),
    /// `ask` (the new-folder dialog, for bookmark `url`), `ask_rename`.
    Folder { op: &'static str, name: String, url: Option<String> },
    /// A bookmark's name (empty: its icon alone on the bar); `AskRename` asks for it.
    RenameBookmark(String, String),
    AskRenameBookmark(String),
    /// A bookmark shown as its icon alone, or with its name again.
    BookmarkIconOnly(String),
    Toast(String),
    /// Registers Perseus as a browser and opens Windows' Default apps at it.
    MakeDefault,
    /// A download's own: open, show, remove, delete, pause, resume, cancel, retry; `clear` (id 0) clears the list.
    DlOp(u32, &'static str),
    /// Check for updates (the space menu); Restart to update, once one is staged (`updates`).
    CheckUpdates,
    RestartToUpdate,
    /// Send feedback's dialog.
    Feedback,
    Omnibox,
    Navigate(String),
    /// A web page in a new tab beside the active one (a link meant for a new window).
    OpenTab(String),
    /// The active tab goes to this address as it is.
    Go(String),
    /// The command menu: centred, and what's picked opens in a new tab when `true`.
    CommandMenu(bool),
    Find,
    Zoom(i32),
    DevTools,
    ViewSource,
    Print,
    OpenDownloads,
    ClearData,
    NewFolder,
    ClearTabs,
    /// The sidebar's Archive: ask, then put the loose tabs away.
    ArchiveAsk,
    ArchiveTabs,
    /// Opens an archived tab again (by address) and takes it off the list.
    Unarchive(String),
    /// The page menu's commands, on tab `id`.
    Download(u32, String),
    CopyText(String),
    CopyImage(u32, String),
    Inspect(u32, i32, i32),
    /// Takes a conversation off the Chats folder.
    ForgetChat(String),
    ReopenClosed,
    FoldAll(bool),
    Copy(String),
    /// The waiting sign-in's answer: "save", "never" (for its site) or "later".
    LoginAnswer(&'static str),
    /// Fills saved sign-in `i` into the active page.
    FillLogin(usize),
    DeleteLogin(usize),
    /// Offers to save passwords on this site again.
    UnNever(String),
    /// The site's passwords, hung from this button.
    PasswordsPop(Rect),
    /// Ctrl+Tab (true: with Shift): the tab switcher opens, or steps.
    CycleTab(bool),
    /// Asks Windows Hello first: always (true), or when Settings › Passwords › Confirm before filling is on.
    Confirm(Box<Act>, bool),
    /// Settings shows saved password `i` in full.
    ShowPassword(usize),
    /// Settings › Passwords › Password check: runs it.
    CheckPasswords,
    /// Settings › Saved passwords › Add: its dialog, then the sign-in (site, username, password).
    AddPassword,
    AddLogin(String, String, String),
    /// Settings › Saved passwords › Export…: a CSV in Downloads (after Windows Hello).
    ExportPasswords,
    /// Split view: the active tab beside this one, and back to one page.
    Split(u32),
    Unsplit,
    PrivateWindow,
    /// The browsers to import from, in a menu; then one of them by id.
    ImportMenu,
    Import(&'static str),
    /// Extensions: from the Web Store by id, from a folder, on/off, removed, its popup (or options) opened, by id.
    InstallExt(String),
    /// The install card's question: add it, or not.
    InstallAnswer(bool),
    /// The install card's Hide, Done or Close (pinning it first when ticked).
    InstallClose,
    ExtFolder,
    ExtToggle(String),
    ExtRemove(String),
    ExtOpen(String),
    /// Pins it to the toolbar, or unpins it.
    ExtPin(String),
    /// Opens one of the browser's pages (History, Extensions) in a tab of its own, or goes to the one open.
    Page(Kind),
    /// History: one page forgotten.
    ForgetVisit(String),
    Restart,
    /// Settings › Spaces: the edit dialog for a space, and deleting one (its tabs go to the first space left).
    EditSpace(usize),
    DeleteSpace(usize),
    /// A dragged tab takes the second one's place (and its pinning and folder).
    MoveTab(u32, u32),
}

pub struct Shot {
    path: String,
    frames: u32,
    asked: bool,
}

pub struct App {
    pub pal: Palette,
    pal_from: Palette,
    pal_to: Palette,
    pal_t0: f64,
    pub a: Anims,
    pub set: HashMap<&'static str, String>,
    pub tabs: Vec<Tab>,
    pub groups: Vec<Group>,
    pub spaces: Vec<Space>,
    pub space: usize,
    pub active: u32,
    next_id: u32,
    pub list_w: f32,
    pub peeking: bool,
    pub peek_edge: Option<f64>,
    pub peek_leave: Option<f64>,
    pub menu: Option<overlay::Menu>,
    pub dialog: Option<overlay::Dialog>,
    pub omni: Option<overlay::Omni>,
    /// The new tab's own field.
    pub nt: overlay::NtField,
    /// What History's and Extensions' search boxes hold.
    pub hist_q: String,
    pub ext_q: String,
    /// Site icons by host, from the profile's copies, for History's rows.
    pub icon_cache: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    pub tip: overlay::TipState,
    pub toast: Option<(String, f64)>,
    /// A region screenshot under way (`overlay::draw_grab`).
    pub grab: Option<Grab>,
    pub pop: Option<overlay::Pop>,
    pub spin: u32,
    pub route: &'static str,
    pub set_search: String,
    pub maximized: bool,
    pub reveal_since: Option<f64>,
    pub relayout: relayout::Relayout,
    acts: Vec<Act>,
    shot: Option<Shot>,
    pub strip_scroll: f32,
    pub light: bool,
    /// The tab the sidebar's player is for, and until when it stays without sound (`shell::player_tab`).
    pub player: Option<(u32, f64)>,
    /// Naming the song that plays, written by its thread (`shell::media_player`).
    pub song: std::sync::Arc<std::sync::Mutex<Option<shell::SongId>>>,
    pub demo: Option<String>,
    /// Tabs closed this session, newest last (Reopen closed tabs, Ctrl+Shift+T).
    pub closed: Vec<Tab>,
    pub system_light: bool,
    pub tray_custom: bool,
    /// The appearance tray as it was last drawn, and when: a theme picked in it sweeps from it.
    pub tray_rect: Option<(Rect, f64)>,
    swipe_gpu: Option<std::sync::Arc<swipe::Gpu>>,
    /// A theme change waiting for the window's picture: where it sweeps from, whether it fades, when it asked.
    swipe_want: Option<(Option<Rect>, bool, f64)>,
    swipe: Option<swipe::Swipe>,
    pub dl: downloads::State,
    pub hwnd: Option<isize>,
    /// The first run, while it shows (onboarding.rs): the whole window, before the browser.
    pub onboarding: Option<onboarding::Onboarding>,
    covers: Option<bool>,
    /// The active page holds the screen (its fullscreen), and whether the window was fullscreen before.
    page_full: Option<bool>,
    /// The window as it is now (maximized, fullscreen, where it sits), written as the browser quits for the next run.
    win_state: store::WindowState,
    pub web: web::Web,
    /// Where web pages go this frame (two in split view): tab, rect, corner radius, whether its top is round
    /// (`page::web`).
    pub page_rects: Vec<(u32, Rect, f32, bool)>,
    /// What was drawn over the page this frame without an area of its own size: rect and corner radius.
    pub overs: Vec<(Rect, f32)>,
    /// The tab being dragged to a new place.
    pub dragging: Option<u32>,
    /// Tabs opened behind the current one since it became current (they line up after it, in order).
    behind: (u32, Vec<u32>),
    /// Split view: the two tabs, left then right, and the left one's share of the width.
    pub split: Option<(u32, u32, f32)>,
    pub bookmarks: Vec<store::Bookmark>,
    /// The bookmarks bar's folders, in order (`store::load_folders`, and any a bookmark names).
    pub folders: Vec<String>,
    pub archived: Vec<store::Bookmark>,
    pub chats: Vec<store::Bookmark>,
    pub exts: Vec<ext::Info>,
    /// What an extension's popup hangs from (the button clicked), and whether one is open.
    pub ext_anchor: Rect,
    pub ext_popup: Option<Rect>,
    pub ext_window: Option<extwin::ExtWindow>,
    /// The extension whose hidden page is open for its bridge.
    pub ext_host: Option<String>,
    /// Extensions changed since the start: Chromium takes them at the next.
    pub ext_restart: bool,
    /// Web Store installs finishing on their threads: the name, or what went wrong.
    ext_jobs: Arc<Mutex<Vec<Result<String, String>>>>,
    /// An install from the Web Store and its card (features/navbar/extensions.luau, "Adding from the Chrome Web Store").
    pub install: Option<Install>,
    /// Where the extension's popup was last placed.
    ext_rect: Rect,
    /// Hover cards' page pictures, by snapshot file, kept until the file changes.
    /// The space the sidebar's foot last scrolled into view.
    pub space_shown: usize,
    previews: HashMap<std::path::PathBuf, (Option<std::time::SystemTime>, Option<egui::TextureHandle>)>,
    /// Pictures decoded on a thread, waiting for the next frame: hover cards' and waking tabs' (tab, when it woke).
    previews_in: Arc<Mutex<Vec<(std::path::PathBuf, Option<std::time::SystemTime>, Option<egui::TextureHandle>)>>>,
    veils_in: Arc<Mutex<Vec<(u32, f64, egui::TextureHandle, egui::TextureHandle)>>>,
    pub history: store::History,
    pub suggest: search::Suggester,
    /// The find bar's text, while it's open.
    pub find: Option<String>,
    /// Sites waiting for an answer about a permission: ticket, origin, what.
    pub perms: Vec<(u64, String, String)>,
    /// Saved passwords, and a sign-in waiting to be saved.
    pub vault: passwords::Vault,
    pub login_offer: Option<LoginOffer>,
    /// Where the address's key was drawn last frame, for the save offer to hang from.
    pub key_rect: Option<Rect>,
    /// The saved password Settings shows in full.
    pub shown_pw: Option<usize>,
    /// Ctrl+Tab's row of tabs, while Ctrl is held.
    pub switcher: Option<switcher::Switcher>,
    /// A sign-in code being looked for in the email, for a page's code field.
    pub code: Option<mailcodes::Offer>,
    /// The mailboxes' hidden pages: where you're signed in, and what they're doing.
    pub mail: mailcodes::Mail,
    /// What Windows Hello let through, for the next frame.
    pub confirmed: Arc<Mutex<Vec<Act>>>,
    /// The password check's last run.
    pub pw_check: Arc<Mutex<passwords::Check>>,
    /// Settings › Saved passwords' search.
    pub pw_query: String,
    saved_at: f64,
}


impl App {
    fn new(cc: &eframe::CreationContext) -> App {
        draw::install_fonts(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let mut set = HashMap::new();
        for (k, v) in settings::DEFAULTS {
            set.insert(*k, v.to_string());
        }
        let pal = Palette::build(false, "stone", None);
        let bookmarks = store::load_bookmarks();
        let mut app = App {
            pal: pal.clone(),
            pal_from: pal.clone(),
            pal_to: pal,
            pal_t0: -10.0,
            a: Anims { scale: 1.0, ..Default::default() },
            set,
            tabs: vec![],
            groups: vec![],
            spaces: vec![
                Space { name: "Work".into(), icon: "briefcase", color: 4 },
                Space { name: "Personal".into(), icon: "house", color: 5 },
                Space { name: "Research".into(), icon: "flask-conical", color: 6 },
            ],
            space: 0,
            active: 0,
            next_id: 1,
            list_w: theme::size::SIDEBAR,
            peeking: false,
            peek_edge: None,
            peek_leave: None,
            menu: None,
            dialog: None,
            omni: None,
            nt: Default::default(),
            hist_q: String::new(),
            ext_q: String::new(),
            icon_cache: Default::default(),
            tip: Default::default(),
            toast: None,
            grab: None,
            pop: None,
            spin: 0,
            route: "appearance",
            set_search: String::new(),
            maximized: false,
            reveal_since: None,
            relayout: Default::default(),
            acts: vec![],
            shot: None,
            strip_scroll: 0.0,
            light: false,
            player: None,
            song: Default::default(),
            demo: None,
            closed: vec![],
            system_light: false,
            tray_custom: false,
            tray_rect: None,
            swipe_gpu: None,
            swipe_want: None,
            swipe: None,
            dl: Default::default(),
            hwnd: win::hwnd(cc),
            onboarding: None,
            covers: None,
            page_full: None,
            win_state: store::load_window(),
            web: web::Web::new(&cc.egui_ctx, win::hwnd(cc)),
            page_rects: vec![],
            overs: vec![],
            dragging: None,
            behind: (0, vec![]),
            split: None,
            folders: {
                let mut f = store::load_folders();
                for b in &bookmarks {
                    if !b.folder.is_empty() && !f.contains(&b.folder) {
                        f.push(b.folder.clone());
                    }
                }
                f
            },
            bookmarks,
            archived: store::load_archived(),
            // A private window keeps none, and shows none of the main window's.
            chats: if store::private() { vec![] } else { store::load_chats() },
            exts: ext::installed(),
            ext_anchor: Rect::NOTHING,
            ext_popup: None,
            ext_restart: false,
            ext_jobs: Default::default(),
            install: None,
            ext_rect: Rect::NOTHING,
            previews: HashMap::new(),
            previews_in: Default::default(),
            veils_in: Default::default(),
            space_shown: usize::MAX,
            history: store::History::load(),
            suggest: Default::default(),
            find: None,
            perms: vec![],
            vault: passwords::Vault::load(),
            login_offer: None,
            key_rect: None,
            shown_pw: None,
            switcher: None,
            code: None,
            mail: Default::default(),
            confirmed: Default::default(),
            ext_window: None,
            ext_host: None,
            pw_check: Default::default(),
            pw_query: String::new(),
            saved_at: 0.0,
        };
        let loaded = store::load_settings();
        // Windows' own language until one is picked.
        app.set.insert("language", l10n::system().into());
        // Someone who has used the browser before has had their first run.
        if !loaded.is_empty() {
            app.set.insert("onboarded", "1".into());
        }
        for (k, v) in loaded {
            if let Some((key, _)) = settings::DEFAULTS.iter().find(|(d, _)| *d == k) {
                app.set.insert(key, v);
            }
        }
        l10n::set(app.opt("language"));
        blocker::set_on(app.flag("block_trackers"));
        blocker::start();
        prune_snapshots();
        let saved = store::load_spaces();
        if !saved.is_empty() {
            app.spaces = saved.into_iter().map(Space::from_saved).collect();
        }
        // Last run's tabs come back asleep, but for the one that was in front. A private window starts empty.
        let session = if store::private() { vec![] } else { store::load_session() };
        for s in session {
            let mut t = app.make_tab(&s.title, "", Kind::Web);
            set_address(&mut t, &s.url);
            t.title = if s.title.is_empty() { t.host.clone() } else { s.title.clone() };
            t.pinned = s.pinned;
            t.muted = s.muted;
            if s.muted {
                app.web.set_muted(t.id, true);
            }
            t.space = s.space.min(app.spaces.len() - 1);
            t.born = -10.0;
            t.asleep = !s.active;
            t.icon = cached_icon(&cc.egui_ctx, &t.host, t.id);
            if s.active {
                app.active = t.id;
                app.web.open(t.id, &s.url);
                t.veil_pending = true;
            }
            app.tabs.push(t);
        }
        if app.tab(app.active).is_none() {
            let first = app.make_tab("New tab", "", Kind::NewTab);
            app.active = first.id;
            app.tabs.push(first);
        }
        win::setup(app.hwnd);
        if store::private() {
            win::exclude_from_capture(app.hwnd, !app.flag("allow_screenshots"));
        }
        app
    }

    /// Memory saver: web tabs out of sight for `sleep_after` minutes close their page, as Sleep does; one playing or
    /// pinned stays awake.
    fn sleep_idle(&mut self) {
        let now = self.a.now;
        let shown = self.split.map(|(a, b, _)| [self.active, a, b]).unwrap_or([self.active; 3]);
        for t in self.tabs.iter_mut().filter(|t| shown.contains(&t.id)) {
            t.used = now;
        }
        let Some(secs) = self.opt("sleep_after").parse::<f64>().ok().filter(|_| self.flag("memory_saver")).map(|m| m * 60.0) else { return };
        let idle: Vec<u32> = self.tabs.iter().filter(|t| t.kind == Kind::Web && !t.asleep && !t.audio && !t.pinned && now - t.used > secs && self.web.has(t.id)).map(|t| t.id).collect();
        for id in idle {
            self.push(Act::Sleep(id));
        }
    }

    fn make_tab(&mut self, title: &str, host: &str, kind: Kind) -> Tab {
        let id = self.next_id;
        self.next_id += 1;
        Tab {
            id,
            title: title.into(),
            host: host.into(),
            fav: self.pal[C::text_tertiary],
            pinned: false,
            group: None,
            asleep: false,
            audio: false,
            muted: false,
            kind,
            space: self.space,
            born: self.a.now,
            used: self.a.now,
            url: String::new(),
            chat: None,
            loading: false,
            icon: None,
            icon_gen: 0,
            media: None,
            load_at: -1.0,
            done_at: -1.0,
            snap_at: -1.0,
            veil_pending: false,
            veil: None,
        }
    }

    /// What an import found, kept: new pages in history and bookmarks not already saved; how many of each.
    pub fn take_import(&mut self, found: import::Found) -> (usize, usize) {
        let pages = self.history.import(found.visits);
        self.history.save();
        let had = self.bookmarks.len();
        for b in found.bookmarks {
            if !self.bookmarks.iter().any(|x| x.url == b.url) {
                self.bookmarks.push(b);
            }
        }
        store::save_bookmarks(&self.bookmarks);
        (pages, self.bookmarks.len() - had)
    }

    pub fn opt(&self, k: &str) -> &str { self.set.get(k).map(|s| s.as_str()).unwrap_or("") }
    pub fn flag(&self, k: &str) -> bool { self.opt(k) == "1" }
    /// Where sign-ins are filled from (Settings › Passwords): the one picked, else the manager whose extension is on,
    /// else Perseus Passwords.
    pub fn manager(&self) -> &'static str {
        let picked = self.opt("password_manager");
        if let Some(m) = passwords::MANAGERS.iter().find(|m| m.0 == picked) {
            return m.0;
        }
        "builtin"
    }
    /// Every frame while `animating`; otherwise one frame each `ms` (none at 0) for what only changes slowly.
    pub fn live(&mut self, ctx: &egui::Context, animating: bool, ms: u64) {
        if animating {
            self.a.busy = true;
        } else if ms > 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(ms));
        }
    }
    pub fn c(&self, c: C) -> Color32 { self.pal[c] }

    pub fn tab(&self, id: u32) -> Option<&Tab> { self.tabs.iter().find(|t| t.id == id) }
    pub fn active_tab(&self) -> Option<&Tab> { self.tab(self.active) }
    /// The address field's star: filled while the page is saved.
    pub fn star(&self) -> &'static str {
        let saved = self.active_tab().is_some_and(|t| t.kind == Kind::Web && self.bookmarks.iter().any(|b| b.url == t.url));
        if saved { "star-filled" } else { "star" }
    }
    /// Tabs listed in the current space (pins are shared across spaces, as the sidebar's pins are).
    /// The space's tabs in order, a split's second half beside its first (outside groups).
    pub fn listed(&self) -> Vec<Tab> {
        // A conversation with an AI shows in the Chats folder instead, while it's on.
        let in_chats = |t: &Tab| self.flag("show_chats") && t.chat.is_some();
        let mut list: Vec<Tab> = self.tabs.iter().filter(|t| !t.pinned && t.space == self.space && !in_chats(t)).cloned().collect();
        if let Some((a, b)) = self.split_pair(&list) {
            let (ia, ib) = (list.iter().position(|t| t.id == a).unwrap(), list.iter().position(|t| t.id == b).unwrap());
            let (first, second) = if ia < ib { (ia, ib) } else { (ib, ia) };
            let t = list.remove(second);
            list.insert(first + 1, t);
        }
        list
    }
    /// The split's two tabs when both are in `list` and in no group, in list order.
    pub fn split_pair(&self, list: &[Tab]) -> Option<(u32, u32)> {
        let (a, b, _) = self.split?;
        let ok = |id| list.iter().any(|t| t.id == id && t.group.is_none());
        (ok(a) && ok(b)).then_some((a, b))
    }
    pub fn pins(&self) -> Vec<Tab> { self.tabs.iter().filter(|t| t.pinned).cloned().collect() }

    pub fn placement(&self) -> &str { self.opt("placement") }
    /// navbar/model.luau `M.horizontal`: tabs along the top.
    pub fn horizontal(&self) -> bool { matches!(self.placement(), "compact" | "docked") }
    pub fn collapsed(&self) -> bool { self.horizontal() || !self.flag("show_sidebar") }
    pub fn nested(&self) -> bool { self.placement() == "sidebar" && self.opt("sidebar_bar") == "page" }
    pub fn right_side(&self) -> bool { self.placement() == "sidebar" && self.opt("sidebar_side") == "right" }

    pub fn push(&mut self, a: Act) {
        if a != Act::None {
            self.acts.push(a);
        }
    }

    /// A hit area with an eased hover (0..1) under `key`.
    pub fn hot(&mut self, ui: &Ui, rect: Rect, key: &str, sense: Sense) -> (Response, f32) {
        let r = ui.interact(rect, Id::new(key), sense);
        let h = self.a.to(&format!("hot:{key}"), if r.hovered() { 1.0 } else { 0.0 }, motion::FAST, OUT);
        (r, h)
    }

    /// The one icon button (kit/button icon_button): a 28-point box, raised fill on hover, 0.94 press.
    pub fn icon_button(&mut self, ui: &Ui, rect: Rect, key: &str, icon: &str, glyph: f32, tip: &str, keys: Option<&str>, enabled: bool) -> bool {
        let (r, h) = self.hot(ui, rect, key, if enabled { Sense::click() } else { Sense::hover() });
        let press = self.a.to(&format!("press:{key}"), if r.is_pointer_button_down_on() && enabled { motion::PRESS_SCALE } else { 1.0 }, 160.0, Ease::Spring { bounce: 0.3 });
        let p = ui.painter();
        draw::fill(p, draw::scale(rect, press), theme::radius::CONTROL, theme::fade(self.c(C::raised), h * enabled as u8 as f32));
        let ink = if !enabled { self.c(C::text_faint) } else { theme::lerp_color(self.c(C::text_secondary), self.c(C::text), h) };
        draw::icon(ui, icon, rect.center(), glyph * press, ink);
        if !tip.is_empty() {
            self.tip.offer(key, rect, tip, keys, r.hovered());
        }
        r.clicked() && enabled
    }

    /// A new theme or tint sweeps across the window (kit/theme_swipe): the window is pictured at this frame's end,
    /// and the palette applies at once under that picture as it arrives. Seeds and text size ease instead.
    fn swipe_theme(&mut self, ctx: &egui::Context) {
        let origin = self.tray_rect.filter(|t| t.1 == self.a.now).map(|t| t.0);
        self.swipe_want = Some((origin, self.flag("reduce_motion"), self.a.now));
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(swipe::TAG)));
    }

    /// The picture a theme change asked for: the palette jumps under it and the sweep starts.
    fn take_swipe(&mut self, ctx: &egui::Context) {
        let Some((origin, fade, asked)) = self.swipe_want else { return };
        let img = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, user_data, .. }
                    if user_data.data.as_ref().and_then(|d| d.downcast_ref::<&str>()) == Some(&swipe::TAG) => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = img {
            self.swipe_want = None;
            self.set_theme_now();
            self.swipe = Some(swipe::Swipe::new(ctx, &img, origin, self.pal[C::accent], self.a.now, fade));
        } else if self.a.now - asked > 0.5 {
            // No picture came: the change eases as any other.
            self.swipe_want = None;
            self.set_theme();
        } else {
            self.a.busy = true;
        }
    }

    fn set_theme_now(&mut self) {
        self.set_theme();
        self.pal = self.pal_to.clone();
        self.pal_t0 = -10.0;
    }

    /// `--demo`: opens a menu, dialog or page a few frames in, for checks.
    fn run_demo(&mut self, ctx: &egui::Context) {
        let Some(d) = self.demo.clone() else { return };
        let frame = ctx.cumulative_frame_nr();
        // The screenshot wants the page in first.
        if d == "grab" {
            if self.a.now < 6.0 || self.grab.is_some() || self.a.peek("demo_grab").is_some() {
                return;
            }
            self.a.set("demo_grab", 1.0);
        } else if let Some(url) = d.strip_prefix("download:") {
            // A download 3 s in, as if clicked mid-page, then the dropdown open 6.5 s in.
            let n = self.a.peek("demo_step").unwrap_or(0.0);
            let due = [3.0, 6.5];
            if n as usize >= due.len() || self.a.now < due[n as usize] {
                self.a.busy = true;
                return;
            }
            self.a.set("demo_step", n + 1.0);
            if n == 0.0 {
                if let Some(&(_, page, ..)) = self.page_rects.iter().find(|r| r.0 == self.active) {
                    self.dl.press = Some((page.center() + Vec2::new(120.0, 60.0), self.a.now));
                }
                self.push(Act::Download(self.active, url.to_string()));
            } else {
                overlay::toggle_pop(self, "downloads", Rect::from_min_size(Pos2::new(14.0, 860.0), Vec2::splat(28.0)));
            }
            return;
        } else if d == "swipe" || d == "relayout" {
            // A theme and a layout change, 3 s in and again 7 s in, for frame-by-frame checks.
            let n = self.a.peek("demo_step").unwrap_or(0.0);
            let due = [3.0, 7.0];
            if n as usize >= due.len() || self.a.now < due[n as usize] {
                self.a.busy = true;
                return;
            }
            self.a.set("demo_step", n + 1.0);
            let back = n as usize == 1;
            if d == "swipe" {
                self.push(Act::Set("theme", if back { "dark" } else { "light" }.into()));
            } else {
                self.push(Act::Set("placement", if back { "sidebar" } else { "docked" }.into()));
            }
            return;
        } else if frame != 5 {
            return;
        }
        let at = Rect::from_min_size(Pos2::new(140.0, 200.0), Vec2::ZERO);
        match d.as_str() {
            "settings" => self.apply(ctx, Act::Settings("appearance")),
            "general" => self.apply(ctx, Act::Settings("general")),
            "extensions" => self.apply(ctx, Act::Page(Kind::Extensions)),
            "history" => self.apply(ctx, Act::Page(Kind::History)),
            "extmenu" => {
                let items = shell::extensions_menu(self);
                overlay::open_menu(self, "demo", Rect::from_min_size(Pos2::new(1200.0, 40.0), Vec2::new(26.0, 26.0)), true, items, 260.0, false);
            }
            "grab" => self.apply(ctx, Act::Screenshot),
            "newtab" => self.apply(ctx, Act::NewTab),
            "quit" => self.dialog = Some(overlay::Dialog::quit(self.a.now, self.tabs.len())),
            "space" => self.dialog = Some(overlay::Dialog::new_space(self.a.now, 4)),
            "omni" => {
                self.omni_anchor(Rect::from_min_size(Pos2::new(10.0, 42.0), Vec2::new(236.0, 32.0)));
                self.omni = Some(overlay::Omni::new(self.a.now));
            }
            "updatemenu" => {
                let items = shell::spaces_menu(self);
                overlay::open_menu(self, "spaces", Rect::from_min_size(Pos2::new(12.0, 8.0), Vec2::new(90.0, 26.0)), true, items, theme::size::MENU_W, true);
            }
            "sidemenu" => {
                let items = shell::section_menu(self);
                overlay::open_menu(self, "demo", at, true, items, theme::size::MENU_W, false);
            }
            "menu" => {
                let t = self.active_tab().cloned().unwrap();
                let items = shell::tab_menu(self, &t);
                overlay::open_menu(self, "demo", at, true, items, theme::size::MENU_W, false);
            }
            "appmenu" => {
                let items = shell::app_menu(self);
                overlay::open_menu(self, "demo", Rect::from_min_size(Pos2::new(1300.0, 40.0), Vec2::new(26.0, 26.0)), true, items, theme::size::MENU_W, false);
            }
            "siteinfo" => overlay::toggle_pop(self, "siteinfo", Rect::from_min_size(Pos2::new(17.0, 46.0), Vec2::splat(22.0))),
            "sitemenu" => overlay::toggle_pop(self, "sitemenu", Rect::from_min_size(Pos2::new(194.0, 46.0), Vec2::splat(24.0))),
            "addrmenu" => {
                let items = shell::address_menu_pub(self);
                overlay::open_menu(self, "demo", Rect::from_min_size(Pos2::new(120.0, 60.0), Vec2::ZERO), true, items, theme::size::MENU_W, false);
            }
            "tray" => overlay::toggle_pop(self, "appearance", Rect::from_min_size(Pos2::new(1390.0, 850.0), Vec2::splat(26.0))),
            "traycustom" => {
                self.tray_custom = true;
                overlay::toggle_pop(self, "appearance", Rect::from_min_size(Pos2::new(1390.0, 850.0), Vec2::splat(26.0)));
            }
            "downloads" => overlay::toggle_pop(self, "downloads", Rect::from_min_size(Pos2::new(14.0, 860.0), Vec2::splat(28.0))),
            "peek" => {
                self.set.insert("show_sidebar", "0".into());
                self.peeking = true;
            }
            _ => {}
        }
    }

    fn set_theme(&mut self) {
        // Auto follows Windows' app mode (`systemLight`).
        let light = match self.opt("theme") {
            "light" => true,
            "system" => self.system_light,
            _ => false,
        };
        let seed = Some(self.opt("seed")).filter(|s| s.len() == 6).map(theme::hex);
        // A private window keeps its own dark violet, whatever the appearance.
        let light = light && !store::private();
        let target = if store::private() { Palette::private() } else { Palette::build(light, self.opt("tint"), seed) };
        let k = [0.92, 1.0, 1.08, 1.16][self.opt("text_size").parse::<usize>().unwrap_or(2).clamp(1, 4) - 1];
        draw::set_text_scale(k);
        self.pal_from = self.pal.clone();
        self.pal_to = target;
        self.pal_t0 = self.a.now;
        self.light = light;
    }

    fn apply(&mut self, ctx: &egui::Context, act: Act) {
        match act {
            Act::None => {}
            Act::Activate(id) => {
                // The tab left is the last one used, for Ctrl+Tab's order.
                let (left, now) = (self.active, self.a.now);
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == left && left != id) {
                    t.used = now;
                }
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.asleep = false;
                    if t.kind == Kind::Web && !self.web.has(id) {
                        self.web.open(id, &t.url);
                        t.veil_pending = true;
                    }
                    if t.kind == Kind::Settings {
                        self.route = if self.route.is_empty() { "general" } else { self.route };
                    }
                }
                self.active = id;
            }
            Act::Close(id) => self.close_tabs(&[id]),
            Act::NewTab => {
                let mut t = self.make_tab("New tab", "", Kind::NewTab);
                t.group = None;
                let id = t.id;
                let at = self.tabs.iter().position(|x| x.id == self.active).map(|i| i + 1).unwrap_or(self.tabs.len());
                self.tabs.insert(at.min(self.tabs.len()), t);
                self.active = id;
            }
            Act::Duplicate(id) => {
                if let Some(t) = self.tab(id).cloned() {
                    let mut n = self.make_tab(&t.title, &t.host, t.kind);
                    n.fav = t.fav;
                    n.group = t.group;
                    n.url = t.url.clone();
                    if n.kind == Kind::Web {
                        self.web.open(n.id, &n.url);
                    }
                    let at = self.tabs.iter().position(|x| x.id == id).unwrap() + 1;
                    let nid = n.id;
                    self.tabs.insert(at, n);
                    self.active = nid;
                }
            }
            Act::Pin(id, on) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.pinned = on;
                    t.group = None;
                    t.born = self.a.now;
                }
            }
            Act::Mute(id) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.muted = !t.muted;
                    self.web.set_muted(id, t.muted);
                }
            }
            Act::Sleep(id) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.asleep = true;
                    self.web.close(id);
                }
            }
            Act::SleepOthers(id) => {
                for t in self.tabs.iter_mut().filter(|t| t.id != id && !t.pinned) {
                    t.asleep = true;
                    self.web.close(t.id);
                }
            }
            Act::CloseOthers(id) => {
                let ids: Vec<u32> = self.listed().iter().filter(|t| t.id != id).map(|t| t.id).collect();
                self.close_tabs(&ids);
            }
            Act::CloseBelow(id) | Act::CloseAbove(id) => {
                let list = self.listed();
                let at = list.iter().position(|t| t.id == id).unwrap_or(0);
                let below = matches!(act, Act::CloseBelow(_));
                let ids: Vec<u32> = list.iter().enumerate().filter(|(i, _)| if below { *i > at } else { *i < at }).map(|(_, t)| t.id).collect();
                self.close_tabs(&ids);
            }
            Act::ToggleGroup(g) => {
                if let Some(g) = self.groups.iter_mut().find(|x| x.id == g) {
                    g.open = !g.open;
                }
            }
            Act::NewGroup(id) => {
                let gid = self.next_id + 1000;
                self.next_id += 1;
                let n = self.groups.len();
                self.groups.push(Group { id: gid, name: "New group".into(), color: (n + 1) % theme::SWATCHES.len(), open: true, space: self.space });
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.group = Some(gid);
                }
            }
            Act::ToggleSidebar => {
                if self.horizontal() {
                    return;
                }
                let v = if self.flag("show_sidebar") { "0" } else { "1" };
                self.set.insert("show_sidebar", v.into());
                self.peeking = false;
                store::save_settings(self.set.iter());
            }
            Act::Page(kind) => {
                if let Some(t) = self.tabs.iter().find(|t| t.kind == kind && t.space == self.space) {
                    self.active = t.id;
                } else {
                    let name = page_name(kind).unwrap_or_default();
                    let title = if kind == Kind::History { "History" } else { "Extensions" };
                    let mut t = self.make_tab(l10n::t(title), name, kind);
                    t.fav = self.c(C::text_secondary);
                    let id = t.id;
                    self.tabs.push(t);
                    self.active = id;
                }
                if kind == Kind::Extensions {
                    self.exts = ext::installed();
                }
            }
            Act::ExtPin(id) => ext::set_pinned(&id, !ext::pinned().contains(&id)),
            Act::ForgetVisit(url) => self.history.forget(&url),
            Act::Settings(route) => {
                self.route = route;
                self.a.set("set_off", 0.0);
                if let Some(t) = self.tabs.iter().find(|t| t.kind == Kind::Settings && t.space == self.space) {
                    self.active = t.id;
                } else {
                    let mut t = self.make_tab("Settings", "settings", Kind::Settings);
                    t.fav = self.c(C::text_secondary);
                    let id = t.id;
                    self.tabs.push(t);
                    self.active = id;
                }
            }
            Act::Set(k, v) => {
                let relayout = k == "placement" && self.opt("placement") != v
                    || (k == "sidebar_side" || k == "sidebar_bar") && self.opt(k) != v;
                if relayout && !self.flag("reduce_motion") && self.onboarding.is_none() {
                    relayout::change(self, k, v);
                    return;
                }
                let swipes = (k == "theme" || k == "tint") && self.opt(k) != v;
                // A password manager picked without its extension: the Web Store's, added the usual way (it asks).
                if k == "password_manager" && !passwords::detected(&self.exts).contains(&v.as_str()) {
                    if let Some(id) = passwords::store_id(&v).filter(|id| !self.exts.iter().any(|e| e.id == *id)) {
                        self.push(Act::InstallExt(id.to_string()));
                    }
                }
                self.set.insert(k, v);
                if k == "tint" {
                    // A preset replaces a seed (theme_engine.luau `fromAppearance`).
                    self.set.insert("seed", String::new());
                }
                if swipes {
                    self.swipe_theme(ctx);
                } else if k == "theme" || k == "tint" || k == "seed" || k == "text_size" {
                    self.set_theme();
                }
                if k == "language" {
                    l10n::set(self.opt("language"));
                }
                if k == "block_trackers" {
                    blocker::set_on(self.flag(k));
                }
                if k == "reduce_motion" {
                    self.a.scale = if self.flag("reduce_motion") { 0.5 } else { 1.0 };
                }
                if k == "hide_location" {
                    self.web.set_hide_location(self.flag(k));
                }
                if k == "allow_screenshots" && store::private() {
                    win::exclude_from_capture(self.hwnd, !self.flag(k));
                }
                store::save_settings(self.set.iter());
            }
            Act::Back => self.web.back(self.active),
            Act::Forward => self.web.forward(self.active),
            Act::Reload => {
                self.spin += 1;
                self.web.reload(self.active);
            }
            Act::Minimize => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            Act::Maximize => {
                self.maximized = !self.maximized;
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.maximized));
            }
            Act::AskQuit => {
                if self.flag("confirm_quit") {
                    self.dialog = Some(overlay::Dialog::quit(self.a.now, self.tabs.len()));
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Act::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Act::CheckUpdates => {
                self.toast = Some((l10n::t("Checking for updates…").to_string(), self.a.now));
                let ctx = ctx.clone();
                updates::check_now(move || ctx.request_repaint());
            }
            Act::Feedback => self.dialog = Some(overlay::Dialog::feedback(self.a.now)),
            Act::RestartToUpdate => {
                updates::relaunch();
                self.a.set("update_restarting", 1.0);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Act::SwitchSpace(i) => {
                if i != self.space && i < self.spaces.len() {
                    let dir = if i > self.space { 1.0 } else { -1.0 };
                    self.a.kick("space_swipe", 28.0 * dir, 0.0, 300.0, OUT);
                    self.space = i;
                    if let Some(t) = self.listed().first() {
                        self.active = t.id;
                    }
                }
            }
            Act::NewSpace => self.dialog = Some(overlay::Dialog::new_space(self.a.now, self.spaces.len() + 1)),
            Act::CloseDialog => {
                if let Some(overlay::DKind::Permission(ticket, ..)) = self.dialog.as_ref().map(|d| d.kind.clone()) {
                    web::answer_permission(ticket, false); // nothing when it was already answered
                }
                if let Some(d) = &mut self.dialog {
                    d.closing = Some(self.a.now);
                }
            }
            Act::Bookmark => {
                let Some(t) = self.active_tab().filter(|t| t.kind == Kind::Web).cloned() else { return };
                let had = self.bookmarks.len();
                self.bookmarks.retain(|b| b.url != t.url);
                let saved = self.bookmarks.len() == had;
                if saved {
                    self.bookmarks.push(store::Bookmark { url: t.url.clone(), title: t.title.clone(), ..Default::default() });
                }
                store::save_bookmarks(&self.bookmarks);
                // With the bookmarks bar hidden the save shows nowhere else: say how to show it.
                let hint = saved && self.opt("bookmarks_bar") == "never";
                let msg = if hint { "Saved to bookmarks · Ctrl+Shift+B shows the bookmarks bar" } else if saved { "Saved to bookmarks" } else { "Removed from bookmarks" };
                self.toast = Some((msg.into(), self.a.now));
            }
            Act::Folder { op, name, url } => {
                match op {
                    "ask" => self.dialog = Some(overlay::Dialog::new_folder(self.a.now, url)),
                    "ask_rename" => self.dialog = Some(overlay::Dialog::rename_folder(self.a.now, &name)),
                    "new" => {
                        let mut n = name.clone();
                        let mut i = 2;
                        while self.folders.contains(&n) {
                            n = format!("{name} {i}");
                            i += 1;
                        }
                        self.folders.push(n.clone());
                        if let Some(b) = url.and_then(|u| self.bookmarks.iter_mut().find(|b| b.url == u)) {
                            b.folder = n;
                        }
                    }
                    "rename" => {
                        let Some(new) = url.filter(|n| !self.folders.contains(n)) else { return };
                        for f in self.folders.iter_mut().filter(|f| **f == name) {
                            *f = new.clone();
                        }
                        for b in self.bookmarks.iter_mut().filter(|b| b.folder == name) {
                            b.folder = new.clone();
                        }
                    }
                    "delete" => {
                        self.folders.retain(|f| *f != name);
                        for b in self.bookmarks.iter_mut().filter(|b| b.folder == name) {
                            b.folder.clear();
                        }
                    }
                    "move" => {
                        if let Some(b) = url.and_then(|u| self.bookmarks.iter_mut().find(|b| b.url == u)) {
                            b.folder = name;
                        }
                    }
                    _ => {}
                }
                store::save_folders(&self.folders);
                store::save_bookmarks(&self.bookmarks);
            }
            Act::AskRenameBookmark(url) => {
                let title = self.bookmarks.iter().find(|b| b.url == url).map(|b| b.title.clone()).unwrap_or_default();
                self.dialog = Some(overlay::Dialog::rename_bookmark(self.a.now, &url, &title));
            }
            Act::RenameBookmark(url, title) => {
                if let Some(b) = self.bookmarks.iter_mut().find(|b| b.url == url) {
                    b.icon_only = title.is_empty();
                    if !title.is_empty() {
                        b.title = title;
                    }
                }
                store::save_bookmarks(&self.bookmarks);
            }
            Act::BookmarkIconOnly(url) => {
                if let Some(b) = self.bookmarks.iter_mut().find(|b| b.url == url) {
                    b.icon_only = !b.icon_only && !b.title.is_empty();
                    if b.title.is_empty() {
                        // Saved without a name: it has none to show, so its page's title becomes it.
                        b.title = self.tabs.iter().find(|t| t.url == url).map(|t| t.title.clone()).or_else(|| self.history.visits.iter().find(|v| v.url == url).map(|v| v.title.clone())).unwrap_or_else(|| web::host(&url));
                    }
                }
                store::save_bookmarks(&self.bookmarks);
            }
            Act::Unbookmark(url) => {
                self.bookmarks.retain(|b| b.url != url);
                store::save_bookmarks(&self.bookmarks);
                self.toast = Some(("Bookmark deleted".into(), self.a.now));
            }
            Act::Toast(s) => self.toast = Some((s, self.a.now)),
            Act::MakeDefault => {
                std::thread::spawn(default_browser::make_default);
            }
            Act::DlOp(id, op) => {
                let d = web::downloads().into_iter().find(|d| d.id == id);
                match (op, d) {
                    ("clear", _) => web::clear_downloads(),
                    ("open", Some(d)) => {
                        let _ = std::process::Command::new("explorer").arg(&d.path).spawn();
                    }
                    ("show", Some(d)) => {
                        let _ = std::process::Command::new("explorer").arg(format!("/select,{}", d.path)).spawn();
                    }
                    ("remove", Some(d)) => web::remove_download(d.id),
                    ("delete", Some(d)) => {
                        // To the Recycle Bin, so a slip can be undone.
                        if win::recycle(&d.path) {
                            web::remove_download(d.id);
                        }
                    }
                    ("retry", Some(d)) => {
                        web::remove_download(d.id);
                        self.web.download(self.active, &d.url);
                    }
                    (op, Some(d)) => web::download_op(d.id, op),
                    _ => {}
                }
            }
            Act::Screenshot => {
                let Some(t) = self.active_tab().filter(|t| t.kind == Kind::Web && !t.asleep) else { return };
                let Some(rect) = self.web.page_rect(t.id, ctx.pixels_per_point()) else { return };
                let path = store::profile().join("grab.png");
                let _ = std::fs::remove_file(&path);
                self.web.capture(t.id, path.clone());
                self.grab = Some(Grab { path, asked: self.a.now, rect, host: t.host.clone(), img: None, tex: None, from: None });
            }
            Act::Omnibox => return self.apply(ctx, Act::CommandMenu(false)),
            Act::NewFolder => {
                let t = self.make_tab("New tab", "", Kind::NewTab);
                let tid = t.id;
                self.tabs.push(t);
                self.active = tid;
                self.apply(ctx, Act::NewGroup(tid));
            }
            // Clear tabs closes the loose tabs of this space, keeping pins and folders (sidebar `clearTabs`).
            Act::ArchiveAsk => {
                let n = self.listed().iter().filter(|t| t.group.is_none()).count();
                if n == 0 {
                    self.toast = Some(("No tabs to archive".into(), self.a.now));
                } else {
                    self.dialog = Some(overlay::Dialog::archive(self.a.now, n));
                }
            }
            Act::ArchiveTabs => {
                let loose: Vec<Tab> = self.listed().into_iter().filter(|t| t.group.is_none()).collect();
                for t in loose.iter().filter(|t| t.kind == Kind::Web && !t.url.is_empty()) {
                    self.archived.retain(|b| b.url != t.url);
                    self.archived.push(store::Bookmark { url: t.url.clone(), title: t.title.clone(), ..Default::default() });
                }
                store::save_archived(&self.archived);
                let ids: Vec<u32> = loose.iter().map(|t| t.id).collect();
                self.close_tabs(&ids);
                self.toast = Some((crate::l10n::f("Archived {} tabs", &[&ids.len()]), self.a.now));
            }
            Act::Unarchive(url) => {
                self.archived.retain(|b| b.url != url);
                store::save_archived(&self.archived);
                return self.apply(ctx, Act::OpenTab(url));
            }
            Act::Download(id, url) => self.web.download(id, &url),
            Act::CopyText(s) => ctx.copy_text(s),
            Act::CopyImage(id, src) => self.web.copy_image(id, &src),
            Act::Inspect(id, x, y) => self.web.inspect(id, x, y),
            Act::ForgetChat(url) => {
                // Its tab lives in the folder: it goes too.
                let ids: Vec<u32> = self.tabs.iter().filter(|t| t.chat.as_deref() == Some(url.as_str())).map(|t| t.id).collect();
                self.close_tabs(&ids);
                self.chats.retain(|b| b.url != url);
                store::save_chats(&self.chats);
            }
            Act::ClearTabs => {
                let ids: Vec<u32> = self.listed().iter().filter(|t| t.group.is_none()).map(|t| t.id).collect();
                let n = ids.len();
                self.close_tabs(&ids);
                self.toast = Some((crate::l10n::f("Cleared {} tabs — Ctrl+Shift+T reopens them", &[&n]), self.a.now));
            }
            Act::ReopenClosed => {
                if let Some(mut t) = self.closed.pop() {
                    t.born = self.a.now;
                    t.space = self.space;
                    t.group = t.group.filter(|g| self.groups.iter().any(|x| x.id == *g));
                    t.asleep = false;
                    if t.kind == Kind::Web {
                        self.web.open(t.id, &t.url);
                    }
                    self.active = t.id;
                    self.tabs.push(t);
                }
            }
            Act::FoldAll(open) => {
                for g in self.groups.iter_mut().filter(|g| g.space == self.space) {
                    g.open = open;
                }
                self.set.insert("chats_open", if open { "1" } else { "0" }.into());
            }
            Act::Copy(text) => {
                ctx.copy_text(text);
                self.toast = Some(("Copied".into(), self.a.now));
            }
            Act::LoginAnswer(answer) => {
                if let Some(o) = self.login_offer.take() {
                    match answer {
                        "save" => {
                            self.vault.keep(&o.origin, o.user.trim(), &o.pass);
                            self.toast = Some((if o.update { "Password updated" } else { "Password saved" }.into(), self.a.now));
                        }
                        "never" => {
                            self.vault.never.push(o.origin);
                            self.vault.save();
                        }
                        _ => {}
                    }
                }
            }
            Act::FillLogin(i) => {
                let here = self.active_tab().and_then(|t| passwords::origin(&t.url));
                if let Some(l) = self.vault.logins.get(i).filter(|l| Some(&l.origin) == here.as_ref()) {
                    self.web.fill_login(self.active, &l.user, &l.pass);
                }
            }
            Act::DeleteLogin(i) => {
                if i < self.vault.logins.len() {
                    self.vault.logins.remove(i);
                    self.vault.save();
                    self.shown_pw = None;
                    self.toast = Some(("Password deleted".into(), self.a.now));
                }
            }
            Act::UnNever(origin) => {
                self.vault.never.retain(|n| *n != origin);
                self.vault.save();
            }
            Act::CycleTab(back) => switcher::step(self, back, ctx.pointer_hover_pos()),
            Act::Confirm(inner, always) => {
                if !always && !self.flag("confirm_fill") {
                    self.apply(ctx, *inner);
                } else {
                    let (hwnd, inbox, ctx) = (self.hwnd.unwrap_or(0), self.confirmed.clone(), ctx.clone());
                    let why = l10n::t("Perseus wants to use a saved password").to_string();
                    std::thread::spawn(move || {
                        if passwords::verify(hwnd, &why) {
                            inbox.lock().unwrap().push(*inner);
                            ctx.request_repaint();
                        }
                    });
                }
            }
            Act::ShowPassword(i) => self.shown_pw = Some(i),
            Act::AddPassword => self.dialog = Some(overlay::Dialog::add_password(self.a.now)),
            Act::AddLogin(site, user, pass) => {
                let site = site.trim();
                let url = if site.contains("://") { site.to_string() } else { format!("https://{site}") };
                match passwords::origin(&url).filter(|_| !pass.is_empty()) {
                    Some(origin) => {
                        self.vault.keep(&origin, user.trim(), &pass);
                        self.toast = Some(("Password saved".into(), self.a.now));
                    }
                    None => self.toast = Some(("Add a site and a password".into(), self.a.now)),
                }
            }
            Act::ExportPasswords => {
                let path = web::download_dir().join("Perseus Passwords.csv");
                self.toast = Some((match std::fs::write(&path, passwords::csv(&self.vault.logins)) {
                    Ok(()) => crate::l10n::f("Saved to Downloads as {}", &[&"Perseus Passwords.csv"]),
                    Err(e) => crate::l10n::f("Couldn't export: {}", &[&e]),
                }, self.a.now));
            }
            Act::CheckPasswords => {
                let mut c = self.pw_check.lock().unwrap();
                if c.running {
                    return;
                }
                c.running = true;
                drop(c);
                let (passes, out, ctx) = (self.vault.logins.iter().map(|l| l.pass.clone()).collect::<Vec<_>>(), self.pw_check.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let mut seen = std::collections::HashSet::new();
                    let (mut breached, mut failed) = (vec![], false);
                    for p in passes.into_iter().filter(|p| seen.insert(p.clone())) {
                        match passwords::pwned(&p) {
                            Some(true) => breached.push(passwords::sha1(&p)),
                            Some(false) => {}
                            None => failed = true,
                        }
                    }
                    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                    *out.lock().unwrap() = passwords::Check { at, running: false, failed, breached };
                    ctx.request_repaint();
                });
            }
            Act::PasswordsPop(anchor) => {
                overlay::close_menu(self);
                self.pop = Some(overlay::Pop { kind: "passwords", anchor, opened: self.a.now, closing: None, born: true });
            }
            Act::Navigate(q) => {
                let url = search::to_url(&q, self.opt("search_engine"));
                match self.active_tab().map(|t| t.kind) {
                    // The new tab and a web tab go where they're told; Settings keeps its tab.
                    Some(Kind::NewTab | Kind::Web) => {
                        let id = self.active;
                        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                            t.kind = Kind::Web;
                            t.asleep = false;
                            set_address(t, &url);
                        }
                        self.web.open(id, &url);
                    }
                    _ => self.apply(ctx, Act::OpenTab(url)),
                }
            }
            Act::OpenTabBehind(url) => {
                let mut t = self.make_tab("", "", Kind::Web);
                set_address(&mut t, &url);
                let id = t.id;
                if self.behind.0 != self.active {
                    self.behind = (self.active, vec![]);
                }
                // After the tabs already opened behind this one, as Chrome lines them up.
                let mut at = self.tabs.iter().position(|x| x.id == self.active).map(|i| i + 1).unwrap_or(self.tabs.len());
                while at < self.tabs.len() && self.behind.1.contains(&self.tabs[at].id) {
                    at += 1;
                }
                self.tabs.insert(at, t);
                self.behind.1.push(id);
                self.web.open(id, &url);
            }
            Act::OpenTab(url) => {
                let mut t = self.make_tab("", "", Kind::Web);
                set_address(&mut t, &url);
                let id = t.id;
                let at = self.tabs.iter().position(|x| x.id == self.active).map(|i| i + 1).unwrap_or(self.tabs.len());
                self.tabs.insert(at, t);
                self.web.open(id, &url);
                self.active = id;
            }
            Act::Go(url) => {
                if self.active_tab().is_some_and(|t| page_name(t.kind).is_some()) {
                    return self.apply(ctx, Act::OpenTab(url));
                }
                let id = self.active;
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.kind = Kind::Web;
                    t.asleep = false;
                    set_address(t, &url);
                }
                self.web.open(id, &url);
            }
            Act::CommandMenu(new_tab) => {
                let url = self.active_tab().filter(|t| t.kind == Kind::Web && !new_tab).map(|t| t.url.clone()).unwrap_or_default();
                self.omni = Some(overlay::Omni::command(self.a.now, new_tab, url));
            }
            Act::Find => self.find = Some(self.find.take().unwrap_or_default()),
            Act::Zoom(step) => {
                self.web.zoom(self.active, step);
                if self.web.has(self.active) {
                    self.toast = Some((crate::l10n::f("Zoom {}%", &[&self.web.zoom_percent(self.active)]), self.a.now));
                }
            }
            Act::DevTools => self.web.devtools(self.active),
            Act::ViewSource => {
                if let Some(url) = self.active_tab().filter(|t| t.kind == Kind::Web).map(|t| format!("view-source:{}", t.url)) {
                    self.apply(ctx, Act::OpenTab(url));
                }
            }
            Act::Print => self.web.print(self.active),
            Act::OpenDownloads => {
                let _ = std::process::Command::new("explorer").arg(web::download_dir()).spawn();
            }
            Act::Split(id) => {
                let web = |t: Option<&Tab>| t.is_some_and(|t| t.kind == Kind::Web);
                if id == self.active || !web(self.active_tab()) || !web(self.tab(id)) {
                    self.toast = Some(("Split view puts two web pages side by side".into(), self.a.now));
                    return;
                }
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.asleep = false;
                    if !self.web.has(id) {
                        self.web.open(id, &t.url);
                    }
                }
                self.split = Some((self.active, id, 0.5));
            }
            Act::Unsplit => self.split = None,
            Act::PrivateWindow => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg("--private").spawn();
                }
            }
            Act::ImportMenu => {
                let found = import::sources();
                if found.is_empty() {
                    self.toast = Some(("No other browser found on this PC".into(), self.a.now));
                    return;
                }
                let mut items = vec![overlay::MItem::Header("Import history and bookmarks".into())];
                items.extend(found.iter().map(|s| overlay::MItem::row(&crate::l10n::f("From {}", &[&s.name]), Some("download"), None, Act::Import(s.id))));
                let at = ctx.pointer_latest_pos().unwrap_or(Pos2::new(400.0, 300.0));
                overlay::open_menu(self, "import", Rect::from_min_size(at, Vec2::ZERO), true, items, 260.0, false);
            }
            Act::Import(id) => {
                let Some(source) = import::sources().into_iter().find(|s| s.id == id) else { return };
                let msg = match import::read(&source) {
                    Ok(found) => {
                        let (pages, marks) = self.take_import(found);
                        crate::l10n::f("From {}: {} new pages in history, {} bookmarks", &[&source.name, &pages, &marks])
                    }
                    Err(e) => crate::l10n::f("Couldn't import from {}: {}", &[&source.name, &e]),
                };
                self.toast = Some((msg, self.a.now));
            }
            Act::InstallExt(id) => {
                if store::private() {
                    self.toast = Some(("Extensions are added in a normal window".into(), self.a.now));
                    return;
                }
                // Installing over a running extension swaps its files out from under Chromium (a crash): it's added.
                if let Some(e) = self.exts.iter().find(|e| e.id == id) {
                    self.toast = Some((crate::l10n::f("{} is already added", &[&e.name]), self.a.now));
                    return;
                }
                if self.install.as_ref().is_some_and(|i| i.closing.is_none()) {
                    if let Some(i) = &mut self.install {
                        i.hidden = false;
                    }
                    return;
                }
                // Its name from the Store page's title until the manifest has it.
                let name = self.tabs.iter().find(|t| ext::store_id(&t.url).as_deref() == Some(id.as_str())).map(|t| t.title.trim_end_matches(" - Chrome Web Store").trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "the extension".into());
                let job = Arc::new(Mutex::new(ext::Progress::new(&id, &name)));
                self.install = Some(Install { job: job.clone(), opened: self.a.now, closing: None, hidden: false, seen: ext::Stage::Downloading, pin: false });
                std::thread::spawn(move || {
                    if let Err(e) = ext::fetch_from_store(&id, &job) {
                        let mut p = job.lock().unwrap();
                        (p.stage, p.error) = (ext::Stage::Failed, format!("{}{}.", e[..1].to_uppercase(), &e[1..]));
                    }
                    web::wake_ui();
                });
            }
            Act::InstallAnswer(yes) => {
                let Some(i) = &mut self.install else { return };
                // Answered once: a second press must not put it in twice (the second moved the first aside).
                let id = {
                    let mut p = i.job.lock().unwrap();
                    if p.stage != ext::Stage::Asking { return }
                    if yes { p.stage = ext::Stage::Downloading }
                    p.id.clone()
                };
                if !yes {
                    ext::discard_store_install(&id);
                    i.closing = Some(self.a.now);
                    return;
                }
                // In place, then into the running browser over the DevTools pipe (as Ask's turn on at once); a run
                // without the pipe turns it on at the next start.
                let job = i.job.clone();
                std::thread::spawn(move || {
                    let done = ext::finish_store_install(&id).and_then(|info| if pipe::ready() { pipe::load(&info.dir).map(|_| ()) } else { Ok(()) });
                    let mut p = job.lock().unwrap();
                    match done {
                        Ok(_) => p.stage = ext::Stage::Installed,
                        Err(e) => (p.stage, p.error) = (ext::Stage::Failed, e),
                    }
                    web::wake_ui();
                });
                self.ext_restart |= !pipe::ready();
            }
            Act::InstallClose => {
                let Some(i) = &mut self.install else { return };
                let p = i.job.lock().unwrap().clone();
                match p.stage {
                    ext::Stage::Downloading => i.hidden = true,
                    ext::Stage::Asking => return self.apply(ctx, Act::InstallAnswer(false)),
                    ext::Stage::Installed | ext::Stage::Failed => {
                        if p.stage == ext::Stage::Installed && i.pin {
                            ext::set_pinned(&p.id, true);
                        }
                        i.closing = Some(self.a.now);
                    }
                }
            }
            Act::ExtFolder => {
                let Some(dir) = ext::pick_folder(self.hwnd) else { return };
                // Off this thread: the load waits on Chromium, which may need this window meanwhile.
                let jobs = self.ext_jobs.clone();
                std::thread::spawn(move || {
                    let done = ext::install_folder(&dir).and_then(|i| if pipe::ready() { pipe::load(&i.dir).map(|_| i.name) } else { Ok(i.name) });
                    jobs.lock().unwrap().push(done);
                    web::wake_ui();
                });
            }
            Act::ExtToggle(ref id) | Act::ExtRemove(ref id) => {
                let Some(e) = self.exts.iter().find(|e| e.id == *id).cloned() else { return };
                let on = !matches!(act, Act::ExtRemove(_)) && !e.enabled;
                if matches!(act, Act::ExtRemove(_)) { ext::remove(&e) } else { ext::set_enabled(&e, on) }
                self.exts = ext::installed();
                if pipe::ready() {
                    // shortcut: unloads by the folder's id, which is Chromium's for Store installs (their key is in the
                    // manifest) but not always for a folder added by hand; that one goes at the next start.
                    let (dir, id) = (e.dir.clone(), e.id.clone());
                    std::thread::spawn(move || drop(if on { pipe::load(&dir).map(|_| ()) } else { pipe::unload(&id) }));
                } else {
                    self.ext_restart = true;
                }
            }
            Act::ExtOpen(id) => {
                let Some(e) = self.exts.iter().find(|e| e.id == id).cloned() else { return };
                match (&e.popup, &e.options) {
                    (Some(p), _) => {
                        self.web.close(EXT_POPUP);
                        self.web.open_fitted(EXT_POPUP, &e.page(p));
                        self.ext_popup = Some(self.ext_anchor);
                    }
                    (None, Some(o)) => return self.apply(ctx, Act::OpenTab(e.page(o))),
                    (None, None) => self.toast = Some((crate::l10n::f("{} works on its own: it has no popup", &[&e.name]), self.a.now)),
                }
            }
            Act::MoveTab(from, to) => {
                let (Some(fi), Some(ti)) = (self.tabs.iter().position(|t| t.id == from), self.tabs.iter().position(|t| t.id == to)) else { return };
                let (pinned, group, space) = (self.tabs[ti].pinned, self.tabs[ti].group, self.tabs[ti].space);
                let mut t = self.tabs.remove(fi);
                (t.pinned, t.group, t.space) = (pinned, group, space);
                self.tabs.insert(ti, t);
            }
            Act::EditSpace(i) => {
                if i < self.spaces.len() {
                    self.dialog = Some(overlay::Dialog::edit_space(self.a.now, i, &self.spaces[i].name));
                }
            }
            Act::DeleteSpace(i) => {
                if self.spaces.len() < 2 || i >= self.spaces.len() {
                    return;
                }
                let name = self.spaces.remove(i).name;
                let to = 0;
                for t in self.tabs.iter_mut() {
                    if t.space == i {
                        t.space = to;
                    } else if t.space > i {
                        t.space -= 1;
                    }
                }
                self.groups.retain(|g| g.space != i);
                for g in self.groups.iter_mut().filter(|g| g.space > i) {
                    g.space -= 1;
                }
                if self.space >= i && self.space > 0 {
                    self.space -= 1;
                }
                for t in self.tabs.iter_mut().filter(|t| t.group.is_some()) {
                    let gid = t.group;
                    if !self.groups.iter().any(|g| Some(g.id) == gid) {
                        t.group = None;
                    }
                }
                self.save_spaces();
                self.toast = Some((crate::l10n::f("Deleted {} — its tabs moved to {}", &[&name, &self.spaces[to].name]), self.a.now));
            }
            Act::Restart => {
                RESTART.store(true, Ordering::Relaxed);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Act::ClearData => {
                self.history.clear();
                self.history.save();
                self.web.clear_cookies();
                self.toast = Some(("History and cookies cleared".into(), self.a.now));
            }
        }
    }

    fn close_tabs(&mut self, ids: &[u32]) {
        if ids.contains(&self.active) {
            let list = self.listed();
            let at = list.iter().position(|t| t.id == self.active).unwrap_or(0);
            let next = list.iter().skip(at + 1).chain(list.iter().take(at).rev()).find(|t| !ids.contains(&t.id)).map(|t| t.id);
            self.active = next.unwrap_or(0);
        }
        for t in self.tabs.iter().filter(|t| ids.contains(&t.id) && t.kind != Kind::NewTab) {
            self.closed.push(t.clone());
        }
        for id in ids {
            self.web.close(*id);
        }
        if self.split.is_some_and(|(a, b, _)| ids.contains(&a) || ids.contains(&b)) {
            self.split = None;
        }
        self.tabs.retain(|t| !ids.contains(&t.id));
        if self.active == 0 || self.tab(self.active).is_none() {
            let t = self.make_tab("New tab", "", Kind::NewTab);
            self.active = t.id;
            self.tabs.push(t);
        }
    }

    /// Takes in what the pages reported since the last frame: their addresses, titles, icons and loading, the tabs
    /// they opened, what they asked for and the shell shortcuts pressed while one had the keyboard.
    fn sync_pages(&mut self, ctx: &egui::Context) {
        let mut closed = vec![];
        let now = self.a.now;
        let veils: Vec<_> = self.veils_in.lock().unwrap().drain(..).collect();
        for t in self.tabs.iter_mut().filter(|t| t.kind == Kind::Web && !t.asleep) {
            // A picture that comes in after its page is already in would only flash over it.
            if let Some((_, since, sharp, soft)) = veils.iter().find(|v| v.0 == t.id).cloned() {
                if t.loading || t.done_at < since {
                    t.veil = Some(Veil { sharp, soft, since, focus_at: None });
                }
            }
            let Some((url, title, loading, icon_gen, done)) = self.web.read(t.id, |s| (s.url.clone(), s.title.clone(), s.loading, s.icon_gen, s.closed)) else { continue };
            if done {
                closed.push(t.id);
                continue;
            }
            let moved = t.url != url;
            if moved {
                let host = std::mem::take(&mut t.host);
                set_address(t, &url);
                // Another site: its icon as it was last seen, until its page sends one.
                if t.host != host {
                    t.icon = cached_icon(ctx, &t.host, t.id);
                }
            }
            let titled = !title.is_empty() && t.title != title;
            if titled {
                t.title = title.clone();
            }
            if moved || titled {
                self.history.record(&t.url, &title, moved);
                // The Chats folder keeps each conversation with an AI, its title kept current (Settings › Tabs).
                if self.set.get("show_chats").is_some_and(|v| v == "1") && !store::private() && store::is_chat(&t.url) {
                    let title = if title.is_empty() { t.title.clone() } else { title.clone() };
                    let had = self.chats.iter().position(|b| b.url == t.url);
                    if had.is_none_or(|i| self.chats[i].title != title) {
                        self.chats.retain(|b| b.url != t.url);
                        self.chats.push(store::Bookmark { url: t.url.clone(), title, ..Default::default() });
                        store::save_chats(&self.chats);
                    }
                }
            }
            if icon_gen != t.icon_gen {
                t.icon_gen = icon_gen;
                if let Some(icon) = self.web.read(t.id, |s| s.icon.clone()).flatten() {
                    let img = egui::ColorImage::from_rgba_unmultiplied(icon.size, &icon.rgba);
                    t.icon = Some(ctx.load_texture(format!("icon{}", t.id), img, egui::TextureOptions::LINEAR));
                    self.icon_cache.insert(t.host.clone(), t.icon.clone());
                    let host = t.host.clone();
                    std::thread::spawn(move || store::save_icon(&host, icon.size, &icon.rgba));
                }
            }
            if loading && !t.loading {
                (t.load_at, t.done_at) = (now, -1.0);
            } else if !loading && t.loading {
                t.done_at = now;
            }
            t.loading = loading;
            // The picture: made as the tab wakes, focusing once its page is in (or has had long enough), gone after.
            if t.veil_pending {
                t.veil_pending = false;
                if !store::private() {
                    // Decoded and blurred on a thread: it comes in through `veils_in`, with when the tab woke.
                    let (inbox, ctx, id, url) = (self.veils_in.clone(), ctx.clone(), t.id, t.url.clone());
                    std::thread::spawn(move || {
                        if let Some((sharp, soft)) = veil_textures(&ctx, id, &url) {
                            inbox.lock().unwrap().push((id, now, sharp, soft));
                            ctx.request_repaint();
                        }
                    });
                }
            }
            if let Some(v) = &mut t.veil {
                if v.focus_at.is_none() && ((!loading && t.done_at > v.since) || now - v.since > VEIL_LONGEST) {
                    v.focus_at = Some(now);
                }
                if v.focus_at.is_some_and(|f| now - f > VEIL_FOCUS) {
                    t.veil = None;
                }
            }
            // Its snapshot: 1.2 s after a load ends, and every 60 s while it shows (each is a GPU readback and a JPEG).
            if t.id == self.active && !loading && !store::private() && t.veil.is_none() && t.url.starts_with("http") {
                let after_load = t.done_at > 0.0 && t.snap_at < t.done_at && now - t.done_at > 1.2;
                if after_load || (t.snap_at > 0.0 && now - t.snap_at > 60.0) {
                    t.snap_at = now;
                    self.web.snapshot(t.id, snapshot_path(&t.url));
                }
            }
            t.media = self.web.read(t.id, |s| s.media.clone()).flatten();
            t.audio = t.media.as_ref().is_some_and(|m| m.playing);
        }
        // A page that closed itself (a sign-in popup, done) takes its tab with it.
        for id in closed {
            self.push(Act::Close(id));
        }
        for e in self.web.events() {
            let act = match e {
                web::Event::OpenTab(url) => Act::OpenTab(url),
                web::Event::OpenTabBehind(url) => Act::OpenTabBehind(url),
                web::Event::Popup(state) => {
                    let url = state.lock().unwrap().url.clone();
                    let mut t = self.make_tab("", "", Kind::Web);
                    set_address(&mut t, &url);
                    let id = t.id;
                    let at = self.tabs.iter().position(|x| x.id == self.active).map(|i| i + 1).unwrap_or(self.tabs.len());
                    self.tabs.insert(at, t);
                    self.web.adopt(id, state);
                    self.active = id;
                    Act::None
                }
                web::Event::Permission { ticket, origin, what } => {
                    self.perms.push((ticket, origin, what));
                    Act::None
                }
                // Told by its flight to the downloads button, or a toast where none flies (downloads::tick).
                web::Event::DownloadStarted(_) => Act::None,
                web::Event::Key { vk, ctrl, shift } => self.key_act(vk as u8, ctrl, shift),
                web::Event::StoreInstall(id) => Act::InstallExt(id),
                web::Event::StoreUninstall(id) => Act::ExtRemove(id),
                // Another launch: a link from another app when Perseus is the default browser, or Perseus opened again.
                web::Event::Relaunched(links) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    for link in links {
                        self.push(Act::OpenTab(link));
                    }
                    Act::None
                }
                web::Event::Login(state, user, pass) => {
                    let Some(id) = self.web.id_of(&state) else { continue };
                    let url = state.lock().unwrap().url.clone();
                    let origin = passwords::origin(&url).filter(|_| !store::private() && self.flag("save_passwords") && self.manager() == "builtin");
                    if let Some(update) = origin.as_deref().and_then(|o| self.vault.offer(o, &user, &pass)) {
                        self.login_offer = Some(LoginOffer { tab: id, origin: origin.unwrap_or_default(), user, pass, update });
                        // It opens by itself once, over the tab that signed in; the key keeps it a click away after.
                        if id == self.active {
                            let anchor = self.key_rect.unwrap_or_else(|| {
                                let r = ctx.content_rect();
                                Rect::from_min_size(Pos2::new(r.right() - 48.0, r.top() + 8.0), Vec2::new(40.0, 32.0))
                            });
                            overlay::close_menu(self);
                            self.pop = Some(overlay::Pop { kind: "passwords", anchor, opened: self.a.now, closing: None, born: true });
                        }
                    }
                    Act::None
                }
                web::Event::CodeField(state, [x, y, w, h]) => {
                    if let Some(id) = self.web.id_of(&state) {
                        mailcodes::start(self, id, Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)));
                    }
                    Act::None
                }
                web::Event::ExtBridge(state, json) => {
                    if self.web.id_of(&state) == Some(EXT_HOST) {
                        extwin::heard(self, &json);
                    }
                    Act::None
                }
                web::Event::Mail(state, json) => {
                    if let Some(id) = self.web.id_of(&state) {
                        mailcodes::answered(self, id, &json);
                    }
                    Act::None
                }
                web::Event::ContextMenu(state, m) => {
                    let Some(id) = self.web.id_of(&state) else { continue };
                    let Some(page) = self.web.page_rect(id, ctx.pixels_per_point()) else { continue };
                    let at = Rect::from_min_size(page.min + Vec2::new(m.x as f32, m.y as f32), Vec2::ZERO);
                    let items = shell::page_menu(self, id, &m);
                    overlay::open_menu(self, "page_menu", at, true, items, theme::size::MENU_W, false);
                    Act::None
                }
                web::Event::Focused(state) => {
                    let id = self.web.id_of(&state);
                    // A click in the other half of a split makes it the active tab; a click on any page closes an
                    // extension's popup.
                    if let (Some(id), Some((a, b, _))) = (id, self.split) {
                        if (id == a || id == b) && self.active != id {
                            self.active = id;
                        }
                    }
                    if id != Some(EXT_POPUP) {
                        self.close_ext_popup();
                    }
                    Act::None
                }
            };
            self.push(act);
        }
        if self.web.read(EXT_POPUP, |s| s.closed) == Some(true) {
            self.close_ext_popup();
        }
        for done in std::mem::take(&mut *self.ext_jobs.lock().unwrap()) {
            self.toast = Some((match done {
                Ok(name) if pipe::ready() => crate::l10n::f("Added {}", &[&name]),
                Ok(name) => {
                    self.ext_restart = true;
                    crate::l10n::f("Added {} — restart to turn it on", &[&name])
                }
                Err(e) => crate::l10n::f("Couldn't add the extension: {}", &[&e]),
            }, self.a.now));
            self.exts = ext::installed();
        }
        // One site's question at a time.
        if self.dialog.is_none() && !self.perms.is_empty() {
            let (ticket, origin, what) = self.perms.remove(0);
            self.dialog = Some(overlay::Dialog::permission(self.a.now, ticket, web::host(&origin), what));
        }
    }

    /// What a shortcut caught in a page does: virtual key, Ctrl, Shift.
    fn key_act(&self, vk: u8, ctrl: bool, shift: bool) -> Act {
        match (vk, ctrl) {
            (b'T', true) if shift => Act::ReopenClosed,
            (b'N', true) if shift => Act::PrivateWindow,
            (b'D', true) => Act::Bookmark,
            (b'H' | b'Y', true) => Act::Page(Kind::History),
            // Ctrl+Shift+S (or C, Ask's) copies the page's address.
            (b'S' | b'C', true) if shift => match self.active_tab().filter(|t| t.kind == Kind::Web && !t.url.is_empty()) {
                Some(t) => Act::Copy(t.url.clone()),
                None => Act::None,
            },
            (b'T', true) => self.new_tab_act(),
            (b'W', true) => Act::Close(self.active),
            (b'L' | b'K', true) => Act::CommandMenu(false),
            (b'R', true) | (0x74, false) => Act::Reload,
            (b'S', true) => Act::ToggleSidebar,
            (b'F', true) => Act::Find,
            (b'U', true) => Act::ViewSource,
            (b'I', true) | (0x7B, false) => Act::DevTools,
            (0xBB | 0x6B, true) => Act::Zoom(1),
            (0xBD | 0x6D, true) => Act::Zoom(-1),
            (b'0' | 0x60, true) => Act::Zoom(0),
            (0xBC, true) => Act::Settings("general"),
            (0x09, true) => Act::CycleTab(shift),
            (b'1'..=b'9', true) => self.nth_tab_act((vk - b'0') as usize),
            (0x61..=0x69, true) => self.nth_tab_act((vk - 0x60) as usize),
            _ => Act::None,
        }
    }

    pub fn save_spaces(&self) {
        store::save_spaces(&self.spaces.iter().map(|s| (s.name.clone(), s.icon.to_string(), s.color)).collect::<Vec<_>>());
    }

    /// Keeps the page's window off `r` this frame (see `place_page`).
    pub fn cover(&mut self, r: Rect, radius: f32) { self.overs.push((r, radius)); }

    fn close_ext_popup(&mut self) {
        if self.ext_popup.take().is_some() {
            self.web.close(EXT_POPUP);
        }
    }

    /// Ctrl+1…8: that tab, as the sidebar lists them (pins first); Ctrl+9: the last, as in Chrome.
    fn nth_tab_act(&self, n: usize) -> Act {
        let order: Vec<u32> = self.pins().iter().chain(self.listed().iter()).map(|t| t.id).collect();
        let i = if n == 9 { order.len().wrapping_sub(1) } else { n - 1 };
        order.get(i).map(|&id| Act::Activate(id)).unwrap_or(Act::None)
    }

    /// Ctrl+T: a new tab, or the command menu when Settings › General says so.
    fn new_tab_act(&self) -> Act { if self.opt("ctrl_t") == "command" { Act::CommandMenu(true) } else { Act::NewTab } }

    fn save_session(&self) {
        let tabs: Vec<store::SavedTab> = self.tabs.iter().filter(|t| t.kind == Kind::Web && !t.url.is_empty())
            .map(|t| store::SavedTab { url: t.chat.clone().unwrap_or_else(|| t.url.clone()), title: t.title.clone(), pinned: t.pinned, active: t.id == self.active, space: t.space, muted: t.muted }).collect();
        store::save_session(&tabs);
    }

    /// Puts the active web page on its card, cut around the popups egui drew over it this frame.
    fn place_page(&mut self, ctx: &egui::Context) {
        use egui::Order;
        // The dims under the omnibox and dialogs cover the window; the page stays visible under them.
        let scrims = [Id::new("omni_dim"), Id::new("dialog_scrim")];
        // Areas that size themselves (menus, dialogs) are found here; cards that only paint (the toast, tips, the
        // peeking sidebar) say where they are with `cover`. Shadows over the page are lost: a cut wide enough for
        // them showed the window's colour round each card.
        let mut over: Vec<(Rect, f32)> = ctx.memory(|m| {
            let layers: Vec<_> = m.areas().visible_layer_ids().into_iter().collect();
            layers.into_iter()
                .filter(|l| matches!(l.order, Order::Foreground | Order::Tooltip) && !scrims.contains(&l.id))
                .filter_map(|l| m.area_rect(l.id))
                .filter(|r| r.width() > 2.0 && r.height() > 2.0)
                .map(|r| (r, 10.0))
                .collect()
        });
        over.append(&mut self.overs);
        // A waking tab's page stays hidden under its picture until the picture has focused.
        let mut shown: Vec<_> = std::mem::take(&mut self.page_rects).into_iter().filter(|(id, ..)| self.tab(*id).is_some_and(|t| t.kind == Kind::Web && !t.asleep && t.veil.is_none())).collect();
        // An extension's popup hangs under its button, right edges lined up, as big as its page asks (a small start
        // until it says).
        // A page in fullscreen takes the window, over the shell, and the window takes the screen.
        let full = self.web.read(self.active, |s| s.fullscreen).unwrap_or(false);
        if full != self.page_full.is_some() {
            if full {
                self.page_full = Some(ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            } else if let Some(was) = self.page_full.take() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(was));
            }
        }
        if full {
            self.web.layout(ctx, &[(self.active, ctx.content_rect(), 0.0, true)], &[]);
            return;
        }
        if let Some(anchor) = self.ext_popup {
            let (w, h) = self.web.read(EXT_POPUP, |s| s.fitted).flatten().unwrap_or((320.0, 120.0));
            let screen = ctx.content_rect();
            let x = (anchor.right() - w).clamp(screen.left() + 8.0, (screen.right() - w - 8.0).max(screen.left() + 8.0));
            self.ext_rect = Rect::from_min_size(Pos2::new(x, anchor.bottom() + 6.0), Vec2::new(w, h));
            shown.push((EXT_POPUP, self.ext_rect, 10.0, true));
        }
        if let Some((_, page)) = extwin::frame(self, ctx.content_rect()) {
            shown.push((EXT_WINDOW, page, 9.0, true));
        }
        self.web.layout(ctx, &shown, &over);
    }

    fn keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        let pressed = |k: Key, m: Modifiers| ctx.input_mut(|i| i.consume_key(m, k));
        if self.omni.is_some() {
            return;
        }
        // Before Ctrl+S, which a held Shift would match too.
        if pressed(Key::S, Modifiers::COMMAND | Modifiers::SHIFT) || pressed(Key::C, Modifiers::COMMAND | Modifiers::SHIFT) {
            let act = self.key_act(b'S', true, true);
            self.push(act);
        }
        if pressed(Key::S, Modifiers::COMMAND) {
            self.push(Act::ToggleSidebar);
        }
        if pressed(Key::T, Modifiers::COMMAND) {
            let act = self.new_tab_act();
            self.push(act);
        }
        if pressed(Key::T, Modifiers::COMMAND | Modifiers::SHIFT) {
            self.push(Act::ReopenClosed);
        }
        if pressed(Key::N, Modifiers::COMMAND | Modifiers::SHIFT) {
            self.push(Act::PrivateWindow);
        }
        if pressed(Key::H, Modifiers::COMMAND) || pressed(Key::Y, Modifiers::COMMAND) {
            self.push(Act::Page(Kind::History));
        }
        if pressed(Key::D, Modifiers::COMMAND) {
            self.push(Act::Bookmark);
        }
        // View › Show Bookmarks Bar: Always and Never.
        if pressed(Key::B, Modifiers::COMMAND | Modifiers::SHIFT) {
            let v = if self.opt("bookmarks_bar") == "always" { "never" } else { "always" };
            self.push(Act::Set("bookmarks_bar", v.into()));
        }
        if pressed(Key::W, Modifiers::COMMAND) {
            self.push(Act::Close(self.active));
        }
        if pressed(Key::Comma, Modifiers::COMMAND) {
            self.push(Act::Settings("general"));
        }
        if pressed(Key::L, Modifiers::COMMAND) || pressed(Key::K, Modifiers::COMMAND) {
            self.push(Act::CommandMenu(false));
        }
        if pressed(Key::R, Modifiers::COMMAND) || pressed(Key::F5, Modifiers::NONE) {
            self.push(Act::Reload);
        }
        if pressed(Key::F, Modifiers::COMMAND) {
            self.push(Act::Find);
        }
        if pressed(Key::F12, Modifiers::NONE) || pressed(Key::I, Modifiers::COMMAND | Modifiers::SHIFT) {
            self.push(Act::DevTools);
        }
        if pressed(Key::Plus, Modifiers::COMMAND) || pressed(Key::Equals, Modifiers::COMMAND) {
            self.push(Act::Zoom(1));
        }
        if pressed(Key::Minus, Modifiers::COMMAND) {
            self.push(Act::Zoom(-1));
        }
        if pressed(Key::Num0, Modifiers::COMMAND) {
            self.push(Act::Zoom(0));
        }
        for (n, k) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9].into_iter().enumerate() {
            if pressed(k, Modifiers::COMMAND) {
                let act = self.nth_tab_act(n + 1);
                self.push(act);
            }
        }
        if pressed(Key::Tab, Modifiers::COMMAND | Modifiers::SHIFT) {
            self.push(Act::CycleTab(true));
        }
        if pressed(Key::Tab, Modifiers::COMMAND) {
            self.push(Act::CycleTab(false));
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.ext_popup.is_some() {
                self.close_ext_popup();
            } else if self.menu.is_some() {
                overlay::close_menu(self);
            } else if self.dialog.is_some() {
                self.push(Act::CloseDialog);
            } else if self.find.take().is_some() {
                self.web.stop_finding(self.active);
            }
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { [0.0, 0.0, 0.0, 0.0] }

    /// The window closes: this run's tabs and history are kept for the next.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_session();
        if self.shot.is_none() && self.demo.is_none() {
            store::save_window(&self.win_state);
        }
        self.history.save();
        // As in Ask, a staged update installs as the browser quits.
        updates::apply_on_quit();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.a.now = ctx.input(|i| i.time);
        self.a.busy = false;
        if let Some(said) = updates::take_said() {
            self.a.set("update_told", 1.0);
            self.toast = Some((said, self.a.now));
        }
        // An update found in the background is told once, as Ask's toast does.
        if self.a.peek("update_told").is_none() {
            if let Some(v) = updates::ready().filter(|_| self.demo.is_none()) {
                self.a.set("update_told", 1.0);
                self.toast = Some((l10n::f("Perseus {} is ready. It installs when you quit", &[&v]), self.a.now));
            }
        }
        self.take_swipe(ctx);
        mailcodes::tick(self, ctx);
        extwin::tick(self);
        let passed: Vec<Act> = std::mem::take(&mut *self.confirmed.lock().unwrap());
        for act in passed {
            self.push(act);
        }
        // A waiting sign-in goes once its tab has left the site (or closed), unless its offer is open.
        if let Some(o) = &self.login_offer {
            let open = self.pop.as_ref().is_some_and(|p| p.kind == "passwords" && p.closing.is_none());
            if self.tab(o.tab).is_none_or(|t| passwords::origin(&t.url).as_deref() != Some(o.origin.as_str()) && !open) {
                self.login_offer = None;
            }
        }
        // The palette eases over 240 ms (smoothstep), as tokens.luau `ease` does.
        let pt = ((self.a.now - self.pal_t0) as f32 * 1000.0 / motion::THEME).clamp(0.0, 1.0);
        self.pal = if pt >= 1.0 { self.pal_to.clone() } else { Palette::lerp(&self.pal_from, &self.pal_to, Ease::Smooth.at(pt, 0.24)) };
        if pt < 1.0 {
            self.a.busy = true;
        }
        // Set again only when the palette has moved: style_mut copies the whole style.
        let shown = ctx.style();
        let stale = shown.visuals.selection.bg_fill != self.pal[C::selection] || shown.visuals.text_cursor.stroke.color != self.pal[C::text] || shown.visuals.widgets.inactive.bg_fill != self.pal[C::line_strong] || shown.visuals.widgets.hovered.bg_fill != self.pal[C::text_faint];
        if stale { ctx.style_mut(|s| {
            s.visuals.selection.bg_fill = self.pal[C::selection];
            s.visuals.text_cursor.stroke.color = self.pal[C::text];
            s.interaction.tooltip_delay = 10.0;
            s.spacing.scroll = egui::style::ScrollStyle::floating();
            s.spacing.scroll.bar_width = 6.0;
            s.visuals.widgets.inactive.bg_fill = self.pal[C::line_strong];
            s.visuals.widgets.hovered.bg_fill = self.pal[C::text_faint];
            s.visuals.widgets.active.bg_fill = self.pal[C::text_faint];
            s.visuals.extreme_bg_color = Color32::TRANSPARENT;
        }); }
        self.maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(self.maximized));
        // Kept for the next run; while minimized it says nothing about how the window was. A page's fullscreen keeps
        // what the window was before it.
        if self.onboarding.is_none() {
            ctx.input(|i| {
                let v = i.viewport();
                if v.minimized != Some(true) {
                    let fullscreen = self.page_full.unwrap_or(v.fullscreen.unwrap_or(false));
                    (self.win_state.maximized, self.win_state.fullscreen) = (self.maximized, fullscreen);
                    if let (false, false, Some(r)) = (self.maximized, v.fullscreen.unwrap_or(false), v.outer_rect) {
                        self.win_state.rect = Some([r.left(), r.top(), r.width(), r.height()]);
                    }
                }
            });
        }
        let sys = ctx.input(|i| i.raw.system_theme) == Some(egui::Theme::Light);
        if sys != self.system_light {
            self.system_light = sys;
            if self.opt("theme") == "system" {
                self.set_theme();
            }
        }
        // Round corners unless the window covers its monitor (glass_windows.rs, re-applied as the window moves).
        let covers = self.maximized || ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if self.covers != Some(covers) {
            self.covers = Some(covers);
            win::corners(self.hwnd, covers);
        }
        // Setup's window is one page, laid out for its size.
        win::set_resizable(ctx.pixels_per_point(), covers || self.onboarding.is_some());
        self.sync_pages(ctx);
        // A press in a page closes what floats over it, as a press in the shell does; in the extension's popup
        // itself, only the rest.
        if let Some((x, y)) = web::take_page_press() {
            let at = Pos2::new(x as f32, y as f32) / ctx.pixels_per_point();
            self.dl.press = Some((at, self.a.now));
            overlay::dismiss(self);
            if self.ext_popup.is_some() && !self.ext_rect.contains(at) {
                self.close_ext_popup();
            }
        }
        // A click anywhere in the shell closes an extension's popup.
        // Not the press on its own button: a slow frame sees that press and the click that opens it together.
        let press = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.press_origin()).flatten());
        if self.ext_popup.is_some() && press.is_some_and(|at| !self.ext_anchor.contains(at)) {
            self.close_ext_popup();
        }
        downloads::tick(self, ctx);
        if self.onboarding.is_some() {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| onboarding::draw(self, ui));
        } else {
            self.keys(ctx);
            self.tip.begin(self.a.now);
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                shell::draw(self, ui);
            });
            overlay::draw(self, ctx);
            self.run_demo(ctx);
            // A tab that changes places mid-drag (a pin dropped into the list) is a new widget: its drag never ends.
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.dragging = None;
            }
        }

        for act in std::mem::take(&mut self.acts) {
            self.apply(ctx, act);
        }
        downloads::draw_flights(self, ctx);
        if let Some(s) = &self.swipe {
            if s.draw(ctx, self.swipe_gpu.as_ref(), self.a.now) {
                self.a.busy = true;
            } else {
                self.swipe = None;
            }
        }
        self.place_page(ctx);
        // Kept as we go too, so a crash loses half a minute at most.
        if self.a.now - self.saved_at > 30.0 {
            self.saved_at = self.a.now;
            self.save_session();
            self.history.save();
            self.sleep_idle();
        }
        // The sleep check above runs with the window idle too.
        ctx.request_repaint_after(std::time::Duration::from_secs(30));
        if self.a.busy || self.tip.waiting(self.a.now) || self.shot.is_some() {
            ctx.request_repaint();
        }
        self.screenshot(ctx);
    }
}

impl App {
    /// `--screenshot <file>`: draw about 120 frames, then save the window's picture and exit.
    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else { return };
        shot.frames += 1;
        if shot.frames == 120 && !shot.asked {
            shot.asked = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let got = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
        });
        if let Some(img) = got {
            let [w, h] = img.size;
            let mut buf = image::RgbaImage::new(w as u32, h as u32);
            for (i, px) in img.pixels.iter().enumerate() {
                buf.put_pixel((i % w) as u32, (i / w) as u32, image::Rgba([px.r(), px.g(), px.b(), 255]));
            }
            let _ = buf.save(&shot.path);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if shot.frames > 600 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// The icon `host` last sent, from the profile's copy.
fn cached_icon(ctx: &egui::Context, host: &str, id: u32) -> Option<egui::TextureHandle> {
    let (size, rgba) = store::load_icon(host)?;
    Some(ctx.load_texture(format!("icon{id}"), egui::ColorImage::from_rgba_unmultiplied(size, &rgba), egui::TextureOptions::LINEAR))
}

/// A web tab's address changed: its host, and the colour its letter tile takes from it.
fn set_address(t: &mut Tab, url: &str) {
    const TILES: [&str; 6] = ["E9A696", "A8BFC4", "E5CB89", "A7B0EF", "BDC9AB", "C9A6D3"];
    t.url = url.to_string();
    t.host = web::host(url);
    if store::is_chat(url) {
        t.chat = Some(url.to_string());
    } else if t.chat.as_deref().is_some_and(|c| web::host(c) != t.host) {
        t.chat = None;
    }
    let h = t.host.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
    t.fav = theme::hex(TILES[h % TILES.len()]);
    if t.title.is_empty() || t.title == "New tab" {
        t.title = t.host.clone();
    }
}

fn main() -> eframe::Result {
    // A link from another app while Perseus is open: that copy takes it (links.rs), this one leaves before CEF,
    // which would refuse a second copy on the profile. CEF's own processes (`--type=…`) skip this.
    {
        let args: Vec<String> = std::env::args().collect();
        if !args.iter().any(|a| a.starts_with("--type=")) && links::forward(&default_browser::links(args.iter().skip(1).cloned())) {
            return Ok(());
        }
    }
    // Before anything else: CEF's child processes are this executable again, and leave here.
    if web::boot().is_none() {
        eprintln!("CEF could not start: is libcef.dll beside the executable, or is another copy running?");
        std::process::exit(1);
    }
    let args: Vec<String> = std::env::args().collect();
    // The zgx shell (docs/zgx-migration-plan.md) is the browser; `--egui` runs the old egui one while it is still here.
    if !args.iter().any(|a| a == "--egui") {
        telemetry::start(updates::unnest_ui());
        let url = args.windows(2).find(|w| w[0] == "--open").map(|w| w[1].clone());
        let shot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).cloned();
        zgx_host::run(url, shot);
        telemetry::quit();
        updates::apply_on_quit();
        cef::shutdown();
        relaunch_if_asked();
        return Ok(());
    }
    let shot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).cloned();
    let demo = args.iter().position(|a| a == "--demo").and_then(|i| args.get(i + 1)).cloned();
    let first_run = shot.is_none() && onboarding::due(demo.as_deref());
    // As the window was left: where it sat and its size, maximized or fullscreen.
    let was = if first_run || shot.is_some() || demo.is_some() { store::WindowState::default() } else { store::load_window() };
    let mut vp = egui::ViewportBuilder::default()
        .with_title(if store::private() { "Perseus — Private" } else { "Perseus" })
        .with_icon(std::sync::Arc::new(eframe::icon_data::from_png_bytes(include_bytes!("../assets/perseus.png")).unwrap_or_default()))
        .with_inner_size(if first_run { onboarding::WINDOW } else { Vec2::new(1440.0, 900.0) })
        .with_min_inner_size(Vec2::new(720.0, 480.0))
        .with_decorations(false)
        .with_transparent(false)
        .with_resizable(true);
    if let Some([x, y, w, h]) = was.rect {
        vp = vp.with_position(Pos2::new(x, y)).with_inner_size(Vec2::new(w, h));
    }
    if was.maximized {
        vp = vp.with_maximized(true);
    }
    if was.fullscreen {
        vp = vp.with_fullscreen(true);
    }
    if shot.is_some() {
        vp = vp.with_active(false).with_position(Pos2::new(40.0, 40.0));
        #[cfg(windows)]
        {
            vp = vp.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let opts = eframe::NativeOptions { viewport: vp, run_and_return: true, ..Default::default() };
    let result = eframe::run_native(
        "perseus_shell",
        opts,
        Box::new(move |cc| {
            let mut app = App::new(cc);
            app.swipe_gpu = cc.gl.as_ref().and_then(|gl| swipe::init(gl));
            if let Some(p) = shot {
                app.shot = Some(Shot { path: p, frames: 0, asked: false });
            }
            // Test hooks: `--set key=value` starts with a setting, `--demo <what>` opens a screen, `--open <url>` a tab.
            let args: Vec<String> = std::env::args().collect();
            for w in args.windows(2) {
                if w[0] == "--set" {
                    if let Some((k, v)) = w[1].split_once('=') {
                        if let Some((key, _)) = settings::DEFAULTS.iter().find(|(d, _)| *d == k) {
                            app.set.insert(key, v.to_string());
                        }
                    }
                }
                if w[0] == "--demo" {
                    app.demo = Some(w[1].clone());
                }
                if w[0] == "--open" {
                    app.push(Act::OpenTab(w[1].clone()));
                }
            }
            // A link from another app that started Perseus (the default browser's `"perseus-shell.exe" "%1"`).
            let opened = args.windows(2).filter(|w| w[0] == "--open").count();
            if opened == 0 {
                for link in default_browser::links(args.iter().skip(1).cloned()) {
                    app.push(Act::OpenTab(link));
                }
            }
            l10n::set(app.opt("language"));
            // `--demo update…`: an update that looks staged, for screenshots; demos never look one up.
            match app.demo.as_deref() {
                Some(d) if d.starts_with("update") => updates::pretend("0.1.16"),
                Some(_) => {}
                None => { let ctx = cc.egui_ctx.clone(); updates::start(move || ctx.request_repaint()) }
            }
            blocker::set_on(app.flag("block_trackers"));
            // After an update, what changed opens in a tab (as the gpui build did).
            if app.demo.is_none() && app.shot.is_none() && !store::private() {
                if let Some(url) = updates::show_changes(first_run) {
                    app.push(Act::OpenTab(url));
                }
            }
            if first_run {
                let step = app.demo.as_deref().and_then(|d| d.strip_prefix("onboarding:"));
                app.onboarding = Some(onboarding::Onboarding::new(&cc.egui_ctx, step));
            }
            app.set_theme_now();
            app.a.scale = if app.flag("reduce_motion") { 0.5 } else { 1.0 };
            Ok(Box::new(app))
        }),
    );
    cef::shutdown();
    relaunch_if_asked();
    result
}

/// Restart (extensions' "Restart to apply changes"): the browser again, in this profile and window kind, once this
/// process is gone (`--wait-pid`, web.rs).
fn relaunch_if_asked() {
    if !RESTART.load(Ordering::Relaxed) { return }
    if let Ok(exe) = std::env::current_exe() {
        let keep = std::env::args().skip(1).filter(|a| a.starts_with("--profile=") || a == "--private" || a == "--egui");
        let _ = std::process::Command::new(exe).arg(format!("--wait-pid={}", std::process::id())).args(keep).spawn();
    }
}
