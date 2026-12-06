//! ask://settings (features/settings): the nav with its sliding pill and search, and a page per route built from
//! groups of rows (settings/components.luau: Group r12, Row px16 py10, Segmented, Switch, Select).
use crate::anim::{Ease, OUT};
use crate::draw::{self, icon, text, W};
use crate::overlay;
use crate::theme::{fade, lerp_color, motion, radius, ty, C, TINTS};
use crate::{Act, App};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

pub const DEFAULTS: &[(&str, &str)] = &[
    ("placement", "sidebar"),
    ("sidebar_bar", "sidebar"),
    ("sidebar_side", "left"),
    ("show_sidebar", "1"),
    ("auto_hide_top", "0"),
    ("expand_on_hover", "1"),
    ("theme", "dark"),
    ("tint", "sage"),
    ("window", "solid"),
    ("omnibox_style", "docked"),
    ("show_full_url", "0"),
    ("bookmarks_bar", "always"),
    ("assistant_button", "1"),
    ("downloads_button", "1"),
    ("extensions_button", "1"),
    ("zoom", "100"),
    ("reduce_motion", "0"),
    ("search_engine", "google"),
    ("ctrl_t", "tab"),
    ("suggestions", "1"),
    ("links_open", "tab"),
    ("confirm_quit", "1"),
    ("warn_quit", "0"),
    ("language", "en"),
    ("onboarded", "0"),
    ("tab_size", "normal"),
    ("scroll_tabs", "1"),
    ("sticky_tab", "1"),
    ("sleep_after", "60"),
    ("memory_saver", "1"),
    ("block_trackers", "1"),
    ("https_only", "1"),
    ("save_passwords", "1"),
    ("dev_frames", "0"),
    ("private_extensions", "0"),
    ("show_chats", "1"),
    ("seed", ""),
    ("text_size", "2"),
    ("show_bookmarks", "0"),
    ("chats_open", "0"),
];

// settings/nav.luau
const ROW_H: f32 = 34.0;
const ROW_GAP: f32 = 2.0;
const GROUP_GAP: f32 = 18.0;
const NAV_W: f32 = 220.0;
const TAB_H: f32 = 28.0;
const TAB_X: f32 = 27.0;
const RULE_X: f32 = 17.0;
// settings/init.luau
const BLOCK: f32 = 1040.0;
const RIGHT_BIAS: f32 = 40.0;
const CONTENT: f32 = 764.0;
const PAD: f32 = 24.0;
const TOP: f32 = 80.0;

struct Route {
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    group: u8,
    tabs: &'static [&'static str],
    tab_of: Option<&'static str>,
}

const ROUTES: &[Route] = &[
    Route { id: "account", label: "Account", icon: "circle-user", group: 1, tabs: &[], tab_of: None },
    Route { id: "general", label: "General", icon: "sliders-horizontal", group: 2, tabs: &[], tab_of: None },
    Route { id: "appearance", label: "Appearance", icon: "palette", group: 2, tabs: &[], tab_of: None },
    Route { id: "tidy_tabs", label: "Tabs", icon: "panels-top-left", group: 2, tabs: &[], tab_of: None },
    Route { id: "spaces", label: "Spaces", icon: "layout-grid", group: 2, tabs: &[], tab_of: None },
    Route { id: "shortcuts", label: "Keyboard shortcuts", icon: "keyboard", group: 2, tabs: &[], tab_of: None },
    Route { id: "performance", label: "Performance", icon: "gauge", group: 2, tabs: &[], tab_of: None },
    Route { id: "extensions", label: "Extensions", icon: "puzzle", group: 2, tabs: &[], tab_of: None },
    Route { id: "assistant", label: "Assistant", icon: "sparkles", group: 3, tabs: &[], tab_of: None },
    Route { id: "providers", label: "Providers", icon: "plug", group: 3, tabs: &[], tab_of: None },
    Route { id: "models", label: "Models", icon: "layers", group: 3, tabs: &[], tab_of: None },
    Route { id: "permissions", label: "Permissions", icon: "list-checks", group: 3, tabs: &[], tab_of: None },
    Route { id: "skills", label: "Skills", icon: "graduation-cap", group: 3, tabs: &[], tab_of: None },
    Route { id: "mcp", label: "MCP servers", icon: "server", group: 3, tabs: &[], tab_of: None },
    Route { id: "memory", label: "Memory", icon: "notebook-pen", group: 3, tabs: &[], tab_of: None },
    Route { id: "privacy", label: "Privacy & security", icon: "shield", group: 4, tabs: &["privacy", "private_browsing", "passwords"], tab_of: None },
    Route { id: "private_browsing", label: "Private browsing", icon: "", group: 4, tabs: &[], tab_of: Some("privacy") },
    Route { id: "passwords", label: "Passwords", icon: "", group: 4, tabs: &[], tab_of: Some("privacy") },
    Route { id: "developer", label: "Developer", icon: "square-terminal", group: 4, tabs: &[], tab_of: None },
    Route { id: "about", label: "About", icon: "info", group: 4, tabs: &[], tab_of: None },
];

fn page_title(id: &str) -> &'static str {
    match id {
        "privacy" => "Privacy",
        "about" => "About",
        _ => ROUTES.iter().find(|r| r.id == id).map(|r| r.label).unwrap_or("Settings"),
    }
}

enum SRow {
    Switch(&'static str, &'static str, Option<&'static str>),
    Seg(&'static str, &'static str, Option<String>, &'static [(&'static str, &'static str)]),
    Select(&'static str, &'static str, Option<&'static str>, &'static [(&'static str, &'static str)]),
    Button(&'static str, Option<&'static str>, &'static str, Act),
    Info(String, Option<String>, String),
    Keys(&'static str, &'static str),
    Tint,
    Seeds,
    Layout,
    Space(usize),
}

struct Section {
    title: Option<&'static str>,
    rows: Vec<SRow>,
    disabled: Vec<&'static str>,
}

fn sec(title: Option<&'static str>, rows: Vec<SRow>) -> Section { Section { title, rows, disabled: vec![] } }

/// The engines `search::ENGINES` knows.
const ENGINES: &[(&str, &str)] = &[("google", "Google"), ("duckduckgo", "DuckDuckGo"), ("brave", "Brave Search"), ("bing", "Bing"), ("kagi", "Kagi"), ("startpage", "Startpage")];
const THEMES: &[(&str, &str)] = &[("dark", "Dark"), ("light", "Light"), ("system", "System")];

fn sections(app: &App, id: &str) -> Vec<Section> {
    let p = app.placement();
    match id {
        "general" => vec![
            sec(Some("Search"), vec![
                SRow::Select("search_engine", "Search engine", None, ENGINES),
                SRow::Switch("suggestions", "Search suggestions", Some("From your search engine. Addresses and bangs are never sent.")),
                SRow::Seg("ctrl_t", "Ctrl+T opens", Some("The command menu searches, opens addresses and switches tabs; what you pick opens in a new tab.".into()), &[("tab", "A new tab"), ("command", "Command menu")]),
            ]),
            sec(Some("Default browser"), vec![if crate::default_browser::is_default() {
                SRow::Info("Default browser".into(), Some("Links you open in other apps open in Perseus.".into()), String::new())
            } else {
                SRow::Button("Default browser", Some("Links you open in other apps open in another browser. Windows asks you to choose Perseus."), "Make default", Act::MakeDefault)
            }]),
            sec(Some("Links from other apps"), vec![SRow::Select("links_open", "Open in", Some("A peek opens over the tab you're on."), &[("tab", "New tab"), ("space", "Current space"), ("peek", "Peek")])]),
            sec(Some("Downloads"), vec![SRow::Button("Save downloads to", Some("Downloads folder"), "Open", Act::OpenDownloads)]),
            Section {
                title: Some("Quitting"),
                rows: vec![
                    SRow::Switch("confirm_quit", "Confirm before quitting", None),
                    SRow::Switch("warn_quit", "Warn before quitting", Some("Off while Confirm before quitting is on: its dialog asks instead.")),
                ],
                disabled: if app.flag("confirm_quit") { vec!["warn_quit"] } else { vec![] },
            },
            sec(Some("Language"), vec![SRow::Select("language", "Language", Some("Websites keep their own language."), &[("en", "English"), ("pt", "Português")])]),
            sec(Some("Import"), vec![SRow::Button("Import from another browser", Some("History and bookmarks from Chrome, Edge, Brave, Arc, Helium, Opera, Firefox, Zen and more."), "Import…", Act::ImportMenu)]),
        ],
        "appearance" => {
            let mut first = vec![SRow::Layout];
            if p == "sidebar" {
                first.push(SRow::Seg("sidebar_bar", "Navigation bar", None, &[("sidebar", "In sidebar"), ("page", "In page")]));
                first.push(SRow::Seg("sidebar_side", "Sidebar side", None, &[("left", "Left"), ("right", "Right")]));
                first.push(SRow::Switch("show_sidebar", "Show sidebar", Some("Off, it hides and slides in when you point at the window's edge.")));
            }
            // The bar over the page: the navigation bar in the page, or the top bar's strip.
            if p == "compact" || p == "docked" || p == "sidebar" && app.opt("sidebar_bar") == "page" {
                first.push(SRow::Switch("auto_hide_top", "Hide the top bar", Some("It slides out of the way and comes back when you point at the window's top.")));
            }
            if p == "compact" {
                first.push(SRow::Switch("expand_on_hover", "Expand on hover", Some("Hovering the address shows the full bar over the page.")));
            }
            if p == "compact" || p == "docked" {
                first.push(SRow::Seg("tab_size", "Tab size", None, &[("long", "Long"), ("normal", "Normal"), ("short", "Short")]));
            }
            vec![
                sec(None, first),
                Section {
                    title: Some("Colour"),
                    rows: vec![
                        SRow::Seg("theme", "Theme", None, THEMES),
                        SRow::Tint,
                        SRow::Seeds,
                        SRow::Seg("text_size", "Text size", None, &[("1", "Small"), ("2", "Default"), ("3", "Large"), ("4", "Larger")]),
                        SRow::Seg("window", "Window", Some("Off on Windows for now: the window stays solid.".into()), &[("solid", "Solid"), ("blurred", "Blurred")]),
                    ],
                    disabled: vec!["window"],
                },
                sec(Some("Address bar"), vec![
                    SRow::Seg("omnibox_style", "Search box", None, &[("docked", "In the bar"), ("floating", "Centred")]),
                    SRow::Switch("show_full_url", "Show full address", None),
                    SRow::Seg("bookmarks_bar", "Bookmarks bar", None, &[("always", "Always"), ("newtab", "New tab"), ("never", "Never")]),
                ]),
                sec(Some("Toolbar"), vec![
                    SRow::Switch("assistant_button", "Assistant button", Some("Ctrl+J opens the assistant either way.")),
                    SRow::Switch("downloads_button", "Downloads button", None),
                    SRow::Switch("extensions_button", "Extensions button", None),
                ]),
                sec(Some("Size and motion"), vec![
                    SRow::Select("zoom", "Zoom", Some("Ctrl+Plus and Ctrl+Minus change it on the browser's own pages. Web pages keep their own zoom."), &[("90", "90%"), ("100", "100%"), ("110", "110%"), ("125", "125%")]),
                    SRow::Switch("reduce_motion", "Reduce motion", Some("Keeps dither still and shortens transitions.")),
                ]),
            ]
        }
        "tidy_tabs" => vec![
            sec(None, vec![
                SRow::Switch("scroll_tabs", "Scrolling tabs", Some("With tabs along the top, they keep a readable width and the strip scrolls.")),
                SRow::Switch("sticky_tab", "Keep active tab in view", None),
                SRow::Seg("tab_size", "Tab size", None, &[("long", "Long"), ("normal", "Normal"), ("short", "Short")]),
            ]),
            sec(Some("Chats"), vec![SRow::Switch("show_chats", "Chats folder", Some("Keeps every conversation you open with an AI (ChatGPT, Claude, Gemini and others) in the sidebar."))]),
            sec(Some("Sleeping tabs"), vec![SRow::Select("sleep_after", "Put tabs to sleep after", Some("A sleeping tab wakes as you open it."), &[("15", "15 minutes"), ("60", "1 hour"), ("240", "4 hours"), ("never", "Never")])]),
        ],
        "spaces" => vec![sec(None, (0..app.spaces.len()).map(SRow::Space).chain([SRow::Button("New space", Some("Spaces keep their own tabs, pins and look."), "New space", Act::NewSpace)]).collect())],
        "shortcuts" => vec![
            sec(Some("Tabs"), vec![SRow::Keys("New tab", "Ctrl+T"), SRow::Keys("Close tab", "Ctrl+W"), SRow::Keys("Reopen closed tab", "Ctrl+Shift+T"), SRow::Keys("Next tab", "Ctrl+Tab"), SRow::Keys("Reload", "Ctrl+R"), SRow::Keys("Bookmark this tab", "Ctrl+D"), SRow::Keys("Copy page link", "Ctrl+Shift+S"), SRow::Keys("Show bookmarks bar", "Ctrl+Shift+B")]),
            sec(Some("Page"), vec![SRow::Keys("Find in page", "Ctrl+F"), SRow::Keys("Zoom in", "Ctrl+Plus"), SRow::Keys("Zoom out", "Ctrl+Minus"), SRow::Keys("Actual size", "Ctrl+0"), SRow::Keys("Developer tools", "F12")]),
            sec(Some("Window"), vec![SRow::Keys("Toggle sidebar", "Ctrl+S"), SRow::Keys("Open the address", "Ctrl+L"), SRow::Keys("Settings", "Ctrl+,"), SRow::Keys("New private window", "Ctrl+Shift+N")]),
        ],
        "performance" => vec![sec(None, vec![
            SRow::Switch("memory_saver", "Memory saver", Some("Tabs you haven't used in a while give back their memory.")),
            SRow::Select("sleep_after", "Sleep tabs after", None, &[("15", "15 minutes"), ("60", "1 hour"), ("240", "4 hours"), ("never", "Never")]),
            SRow::Switch("dev_frames", "Show frame counter", None),
        ])],
        // The list and its controls are on the Extensions page; here, what applies everywhere.
        "extensions" => {
            let mut v = vec![sec(None, vec![
                SRow::Button("Manage extensions", Some("Turn them on and off, pin them to the toolbar, add and remove them."), "Open", Act::Page(crate::Kind::Extensions)),
                SRow::Switch("private_extensions", "Allow in private windows", Some("New private windows load your extensions. What they keep there is gone when the window closes.")),
            ])];
            if app.ext_restart {
                v.push(sec(None, vec![SRow::Button("Restart to apply changes", Some("Extensions are loaded as the browser starts."), "Restart", Act::Restart)]));
            }
            v.push(sec(Some("Add"), vec![
                SRow::Button("Chrome Web Store", Some("Open an extension's page there, then press + in the toolbar."), "Open", Act::OpenTab(crate::ext::STORE_HOME.into())),
                SRow::Button("Load unpacked", Some("A folder with a manifest.json, for extensions in development."), "Choose folder…", Act::ExtFolder),
            ]));
            v
        }
        "privacy" => vec![sec(None, vec![
            SRow::Switch("block_trackers", "Block trackers and ads", Some("Sites can still ask to be allowed.")),
            SRow::Switch("https_only", "Always use secure connections", None),
            SRow::Button("Clear browsing data", Some("History and cookies."), "Clear", Act::ClearData),
        ])],
        "private_browsing" => vec![
            sec(None, vec![
                SRow::Button("Private windows", Some("Nothing in them is saved: no history, no cookies, no cache, and the assistant can't see them."), "New private window", Act::PrivateWindow),
            ]),
            sec(None, vec![
                SRow::Switch("hide_location", "Hide My Location", Some("Private windows never share your location, and report UTC time and US English. Your IP address stays visible.")),
                SRow::Switch("allow_screenshots", "Allow screenshots", Some("Off: private windows are hidden from screenshots, recordings and screen sharing.")),
                SRow::Switch("private_extensions", "Allow extensions", Some("New private windows load your extensions.")),
            ]),
            sec(Some("Shortcuts"), vec![SRow::Keys("New private window", "Ctrl+Shift+N")]),
        ],
        "passwords" => vec![sec(None, vec![SRow::Switch("save_passwords", "Offer to save passwords", None)])],
        // Drawn by `about`; these are what Search finds there.
        "about" => vec![sec(None, vec![
            SRow::Info("Version".into(), None, crate::updates::VERSION.into()),
            SRow::Button("Check for updates", Some("Checks every 6 hours. Updates install when you quit."), "Check now", Act::CheckUpdates),
            SRow::Button("Send feedback", None, "Send…", Act::Feedback),
        ])],
        "account" => vec![sec(None, vec![SRow::Info("Signed out".into(), Some("Sign in to sync spaces and settings.".into()), String::new()), SRow::Button("Sign in", None, "Sign in", Act::Toast("Accounts aren't part of this rebuild".into()))])],
        _ => vec![sec(None, vec![SRow::Info(page_title(id).into(), Some("This page's assistant settings aren't part of this rebuild.".into()), String::new())])],
    }
}

fn row_title(r: &SRow) -> String {
    match r {
        SRow::Switch(_, t, _) | SRow::Seg(_, t, _, _) | SRow::Select(_, t, _, _) | SRow::Button(t, ..) | SRow::Keys(t, _) => t.to_string(),
        SRow::Info(t, ..) => t.clone(),
        SRow::Tint => "Tint".into(),
        SRow::Seeds => "Accent colour".into(),
        SRow::Layout => "Layout".into(),
        SRow::Space(_) => "Space".into(),
    }
}

pub fn draw(app: &mut App, ui: &mut Ui, rect: Rect) {
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, app.c(C::page));
    let vw = rect.width();
    let left_w = PAD.max(((vw - BLOCK - RIGHT_BIAS) / 2.0).floor()) + NAV_W;
    let inset = if vw - left_w > CONTENT + 2.0 * 56.0 { 56.0 } else { PAD + (56.0 - PAD) * ((vw - left_w - CONTENT - 2.0 * PAD) / 64.0).clamp(0.0, 1.0) };
    let content_w = CONTENT.min(vw - left_w - inset - PAD).max(280.0);
    let nav_r = Rect::from_min_size(Pos2::new(rect.left() + left_w - NAV_W, rect.top()), Vec2::new(NAV_W, rect.height()));
    let area = Rect::from_min_max(Pos2::new(rect.left() + left_w, rect.top()), rect.max);
    // The nav and the page each scroll on their own (settings/nav.luau `settings_nav_scroll`, init.luau
    // `settings_scroll`); the wheel goes to the column under the pointer.
    let wheel = if app.menu.is_none() && app.pop.is_none() { ui.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
    let pointer = ui.ctx().pointer_hover_pos();
    let in_nav = pointer.map(|p| rect.contains(p) && p.x < area.left()).unwrap_or(false);
    let in_page = pointer.map(|p| area.contains(p)).unwrap_or(false);
    ui.scope(|ui| nav(app, ui, nav_r, if in_nav { wheel } else { 0.0 }));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.set_clip_rect(area.intersect(ui.clip_rect()));
    let route = app.route;
    let h_prev = app.a.peek("set_h").unwrap_or(0.0);
    let max = (h_prev + 2.0 * TOP - area.height()).max(0.0);
    let off = (app.a.peek("set_off").unwrap_or(0.0) - if in_page { wheel } else { 0.0 }).clamp(0.0, max);
    app.a.set("set_off", off);
    let x = area.left() + inset;
    let top = area.top() + TOP - off;
    let h = if app.set_search.trim().is_empty() { page(app, &mut child, Pos2::new(x, top), content_w, route) } else { results(app, &mut child, Pos2::new(x, top), content_w) };
    app.a.set("set_h", h);
    scroll_thumb(app, &child, area, off, h + 2.0 * TOP);
}

// ---------------------------------------------------------------- About (settings/screens/about.luau)

const REPO_URL: &str = "https://github.com/GabrielSantos23/Perseu-Browser-GPUI";

fn channel() -> &'static str { if cfg!(debug_assertions) { "Development" } else { "Stable" } }

/// { name copied (English, for a bug report), value }: what Versions lists.
fn versions() -> Vec<(&'static str, String)> {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let profile = crate::store::profile().display().to_string();
    let profile = match profile.strip_prefix(&home) {
        Some(rest) if !home.is_empty() => format!("~{rest}"),
        _ => profile,
    };
    vec![
        ("Commit", crate::feedback::commit().to_string()),
        ("Build", crate::feedback::build()),
        ("Chromium", crate::feedback::chromium()),
        ("OS", crate::feedback::os()),
        ("Profile", profile),
    ]
}

/// A label-only button that washes on hover (C.Action tone "ghost").
fn ghost(app: &mut App, ui: &Ui, r: Rect, key: &str, label: &str) -> bool {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let p = ui.painter();
    p.rect_filled(r, draw::cr(radius::MD), fade(app.c(C::set_control_hover), h));
    text(ui, p, r.center(), Align2::CENTER_CENTER, label, ty::BODY, W::Medium, app.c(C::text_secondary), None);
    res.clicked()
}

/// The ink button (C.Action tone "primary").
fn primary(app: &mut App, ui: &Ui, r: Rect, key: &str, label: &str) -> bool {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let p = ui.painter();
    p.rect_filled(r, draw::cr(radius::MD), lerp_color(app.c(C::ink), app.c(C::ink_hover), h));
    text(ui, p, r.center(), Align2::CENTER_CENTER, label, ty::BODY, W::Medium, app.c(C::on_ink), None);
    res.clicked()
}

fn label_button_w(ui: &Ui, label: &str) -> f32 { draw::text_w(ui, label, ty::BODY, W::Medium) + 24.0 }

/// The page: the mark, the name and the version; the update row; Versions with Copy; More.
fn about(app: &mut App, ui: &mut Ui, at: Pos2, w: f32) -> f32 {
    let p = ui.painter().clone();
    let mut y = at.y;
    // Head: the mark (44) and, beside it, the title and the version.
    let mark = Rect::from_min_size(Pos2::new(at.x, y), Vec2::splat(44.0));
    egui::Image::new(egui::include_image!("../assets/perseus.png")).paint_at(ui, mark);
    let tx = mark.right() + 14.0;
    text(ui, &p, Pos2::new(tx, y - 3.0), Align2::LEFT_TOP, "About Perseus", ty::PAGE_TITLE, W::Medium, app.c(C::text), None);
    let summary = crate::l10n::f("Version {} · {}", &[&crate::updates::VERSION, &crate::l10n::t(channel())]);
    text(ui, &p, Pos2::new(tx, y + 38.0), Align2::LEFT_CENTER, &summary, ty::FIELD, W::Regular, app.c(C::text_tertiary), None);
    y += 44.0 + 32.0;

    // The update row: the state, what it means, Release notes and Check now (or Restart, with one ready).
    let ready = crate::updates::ready();
    let checking = crate::updates::checking();
    if checking {
        app.a.busy = true; // it says when it's done
    }
    let (title, desc) = match (&ready, checking, crate::updates::failed()) {
        (Some(v), ..) => (crate::l10n::f("Perseus {} is ready", &[v]), crate::l10n::t("It installs when you quit, or now with Restart.").to_string()),
        (None, true, _) => (crate::l10n::t("Checking for updates…").to_string(), crate::l10n::t("Checks every 6 hours. Updates install when you quit.").to_string()),
        (None, false, true) => (crate::l10n::t("Couldn't check for updates").to_string(), crate::l10n::t("Check your connection, then try again.").to_string()),
        (None, false, false) => (crate::l10n::t("Perseus is up to date").to_string(), crate::l10n::t("Checks every 6 hours. Updates install when you quit.").to_string()),
    };
    let row_h = 62.0;
    let g = Rect::from_min_size(Pos2::new(at.x, y), Vec2::new(w, row_h));
    p.rect_filled(g, draw::cr(12), app.c(C::group));
    let mut lx = g.left() + 16.0;
    if ready.is_some() {
        let tile = Rect::from_min_size(Pos2::new(lx, g.center().y - 14.0), Vec2::splat(28.0));
        p.rect_filled(tile, draw::cr(8), fade(app.c(C::waiting), 0.16));
        icon(ui, "circle-arrow-down", tile.center(), 14.0, app.c(C::waiting));
        lx = tile.right() + 12.0;
    }
    let right_label = if ready.is_some() { "Restart" } else { "Check now" };
    let bw = label_button_w(ui, right_label);
    let b2 = Rect::from_min_size(Pos2::new(g.right() - 16.0 - bw, g.center().y - 14.0), Vec2::new(bw, 28.0));
    let nw = label_button_w(ui, "Release notes");
    let b1 = Rect::from_min_size(Pos2::new(b2.left() - 8.0 - nw, b2.top()), Vec2::new(nw, 28.0));
    let lw = b1.left() - 12.0 - lx;
    text(ui, &p, Pos2::new(lx, g.top() + 13.0), Align2::LEFT_TOP, &title, ty::FIELD, W::Regular, app.c(C::text), Some(lw));
    draw::para(ui, &p, Pos2::new(lx, g.top() + 32.0), &desc, ty::NOTE, app.c(C::text_tertiary), lw);
    if ghost(app, ui, b1, "about_release_notes", "Release notes") {
        app.push(Act::OpenTab(crate::updates::changelog_url(crate::updates::VERSION)));
    }
    if ready.is_some() {
        if primary(app, ui, b2, "about_restart", "Restart") {
            app.push(Act::RestartToUpdate);
        }
    } else if checking {
        p.rect_filled(b2, draw::cr(radius::MD), fade(app.c(C::set_control), 0.5));
        text(ui, &p, b2.center(), Align2::CENTER_CENTER, "Check now", ty::BODY, W::Medium, app.c(C::text_muted), None);
    } else if button(app, ui, b2, "about_check", "Check now") {
        app.push(Act::CheckUpdates);
    }
    y += row_h + 32.0;

    // Versions, with Copy (Copied for a moment) at the section's end.
    text(ui, &p, Pos2::new(at.x + 2.0, y), Align2::LEFT_TOP, "Versions", ty::BODY, W::Medium, app.c(C::text_secondary), None);
    let copied = app.a.peek("about_copied").is_some_and(|t| app.a.now as f32 - t < 1.4);
    if copied {
        app.a.busy = true;
    }
    let cl = if copied { "Copied" } else { "Copy" };
    let cw = draw::text_w(ui, cl, ty::BODY, W::Medium) + 12.0;
    let cr_ = Rect::from_min_size(Pos2::new(at.x + w - cw, y - 4.0), Vec2::new(cw, 24.0));
    let (cres, ch) = app.hot(ui, cr_, "about_copy", Sense::click());
    text(ui, &p, cr_.center(), Align2::CENTER_CENTER, cl, ty::BODY, W::Medium, lerp_color(app.c(C::text_secondary), app.c(C::text), ch), None);
    let list = versions();
    if cres.clicked() {
        let mut lines = vec![format!("Perseus: {} · {}", crate::updates::VERSION, channel())];
        lines.extend(list.iter().map(|(k, v)| format!("{k}: {v}")));
        ui.ctx().copy_text(lines.join("\n"));
        app.a.set("about_copied", app.a.now as f32);
    }
    y += 16.0 + 10.0;
    let col = list.iter().map(|(k, _)| draw::text_w(ui, &crate::l10n::t(k), ty::BODY, W::Regular)).fold(80.0f32, f32::max);
    let vg = Rect::from_min_size(Pos2::new(at.x, y), Vec2::new(w, 14.0 * 2.0 + list.len() as f32 * 16.0 + (list.len() - 1) as f32 * 9.0));
    p.rect_filled(vg, draw::cr(12), app.c(C::group));
    for (i, (k, v)) in list.iter().enumerate() {
        let ry = vg.top() + 14.0 + i as f32 * 25.0 + 8.0;
        text(ui, &p, Pos2::new(vg.left() + 16.0, ry), Align2::LEFT_CENTER, k, ty::BODY, W::Regular, app.c(C::text_tertiary), None);
        text(ui, &p, Pos2::new(vg.left() + 16.0 + col + 12.0, ry), Align2::LEFT_CENTER, v, ty::BODY, W::Regular, app.c(C::text_body), Some(w - col - 44.0));
    }
    y = vg.bottom() + 32.0;

    // More: Send feedback, and the source.
    text(ui, &p, Pos2::new(at.x + 2.0, y), Align2::LEFT_TOP, "More", ty::BODY, W::Medium, app.c(C::text_secondary), None);
    y += 16.0 + 10.0;
    let rows: [(&str, Option<&str>, &str, Act); 2] = [
        ("Send feedback", None, "chevron-right", Act::Feedback),
        ("Open source", Some("Perseus is GPL-3.0, on GitHub. Fonts: Geist (OFL); icons: Lucide (ISC)."), "arrow-up-right", Act::OpenTab(REPO_URL.into())),
    ];
    let heights: Vec<f32> = rows.iter().map(|r| if r.1.is_some() { 62.0 } else { 48.0 }).collect();
    let mg = Rect::from_min_size(Pos2::new(at.x, y), Vec2::new(w, heights.iter().sum()));
    p.rect_filled(mg, draw::cr(12), app.c(C::group));
    let mut ry = y;
    for (i, ((title, desc, ic, act), h)) in rows.into_iter().zip(heights).enumerate() {
        let rr = Rect::from_min_size(Pos2::new(at.x, ry), Vec2::new(w, h));
        if i > 0 {
            p.rect_filled(Rect::from_min_size(rr.min, Vec2::new(w, 1.0)), 0.0, app.c(C::line));
        }
        let (res, hv) = app.hot(ui, rr, &format!("about_more{i}"), Sense::click());
        p.rect_filled(rr.shrink(1.0), draw::cr(10), fade(app.c(C::group_hover), hv * 0.6));
        let ty0 = if desc.is_some() { rr.top() + 13.0 } else { rr.center().y - 8.5 };
        text(ui, &p, Pos2::new(rr.left() + 16.0, ty0), Align2::LEFT_TOP, title, ty::FIELD, W::Regular, app.c(C::text), None);
        if let Some(d) = desc {
            draw::para(ui, &p, Pos2::new(rr.left() + 16.0, ty0 + 19.0), d, ty::NOTE, app.c(C::text_tertiary), label_w(w));
        }
        icon(ui, ic, Pos2::new(rr.right() - 16.0 - 7.0, rr.center().y), 14.0, app.c(C::text_tertiary));
        if res.clicked() {
            app.push(act);
        }
        ry += h;
    }
    ry - at.y
}

/// A thin thumb at a scrolled column's right edge, only while it overflows.
fn scroll_thumb(app: &App, ui: &Ui, view: Rect, off: f32, content: f32) {
    if content <= view.height() + 1.0 {
        return;
    }
    let h = (view.height() * view.height() / content).max(24.0);
    let y = view.top() + (view.height() - h) * (off / (content - view.height()));
    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(view.right() - 7.0, y), Vec2::new(4.0, h)), draw::cr(2), app.c(C::line_strong));
}

fn nav(app: &mut App, ui: &mut Ui, r: Rect, wheel: f32) {
    let p = ui.painter().clone();
    let mut y = r.top() + TOP;
    text(ui, &p, Pos2::new(r.left(), y), Align2::LEFT_TOP, "Settings", ty::PAGE_TITLE, W::Medium, app.c(C::text), None);
    y += 29.0 + 20.0;
    // Search (C.SearchBox: 32, pl 10, r 8).
    let sr = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(NAV_W, 32.0));
    p.rect_filled(sr, draw::cr(radius::MD), app.c(C::set_control));
    icon(ui, "search", Pos2::new(sr.left() + 10.0 + 7.0, sr.center().y), 14.0, app.c(C::text_muted));
    let mut q = app.set_search.clone();
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(sr.left() + 32.0, sr.top() + 8.0), Pos2::new(sr.right() - 10.0, sr.bottom() - 6.0))));
    child.add(egui::TextEdit::singleline(&mut q).frame(false).hint_text(egui::RichText::new(crate::l10n::t("Search settings")).color(app.c(C::text_muted))).font(draw::font(ty::BODY, W::Regular)).text_color(app.c(C::text)).desired_width(NAV_W - 44.0));
    app.set_search = q;
    y += 32.0 + 16.0;
    // The rows scroll under the title and the search when they don't fit.
    let list = Rect::from_min_max(Pos2::new(r.left() - 4.0, y - 2.0), Pos2::new(r.right() + 4.0, r.bottom()));
    let list_h = app.a.peek("nav_h").unwrap_or(0.0);
    let off = (app.a.peek("nav_off").unwrap_or(0.0) - wheel).clamp(0.0, (list_h + 24.0 - list.height()).max(0.0));
    app.a.set("nav_off", off);
    let list_top = y;
    y -= off;
    ui.set_clip_rect(ui.clip_rect().intersect(list));
    let p = p.with_clip_rect(ui.clip_rect());
    // Rows and the sliding pill: it follows the pointer between rows and rests on the chosen one.
    let mut spots: Vec<(&Route, Rect, bool)> = vec![];
    let mut last = 0u8;
    for route in ROUTES {
        if route.tab_of.is_some() {
            continue;
        }
        if last != 0 && route.group != last {
            y += GROUP_GAP - ROW_GAP;
        }
        last = route.group;
        spots.push((route, Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(NAV_W, ROW_H)), false));
        y += ROW_H + ROW_GAP;
        if !route.tabs.is_empty() {
            y += 2.0;
            let rule_top = y;
            for tid in route.tabs {
                if let Some(t) = ROUTES.iter().find(|x| x.id == *tid) {
                    spots.push((t, Rect::from_min_size(Pos2::new(r.left() + TAB_X, y), Vec2::new(NAV_W - TAB_X, TAB_H)), true));
                    y += TAB_H + 2.0;
                }
            }
            p.rect_filled(Rect::from_min_size(Pos2::new(r.left() + RULE_X, rule_top), Vec2::new(1.0, y - rule_top - 2.0)), 0.0, app.c(C::line));
            y += 4.0 - 2.0;
        }
    }
    app.a.set("nav_h", y + off - list_top);
    let mut hovered = None;
    let mut clicked = None;
    for (route, rr, _) in &spots {
        let res = ui.interact(*rr, Id::new(("nav", route.id, rr.left() as i32)), Sense::click());
        if res.hovered() {
            hovered = Some(*rr);
        }
        if res.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            clicked = Some(route.id);
        }
    }
    let chosen = spots.iter().find(|s| s.0.id == app.route).map(|s| s.1).unwrap_or(spots[0].1);
    let target = hovered.unwrap_or(chosen);
    let py = app.a.to("nav_pill_y", target.top(), motion::SLIDE, OUT);
    let px = app.a.to("nav_pill_x", target.left(), motion::SLIDE, OUT);
    let pw = app.a.to("nav_pill_w", target.width(), motion::SLIDE, OUT);
    let ph = app.a.to("nav_pill_h", target.height(), motion::SLIDE, OUT);
    p.rect_filled(Rect::from_min_size(Pos2::new(px, py), Vec2::new(pw, ph)), draw::cr(if ph < 30.0 { 7 } else { 8 }), app.c(C::raised));
    for (route, rr, tab) in &spots {
        let on = route.id == app.route || (route.tabs.contains(&app.route) && !tab);
        let k = app.a.to(&format!("nav_on:{}", route.id), if on { 1.0 } else { 0.0 }, motion::FAST, OUT);
        let ink = lerp_color(app.c(C::text_secondary), app.c(C::text), k);
        let mut x = rr.left() + 10.0;
        if !tab {
            if route.id == "account" {
                p.circle_filled(Pos2::new(x + 9.0, rr.center().y), 9.0, app.c(C::ink));
                text(ui, &p, Pos2::new(x + 9.0, rr.center().y), Align2::CENTER_CENTER, "Y", ty::SECTION, W::Semi, app.c(C::on_ink), None);
                x += 18.0 + 9.0;
            } else {
                icon(ui, route.icon, Pos2::new(x + 7.5, rr.center().y), 15.0, ink);
                x += 15.0 + 12.0;
            }
        }
        let label = if route.id == "account" { "Your account" } else if *tab { page_title(route.id) } else { route.label };
        text(ui, &p, Pos2::new(x, rr.center().y), Align2::LEFT_CENTER, label, if *tab { ty::LABEL } else { ty::BODY }, W::Regular, ink, Some(rr.right() - x - 8.0));
    }
    if let Some(id) = clicked {
        let r = ROUTES.iter().find(|x| x.id == id).unwrap();
        app.route = r.id;
        app.set_search.clear();
        app.a.set("set_off", 0.0);
    }
    if ui.rect_contains_pointer(r.expand2(Vec2::new(10.0, 0.0))) {
        scroll_thumb(app, ui, Rect::from_min_max(Pos2::new(r.left(), list_top), Pos2::new(r.right() + 10.0, r.bottom())), off, app.a.peek("nav_h").unwrap_or(0.0) + 24.0);
    }
}

fn page(app: &mut App, ui: &mut Ui, at: Pos2, w: f32, route: &'static str) -> f32 {
    if route == "about" {
        return about(app, ui, at, w);
    }
    let p = ui.painter().clone();
    let mut y = at.y;
    if let Some(r) = ROUTES.iter().find(|r| r.id == route).and_then(|r| r.tab_of) {
        let pr = text(ui, &p, Pos2::new(at.x, y), Align2::LEFT_TOP, page_title(r), ty::PAGE_TITLE, W::Medium, app.c(C::text_tertiary), None);
        let sl = text(ui, &p, Pos2::new(pr.right() + 8.0, y), Align2::LEFT_TOP, "/", ty::PAGE_TITLE, W::Regular, app.c(C::text_muted), None);
        text(ui, &p, Pos2::new(sl.right() + 8.0, y), Align2::LEFT_TOP, page_title(route), ty::PAGE_TITLE, W::Medium, app.c(C::text), None);
    } else {
        text(ui, &p, Pos2::new(at.x, y), Align2::LEFT_TOP, page_title(route), ty::PAGE_TITLE, W::Medium, app.c(C::text), None);
    }
    y += 29.0 + 32.0;
    for s in sections(app, route) {
        y += section(app, ui, Pos2::new(at.x, y), w, &s, route) + 32.0;
    }
    y - at.y
}

fn results(app: &mut App, ui: &mut Ui, at: Pos2, w: f32) -> f32 {
    let p = ui.painter().clone();
    let q = app.set_search.trim().to_lowercase();
    text(ui, &p, at, Align2::LEFT_TOP, "Results", ty::PAGE_TITLE, W::Medium, app.c(C::text), None);
    let mut y = at.y + 29.0 + 32.0;
    let mut any = false;
    for r in ROUTES {
        let found: Vec<SRow> = sections(app, r.id).into_iter().flat_map(|s| s.rows).filter(|row| row_title(row).to_lowercase().contains(&q) || r.label.to_lowercase().contains(&q)).collect();
        if found.is_empty() {
            continue;
        }
        any = true;
        let s = Section { title: Some(r.label), rows: found, disabled: vec!["window"] };
        y += section(app, ui, Pos2::new(at.x, y), w, &s, r.id) + 32.0;
    }
    if !any {
        text(ui, &p, Pos2::new(at.x, y), Align2::LEFT_TOP, "No settings match.", ty::BODY, W::Regular, app.c(C::text_tertiary), None);
        y += 20.0;
    }
    y - at.y
}

/// C.Section: a title (body_strong, text_secondary, px 2), 10 above its group (r 12, hairlines between rows).
fn section(app: &mut App, ui: &mut Ui, at: Pos2, w: f32, s: &Section, route: &str) -> f32 {
    let p = ui.painter().clone();
    let mut y = at.y;
    if let Some(t) = s.title {
        text(ui, &p, Pos2::new(at.x + 2.0, y), Align2::LEFT_TOP, t, ty::BODY, W::Medium, app.c(C::text_secondary), None);
        y += 16.0 + 10.0;
    }
    // Measure first, so the group's fill lies under its rows.
    let heights: Vec<f32> = s.rows.iter().map(|r| row_h(app, ui, r, w)).collect();
    let total: f32 = heights.iter().sum();
    let g = Rect::from_min_size(Pos2::new(at.x, y), Vec2::new(w, total));
    p.rect_filled(g, draw::cr(12), app.c(C::group));
    for (i, (r, h)) in s.rows.iter().zip(&heights).enumerate() {
        let rr = Rect::from_min_size(Pos2::new(at.x, y), Vec2::new(w, *h));
        if i > 0 {
            p.rect_filled(Rect::from_min_size(rr.min, Vec2::new(w, 1.0)), 0.0, app.c(C::line));
        }
        let off = match r {
            SRow::Switch(k, ..) | SRow::Seg(k, ..) => s.disabled.contains(k),
            _ => false,
        };
        row(app, ui, rr, r, off, route);
        y += h;
    }
    y - at.y
}

fn desc_of(r: &SRow) -> Option<String> {
    match r {
        SRow::Switch(_, _, d) | SRow::Select(_, _, d, _) | SRow::Button(_, d, ..) => d.map(|s| s.to_string()),
        SRow::Seg(_, _, d, _) => d.clone(),
        SRow::Info(_, d, _) => d.clone(),
        _ => None,
    }
}

fn label_w(w: f32) -> f32 { (w - 32.0 - 12.0 - 240.0).max(180.0) }

fn row_h(app: &App, ui: &Ui, r: &SRow, w: f32) -> f32 {
    match r {
        SRow::Layout => return 200.0 + 12.0 + layout_tile_h(w) + 12.0,
        SRow::Space(_) => return 52.0,
        _ => {}
    }
    let _ = app;
    let dh = desc_of(r)
        .map(|d| {
            let mut job = egui::text::LayoutJob::single_section(crate::l10n::t(&d).to_string(), egui::TextFormat::simple(draw::font(ty::NOTE, W::Regular), Color32::WHITE));
            job.wrap.max_width = label_w(w);
            ui.fonts_mut(|f| f.layout_job(job)).size().y + 2.0
        })
        .unwrap_or(0.0);
    (17.0 + dh).max(28.0) + 20.0
}

fn row(app: &mut App, ui: &mut Ui, rr: Rect, r: &SRow, off: bool, route: &str) {
    let p = ui.painter().clone();
    if let SRow::Layout = r {
        layout_picker(app, ui, rr);
        return;
    }
    if let SRow::Space(i) = r {
        // A space: its tile in its colour, its name (Current on the one open), its tabs and pins, and … for Edit and
        // Delete. A click elsewhere on the row switches to it.
        let i = *i;
        let tint = crate::theme::hex(crate::theme::SPACE_COLORS[app.spaces[i].color % crate::theme::SPACE_COLORS.len()]);
        let mb = Rect::from_center_size(Pos2::new(rr.right() - 16.0 - 12.0, rr.center().y), Vec2::splat(26.0));
        let (res, h) = app.hot(ui, rr.with_max_x(mb.left() - 4.0), &format!("sp_row{i}"), Sense::click());
        p.rect_filled(rr.shrink(1.0), draw::cr(10), fade(app.c(C::group_hover), h * 0.6));
        let tile = Rect::from_min_size(Pos2::new(rr.left() + 16.0, rr.center().y - 14.0), Vec2::splat(28.0));
        p.rect_filled(tile, draw::cr(8), tint.gamma_multiply(0.22));
        icon(ui, app.spaces[i].icon, tile.center(), 15.0, tint);
        let nr = text(ui, &p, Pos2::new(tile.right() + 12.0, rr.center().y - 8.0), Align2::LEFT_CENTER, &app.spaces[i].name, ty::FIELD, W::Regular, app.c(C::text), None);
        if i == app.space {
            let bw = draw::text_w(ui, "Current", ty::NOTE, W::Regular) + 12.0;
            let badge = Rect::from_min_size(Pos2::new(nr.right() + 8.0, nr.center().y - 9.0), Vec2::new(bw, 18.0));
            p.rect_filled(badge, draw::cr(5), app.c(C::set_control_hover));
            text(ui, &p, badge.center(), Align2::CENTER_CENTER, "Current", ty::NOTE, W::Regular, app.c(C::text_secondary), None);
        }
        let n = app.tabs.iter().filter(|t| t.space == i && !t.pinned).count();
        let pins = app.tabs.iter().filter(|t| t.space == i && t.pinned).count();
        let sub = match (n, pins) {
            (0, 0) => "No tabs".to_string(),
            (1, 0) => crate::l10n::f("1 tab", &[]),
            (n, 0) => crate::l10n::f("{} tabs", &[&n]),
            (1, p) => crate::l10n::f("1 tab · {} pinned", &[&p]),
            (n, p) => crate::l10n::f("{} tabs · {} pinned", &[&n, &p]),
        };
        text(ui, &p, Pos2::new(tile.right() + 12.0, rr.center().y + 9.0), Align2::LEFT_CENTER, &sub, ty::NOTE, W::Regular, app.c(C::text_tertiary), None);
        if app.icon_button(ui, mb, &format!("sp_more{i}"), "ellipsis", 15.0, "", None, true) {
            let only = app.spaces.len() < 2;
            let items = vec![
                overlay::MItem::row("Edit space…", None, None, Act::EditSpace(i)),
                overlay::MItem::Row(overlay::Row { danger: !only, disabled: only, note: if only { Some("The only space".into()) } else { None }, ..overlay::Row::new("Delete space", None, None, Act::DeleteSpace(i)) }),
            ];
            overlay::open_menu(app, &format!("space_menu{i}"), mb, true, items, 240.0, true);
        }
        if res.clicked() && i != app.space {
            app.push(Act::SwitchSpace(i));
        }
        return;
    }
    let alpha = if off { 0.45 } else { 1.0 };
    let title = row_title(r);
    let desc = desc_of(r);
    let lx = rr.left() + 16.0;
    let has_desc = desc.is_some();
    let ty0 = if has_desc { rr.top() + 10.0 } else { rr.center().y - 8.5 };
    let title = if let SRow::Tint = r {
        title
    } else {
        title
    };
    text(ui, &p, Pos2::new(lx, ty0), Align2::LEFT_TOP, &title, ty::FIELD, W::Regular, fade(app.c(C::text), alpha), Some(label_w(rr.width())));
    let desc = if let SRow::Tint = r { Some(TINTS.iter().find(|t| t.0 == app.opt("tint")).map(|t| t.1).unwrap_or("Stone").to_string()) } else { desc };
    if let Some(d) = &desc {
        draw::para(ui, &p, Pos2::new(lx, ty0 + 19.0), d, ty::NOTE, fade(app.c(C::text_tertiary), alpha), label_w(rr.width()));
    }
    let slot_r = rr.right() - 16.0;
    let cy = rr.center().y;
    match r {
        SRow::Switch(k, ..) => {
            let sr = Rect::from_min_size(Pos2::new(slot_r - 32.0, cy - 9.0), Vec2::new(32.0, 18.0));
            switch(app, ui, sr, k, off);
        }
        SRow::Seg(k, _, _, opts) => segmented(app, ui, Pos2::new(slot_r, cy), k, opts, off),
        SRow::Select(k, _, _, opts) => {
            let w = overlay::dropdown_w(ui, opts).max(120.0);
            let dr = Rect::from_min_size(Pos2::new(slot_r - w, cy - 14.0), Vec2::new(w, 28.0));
            overlay::dropdown(app, ui, dr, k, opts);
        }
        SRow::Button(_, _, label, act) => {
            let w = draw::text_w(ui, label, ty::BODY, W::Medium) + 24.0;
            let br = Rect::from_min_size(Pos2::new(slot_r - w, cy - 14.0), Vec2::new(w, 28.0));
            if button(app, ui, br, &format!("btn:{route}:{title}"), label) {
                app.push(act.clone());
            }
        }
        SRow::Info(_, _, v) => {
            text(ui, &p, Pos2::new(slot_r, cy), Align2::RIGHT_CENTER, v, ty::BODY, W::Regular, app.c(C::text_secondary), None);
        }
        SRow::Keys(_, keys) => {
            let mut x = slot_r;
            for part in keys.split('+').collect::<Vec<_>>().iter().rev() {
                let kw = draw::text_w(ui, part, ty::KEYS, W::Regular) + 12.0;
                let kr = Rect::from_min_size(Pos2::new(x - kw.max(20.0), cy - 10.0), Vec2::new(kw.max(20.0), 20.0));
                p.rect_stroke(kr, draw::cr(radius::XS), Stroke::new(1.0, app.c(C::set_key_line)), StrokeKind::Inside);
                text(ui, &p, kr.center(), Align2::CENTER_CENTER, part, ty::KEYS, W::Regular, app.c(C::text_secondary), None);
                x = kr.left() - 4.0;
            }
        }
        SRow::Tint => tint_swatches(app, ui, Pos2::new(slot_r, cy)),
        SRow::Seeds => crate::tray::seeds(app, ui, Pos2::new(slot_r - crate::tray::seeds_w(18.0, 8.0), cy), 18.0, 8.0),
        _ => {}
    }
}

fn button(app: &mut App, ui: &Ui, r: Rect, key: &str, label: &str) -> bool {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let k = app.a.to(&format!("press:{key}"), if res.is_pointer_button_down_on() { motion::PRESS_SCALE } else { 1.0 }, 160.0, OUT);
    let p = ui.painter();
    p.rect_filled(draw::scale(r, k), draw::cr(radius::MD), lerp_color(app.c(C::set_control), app.c(C::set_control_hover), h));
    text(ui, p, r.center(), Align2::CENTER_CENTER, label, ty::BODY, W::Medium, app.c(C::text), None);
    res.clicked()
}

/// Toggle.switch: 32×18, a knob on two springs that stretches as it travels (kit/toggle.luau).
pub fn switch(app: &mut App, ui: &Ui, r: Rect, key: &'static str, off: bool) {
    let on = app.flag(key);
    let res = ui.interact(r.expand(4.0), Id::new(("switch", key)), if off { Sense::hover() } else { Sense::click() });
    let pressed = res.is_pointer_button_down_on();
    let knob = r.height() - 4.0;
    let (a, b) = (2.0 + knob / 2.0, r.width() - 2.0 - knob / 2.0);
    let home = if on { b } else { a };
    let goal = home + if pressed { if on { -4.0 } else { 4.0 } } else { 0.0 };
    let lead = app.a.to(&format!("sw_lead:{key}"), goal, 400.0, Ease::Physical { k: 900.0, c: 42.0 });
    let tail = app.a.to(&format!("sw_tail:{key}"), home, 500.0, Ease::Physical { k: 300.0, c: 22.0 });
    let alpha = if off { 0.45 } else { 1.0 };
    let tk = app.a.to(&format!("sw_bg:{key}"), if on { 1.0 } else { 0.0 }, motion::FAST, OUT);
    let p = ui.painter();
    p.rect_filled(r, draw::cr(9), fade(lerp_color(app.c(C::active), app.c(C::accent), tk), alpha));
    let gap = (lead - tail).abs();
    let rad = knob / 2.0;
    let (rl, rt) = (rad - (gap * 0.07).min(1.0), rad - (gap * 0.32).min(3.2));
    let fill = fade(lerp_color(app.c(C::text_muted), app.c(C::on_accent), tk), alpha);
    let (lo, hi) = (lead.min(tail), lead.max(tail));
    let m = rl.min(rt);
    p.rect_filled(Rect::from_min_max(Pos2::new(r.left() + lo, r.center().y - m), Pos2::new(r.left() + hi, r.center().y + m)), 0.0, fill);
    p.circle_filled(Pos2::new(r.left() + lead, r.center().y), rl, fill);
    p.circle_filled(Pos2::new(r.left() + tail, r.center().y), rt, fill);
    if res.clicked() {
        app.push(Act::Set(key, if on { "0" } else { "1" }.into()));
        if key == "show_sidebar" {
            app.peeking = false;
        }
    }
}

/// C.Segmented: 28 high, p 2, the control wash, r 9; one pill (r 7) slides between the options.
pub fn segmented(app: &mut App, ui: &Ui, right_center: Pos2, key: &'static str, opts: &[(&str, &str)], off: bool) {
    let p = ui.painter().clone();
    let widths: Vec<f32> = opts.iter().map(|o| draw::text_w(ui, o.1, ty::BODY, W::Regular) + 24.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 4.0;
    let r = Rect::from_min_size(Pos2::new(right_center.x - total, right_center.y - 14.0), Vec2::new(total, 28.0));
    let alpha = if off { 0.45 } else { 1.0 };
    p.rect_filled(r, draw::cr(9), fade(app.c(C::set_control), alpha));
    let cur = app.opt(key).to_string();
    let mut x = r.left() + 2.0;
    let mut spots = vec![];
    for (i, o) in opts.iter().enumerate() {
        spots.push((Rect::from_min_size(Pos2::new(x, r.top() + 2.0), Vec2::new(widths[i], 24.0)), o));
        x += widths[i];
    }
    if let Some((sr, _)) = spots.iter().find(|s| s.1 .0 == cur) {
        let tx = app.a.to(&format!("seg_x:{key}"), sr.left() - r.left(), motion::MEDIUM, OUT);
        let tw = app.a.to(&format!("seg_w:{key}"), sr.width(), motion::MEDIUM, OUT);
        let thumb = Rect::from_min_size(Pos2::new(r.left() + tx, sr.top()), Vec2::new(tw, 24.0));
        draw::shadow(&p, thumb, draw::cr(7), &[(1.0, 2.0, Color32::from_black_alpha(0x2E))], alpha);
        p.rect_filled(thumb, draw::cr(7), fade(if app.light { app.c(C::elevated) } else { app.c(C::active) }, alpha));
    }
    for (sr, o) in spots {
        let res = ui.interact(sr, Id::new(("seg", key, o.0)), if off { Sense::hover() } else { Sense::click() });
        let on = o.0 == cur;
        let k = app.a.to(&format!("seg_on:{key}:{}", o.0), if on { 1.0 } else { 0.0 }, motion::FAST, OUT);
        let hover = if res.hovered() && !on { 0.5 } else { 0.0 };
        text(ui, &p, sr.center(), Align2::CENTER_CENTER, o.1, ty::BODY, W::Regular, fade(lerp_color(app.c(C::text_secondary), app.c(C::text), k.max(hover)), alpha), None);
        if res.clicked() && !on {
            app.push(Act::Set(key, o.0.to_string()));
        }
    }
}

pub fn tint_swatches(app: &mut App, ui: &Ui, right_center: Pos2) {
    let p = ui.painter().clone();
    let n = TINTS.len() as f32;
    let (d, gap) = (20.0, 8.0);
    let mut x = right_center.x - n * d - (n - 1.0) * gap;
    for (id, name, hue_unused) in TINTS {
        let c = Pos2::new(x + d / 2.0, right_center.y);
        // The swatches' hues (tokens.luau T.TINTS): stone none, slate 255, sage 150, sand 80, rose 15, iris 292.
        let hue = match *id { "slate" => Some(255.0f32), "sage" => Some(150.0), "sand" => Some(80.0), "rose" => Some(15.0), "iris" => Some(292.0), "ember" => Some(50.0), _ => None };
        let _ = hue_unused;
        let col = match hue {
            Some(h) => {
                let (r, g, b) = crate::theme::from_oklab(0.62, 0.06 * h.to_radians().cos(), 0.06 * h.to_radians().sin());
                Color32::from_rgb(r, g, b)
            }
            None if *id == "mono" => crate::theme::hex("4A4A4A"),
            None => crate::theme::hex("A3A199"),
        };
        let res = ui.interact(Rect::from_center_size(c, Vec2::splat(d + 4.0)), Id::new(("tint", *id)), Sense::click());
        let on = app.opt("tint") == *id;
        let k = app.a.to(&format!("tint_on:{id}"), if on { 1.0 } else { 0.0 }, motion::BASE, OUT);
        let hk = app.a.to(&format!("tint_h:{id}"), if res.hovered() { 1.0 } else { 0.0 }, motion::FAST, OUT);
        p.circle_filled(c, d / 2.0 * (1.0 + 0.06 * hk), col);
        if k > 0.0 {
            p.circle_stroke(c, d / 2.0 + 3.0, Stroke::new(1.5, fade(app.c(C::text), k)));
        }
        app.tip.offer(&format!("tint:{id}"), Rect::from_center_size(c, Vec2::splat(d)), name, None, res.hovered());
        if res.clicked() {
            app.push(Act::Set("tint", id.to_string()));
        }
        x += d + gap;
    }
}

fn layout_tile_h(w: f32) -> f32 {
    let tw = ((w - 24.0 - 24.0) / 4.0).min(163.0);
    (tw - 16.0) * 0.56 + 8.0 + 16.0 + 16.0
}

/// The live window heading the card (NavPreview), the four layout tiles under it.
fn layout_picker(app: &mut App, ui: &mut Ui, rr: Rect) {
    let p = ui.painter().clone();
    let prev = Rect::from_min_size(rr.min, Vec2::new(rr.width(), 200.0));
    p.rect_filled(prev, egui::CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }, app.c(C::inset));
    let place = app.placement().to_string();
    let k = app.a.to(&format!("prev:{place}"), 1.0, 1.0, OUT);
    let _ = k;
    let win = Rect::from_center_size(prev.center(), Vec2::new((prev.width() - 120.0).min(420.0), 150.0));
    wire(app, ui, win, &place, true);
    let tw = ((rr.width() - 24.0 - 24.0) / 4.0).min(163.0);
    let th = layout_tile_h(rr.width());
    let total = 4.0 * tw + 24.0;
    let mut x = rr.center().x - total / 2.0;
    let y = prev.bottom() + 12.0;
    for (id, label) in [("compact", "Compact"), ("docked", "Docked"), ("sidebar", "Sidebar"), ("floating", "Floating")] {
        let disabled = id == "floating";
        let tr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(tw, th));
        let (res, h) = app.hot(ui, tr, &format!("tile:{id}"), if disabled { Sense::hover() } else { Sense::click() });
        let on = place == id;
        let a = if disabled { 0.4 } else { 1.0 };
        let press = app.a.to(&format!("press:tile{id}"), if res.is_pointer_button_down_on() && !disabled { 0.99 } else { 1.0 }, 120.0, OUT);
        let tr2 = draw::scale(tr, press);
        p.rect_filled(tr2, draw::cr(10), fade(app.c(C::set_control), if on { 1.0 } else if disabled { 0.0 } else { h }));
        let thumb = Rect::from_min_size(tr2.min + Vec2::splat(8.0), Vec2::new(tr2.width() - 16.0, (tw - 16.0) * 0.56));
        ui.scope(|ui| {
            ui.set_opacity(a);
            wire(app, ui, thumb, id, on);
        });
        if on {
            // The chosen layout's thumbnail is ringed in the text colour (pen Placement).
            p.rect_stroke(thumb.expand(1.0), draw::cr(7), Stroke::new(1.5, app.c(C::text)), StrokeKind::Outside);
        }
        let ink = app.a.to(&format!("tile_on:{id}"), if on { 1.0 } else { 0.0 }, motion::FAST, OUT);
        let lr = text(ui, &p, Pos2::new(thumb.left(), thumb.bottom() + 8.0 + 8.0), Align2::LEFT_CENTER, label, ty::BODY, W::Regular, fade(lerp_color(app.c(C::text_secondary), app.c(C::text), ink), a), None);
        if disabled {
            text(ui, &p, Pos2::new(lr.right() + 6.0, lr.center().y), Align2::LEFT_CENTER, "Soon", ty::SECTION, W::Regular, app.c(C::text_tertiary), None);
            app.tip.offer("tile:floating", tr, "Floating is coming soon", None, res.hovered());
        }
        if res.clicked() && !disabled && !on {
            app.push(Act::Set("placement", id.to_string()));
        }
        x += tw + 8.0;
    }
}

/// A layout's wire thumbnail: the window, its chrome and the page card, drawn in neutral strokes.
pub fn wire(app: &App, ui: &Ui, r: Rect, id: &str, on: bool) {
    let p = ui.painter();
    let line = if on { app.c(C::text_tertiary) } else { app.c(C::text_faint) };
    let soft = fade(line, 0.5);
    p.rect_filled(r, draw::cr(6), app.c(C::window));
    p.rect_stroke(r, draw::cr(6), Stroke::new(1.0, app.c(C::line)), StrokeKind::Inside);
    let s = r.height() / 100.0;
    let g = 3.0 * s.max(0.6);
    let pill = |x: f32, y: f32, w: f32, h: f32, c: Color32| p.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)), draw::cr(((h / 2.0) as u8).max(1)), c);
    match id {
        "sidebar" => {
            let sw = r.width() * 0.26;
            let card = Rect::from_min_max(Pos2::new(r.left() + sw, r.top() + g), r.max - Vec2::splat(g));
            p.rect_filled(card, draw::cr(4), app.c(C::page));
            p.rect_stroke(card, draw::cr(4), Stroke::new(1.0, app.c(C::line)), StrokeKind::Inside);
            pill(r.left() + g * 2.0, r.top() + 8.0 * s, sw - g * 4.0, 7.0 * s, soft);
            for i in 0..6 {
                let y = r.top() + (24.0 + i as f32 * 11.0) * s;
                let c = if i == 1 { line } else { soft };
                pill(r.left() + g * 2.0, y, (sw - g * 4.0) * if i % 3 == 2 { 0.6 } else { 0.85 }, 5.0 * s, c);
            }
        }
        _ => {
            let top = 14.0 * s;
            let card = Rect::from_min_max(Pos2::new(r.left() + g, r.top() + top), r.max - Vec2::splat(g));
            p.rect_filled(card, draw::cr(4), app.c(C::page));
            p.rect_stroke(card, draw::cr(4), Stroke::new(1.0, app.c(C::line)), StrokeKind::Inside);
            let mut x = r.left() + g * 3.0;
            if id == "compact" {
                pill(x, r.top() + 4.0 * s, r.width() * 0.28, 7.0 * s, line);
                x += r.width() * 0.28 + g * 2.0;
            }
            for i in 0..3 {
                let w = r.width() * 0.13;
                pill(x, r.top() + 4.0 * s, w, 7.0 * s, if i == 0 && id != "compact" { line } else { soft });
                x += w + g;
            }
            if id == "docked" {
                p.rect_filled(Rect::from_min_size(card.min + Vec2::new(1.0, 1.0), Vec2::new(card.width() - 2.0, 10.0 * s)), 0.0, app.c(C::elevated));
                pill(card.left() + g * 4.0, card.top() + 3.0 * s, card.width() * 0.6, 5.0 * s, soft);
            }
            if id == "floating" {
                pill(card.center().x - card.width() * 0.32, card.top() + 4.0 * s, card.width() * 0.64, 8.0 * s, line);
            }
        }
    }
}
