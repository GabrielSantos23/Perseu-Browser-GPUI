//! The shell's layout (ui/shell.luau): the tab strip or the sidebar, the page card and the bars, per placement.
use crate::anim::{Ease, OUT};
use crate::draw::{self, fill, icon, text, W};
use crate::overlay::{self, MItem, Row};
use crate::theme::{fade, lerp_color, motion, radius, size, ty, C, SWATCHES};
use crate::relayout::{self, Part};
use crate::{page, Act, App, Kind, Tab};
use eframe::egui::{
    self, epaint::PathShape, epaint::PathStroke, Align2, Color32, CornerRadius, CursorIcon, Id, Mesh, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

// sidebar/init.luau
const LIGHTS_ROW: f32 = 40.0;
const CORNER_PL: f32 = 2.0;
const CORNER_GAP: f32 = 10.0;
const ROW_GAP: f32 = 2.0;
const NEW_TAB_ROW: f32 = 30.0;
const SECTION_GAP: f32 = 6.0;
const PIN_H: f32 = 36.0;
const PIN_GAP: f32 = 6.0;
const PEEK_EDGE: f32 = 8.0;
const PEEK_INSET: f32 = 8.0;
const PEEK_LINGER: f64 = 0.280;
const PEEK_INTENT: f64 = 0.070;
const CARD_R: u8 = 14;
// tabstrip/init.luau
const STANDARD: f32 = 148.0;
const GAP: f32 = 3.0;
const NEW_TAB: f32 = 30.0;
const FOOT: f32 = 12.0;

pub fn draw(app: &mut App, ui: &mut Ui) {
    let full = ui.max_rect();
    app.a.set("scr_w", full.width());
    app.a.set("scr_h", full.height());
    let p = ui.painter().clone();
    p.rect_filled(full, 0.0, app.c(C::window));
    relayout::begin(app, ui);

    match app.placement() {
        "compact" | "docked" => {
            let docked = app.placement() == "docked";
            let bm = bookmarks_bar_h(app);
            // Under the docked bar the bookmarks bar heads the card; elsewhere it sits in the window's chrome above it.
            let in_card = docked && !on_new_tab(app);
            let barred = docked && !on_new_tab(app);
            // Hidden, everything over the page goes up out of the window: the strip, the bookmarks bar, the docked bar.
            let chrome = size::STRIP + bm + if barred { size::BAR } else { 0.0 } - size::GUTTER;
            let off = top_hide(app, ui, full, chrome);
            let mut card = Rect::from_min_max(Pos2::new(full.left() + size::GUTTER, full.top() + size::STRIP - off), full.max - Vec2::splat(size::GUTTER));
            if !in_card {
                card.min.y += bm;
            }
            let card = relayout::card(app, card);
            page_card(app, ui, card, if docked { radius::LG } else { radius::XL }, docked, if in_card { bm } else { 0.0 });
            if !in_card {
                relayout::mark(app, ui, Part::Bar);
                bookmarks_bar(app, ui, Rect::from_min_max(Pos2::new(card.left(), card.top() - bm), Pos2::new(card.right(), card.top())), false, 0.0);
            }
            // With the bookmarks bar between them, the active tab meets the bar's top instead of the card's.
            let reach = if in_card { card } else { Rect::from_min_max(Pos2::new(card.left(), card.top() - bm), card.max) };
            strip(app, ui, Rect::from_min_size(full.min - Vec2::new(0.0, off), Vec2::new(full.width(), size::STRIP)), reach, docked);
            relayout::mark(app, ui, Part::None);
            window_controls(app, ui, full.translate(Vec2::new(0.0, -off)));
        }
        _ => {
            let room = sidebar_room(app);
            let right = app.right_side();
            let bm = bookmarks_bar_h(app);
            // Under the nested bar the bookmarks bar heads the card; with the bar in the sidebar it sits above the card.
            let in_card = app.nested() && !on_new_tab(app);
            // The navigation bar in the page, hidden: it and the bookmarks bar under it go up out of the window.
            let off = if in_card { top_hide(app, ui, full, size::BAR + bm) } else { top_hide(app, ui, full, 0.0) };
            let mut card = if right {
                Rect::from_min_max(full.min + Vec2::splat(size::GUTTER), Pos2::new(full.right() - room.max(size::GUTTER), full.bottom() - size::GUTTER))
            } else {
                Rect::from_min_max(Pos2::new(full.left() + room.max(size::GUTTER), full.top() + size::GUTTER), full.max - Vec2::splat(size::GUTTER))
            };
            card.min.y -= off;
            if !in_card {
                card.min.y += bm;
            }
            let card = relayout::card(app, card);
            page_card(app, ui, card, radius::XL, false, if in_card { bm } else { 0.0 });
            if !in_card {
                relayout::mark(app, ui, Part::Bar);
                bookmarks_bar(app, ui, Rect::from_min_max(Pos2::new(card.left(), card.top() - bm), Pos2::new(card.right(), card.top())), false, 0.0);
            }
            relayout::mark(app, ui, Part::None);
            sidebar(app, ui, full, room);
            // With the navigation bar in the sidebar, Windows' controls wait at the window's top right, out of sight.
            if !app.nested() {
                hidden_controls(app, ui, full);
            }
            relayout::mark(app, ui, Part::None);
        }
    }
    relayout::finish(app, ui);
}

/// Settings › Appearance › Hide the top bar: how far what's over the page (`chrome` points of it) is pulled up out of
/// the window. As the hidden sidebar: the pointer resting at the window's top brings it back, and it goes once the
/// pointer has left it a moment; never while a menu, a dialog or the command menu is open or the bar is being typed in.
/// Eases 260 ms outCubic each way; the page grows and shrinks with it.
fn top_hide(app: &mut App, ui: &Ui, full: Rect, chrome: f32) -> f32 {
    let on = app.flag("auto_hide_top") && chrome > 0.0 && app.onboarding.is_none();
    let shown = top_reveal(app, ui, full, "top", on, full.x_range(), chrome + size::GUTTER + 8.0);
    let k = app.a.to("top_hidden", if on && !shown { 1.0 } else { 0.0 }, 260.0, Ease::OutCubic);
    k * chrome
}

/// Whether what hides at the window's top is out: the pointer resting 70 ms at the top edge (within `xs`) brings it,
/// and it goes 280 ms after the pointer is lower than `keep` below the top; never while a menu, a dialog or the
/// command menu is open, or something is being typed in. State is kept under `key`.
fn top_reveal(app: &mut App, ui: &Ui, full: Rect, key: &str, on: bool, xs: egui::Rangef, keep: f32) -> bool {
    let now = app.a.now;
    let (k_shown, k_edge, k_leave) = (format!("{key}_shown"), format!("{key}_edge"), format!("{key}_leave"));
    let mut shown = app.a.peek(&k_shown).unwrap_or(0.0) > 0.5;
    if on {
        let ppp = ui.ctx().pixels_per_point();
        // Over a page the shell hears nothing of the pointer: Windows says where it is.
        let at = ui.ctx().pointer_hover_pos().or_else(|| crate::win::cursor(app.hwnd).map(|(x, y)| Pos2::new(x, y) / ppp));
        let band = crate::win::border(ppp);
        let edge = if band > 0.0 { band + PEEK_EDGE } else { PEEK_EDGE };
        let busy = app.menu.is_some() || app.dialog.is_some() || app.omni.is_some() || ui.ctx().wants_keyboard_input();
        if !shown {
            if at.is_some_and(|p| p.y - full.top() < edge && xs.contains(p.x)) {
                let since = app.a.peek(&k_edge).filter(|t| *t > 0.0).unwrap_or(now as f32);
                app.a.set(&k_edge, since);
                if now as f32 - since >= PEEK_INTENT as f32 {
                    shown = true;
                } else {
                    app.a.busy = true;
                }
            } else {
                app.a.set(&k_edge, 0.0);
            }
        } else if busy || at.is_some_and(|p| p.y - full.top() < keep) {
            app.a.set(&k_leave, 0.0);
        } else {
            let since = app.a.peek(&k_leave).filter(|t| *t > 0.0).unwrap_or(now as f32);
            app.a.set(&k_leave, since);
            if now as f32 - since >= PEEK_LINGER as f32 {
                shown = false;
                app.a.set(&k_leave, 0.0);
            } else {
                app.a.busy = true;
            }
        }
    } else {
        shown = false;
    }
    app.a.set(&k_shown, if shown { 1.0 } else { 0.0 });
    shown
}

/// The bar-in-sidebar layout's window controls: out of sight above the window's top right, they slide down over the
/// page when the pointer rests at the top there, and go back once it has left them.
fn hidden_controls(app: &mut App, ui: &Ui, full: Rect) {
    let w = 3.0 * size::CONTROL_W;
    let xs = egui::Rangef::new(full.right() - w - 60.0, full.right());
    let shown = top_reveal(app, ui, full, "wc", app.onboarding.is_none(), xs, size::STRIP + 12.0);
    let k = app.a.to("wc_out", if shown { 1.0 } else { 0.0 }, 220.0, Ease::OutCubic);
    if k < 0.01 {
        return;
    }
    let r = Rect::from_min_size(Pos2::new(full.right() - w, full.top() - size::STRIP * (1.0 - k)), Vec2::new(w, size::STRIP));
    let crn = CornerRadius { sw: CARD_R, ..Default::default() };
    app.cover(r, CARD_R as f32);
    let p = ui.painter();
    draw::shadow(p, r, crn, &draw::sh_overlay(), k);
    p.rect_filled(r, crn, app.c(C::window));
    window_controls(app, ui, r);
}

/// The width the sidebar takes in the window's row: the list and its sides docked, none hidden (eases 260 ms outCubic).
fn sidebar_room(app: &mut App) -> f32 {
    let target = if app.collapsed() { 0.0 } else { app.list_w + 12.0 };
    if app.a.peek("resizing").unwrap_or(0.0) > 0.5 {
        app.a.set("sidebar_w", target);
        return target;
    }
    app.a.to("sidebar_w", target, 260.0, Ease::OutCubic)
}

// ---------------------------------------------------------------- the page card

fn page_card(app: &mut App, ui: &mut Ui, card: Rect, r: u8, docked: bool, bm: f32) {
    fill(ui.painter(), card, r, app.c(C::page));
    let mut content = card;
    // A flat bar heads the card: docked, or the sidebar placement's nested bar.
    // A new tab has no bar: its own field takes the address (shell.luau `dockedBar`).
    let newtab = app.active_tab().map(|t| t.kind == Kind::NewTab).unwrap_or(false);
    let barred = (docked || app.nested()) && !newtab;
    if barred {
        let bar = Rect::from_min_size(card.min, Vec2::new(card.width(), size::BAR));
        relayout::mark(app, ui, Part::Bar);
        attached_bar(app, ui, bar, r, app.nested());
        content.min.y = bar.max.y;
        if bm > 0.0 {
            bookmarks_bar(app, ui, Rect::from_min_size(Pos2::new(card.left(), content.min.y), Vec2::new(card.width(), bm)), true, 0.0);
            content.min.y += bm;
        }
        relayout::mark(app, ui, Part::None);
    }
    page::draw(app, ui, content.shrink2(Vec2::new(1.0, 0.0)), r, !barred);
    ui.painter().rect_stroke(card, draw::cr(r), Stroke::new(1.0, app.c(C::line)), StrokeKind::Inside);
}

// ---------------------------------------------------------------- the bookmarks bar (features/bookmarksbar.luau)

fn on_new_tab(app: &App) -> bool { app.active_tab().is_some_and(|t| t.kind == Kind::NewTab) }

/// The room the bookmarks bar takes as it folds in and out: Settings › Appearance › Bookmarks bar shows it always,
/// only over a new tab, or never; with no bookmarks it stays away.
fn bookmarks_bar_h(app: &mut App) -> f32 {
    let shown = !(app.bookmarks.is_empty() && app.folders.is_empty()) && match app.opt("bookmarks_bar") {
        "always" => true,
        "newtab" => on_new_tab(app),
        _ => false,
    };
    app.a.to("bm_bar_h", if shown { size::BAR } else { 0.0 }, motion::MEDIUM, OUT)
}

/// Always / New tab / Never, in the bar's own menus and the window's.
fn add_folder_row() -> MItem { MItem::row("Add folder…", Some("folder-plus"), None, Act::Folder { op: "ask", name: String::new(), url: None }) }

fn bookmarks_bar_menu(app: &App) -> MItem {
    let modes = [("always", "Always", Some("Ctrl+Shift+B")), ("newtab", "Only on new tab", None), ("never", "Never", None)];
    let sub = modes.iter().map(|(id, label, keys)| MItem::Row(Row { checked: app.opt("bookmarks_bar") == *id, ..Row::new(label, None, *keys, Act::Set("bookmarks_bar", id.to_string())) })).collect();
    MItem::Row(Row { sub: Some(sub), ..Row::new("Bookmarks bar", Some("bookmark"), None, Act::None) })
}

/// A bookmark's right-click menu.
fn bookmark_menu(app: &App, url: &str, title: &str) -> Vec<MItem> {
    let here = app.bookmarks.iter().find(|b| b.url == url).map(|b| b.folder.clone()).unwrap_or_default();
    let bare = app.bookmarks.iter().find(|b| b.url == url).is_some_and(|b| b.icon_only || b.title.is_empty());
    // The bar draws one shown as its icon without its name; Copy as Markdown still takes the name.
    let title = app.bookmarks.iter().find(|b| b.url == url).map(|b| b.title.as_str()).filter(|t| !t.is_empty()).unwrap_or(title);
    let mut to: Vec<MItem> = vec![MItem::Row(Row { checked: here.is_empty(), ..Row::new("Bookmarks bar", Some("bookmark"), None, Act::Folder { op: "move", name: String::new(), url: Some(url.into()) }) })];
    to.extend(app.folders.iter().map(|f| MItem::Row(Row { checked: *f == here, ..Row::new(f, Some("folder"), None, Act::Folder { op: "move", name: f.clone(), url: Some(url.into()) }) })));
    to.push(MItem::Sep);
    to.push(MItem::row("New folder…", Some("folder-plus"), None, Act::Folder { op: "ask", name: String::new(), url: Some(url.into()) }));
    vec![
        MItem::row("Rename…", Some("pencil"), None, Act::AskRenameBookmark(url.into())),
        if bare { MItem::row("Show name", Some("type"), None, Act::BookmarkIconOnly(url.into())) } else { MItem::row("Show icon only", Some("image"), None, Act::BookmarkIconOnly(url.into())) },
        MItem::Row(Row { sub: Some(to), ..Row::new("Move to folder", Some("folder"), None, Act::None) }),
        MItem::Sep,
        MItem::row("Open", Some("arrow-up-right"), None, Act::Go(url.into())),
        MItem::row("Open in new tab", Some("external-link"), Some("Ctrl+Click"), Act::OpenTab(url.into())),
        MItem::row("Copy link", Some("link"), None, Act::CopyText(url.into())),
        MItem::row("Copy clean link", Some("link"), None, Act::CopyText(crate::web::clean_link(url))),
        MItem::row("Copy as Markdown", Some("link"), None, Act::CopyText(format!("[{}]({url})", if title.is_empty() { url } else { title }))),
        MItem::Sep,
        MItem::Row(Row { danger: true, ..Row::new("Delete", Some("trash-2"), None, Act::Unbookmark(url.into())) }),
    ]
}

/// The bookmarks in saved order, each its site's icon and title (a click opens it here, Ctrl or a middle click in a new
/// tab), and at the right … with whatever doesn't fit and the bar's own menu. `in_card`: under the docked or nested
/// bar, on the bar's ground with a rule under it; else in the window's chrome. `right_room`: kept clear at the right.
/// Folders come first, each a button whose menu lists its bookmarks.
/// shortcut: no "Other bookmarks", nested folders or drag to reorder.
fn bookmarks_bar(app: &mut App, ui: &mut Ui, r: Rect, in_card: bool, right_room: f32) {
    if r.height() < 1.0 {
        return;
    }
    let p = ui.painter().with_clip_rect(r);
    if in_card {
        p.rect_filled(r, 0.0, app.c(C::raised));
        p.line_segment([Pos2::new(r.left() + 1.0, r.bottom() - 0.5), Pos2::new(r.right() - 1.0, r.bottom() - 0.5)], Stroke::new(1.0, app.c(C::line)));
    }
    let bg = ui.interact(r, Id::new("bm_bar"), Sense::click());
    if bg.secondary_clicked() {
        let at = Rect::from_min_size(ui.ctx().pointer_latest_pos().unwrap_or(r.center()), Vec2::ZERO);
        let items = vec![add_folder_row(), MItem::Sep, bookmarks_bar_menu(app)];
        overlay::open_menu(app, "bm_bar_menu", at, true, items, size::MENU_W, false);
    }
    // It slides in from under its top edge as it unfolds.
    let b = size::BAR_BUTTON;
    let cy = r.bottom() - size::BAR / 2.0;
    let more = Rect::from_center_size(Pos2::new(r.right() - 6.0 - right_room - b / 2.0, cy), Vec2::splat(b));
    let room_right = more.left() - 8.0;
    let mut x = r.left() + 6.0;
    // Those shown as their icon alone are drawn as if they had no name.
    let marks: Vec<_> = app.bookmarks.iter().filter(|b| b.folder.is_empty()).cloned().map(|mut b| { if b.icon_only { b.title.clear() } b }).collect();
    let mut over: Vec<&crate::store::Bookmark> = vec![];
    let mut over_folders: Vec<String> = vec![];
    for (fi, f) in app.folders.clone().iter().enumerate() {
        let tw = draw::text_w(ui, f, ty::BODY, W::Regular).min(180.0);
        let w = 7.0 + 14.0 + 6.0 + tw + 8.0;
        if !over_folders.is_empty() || x + w > room_right {
            over_folders.push(f.clone());
            continue;
        }
        let br = Rect::from_min_size(Pos2::new(x, cy - b / 2.0), Vec2::new(w, b));
        let key = format!("bm_f{fi}");
        let (res, h) = app.hot(ui, br, &key, Sense::click());
        let lit = if overlay::menu_open_for(app, &key) || overlay::menu_open_for(app, &format!("{key}m")) { 1.0 } else { h };
        p.rect_filled(br, draw::cr(radius::SM), fade(app.c(C::selected), lit));
        icon(ui, "folder", Pos2::new(br.left() + 14.0, cy), 13.0, app.c(C::text_tertiary));
        text(ui, &p, Pos2::new(br.left() + 27.0, cy), Align2::LEFT_CENTER, f, ty::BODY, W::Regular, lerp_color(app.c(C::text_secondary), app.c(C::text), lit), Some(tw));
        if res.clicked() {
            let items = folder_items(app, f);
            overlay::open_menu(app, &key, Rect::from_min_max(br.left_bottom(), br.left_bottom()), true, items, 260.0, false);
        }
        if res.secondary_clicked() {
            let at = Rect::from_min_size(ui.ctx().pointer_latest_pos().unwrap_or(br.center()), Vec2::ZERO);
            let items = folder_menu(f);
            overlay::open_menu(app, &format!("{key}m"), at, true, items, 220.0, false);
        }
        x += w + 2.0;
    }
    for (i, m) in marks.iter().enumerate() {
        let tw = if m.title.is_empty() { 0.0 } else { draw::text_w(ui, &m.title, ty::BODY, W::Regular).min(180.0) };
        // A bookmark saved without a name: its icon alone, square.
        let w = if m.title.is_empty() { 6.0 + 14.0 + 6.0 } else { 7.0 + 14.0 + 6.0 + tw + 8.0 };
        if !over.is_empty() || x + w > room_right {
            over.push(m);
            continue;
        }
        let br = Rect::from_min_size(Pos2::new(x, cy - b / 2.0), Vec2::new(w, b));
        let key = format!("bm_b{i}");
        let menu_key = format!("bm_menu{i}");
        let (res, h) = app.hot(ui, br, &key, Sense::click());
        let lit = if overlay::menu_open_for(app, &menu_key) { 1.0 } else { h };
        p.rect_filled(br, draw::cr(radius::SM), fade(app.c(C::selected), lit));
        let ic = Pos2::new(br.left() + if m.title.is_empty() { 6.0 } else { 7.0 } + 7.0, cy);
        match app.tabs.iter().find(|t| t.kind == Kind::Web && crate::web::host(&t.url) == crate::web::host(&m.url)).cloned() {
            Some(t) if t.icon.is_some() => favicon(app, ui, &t, ic, 14.0),
            // No tab of it open (or none that has its icon yet): the icon the site last sent, kept in the profile.
            _ => match crate::pages::site_icon(app, ui.ctx(), &crate::web::host(&m.url)) {
                Some(tex) => {
                    p.image(tex.id(), Rect::from_center_size(ic, Vec2::splat(14.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
                None => icon(ui, "globe", ic, 13.0, app.c(C::text_tertiary)),
            },
        }
        if !m.title.is_empty() {
            text(ui, &p, Pos2::new(br.left() + 27.0, cy), Align2::LEFT_CENTER, &m.title, ty::BODY, W::Regular, lerp_color(app.c(C::text_secondary), app.c(C::text), lit), Some(tw));
        }
        app.tip.offer(&key, br, &m.url, None, res.hovered());
        if res.clicked() {
            let new_tab = ui.input(|i| i.modifiers.command);
            app.push(if new_tab { Act::OpenTab(m.url.clone()) } else { Act::Go(m.url.clone()) });
        }
        if res.middle_clicked() {
            app.push(Act::OpenTab(m.url.clone()));
        }
        if res.secondary_clicked() {
            let at = Rect::from_min_size(ui.ctx().pointer_latest_pos().unwrap_or(br.center()), Vec2::ZERO);
            let items = bookmark_menu(app, &m.url, &m.title);
            overlay::open_menu(app, &menu_key, at, true, items, 220.0, false);
        }
        x += w + 2.0;
    }
    let (mres, mh) = app.hot(ui, more, "bm_more", Sense::click());
    let lit = if overlay::menu_open_for(app, "bm_more") { 1.0 } else { mh };
    p.rect_filled(more, draw::cr(radius::SM), fade(app.c(C::selected), lit));
    icon(ui, "ellipsis", more.center(), 13.0, app.c(C::text_tertiary));
    app.tip.offer("bm_more", more, if over.is_empty() && over_folders.is_empty() { "Bookmarks bar" } else { "More bookmarks" }, None, mres.hovered());
    if mres.clicked() {
        let mut items: Vec<MItem> = over_folders.iter().map(|f| MItem::Row(Row { sub: Some(folder_items(app, f)), ..Row::new(f, Some("folder"), None, Act::None) })).collect();
        items.extend(over.iter().map(|m| MItem::row(if m.title.is_empty() { &m.url } else { &m.title }, Some("star"), None, Act::Go(m.url.clone()))));
        if !items.is_empty() {
            items.push(MItem::Sep);
        }
        items.push(add_folder_row());
        items.push(bookmarks_bar_menu(app));
        overlay::open_menu(app, "bm_more", more, true, items, 240.0, true);
    }
}

/// A folder's bookmarks, as its button's menu lists them.
fn folder_items(app: &App, folder: &str) -> Vec<MItem> {
    let items: Vec<MItem> = app.bookmarks.iter().filter(|b| b.folder == folder)
        .map(|b| MItem::row(if b.title.is_empty() { &b.url } else { &b.title }, Some("star"), None, Act::Go(b.url.clone()))).collect();
    if items.is_empty() { vec![MItem::Header("This folder is empty".into())] } else { items }
}

/// A folder's right-click menu.
fn folder_menu(folder: &str) -> Vec<MItem> {
    vec![
        MItem::row("Rename…", Some("pencil"), None, Act::Folder { op: "ask_rename", name: folder.into(), url: None }),
        MItem::Sep,
        MItem::Row(Row { danger: true, ..Row::new("Delete folder", Some("trash-2"), None, Act::Folder { op: "delete", name: folder.into(), url: None }) }),
    ]
}

// ---------------------------------------------------------------- the docked / nested bar

fn attached_bar(app: &mut App, ui: &mut Ui, bar: Rect, r: u8, nested: bool) {
    let p = ui.painter().clone();
    let own_page = app.active_tab().map(|t| t.kind != Kind::Web).unwrap_or(false);
    let bg = if own_page { app.c(C::page) } else if app.light { app.c(C::window) } else { app.c(C::elevated) };
    p.rect_filled(bar, CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, bg);
    p.line_segment([Pos2::new(bar.left() + 1.0, bar.bottom() - 0.5), Pos2::new(bar.right() - 1.0, bar.bottom() - 0.5)], Stroke::new(1.0, app.c(C::line)));
    let drag = ui.interact(bar, Id::new("bar_drag"), Sense::click_and_drag());
    if nested {
        drag_window(app, ui, &drag);
    }
    let cy = bar.center().y;
    let mut x = bar.left() + 6.0;
    let b = size::BAR_BUTTON;
    for (key, ic, tip, act) in [("bar_back", "arrow-left", "Back", Act::Back), ("bar_fwd", "arrow-right", "Forward", Act::Forward)] {
        let rr = Rect::from_center_size(Pos2::new(x + b / 2.0, cy), Vec2::splat(b));
        if round_button(app, ui, rr, key, ic, tip, act != Act::Forward) {
            app.push(act);
        }
        x += b + 2.0;
    }
    x += 6.0;
    let tools = toolbar(app, nested);
    let ctrl_w = if nested { 3.0 * size::CONTROL_W + 4.0 } else { 0.0 };
    let tools_w = tools.len() as f32 * (b + 4.0);
    let addr_right = bar.right() - 8.0 - tools_w - ctrl_w - 4.0;
    let addr = Rect::from_min_max(Pos2::new(x, cy - size::BAR_FIELD / 2.0), Pos2::new(addr_right.max(x + 120.0), cy + size::BAR_FIELD / 2.0));
    let hover = if app.light { app.c(C::raised) } else { app.c(C::page) };
    address_field(app, ui, addr, "bar_addr", app.c(C::panel), hover, true);
    let mut tx = addr.right() + 8.0;
    for (key, ic, tip) in tools {
        let rr = Rect::from_center_size(Pos2::new(tx + b / 2.0, cy), Vec2::splat(b));
        if round_button(app, ui, rr, key, ic, tip, true) {
            tool_click(app, key, rr);
        }
        tx += b + 4.0;
    }
    if nested {
        let mut cx = bar.right() - (size::BAR - 28.0) / 2.0 - 3.0 * size::CONTROL_W;
        let max = if app.maximized { "restore" } else { "maximize" };
        for kind in ["minimize", max, "close"] {
            let rr = Rect::from_min_size(Pos2::new(cx, cy - 14.0), Vec2::new(size::CONTROL_W, 28.0));
            caption(app, ui, rr, &format!("nb_{kind}"), kind, draw::cr(radius::SM));
            cx += size::CONTROL_W;
        }
    }
}

/// The bar's tools (navbar/tools.luau), as Settings › Appearance › Toolbar has them.
pub fn toolbar(app: &App, nested: bool) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut v = vec![];
    if crate::store::private() {
        v.push(("bar_private", "venetian-mask", "Private window: nothing you do here is kept after it closes"));
    }
    // On a Web Store page of an extension that isn't installed: add it.
    if store_ext(app).is_some() {
        v.push(("bar_addext", "plus", "Add this extension to Perseus"));
    }
    // Extensions pinned to the toolbar, each opening its popup.
    let pinned = crate::ext::pinned();
    for e in app.exts.iter().filter(|e| e.enabled && pinned.contains(&e.id)) {
        v.push((forever(format!("bar_pin:{}", e.id)), e.glyph(), forever(e.name.clone())));
    }
    if app.flag("extensions_button") {
        v.push(("bar_ext", "puzzle", "Extensions"));
    }
    if app.flag("downloads_button") && !nested {
        v.push(("bar_dl", "dl", "Downloads"));
    }
    if app.flag("assistant_button") && !nested {
        v.push(("bar_ai", "sparkles", "Assistant"));
    }
    v
}

/// A toolbar key or tip made at run time (a pinned extension's), kept once for the session.
pub fn forever(s: String) -> &'static str {
    static KEPT: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap();
    if let Some(k) = kept.iter().find(|k| **k == s) {
        return k;
    }
    let k: &'static str = Box::leak(s.into_boxed_str());
    kept.push(k);
    k
}

pub fn tool_click(app: &mut App, key: &str, at: Rect) {
    if let Some(id) = key.strip_prefix("bar_pin:") {
        app.ext_anchor = at;
        app.push(Act::ExtOpen(id.to_string()));
        return;
    }
    match key {
        "bar_dl" | "sb_dl" | "fb_dl" | "nt_dl" => overlay::toggle_pop(app, "downloads", at),
        "bar_ext" | "fb_ext" | "nt_ext" => {
            app.ext_anchor = at;
            let items = extensions_menu(app);
            overlay::open_menu(app, "extensions", at, true, items, 260.0, true)
        }
        "bar_addext" => {
            if let Some(id) = store_ext(app) {
                app.push(Act::InstallExt(id));
            }
        }
        "bar_private" => {}
        _ => app.push(Act::Toast("The assistant isn't part of this rebuild".into())),
    }
}

pub fn app_menu(app: &App) -> Vec<MItem> { spaces_menu(app) }

#[allow(dead_code)]
fn old_app_menu(app: &App) -> Vec<MItem> {
    let side = if app.flag("show_sidebar") { "Hide sidebar" } else { "Show sidebar" };
    vec![
        MItem::row("New tab", Some("plus"), Some("Ctrl+T"), Act::NewTab),
        MItem::row("New space", Some("layout-grid"), None, Act::NewSpace),
        MItem::Sep,
        MItem::Row(Row { sub: Some(layout_items(app)), ..Row::new("Layout", Some("panels-top-left"), None, Act::None) }),
        MItem::Row(Row { disabled: app.horizontal(), ..Row::new(side, Some("panel-left"), Some("Ctrl+S"), Act::ToggleSidebar) }),
        MItem::Sep,
        MItem::row("History", Some("history"), Some("Ctrl+H"), Act::Page(Kind::History)),
        MItem::row("Bookmarks", Some("bookmark"), None, Act::Toast("Bookmarks aren't part of this rebuild".into())),
        MItem::row("Downloads", Some("arrow-down-to-line"), Some("Ctrl+J"), Act::Toast("Downloads aren't part of this rebuild".into())),
        MItem::Sep,
        MItem::row("Settings", Some("settings"), Some("Ctrl+,"), Act::Settings("general")),
        MItem::Row(Row { danger: true, ..Row::new("Quit", Some("x"), Some("Ctrl+Q"), Act::AskQuit) }),
    ]
}

fn layout_items(app: &App) -> Vec<MItem> {
    let mut v = vec![MItem::Header("Layout".into())];
    for (id, label) in [("compact", "Compact"), ("docked", "Docked"), ("sidebar", "Sidebar")] {
        v.push(MItem::Row(Row { checked: app.placement() == id, ..Row::new(label, None, None, Act::Set("placement", id.into())) }));
    }
    v.push(MItem::Row(Row { disabled: true, note: Some("Soon".into()), ..Row::new("Floating", None, None, Act::None) }));
    v
}

fn downloads_menu() -> Vec<MItem> {
    vec![
        MItem::Header("Downloads".into()),
        MItem::row("report-q3.pdf", Some("arrow-down-to-line"), Some("2.4 MB"), Act::Toast("Opened report-q3.pdf".into())),
        MItem::row("photos.zip", Some("arrow-down-to-line"), Some("18 MB"), Act::Toast("Opened photos.zip".into())),
        MItem::Sep,
        MItem::row("Show all downloads", Some("folder"), None, Act::Toast("Downloads aren't part of this rebuild".into())),
    ]
}

/// The extension the active tab's Web Store page is about, when it isn't installed.
fn store_ext(app: &App) -> Option<String> {
    let id = app.active_tab().and_then(|t| crate::ext::store_id(&t.url))?;
    (!app.exts.iter().any(|e| e.id == id)).then_some(id)
}

/// The toolbar's extensions (navbar/extensions.luau): the pinned ones, then the rest that are on, each opening its popup;
/// adding the one whose Store page is open; the Store, and the Extensions page.
pub fn extensions_menu(app: &App) -> Vec<MItem> {
    let mut v = vec![MItem::Header("Extensions".into())];
    let on: Vec<_> = app.exts.iter().filter(|e| e.enabled).collect();
    if on.is_empty() {
        v.push(MItem::Row(Row { disabled: true, ..Row::new("No extensions yet", Some("puzzle"), None, Act::None) }));
    }
    let pins = crate::ext::pinned();
    let (pinned, rest): (Vec<&crate::ext::Info>, Vec<&crate::ext::Info>) = on.into_iter().partition(|e| pins.contains(&e.id));
    if !pinned.is_empty() {
        v.push(MItem::Header("Pinned".into()));
        v.extend(pinned.iter().map(|e| MItem::row(&e.name, Some(e.glyph()), None, Act::ExtOpen(e.id.clone()))));
        if !rest.is_empty() {
            v.push(MItem::Sep);
        }
    }
    v.extend(rest.iter().map(|e| MItem::row(&e.name, Some(e.glyph()), None, Act::ExtOpen(e.id.clone()))));
    if let Some(id) = store_ext(app) {
        v.push(MItem::row("Add this extension", Some("plus"), None, Act::InstallExt(id)));
    }
    if app.ext_restart {
        v.push(MItem::row("Restart to apply changes", Some("rotate-cw"), None, Act::Restart));
    }
    v.push(MItem::Sep);
    v.push(MItem::row("Manage extensions", Some("sliders-horizontal"), None, Act::Page(Kind::Extensions)));
    v.push(MItem::row("Chrome Web Store", Some("arrow-up-right"), None, Act::OpenTab(crate::ext::STORE_HOME.into())));
    v
}

/// A round 26-point bar button (Tools.history { round = true }).
fn round_button(app: &mut App, ui: &Ui, r: Rect, key: &str, ic: &str, tip: &str, enabled: bool) -> bool {
    let (res, h) = app.hot(ui, r, key, if enabled { Sense::click() } else { Sense::hover() });
    let k = app.a.to(&format!("press:{key}"), if res.is_pointer_button_down_on() { motion::PRESS_SCALE } else { 1.0 }, 160.0, OUT);
    let p = ui.painter();
    p.circle_filled(r.center(), r.width() / 2.0 * k, fade(app.c(C::raised), h * enabled as u8 as f32));
    let ink = if enabled { lerp_color(app.c(C::text_secondary), app.c(C::text), h) } else { app.c(C::text_faint) };
    let angle = if ic == "rotate-cw" { spin_angle(app) } else { 0.0 };
    draw::icon_rot(ui, ic, r.center(), 15.0 * k, ink, angle);
    app.tip.offer(key, r, tip, None, res.hovered());
    res.clicked() && enabled
}

/// Reload's glyph turns a full turn per press, 520 ms on the move ease (sidebar/init.luau `spin`).
fn spin_angle(app: &mut App) -> f32 {
    let target = app.spin as f32 * std::f32::consts::TAU;
    app.a.to("spin", target, 520.0, crate::anim::MOVE)
}

/// The address field at rest (navbar/address.luau): the page's identity, its title, the host on hover, the star.
fn address_field(app: &mut App, ui: &Ui, r: Rect, key: &str, rest: Color32, hover: Color32, reload: bool) {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let p = ui.painter().clone();
    let rad = (r.height() / 2.0) as u8;
    p.rect_filled(r, draw::cr(rad), lerp_color(rest, hover, h));
    let t = app.active_tab().cloned();
    if let Some(t) = &t {
        load_wash(app, ui, r, t);
    }
    let cy = r.center().y;
    let x = r.left() + 10.0;
    let empty = t.as_ref().map(|t| t.kind == Kind::NewTab).unwrap_or(true);
    match &t {
        Some(t) if !empty => favicon(app, ui, t, Pos2::new(x + 7.0, cy), 14.0),
        _ => icon(ui, "search", Pos2::new(x + 7.0, cy), 13.0, app.c(C::text_muted)),
    }
    let x = x + 22.0;
    let key_on = !empty && has_key(app);
    let actions = (if reload { 3.0 } else { 2.0 } + if key_on { 1.0 } else { 0.0 }) * 26.0;
    let max_w = r.right() - actions - 6.0 - x;
    let clip = p.with_clip_rect(r);
    match &t {
        Some(t) if !empty => {
            // Hovering cross-fades the address into the title's place (URL_MS 220).
            let m = if app.flag("show_full_url") { 1.0 } else { app.a.to(&format!("{key}:url"), if res.hovered() { 1.0 } else { 0.0 }, 220.0, OUT) };
            let host = crate::page_name(t.kind).map(str::to_string).unwrap_or_else(|| t.url.clone());
            if m < 1.0 {
                text(ui, &clip, Pos2::new(x, cy - 3.0 * m), Align2::LEFT_CENTER, &t.title, ty::LABEL, W::Regular, fade(app.c(C::text), 1.0 - m), Some(max_w));
            }
            if m > 0.0 {
                text(ui, &clip, Pos2::new(x, cy + 3.0 * (1.0 - m)), Align2::LEFT_CENTER, &host, ty::LABEL, W::Regular, fade(app.c(C::text_secondary), m), Some(max_w));
            }
        }
        _ => {
            text(ui, &clip, Pos2::new(x, cy), Align2::LEFT_CENTER, "Search or enter address", ty::LABEL, W::Regular, app.c(C::text_muted), Some(max_w));
        }
    }
    let mut bx = r.right() - 2.0 - 24.0;
    if reload {
        let br = Rect::from_min_size(Pos2::new(bx, cy - 12.0), Vec2::splat(24.0));
        if field_button(app, ui, br, &format!("{key}:reload"), "rotate-cw", "Reload", rad) {
            app.push(Act::Reload);
        }
        bx -= 26.0;
    }
    if !empty {
        let br = Rect::from_min_size(Pos2::new(bx, cy - 12.0), Vec2::splat(24.0));
        if field_button(app, ui, br, &format!("{key}:star"), app.star(), "Bookmark this page", rad) {
            app.push(Act::Bookmark);
        }
        let sr = br.translate(Vec2::new(-26.0, 0.0));
        if field_button(app, ui, sr, &format!("{key}:site"), "sliders-horizontal", "Site controls", rad) {
            overlay::toggle_pop(app, "sitemenu", sr);
        }
        if key_on {
            // Lit while a sign-in waits to be saved (navbar/passwords.luau "In the toolbar").
            let kr = sr.translate(Vec2::new(-26.0, 0.0));
            app.key_rect = Some(kr);
            if app.login_offer.as_ref().is_some_and(|o| o.tab == app.active) {
                ui.painter().rect_filled(kr, draw::cr(rad), fade(app.c(C::selected), 0.9));
            }
            if field_button(app, ui, kr, &format!("{key}:key"), "key-round", "Passwords", rad) {
                overlay::toggle_pop(app, "passwords", kr);
            }
        }
    }
    address_extras(app, ui, &res, r, (!empty).then_some(Pos2::new(r.left() + 17.0, cy)));
    if res.clicked() {
        app.omni_anchor(r);
        app.push(Act::Omnibox);
    }
}

/// Whether the address shows its key: a sign-in on this tab waits to be saved, or the site has saved passwords.
fn has_key(app: &App) -> bool {
    if app.manager() != "builtin" {
        return false;
    }
    if app.login_offer.as_ref().is_some_and(|o| o.tab == app.active) {
        return true;
    }
    let here = app.active_tab().and_then(|t| crate::passwords::origin(&t.url));
    here.is_some_and(|o| !app.vault.for_origin(&o).is_empty())
}

/// The "Connecting" curve (tokens.luau `connecting`): a quintic ease-out into an exponential cap at 99.5 %.
fn connecting(t: f32) -> f32 {
    let eased = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(5);
    0.995 * (1.0 - (-3.0 * eased).exp()) / (1.0 - (-3.0f32).exp())
}

/// How far the load wash has filled the field (0 to 1) and how much of it shows, at `now` (navbar/address.luau): a
/// load connects from nothing 150 ms in, along the curve to 90 % over 8 s; once the page is in, it glides the rest
/// (its peak speed under 1.5 field widths a second, at least 140 ms) and the dots fade over 500 ms.
fn wash_at(load_at: f64, done_at: f64, now: f64) -> Option<(f32, f32)> {
    if load_at < 0.0 {
        return None;
    }
    let along = |at: f64| 0.9 * connecting(((at - load_at - 0.15) / 8.0) as f32);
    if done_at < load_at {
        return Some((along(now), 1.0));
    }
    let from = along(done_at);
    if from <= 0.001 {
        return None;
    }
    let glide = (3.0 * (1.0 - from) / 1.5).max(0.14) as f64;
    let after = now - done_at;
    if after < glide {
        let k = (after / glide) as f32;
        return Some((from + (1.0 - from) * (1.0 - (1.0 - k).powi(3)), 1.0));
    }
    let fade = ((after - glide) / 0.5) as f32;
    (fade < 1.0).then_some((1.0, 1.0 - fade))
}

/// The address field's load wash (navbar/address.luau `wash`, kit/shaders `wash`): the field fills from its start
/// with dots, thicker behind, thinner toward the moving edge, under the address.
fn load_wash(app: &mut App, ui: &Ui, r: Rect, t: &Tab) {
    let Some((progress, shown)) = wash_at(t.load_at, t.done_at, app.a.now) else { return };
    // Past 8 s a load that never ends barely moves along its curve.
    app.live(ui.ctx(), t.done_at >= t.load_at || app.a.now - t.load_at < 8.15, 250);
    let ink = if app.light { fade(app.c(C::text_tertiary), 0.55) } else { fade(app.c(C::text), 0.14) };
    let ink = fade(ink, shown);
    let edge = r.left() + r.width() * progress;
    let cell = 1.5f32;
    let p = ui.painter().with_clip_rect(Rect::from_min_max(r.min, Pos2::new(edge, r.bottom())));
    let mut mesh = egui::epaint::Mesh::default();
    let (cols, rows) = ((r.width() / cell) as i32, (r.height() / cell) as i32);
    let rad = r.height() / 2.0;
    for j in 0..rows {
        for i in 0..cols {
            let (x, y) = (r.left() + i as f32 * cell, r.top() + j as f32 * cell);
            if x > edge {
                break;
            }
            // Inside the pill's round ends.
            let cx = x.clamp(r.left() + rad, r.right() - rad);
            if (Pos2::new(x + cell / 2.0, y + cell / 2.0) - Pos2::new(cx, r.center().y)).length() > rad - 1.0 {
                continue;
            }
            // A linear ramp along the field, 0.4 to 0.16, with a little noise.
            let u = (i as f32 + 0.5) * cell / r.width();
            let n = (((i as f32 * 12.9898 + j as f32 * 78.233).sin() * 43758.547).fract().abs() - 0.5) * 0.25;
            let v = (0.4 + (0.16 - 0.4) * u + n * 0.4).clamp(0.0, 1.0);
            if bayer8(i as f32, j as f32) + 0.5 / 64.0 <= v {
                mesh.add_colored_rect(Rect::from_min_size(Pos2::new(x, y), Vec2::splat(cell * 0.75)), ink);
            }
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

fn bayer2(x: f32, y: f32) -> f32 {
    let (mx, my) = (x.floor() - 2.0 * (x.floor() / 2.0).floor(), y.floor() - 2.0 * (y.floor() / 2.0).floor());
    (mx * 0.5 + my * my * 0.75).fract()
}
fn bayer8(x: f32, y: f32) -> f32 { (bayer2(0.25 * x, 0.25 * y) * 0.25 + bayer2(0.5 * x, 0.5 * y)) * 0.25 + bayer2(x, y) }

#[cfg(test)]
mod wash_tests {
    #[test]
    fn the_wash_connects_glides_and_fades() {
        assert_eq!(super::wash_at(-1.0, -1.0, 5.0), None);
        let (p, a) = super::wash_at(0.0, -1.0, 4.0).unwrap();
        assert!(p > 0.5 && p < 0.9 && a == 1.0, "connecting: {p}");
        assert!(super::wash_at(0.0, -1.0, 0.1).unwrap().0 < 0.01, "nothing in the first 150 ms");
        let done = super::wash_at(0.0, 2.0, 2.0 + 3.0).map(|w| w.1);
        assert_eq!(done, None, "gone after the glide and the fade");
        assert!(super::wash_at(0.0, 2.0, 2.1).unwrap().0 > super::wash_at(0.0, 2.0, 2.0).unwrap().0);
    }
}

/// What every address field shares: its favicon opens the site's information (navbar/site.luau), and a right
/// click opens the address's menu (features/menus.luau `Menus.address`).
fn address_extras(app: &mut App, ui: &Ui, res: &egui::Response, field: Rect, fav: Option<Pos2>) {
    if let Some(c) = fav {
        let fr = Rect::from_center_size(c, Vec2::splat(22.0));
        let key = format!("fav:{}", field.left() as i32);
        let (fres, fh) = app.hot(ui, fr, &key, Sense::click());
        let open = app.pop.as_ref().map(|p| p.kind == "siteinfo" && p.closing.is_none()).unwrap_or(false);
        if fh > 0.01 || open {
            ui.painter().rect_filled(fr, draw::cr(radius::SM), fade(app.c(C::selected), fh.max(open as u8 as f32) * 0.8));
            if let Some(t) = app.active_tab().cloned() {
                favicon(app, ui, &t, c, 14.0);
            }
        }
        app.tip.offer(&key, fr, "View site information", None, fres.hovered());
        if fres.clicked() {
            overlay::toggle_pop(app, "siteinfo", fr);
        }
    }
    if res.secondary_clicked() {
        app.omni_anchor(field);
        let at = Rect::from_min_size(ui.ctx().pointer_latest_pos().unwrap_or(field.center()), Vec2::ZERO);
        let items = address_menu(app);
        overlay::open_menu(app, "address_menu", at, true, items, size::MENU_W, false);
    }
}

pub fn address_menu_pub(app: &App) -> Vec<MItem> { address_menu(app) }

/// The address's context menu (the person's picture 7).
fn address_menu(app: &App) -> Vec<MItem> {
    let t = app.active_tab().cloned();
    let web = t.as_ref().map(|t| t.kind == Kind::Web).unwrap_or(false);
    let url = t.as_ref().map(|t| t.url.clone()).unwrap_or_default();
    let title = t.as_ref().map(|t| t.title.clone()).unwrap_or_default();
    vec![
        MItem::row("Edit address", Some("text-cursor-input"), Some("Ctrl+L"), Act::Omnibox),
        MItem::Row(Row { disabled: !web, ..Row::new("Copy link", Some("link"), Some("Ctrl+Shift+S"), Act::Copy(url.clone())) }),
        MItem::Row(Row { disabled: !web, ..Row::new("Copy clean link", Some("link"), None, Act::Copy(url.clone())) }),
        MItem::Row(Row { disabled: !web, ..Row::new("Copy as Markdown", Some("link"), None, Act::Copy(format!("[{title}]({url})"))) }),
        MItem::Sep,
        MItem::Row(Row { checked: app.flag("show_full_url"), ..Row::new("Always show full URLs", None, None, Act::Set("show_full_url", if app.flag("show_full_url") { "0" } else { "1" }.into())) }),
        MItem::Sep,
        MItem::row("Ask about this page", Some("sparkles"), Some("Ctrl+J"), Act::Toast("The assistant isn't part of this rebuild".into())),
    ]
}

fn field_button(app: &mut App, ui: &Ui, r: Rect, key: &str, ic: &str, tip: &str, rad: u8) -> bool {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    ui.painter().rect_filled(r, draw::cr(rad.min(12)), fade(app.c(C::selected), h));
    let angle = if ic == "rotate-cw" { spin_angle(app) } else { 0.0 };
    draw::icon_rot(ui, ic, r.center(), 14.0, lerp_color(app.c(C::text_tertiary), app.c(C::text), h), angle);
    app.tip.offer(key, r, tip, if ic.starts_with("star") { Some("Ctrl+D") } else { Some("Ctrl+R") }, res.hovered());
    res.clicked()
}

pub fn favicon(app: &App, ui: &Ui, t: &Tab, c: Pos2, s: f32) {
    let p = ui.painter();
    match t.kind {
        Kind::NewTab => icon(ui, "search", c, s - 1.0, app.c(C::text_tertiary)),
        Kind::Settings => icon(ui, "settings", c, s, app.c(C::text_secondary)),
        Kind::History => icon(ui, "history", c, s, app.c(C::text_secondary)),
        Kind::Extensions => icon(ui, "puzzle", c, s, app.c(C::text_secondary)),
        Kind::Web if t.icon.is_some() => {
            let tex = t.icon.as_ref().unwrap();
            let tint = if t.asleep { Color32::from_white_alpha(140) } else { Color32::WHITE };
            p.image(tex.id(), Rect::from_center_size(c, Vec2::splat(s)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
        }
        Kind::Web => {
            // Until the site sends its icon: a rounded tile in a colour of its host, with its initial.
            let col = if t.asleep { fade(t.fav, 0.55) } else { t.fav };
            p.rect_filled(Rect::from_center_size(c, Vec2::splat(s)), draw::cr(4), col);
            let ch: String = t.title.chars().next().unwrap_or(' ').to_uppercase().collect();
            text(ui, p, c + Vec2::new(0.0, 0.5), Align2::CENTER_CENTER, &ch, s * 0.62, W::Semi, Color32::from_rgb(0x1A, 0x1A, 0x18), None);
        }
    }
}

// ---------------------------------------------------------------- window controls

fn window_controls(app: &mut App, ui: &Ui, full: Rect) {
    let mut x = full.right() - 3.0 * size::CONTROL_W;
    let max = if app.maximized { "restore" } else { "maximize" };
    for kind in ["minimize", max, "close"] {
        let r = Rect::from_min_size(Pos2::new(x, full.top()), Vec2::new(size::CONTROL_W, size::STRIP));
        let rad = if kind == "close" && !app.maximized { CornerRadius { ne: 8, ..Default::default() } } else { CornerRadius::ZERO };
        caption(app, ui, r, &format!("wc_{kind}"), kind, rad);
        x += size::CONTROL_W;
    }
}

fn caption(app: &mut App, ui: &Ui, r: Rect, key: &str, kind: &str, rad: CornerRadius) {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let p = ui.painter();
    let (bg, ink) = if kind == "close" {
        (fade(app.c(C::window_close), h), lerp_color(app.c(C::text_secondary), app.c(C::on_window_close), h))
    } else {
        (fade(app.c(C::raised), h), lerp_color(app.c(C::text_secondary), app.c(C::text), h))
    };
    p.rect_filled(r, rad, bg);
    draw::window_glyph(p, kind, r.center(), ink);
    let tip = match kind {
        "minimize" => "Minimize",
        "close" => "Close",
        "restore" => "Restore",
        _ => "Maximize",
    };
    app.tip.offer(key, r, tip, None, res.hovered());
    if res.clicked() {
        app.push(match kind {
            "minimize" => Act::Minimize,
            "close" => Act::AskQuit,
            _ => Act::Maximize,
        });
    }
}

fn drag_window(app: &mut App, ui: &Ui, res: &egui::Response) {
    if res.drag_started() {
        crate::win::os_drag(app.hwnd, 2);
    }
    if res.double_clicked() {
        app.push(Act::Maximize);
    }
}

// ---------------------------------------------------------------- the tab strip (compact, docked)

fn strip(app: &mut App, ui: &mut Ui, r: Rect, card: Rect, docked: bool) {
    let drag = ui.interact(r, Id::new("strip_drag"), Sense::click_and_drag());
    drag_window(app, ui, &drag);
    if drag.secondary_clicked() {
        let at = Rect::from_min_size(ui.ctx().pointer_latest_pos().unwrap_or(r.center()), Vec2::ZERO);
        let items = strip_menu(app);
        overlay::open_menu(app, "strip_menu", at, true, items, size::MENU_W, false);
    }
    let cy = r.center().y;
    let mut x = r.left() + 16.0; // Navbar.leading(12): Windows' 4 more
    let name = app.spaces[app.space].name.clone();
    let sw = draw::text_w(ui, &name, ty::BODY, W::Semi) + 8.0 + 4.0 + 12.0 + 6.0;
    let sb = Rect::from_min_size(Pos2::new(x - 4.0, cy - 13.0), Vec2::new(sw, 26.0));
    relayout::mark(app, ui, Part::Space { x: sb.left() });
    space_button(app, ui, sb, "strip_space", true);
    x += sw + 2.0;
    if !docked {
        relayout::mark(app, ui, Part::Strip { x });
        // Compact: history and the address beside the tabs (pen qfyvv).
        for (key, ic, tip, act) in [("st_back", "arrow-left", "Back", Act::Back), ("st_fwd", "arrow-right", "Forward", Act::Forward), ("st_reload", "rotate-cw", "Reload", Act::Reload)] {
            let br = Rect::from_center_size(Pos2::new(x + 13.0, cy), Vec2::splat(26.0));
            let angle = if ic == "rotate-cw" { spin_angle(app) } else { 0.0 };
            let enabled = act != Act::Forward;
            let (res, h) = app.hot(ui, br, key, Sense::click());
            fill(ui.painter(), br, radius::SM, fade(app.c(C::raised), h * enabled as u8 as f32));
            let ink = if enabled { lerp_color(app.c(C::text_secondary), app.c(C::text), h) } else { app.c(C::text_faint) };
            draw::icon_rot(ui, ic, br.center(), 15.0, ink, angle);
            app.tip.offer(key, br, tip, None, res.hovered());
            if res.clicked() && enabled {
                app.push(act);
            }
            x += 28.0;
        }
        x += 4.0;
        let ar = Rect::from_min_size(Pos2::new(x, cy - size::BAR_FIELD / 2.0), Vec2::new(320.0, size::BAR_FIELD));
        compact_address(app, ui, ar, card);
        x += 320.0 + 6.0;
    }
    // Pins, then tabs.
    let pins = app.pins();
    for t in &pins {
        let w = if docked { 34.0 } else { size::BAR_FIELD };
        let ph = if docked { 30.0 } else { 28.0 };
        let top = if docked { r.bottom() - 3.0 - ph } else { cy - ph / 2.0 };
        let pr = Rect::from_min_size(Pos2::new(x, top), Vec2::new(w, ph));
        strip_tab(app, ui, t, pr, true, docked, card);
        x += w + 2.0;
    }
    if pins.is_empty() && app.dragging.is_some() {
        let ph = if docked { 30.0 } else { 28.0 };
        let top = if docked { r.bottom() - 3.0 - ph } else { cy - ph / 2.0 };
        pin_drop(app, ui, Rect::from_min_size(Pos2::new(x, top), Vec2::new(34.0, ph)), false);
        x += 34.0 + 2.0;
    }
    if !pins.is_empty() {
        x += 4.0;
    }
    let end = r.right() - 3.0 * size::CONTROL_W - 8.0;
    let list = app.listed();
    let n = list.len().max(1) as f32;
    let avail = (end - x - NEW_TAB - 8.0 - if docked { FOOT } else { 0.0 }).max(60.0);
    let min: f32 = match app.opt("tab_size") {
        "long" => 180.0,
        "short" => 96.0,
        _ => 128.0,
    };
    let w = ((avail - GAP * (n - 1.0)) / n).clamp(min.min(STANDARD), STANDARD);
    let total = n * (w + GAP) - GAP;
    let max_scroll = (total - avail).max(0.0);
    let region = Rect::from_min_max(Pos2::new(x, r.top()), Pos2::new(end, r.bottom()));
    if ui.rect_contains_pointer(region) {
        let d = ui.input(|i| i.smooth_scroll_delta);
        app.strip_scroll -= d.y + d.x;
    }
    app.strip_scroll = app.strip_scroll.clamp(0.0, max_scroll);
    // The tabs' view ends where the new-tab button begins (docked, the active tab's foot runs into the button's room).
    let view_right = x + avail + if docked { FOOT } else { 0.0 };
    let view = Rect::from_min_max(Pos2::new(x - 12.0, r.top()), Pos2::new(view_right, card.top() + 2.0));
    let clip = ui.clip_rect().intersect(view);
    let mut tx = x - app.strip_scroll;
    let mut active_rect = None;
    // A split's two tabs sit side by side in one frame.
    let pair = app.split_pair(&list);
    let mut pair_left: Option<f32> = None;
    let mut pair_rect: Option<Rect> = None;
    let mut last_group: Option<u32> = None;
    for t in &list {
        let group = t.group.and_then(|g| app.groups.iter().find(|x| x.id == g).cloned());
        if t.group != last_group {
            last_group = t.group;
            if let Some(g) = &group {
                // A group's chip leads its block, in a tint of its colour; clicking it folds the group.
                let cw = draw::text_w(ui, &g.name, ty::BODY, W::Medium) + 16.0 + 19.0;
                let gr = Rect::from_min_size(Pos2::new(tx, if docked { r.bottom() - 3.0 - 28.0 } else { cy - 14.0 }), Vec2::new(cw, 28.0));
                let col = crate::theme::hex(SWATCHES[g.color]);
                relayout::mark(app, ui, Part::Strip { x: gr.left() });
                let (res, h) = app.hot(ui, gr, &format!("sg{}", g.id), Sense::click());
                let p = ui.painter().with_clip_rect(clip);
                p.rect_filled(gr, draw::cr(radius::MD), lerp_color(lerp_color(app.c(C::group), col, 0.13), lerp_color(app.c(C::group), col, 0.2), h));
                icon(ui, "folder", Pos2::new(gr.left() + 14.0, gr.center().y), 13.0, col);
                text(ui, &p, Pos2::new(gr.left() + 25.0, gr.center().y), Align2::LEFT_CENTER, &g.name, ty::BODY, W::Medium, lerp_color(app.c(C::text), col, 0.5), None);
                if res.clicked() {
                    app.push(Act::ToggleGroup(g.id));
                }
                tx += cw + GAP;
            }
        }
        if let Some(g) = &group {
            if !g.open && t.id != app.active {
                continue;
            }
        }
        // A new tab grows into its place (estimated 200 ms out).
        if app.a.now - t.born < 0.02 {
            app.a.kick(&format!("born{}", t.id), 0.0, 1.0, motion::MEDIUM, OUT);
        }
        let grow = app.a.to(&format!("born{}", t.id), 1.0, motion::MEDIUM, OUT);
        let tw = w * grow;
        let tr = if docked {
            Rect::from_min_size(Pos2::new(tx, r.bottom() - 3.0 - 30.0), Vec2::new(tw, 30.0))
        } else {
            Rect::from_min_size(Pos2::new(tx, cy - 14.0), Vec2::new(tw, size::BAR_FIELD))
        };
        if let Some((a, b)) = pair {
            if t.id == a || t.id == b {
                match pair_left {
                    None => pair_left = Some(tr.left()),
                    Some(l) => pair_rect = Some(Rect::from_min_max(Pos2::new(l, tr.top()), tr.max)),
                }
            }
        }
        if t.id == app.active {
            active_rect = Some((tr, t.clone()));
        } else if tr.right() > clip.left() && tr.left() < clip.right() {
            ui.scope(|ui| {
                ui.set_clip_rect(clip);
                strip_tab(app, ui, t, tr, false, docked, card);
            });
        }
        tx += tw + GAP;
    }
    if let Some((tr, t)) = active_rect {
        ui.scope(|ui| {
            ui.set_clip_rect(if docked { clip.expand2(Vec2::new(FOOT, 0.0)) } else { clip });
            strip_tab(app, ui, &t, tr, false, docked, card);
        });
    }
    if let Some(pr) = pair_rect {
        relayout::mark(app, ui, Part::Strip { x: pr.left() });
        let p = ui.painter().with_clip_rect(clip);
        let pr = if docked { Rect::from_min_max(pr.min, Pos2::new(pr.max.x, pr.min.y + 30.0)) } else { pr };
        p.rect_stroke(pr.expand(2.0), draw::cr(radius::MD + 2), Stroke::new(1.0, app.c(C::line_active)), StrokeKind::Outside);
    }
    // The new-tab button.
    let nx = tx.min(view_right) + if docked { 3.0 } else { 5.0 };
    let ny = if docked { r.bottom() - 3.0 - NEW_TAB } else { cy - NEW_TAB / 2.0 };
    let nr = Rect::from_min_size(Pos2::new(nx, ny), Vec2::splat(NEW_TAB));
    relayout::mark(app, ui, Part::Strip { x: nx });
    if app.icon_button(ui, nr, "strip_new_tab", "plus", 15.0, "New tab", Some("Ctrl+T"), true) {
        app.push(Act::NewTab);
    }
}

fn strip_menu(app: &App) -> Vec<MItem> { section_menu(app) }

fn strip_tab(app: &mut App, ui: &Ui, t: &Tab, r: Rect, pin: bool, docked: bool, card: Rect) {
    relayout::mark(app, ui, Part::Strip { x: r.left() });
    let key = format!("st{}", t.id);
    let on = t.id == app.active;
    let (res, h) = app.hot(ui, r, &key, Sense::click_and_drag());
    let p = ui.painter().clone();
    if docked && on && !pin {
        // The active tab is the card's own top running up into the strip, its feet curving into the card's edge.
        let top = card.top() + 1.0 - (((size::STRIP + 30.0) / 2.0).floor() + 1.0);
        let body = Rect::from_min_max(Pos2::new(r.left(), top), Pos2::new(r.right(), card.top() + 1.0));
        let bg = if t.kind != Kind::Web { app.c(C::page) } else if app.light { app.c(C::window) } else { app.c(C::elevated) };
        flat_tab_shape(&p, body, bg, app.c(C::line));
        let tr = Rect::from_min_max(Pos2::new(r.left(), top), Pos2::new(r.right(), top + 30.0));
        tab_inner(app, ui, t, tr, on, h, pin, &key);
    } else {
        let bg = if on { app.c(C::raised) } else { fade(app.c(C::chip), h) };
        p.rect_filled(r, draw::cr(radius::MD), bg);
        tab_inner(app, ui, t, r, on, h, pin, &key);
    }
    tab_behaviour(app, ui, t, &res, r);
}

fn tab_inner(app: &mut App, ui: &Ui, t: &Tab, r: Rect, on: bool, h: f32, pin: bool, key: &str) {
    let p = ui.painter().clone();
    let cy = r.center().y;
    if pin || r.width() < 46.0 {
        favicon(app, ui, t, r.center(), 14.0);
        return;
    }
    favicon(app, ui, t, Pos2::new(r.left() + 9.0 + 7.0, cy), 14.0);
    let show_close = on || h > 0.01;
    let title_right = r.right() - if show_close { 9.0 + 18.0 + 4.0 } else { 9.0 };
    let color = if on { app.c(C::text) } else if t.asleep { app.c(C::text_asleep) } else { app.c(C::text_tab) };
    let tx = r.left() + 9.0 + 14.0 + 8.0;
    text(ui, &p, Pos2::new(tx, cy), Align2::LEFT_CENTER, &t.title, ty::BODY, if on { W::Medium } else { W::Regular }, color, Some(title_right - tx));
    if show_close {
        let cr_ = Rect::from_center_size(Pos2::new(r.right() - 9.0 - 9.0, cy), Vec2::splat(18.0));
        let (cres, ch) = app.hot(ui, cr_, &format!("{key}:x"), Sense::click());
        p.rect_filled(cr_, draw::cr(radius::SM), fade(app.c(C::selected), ch));
        let alpha = if on { 1.0 } else { h };
        icon(ui, "x", cr_.center(), 12.0, fade(lerp_color(app.c(C::text_muted), app.c(C::text), ch), alpha));
        app.tip.offer(&format!("{key}:x"), cr_, "Close tab", Some("Ctrl+W"), cres.hovered());
        if cres.clicked() {
            app.push(Act::Close(t.id));
        }
    } else if t.muted || t.audio {
        icon(ui, if t.muted { "volume-3" } else { "volume-2" }, Pos2::new(r.right() - 9.0 - 6.0, cy), 12.0, if t.muted { app.c(C::text_tertiary) } else { app.c(C::audio) });
    }
}

/// A press selects, a middle click closes, a right click opens the tab's menu (features/menus.luau `Menus.tab`).
fn tab_behaviour(app: &mut App, ui: &Ui, t: &Tab, res: &egui::Response, r: Rect) {
    // On press, as the original; a press and release inside one frame (a fast click) only shows as a click.
    if res.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) || res.clicked() && app.active != t.id {
        app.push(Act::Activate(t.id));
    }
    if res.middle_clicked() {
        app.push(Act::Close(t.id));
    }
    // Dragging: the tab held takes the place of each tab the pointer passes over, so the list reorders as you go.
    if res.dragged() {
        app.dragging = Some(t.id);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if res.drag_stopped() {
        app.dragging = None;
    }
    if let Some(held) = app.dragging.filter(|h| *h != t.id) {
        if ui.ctx().pointer_latest_pos().is_some_and(|p| r.contains(p)) && ui.input(|i| i.pointer.primary_down()) {
            app.push(Act::MoveTab(held, t.id));
        }
    }
    if res.secondary_clicked() {
        let at = Rect::from_min_size(ui.ctx().pointer_latest_pos().unwrap_or(r.center()), Vec2::ZERO);
        let items = tab_menu(app, t);
        overlay::open_menu(app, &format!("tab_menu{}", t.id), at, true, items, size::MENU_W, false);
    }
    if t.kind == Kind::Web {
        app.tip.offer_card(&format!("card{}", t.id), r, &t.title, &t.host, res.hovered());
    }
}

pub fn tab_menu(app: &App, t: &Tab) -> Vec<MItem> {
    let spaces: Vec<MItem> = app
        .spaces
        .iter()
        .enumerate()
        .map(|(i, s)| MItem::Row(Row { checked: i == t.space, ..Row::new(&s.name, Some(s.icon), None, Act::SwitchSpace(i)) }))
        .collect();
    vec![
        MItem::row("Ask about this tab", Some("sparkles"), Some("Ctrl+J"), Act::Toast("The assistant isn't part of this rebuild".into())),
        MItem::Sep,
        MItem::row("Duplicate", Some("copy"), None, Act::Duplicate(t.id)),
        MItem::row("Reload", Some("rotate-cw"), if t.id == app.active { Some("Ctrl+R") } else { None }, Act::Reload),
        if t.muted { MItem::row("Unmute tab", Some("volume-2"), None, Act::Mute(t.id)) } else { MItem::Row(Row { disabled: t.kind != Kind::Web || t.asleep, ..Row::new("Mute tab", Some("volume-3"), None, Act::Mute(t.id)) }) },
        if t.pinned { MItem::row("Unpin tab", Some("pin"), None, Act::Pin(t.id, false)) } else { MItem::row("Pin as tile", Some("pin"), None, Act::Pin(t.id, true)) },
        MItem::row("Add to new group", Some("folder"), None, Act::NewGroup(t.id)),
        MItem::Row(Row { sub: Some(spaces), ..Row::new("Move to space", Some("layout-grid"), None, Act::None) }),
        if app.split.is_some_and(|(a, b, _)| t.id == a || t.id == b) {
            MItem::row("Close split view", Some("columns-2"), None, Act::Unsplit)
        } else if t.id != app.active && t.kind == crate::Kind::Web && app.active_tab().is_some_and(|a| a.kind == crate::Kind::Web) {
            MItem::row("Open in split view", Some("columns-2"), None, Act::Split(t.id))
        } else {
            MItem::Row(Row { disabled: true, ..Row::new("Open in split view", Some("columns-2"), None, Act::None) })
        },
        MItem::row("Put tab to sleep", Some("moon"), None, Act::Sleep(t.id)),
        MItem::row("Sleep other tabs", Some("moon"), None, Act::SleepOthers(t.id)),
        MItem::Sep,
        MItem::row("Copy link", Some("link"), Some("Ctrl+Shift+S"), Act::Copy(t.url.clone())),
        MItem::row("Copy as Markdown", Some("link"), None, Act::Copy(format!("[{}]({})", if t.title.is_empty() { &t.url } else { &t.title }, t.url))),
        MItem::Sep,
        MItem::row("Developer tools", Some("code"), Some("Ctrl+Shift+I"), Act::DevTools),
        MItem::Sep,
        MItem::row("Close tab", Some("x"), Some("Ctrl+W"), Act::Close(t.id)),
        MItem::row("Close other tabs", None, None, Act::CloseOthers(t.id)),
        MItem::row("Close tabs above", None, None, Act::CloseAbove(t.id)),
        MItem::row("Close tabs below", None, None, Act::CloseBelow(t.id)),
    ]
}

/// The flat body's active tab: top corners and feet of FOOT (12), filled with the bar's colour, edged on its sides and
/// top so it covers the card's edge under it.
fn flat_tab_shape(p: &egui::Painter, b: Rect, fill_c: Color32, edge: Color32) {
    use std::f32::consts::PI;
    let q = FOOT;
    let arc = |c: Pos2, a0: f32, a1: f32, out: &mut Vec<Pos2>| {
        for i in 0..=8 {
            let a = a0 + (a1 - a0) * i as f32 / 8.0;
            out.push(c + Vec2::new(a.cos(), a.sin()) * q);
        }
    };
    let mut body = vec![Pos2::new(b.left(), b.bottom())];
    arc(Pos2::new(b.left() + q, b.top() + q), PI, 1.5 * PI, &mut body);
    arc(Pos2::new(b.right() - q, b.top() + q), 1.5 * PI, 2.0 * PI, &mut body);
    body.push(Pos2::new(b.right(), b.bottom()));
    p.add(Shape::convex_polygon(body, fill_c, Stroke::NONE));
    // Feet: fans from the inner corner along the concave arc.
    for (corner, center, a0, a1) in [
        (Pos2::new(b.left(), b.bottom()), Pos2::new(b.left() - q, b.bottom() - q), 0.0, 0.5 * PI),
        (Pos2::new(b.right(), b.bottom()), Pos2::new(b.right() + q, b.bottom() - q), PI, 0.5 * PI),
    ] {
        let mut pts = vec![];
        arc(center, a0, a1, &mut pts);
        let mut mesh = Mesh::default();
        mesh.colored_vertex(corner, fill_c);
        for pt in &pts {
            mesh.colored_vertex(*pt, fill_c);
        }
        for i in 1..pts.len() as u32 {
            mesh.add_triangle(0, i, i + 1);
        }
        p.add(Shape::mesh(mesh));
    }
    let mut line = vec![];
    arc(Pos2::new(b.left() - q, b.bottom() - q), 0.5 * PI, 0.0, &mut line);
    arc(Pos2::new(b.left() + q, b.top() + q), PI, 1.5 * PI, &mut line);
    arc(Pos2::new(b.right() - q, b.top() + q), 1.5 * PI, 2.0 * PI, &mut line);
    arc(Pos2::new(b.right() + q, b.bottom() - q), PI, 0.5 * PI, &mut line);
    let line: Vec<Pos2> = line.into_iter().map(|p| p + Vec2::new(0.0, 0.5)).collect();
    p.add(PathShape::line(line, PathStroke::new(1.0, edge)));
}

/// Compact's address in the strip (navbar/init.luau `compactAddress`): 320 wide, chip at rest, raised on hover;
/// hovering it drops the full bar over the page while Expand on hover is on.
fn compact_address(app: &mut App, ui: &mut Ui, r: Rect, card: Rect) {
    let (res, h) = app.hot(ui, r, "compact_addr", Sense::click());
    let p = ui.painter().clone();
    let open = app.reveal_since.is_some();
    p.rect_filled(r, draw::cr(radius::MD), lerp_color(app.c(C::chip), app.c(C::raised), h.max(open as u8 as f32)));
    let t = app.active_tab().cloned();
    let cy = r.center().y;
    let empty = t.as_ref().map(|t| t.kind == Kind::NewTab).unwrap_or(true);
    match &t {
        Some(t) if !empty => favicon(app, ui, t, Pos2::new(r.left() + 15.0, cy), 14.0),
        _ => icon(ui, "search", Pos2::new(r.left() + 15.0, cy), 13.0, app.c(C::text_muted)),
    }
    let x = r.left() + 8.0 + 14.0 + 8.0;
    let max = r.right() - 4.0 - 2.0 * 26.0 - x;
    match &t {
        Some(t) if !empty => {
            let host = crate::page_name(t.kind).unwrap_or(t.host.as_str());
            let hr = text(ui, &p, Pos2::new(x, cy), Align2::LEFT_CENTER, host, ty::LABEL, W::Medium, app.c(C::text), Some(max));
            let rest = t.url.split_once("://").map(|(_, r)| r).unwrap_or(&t.url);
            let path = rest.find('/').map(|i| rest[i..].trim_end_matches('/').replace('/', "  /  ")).unwrap_or_default();
            text(ui, &p, Pos2::new(hr.right(), cy), Align2::LEFT_CENTER, &path, ty::LABEL, W::Regular, app.c(C::text_muted), Some((max - hr.width()).max(1.0)));
        }
        _ => {
            text(ui, &p, Pos2::new(x, cy), Align2::LEFT_CENTER, "Search or enter address", ty::LABEL, W::Medium, app.c(C::text_muted), Some(max));
        }
    }
    for (i, (ic, tip)) in [("star", "Bookmark this page"), ("sliders-horizontal", "Site controls")].iter().enumerate() {
        let br = Rect::from_min_size(Pos2::new(r.right() - 4.0 - 26.0 * (2 - i) as f32, cy - 13.0), Vec2::splat(26.0));
        let (bres, bh) = app.hot(ui, br, &format!("ca{i}"), Sense::click());
        fill(&p, br, radius::SM, fade(app.c(C::selected), bh));
        icon(ui, if i == 0 { app.star() } else { ic }, br.center(), 15.0, lerp_color(app.c(C::text_secondary), app.c(C::text), bh));
        app.tip.offer(&format!("ca{i}"), br, tip, if i == 0 { Some("Ctrl+D") } else { None }, bres.hovered());
        if bres.clicked() {
            if i == 0 {
                app.push(Act::Bookmark)
            } else {
                overlay::toggle_pop(app, "sitemenu", br);
            }
        }
    }
    address_extras(app, ui, &res, r, (!empty).then_some(Pos2::new(r.left() + 15.0, cy)));
    if res.clicked() {
        app.omni_anchor(r);
        app.push(Act::Omnibox);
    }
    // Reveal: hover settles after 120 ms, leaving lets go after 400 ms (navbar/model.luau INTENT).
    let bar_r = reveal_rect(card);
    let over_bar = open && ui.rect_contains_pointer(bar_r.expand(4.0));
    let inside = (res.hovered() || over_bar) && app.flag("expand_on_hover") && app.omni.is_none() && app.menu.is_none();
    let k = app.a.to("reveal_intent", if inside { 1.0 } else { 0.0 }, if inside { 120.0 } else { 400.0 }, Ease::Linear);
    if inside && k >= 0.999 && app.reveal_since.is_none() {
        app.reveal_since = Some(app.a.now);
    }
    if !inside && k <= 0.001 && app.menu.is_none() {
        app.reveal_since = None;
    }
    let m = app.a.to2("reveal", if app.reveal_since.is_some() { 1.0 } else { 0.0 }, (280.0, OUT), (150.0, crate::anim::EXIT));
    if m > 0.001 {
        floating_bar(app, ui, bar_r.translate(Vec2::new(0.0, -6.0 * (1.0 - m))), m);
    }
}

fn reveal_rect(card: Rect) -> Rect {
    let w = (card.width() - 16.0).min(762.0);
    Rect::from_min_size(Pos2::new(card.center().x - w / 2.0, card.top() + 8.0), Vec2::new(w, size::FLOAT_BAR))
}

/// The floating full bar (pen HOmy8): a 40-point glass bar with 12 corners, history | address | tools.
fn floating_bar(app: &mut App, ui: &mut Ui, r: Rect, alpha: f32) {
    let p = ui.painter().clone();
    draw::shadow(&p, r, draw::cr(12), &[(10.0, 28.0, Color32::from_black_alpha(0x73))], alpha);
    p.rect_filled(r, draw::cr(12), fade(app.c(C::glass), alpha));
    ui.interact(r, Id::new("fbar_bg"), Sense::click());
    let cy = r.center().y;
    let mut x = r.left() + 6.0;
    for (key, ic, tip, act) in [("fb_back", "arrow-left", "Back", Act::Back), ("fb_fwd", "arrow-right", "Forward", Act::Forward), ("fb_reload", "rotate-cw", "Reload", Act::Reload)] {
        let br = Rect::from_center_size(Pos2::new(x + 13.0, cy), Vec2::splat(26.0));
        if round_button(app, ui, br, key, ic, tip, act != Act::Forward) {
            app.push(act);
        }
        x += 28.0;
    }
    x += 4.0;
    p.rect_filled(Rect::from_center_size(Pos2::new(x, cy), Vec2::new(1.0, 16.0)), 0.0, fade(app.c(C::bar_divider), alpha));
    x += 7.0;
    let tools = 3.0 * 30.0 + 14.0;
    let ar = Rect::from_min_max(Pos2::new(x, cy - 14.0), Pos2::new(r.right() - tools, cy + 14.0));
    address_field(app, ui, ar, "fbar_addr", app.c(C::chip), app.c(C::raised), false);
    let mut tx = ar.right() + 6.0;
    p.rect_filled(Rect::from_center_size(Pos2::new(tx, cy), Vec2::new(1.0, 16.0)), 0.0, fade(app.c(C::bar_divider), alpha));
    tx += 7.0;
    for (key, ic, tip) in [("fb_ext", "puzzle", "Extensions"), ("fb_dl", "dl", "Downloads"), ("fb_ai", "sparkles", "Assistant")] {
        let br = Rect::from_center_size(Pos2::new(tx + 13.0, cy), Vec2::splat(26.0));
        if round_button(app, ui, br, key, ic, tip, true) {
            tool_click(app, key, br);
        }
        tx += 30.0;
    }
}

/// The space switcher (Sidebar.SpaceButton, pen Waohp): in the strip the space's name and a chevron; heading the
/// sidebar a capsule with its glyph. It opens the window's one menu: the spaces, then the app's commands.
fn space_button(app: &mut App, ui: &Ui, r: Rect, key: &str, named: bool) {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let open = overlay::menu_open_for(app, "spaces");
    let p = ui.painter().clone();
    let ic = app.spaces[app.space].icon;
    if named {
        fill(&p, r, radius::SM, fade(app.c(C::raised), h.max(open as u8 as f32)));
        let name = app.spaces[app.space].name.clone();
        let tr = text(ui, &p, Pos2::new(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, &name, ty::BODY, W::Semi, app.c(C::text), None);
        icon(ui, "chevron-down", Pos2::new(tr.right() + 4.0 + 6.0, r.center().y + 0.5), 12.0, app.c(C::text_secondary));
    } else {
        // A tint of the space's own colour, its glyph over it.
        let col = space_color(app.space);
        p.rect_filled(r, draw::cr(radius::CONTROL), lerp_color(lerp_color(app.c(C::raised), col, 0.28), lerp_color(app.c(C::raised), col, 0.38), h.max(open as u8 as f32)));
        icon(ui, ic, r.center(), 14.0, lerp_color(app.c(C::text), col, 0.35));
    }
    // An update waiting (Ask's): a gold dot at the top right, scaling in.
    if crate::updates::ready().is_some() {
        if app.a.peek("update_dot").is_none() {
            app.a.set("update_dot", 0.4);
        }
        let k = app.a.to("update_dot", 1.0, motion::MEDIUM, OUT);
        let c = if named { Pos2::new(r.right() - 1.0 - 3.0, r.top() + 5.0 + 3.0) } else { Pos2::new(r.right() - 3.0 - 3.0, r.top() + 3.0 + 3.0) };
        p.circle_filled(c, 3.0 * k, app.c(C::waiting));
    }
    app.tip.offer(key, r, "Spaces and menu", None, res.hovered() && !open);
    if res.clicked() {
        let items = spaces_menu(app);
        overlay::open_menu(app, "spaces", r, true, items, size::MENU_W, true);
    }
}

fn space_color(i: usize) -> Color32 { crate::theme::hex(["A7B0EF", "BDC9AB", "E6B887", "E9A696", "A8BFC4"][i % 5]) }

/// The window's one menu under the space switcher (the person's picture 1): the spaces, a profile, then the app's
/// commands, Quit last in the error colour.
/// "Archived tabs": what the sidebar's Archive put away, newest first, each opening again.
fn archived_row(app: &App) -> MItem {
    if app.archived.is_empty() {
        return MItem::Row(Row { disabled: true, note: Some("None yet".into()), ..Row::new("Archived tabs", Some("archive"), None, Act::None) });
    }
    // shortcut: the 20 newest; an archive page would list them all.
    let sub = app.archived.iter().rev().take(20).map(|b| MItem::row(if b.title.is_empty() { &b.url } else { &b.title }, Some("globe"), None, Act::Unarchive(b.url.clone()))).collect();
    MItem::Row(Row { sub: Some(sub), ..Row::new("Archived tabs", Some("archive"), Some(&app.archived.len().to_string()), Act::None) })
}

pub fn spaces_menu(app: &App) -> Vec<MItem> {
    let mut v = vec![MItem::Header("Spaces".into())];
    for (i, s) in app.spaces.iter().enumerate() {
        v.push(MItem::Row(Row { current: i == app.space, ..Row::new(&s.name, Some(s.icon), Some(&format!("Alt+{}", i + 1)), Act::SwitchSpace(i)) }));
    }
    let profiles = vec![
        MItem::Row(Row { checked: true, ..Row::new("Default", Some("circle-user"), None, Act::None) }),
        MItem::Sep,
        MItem::row("New profile…", Some("plus"), None, Act::Toast("Profiles aren't part of this rebuild".into())),
    ];
    v.push(MItem::Row(Row { sub: Some(profiles), ..Row::new("Profile", Some("circle-user"), Some("Default"), Act::None) }));
    v.push(MItem::row("New space", Some("plus"), None, Act::NewSpace));
    v.push(MItem::Sep);
    v.push(MItem::row("New tab", Some("plus"), Some("Ctrl+T"), Act::NewTab));
    v.push(MItem::row("New window", Some("app-window"), Some("Ctrl+N"), Act::Toast("One window in this rebuild".into())));
    v.push(MItem::row("New private window", Some("venetian-mask"), Some("Ctrl+Shift+N"), Act::PrivateWindow));
    v.push(MItem::Sep);
    v.push(MItem::row("History", Some("history"), Some("Ctrl+H"), Act::Page(Kind::History)));
    v.push(archived_row(app));
    v.push(MItem::row("Extensions", Some("puzzle"), None, Act::Page(Kind::Extensions)));
    v.push(MItem::row("Downloads", Some("arrow-down-to-line"), Some("Ctrl+Shift+Y"), Act::Toast("Downloads open from the toolbar".into())));
    let mut marks = vec![MItem::row("Bookmark this tab", Some("star"), Some("Ctrl+D"), Act::Bookmark)];
    if !app.bookmarks.is_empty() {
        marks.push(MItem::Sep);
    }
    // shortcut: the 20 newest; a bookmarks manager would page through the rest.
    marks.extend(app.bookmarks.iter().rev().take(20).map(|b| MItem::row(if b.title.is_empty() { &b.url } else { &b.title }, Some("star"), None, Act::OpenTab(b.url.clone()))));
    marks.push(MItem::Sep);
    marks.push(MItem::row("Show bookmarks in the sidebar", Some("bookmark"), None, Act::Set("show_bookmarks", "1".into())));
    marks.push(MItem::row("Import from another browser", Some("download"), None, Act::ImportMenu));
    v.push(MItem::Row(Row { sub: Some(marks), ..Row::new("Bookmarks", Some("bookmark"), None, Act::None) }));
    v.push(MItem::row("Settings", Some("settings"), Some("Ctrl+,"), Act::Settings("general")));
    // Ask's first row under Settings: an update to install, in gold with its version, else a check for one.
    match crate::updates::ready() {
        Some(ver) => v.push(MItem::Row(Row { waiting: true, ..Row::new("Restart to update", Some("circle-arrow-down"), Some(&ver), Act::RestartToUpdate) })),
        None => v.push(MItem::row("Check for updates", Some("circle-arrow-down"), None, Act::CheckUpdates)),
    }
    v.push(MItem::row("Send feedback", Some("message-square"), None, Act::Feedback));
    v.push(MItem::Sep);
    v.push(MItem::Row(Row { danger: true, ..Row::new("Quit", Some("power"), Some("Ctrl+Shift+Q"), Act::AskQuit) }));
    v
}

// ---------------------------------------------------------------- the sidebar (vertical tabs)

fn sidebar(app: &mut App, ui: &mut Ui, full: Rect, room: f32) {
    let right = app.right_side();
    let list_w = app.list_w;
    let w = list_w + 12.0;
    let collapsed = app.collapsed();
    // Hidden mode's peek: the pointer resting 70 ms at the window's edge brings it over the page; it goes 280 ms after
    // the pointer leaves it.
    let pointer = ui.ctx().pointer_hover_pos();
    let now = app.a.now;
    if collapsed {
        // Inside the band Windows resizes the window from, which never reaches the shell, and wider while the window
        // doesn't fill the screen, where the pointer can't be pushed against its edge.
        let band = crate::win::border(ui.ctx().pixels_per_point());
        let edge = if band > 0.0 { band + PEEK_EDGE + 8.0 } else { PEEK_EDGE };
        // Over a page the shell hears nothing of the pointer: Windows says where it is.
        let ppp = ui.ctx().pixels_per_point();
        let at = pointer.or_else(|| crate::win::cursor(app.hwnd).map(|(x, y)| Pos2::new(x, y) / ppp));
        let at_edge = at
            .map(|p| (if right { full.right() - p.x } else { p.x - full.left() }) < edge && p.y > full.top() + 40.0)
            .unwrap_or(false);
        if at_edge && !app.peeking {
            let since = *app.peek_edge.get_or_insert(now);
            if now - since >= PEEK_INTENT {
                app.peeking = true;
            } else {
                app.a.busy = true;
            }
        } else if !at_edge {
            app.peek_edge = None;
        }
    } else {
        app.peeking = false;
    }
    let gone = -(list_w + 20.0) - 24.0;
    let target = if !collapsed { 0.0 } else if app.peeking { PEEK_INSET } else { gone };
    // Going, it accelerates away (240 ms in(2)); coming, a spring (460 ms, bounce 0.12).
    let x = app.a.to2("side_x", target, (460.0, Ease::Spring { bounce: 0.12 }), (240.0, Ease::InQuad));
    let y = app.a.to("side_y", if collapsed && app.peeking { PEEK_INSET } else { 0.0 }, 300.0, OUT);
    if x <= gone + 1.0 && collapsed && !app.peeking {
        return;
    }
    let left = if right { full.right() - w - x } else { full.left() + x };
    let panel = Rect::from_min_size(Pos2::new(left, full.top() + y), Vec2::new(w, full.height() - 2.0 * y));
    let floating = collapsed;
    relayout::mark(app, ui, Part::Side { y: panel.top(), pin: None });
    if floating {
        // The peek card: outer corners 8 inside Windows' own (min 4), the inner ones CARD_R.
        let outer = 4;
        let crn = if right { CornerRadius { nw: CARD_R, sw: CARD_R, ne: outer, se: outer } } else { CornerRadius { nw: outer, sw: outer, ne: CARD_R, se: CARD_R } };
        app.cover(panel, CARD_R as f32);
        let p = ui.painter();
        draw::shadow(p, panel, crn, &draw::sh_overlay(), 1.0);
        p.rect_filled(panel, crn, app.c(C::window));
        p.rect_stroke(panel, crn, Stroke::new(1.0, app.c(C::card_line)), StrokeKind::Inside);
        let inside = pointer.map(|pp| panel.expand(4.0).contains(pp)).unwrap_or(false) || app.menu.is_some();
        if app.peeking {
            if inside {
                app.peek_leave = None;
            } else {
                let since = *app.peek_leave.get_or_insert(now);
                if now - since >= PEEK_LINGER {
                    app.peeking = false;
                    app.peek_leave = None;
                } else {
                    app.a.busy = true;
                }
            }
        }
    }
    // The panel's sides: 10 in, the page side's resize gutter making up the rest.
    let (pl, pr) = if floating { (10.0, 10.0) } else if right { (10.0 - size::GUTTER, 10.0) } else { (10.0, 10.0 - size::GUTTER) };
    let inner = Rect::from_min_max(Pos2::new(panel.left() + pl, panel.top()), Pos2::new(panel.right() - pr, panel.bottom() - 10.0));
    let bg = ui.interact(panel, Id::new("sidebar_bg"), Sense::click_and_drag());
    drag_window(app, ui, &bg);
    if bg.secondary_clicked() {
        let at = Rect::from_min_size(ui.ctx().pointer_latest_pos().unwrap_or(panel.center()), Vec2::ZERO);
        let items = section_menu(app);
        overlay::open_menu(app, "sidebar_menu", at, true, items, size::MENU_W, false);
    }
    let mut y = inner.top();
    sidebar_header(app, ui, Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), LIGHTS_ROW)), floating);
    y += LIGHTS_ROW;
    if !app.nested() {
        let ar = Rect::from_min_size(Pos2::new(inner.left(), y + 2.0), Vec2::new(inner.width(), 32.0));
        relayout::mark(app, ui, Part::Bar);
        sidebar_address(app, ui, ar);
        y += 34.0;
    }
    // Pins: four to a row.
    let pins = app.pins();
    if !pins.is_empty() {
        y += SECTION_GAP;
        // pinRowCounts: as many rows as four to a row needs, the pins shared evenly, each row filling the width.
        let n = pins.len();
        let rows = n.div_ceil(4);
        let mut i = 0;
        for r in 0..rows {
            let in_row = n / rows + usize::from(r < n % rows);
            let cw = (inner.width() - PIN_GAP * (in_row as f32 - 1.0)) / in_row as f32;
            for c in 0..in_row {
                let rr = Rect::from_min_size(Pos2::new(inner.left() + c as f32 * (cw + PIN_GAP), y), Vec2::new(cw, PIN_H));
                pin_tile(app, ui, &pins[i], rr);
                i += 1;
            }
            y += PIN_H + PIN_GAP;
        }
        y -= PIN_GAP;
    } else if app.dragging.is_some() {
        y += SECTION_GAP;
        pin_drop(app, ui, Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), PIN_H)), true);
        y += PIN_H;
    }
    y += SECTION_GAP;
    relayout::mark(app, ui, Part::Side { y, pin: None });
    // Chats (folded here: the assistant isn't part of this rebuild), then the divider with Tidy (sidebar/init.luau
    // `chatsSection`, `tabsSection`: a 20-point row, a faint hairline and the Tidy button).
    let pp = ui.painter().clone();
    if app.flag("show_bookmarks") {
        y += section_head(app, ui, Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 24.0)), "Bookmarks", "bookmarks_open");
        if app.flag("bookmarks_open") {
            // shortcut: the 12 newest; the app menu's Bookmarks lists more.
            let marks: Vec<_> = app.bookmarks.iter().rev().take(12).cloned().collect();
            if marks.is_empty() {
                let br = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), size::ROW));
                text(ui, &pp, Pos2::new(br.left() + 10.0, br.center().y), Align2::LEFT_CENTER, "Ctrl+D saves the page you're on", ty::SMALL, W::Regular, app.c(C::text_muted), Some(br.width() - 20.0));
                y += size::ROW;
            }
            for (i, b) in marks.iter().enumerate() {
                let br = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), size::ROW));
                let (res, h) = app.hot(ui, br, &format!("sb_bm{i}"), Sense::click());
                pp.rect_filled(br, draw::cr(radius::SM), fade(app.c(C::raised), h));
                icon(ui, "star", Pos2::new(br.left() + 16.0, br.center().y), 13.0, app.c(C::text_tertiary));
                let label = if b.title.is_empty() { crate::web::host(&b.url) } else { b.title.clone() };
                text(ui, &pp, Pos2::new(br.left() + 33.0, br.center().y), Align2::LEFT_CENTER, &label, ty::BODY, W::Regular, app.c(C::text_tab), Some(br.width() - 40.0));
                if res.clicked() {
                    // The tab already showing it, else a new one.
                    match app.tabs.iter().find(|t| t.url == b.url) {
                        Some(t) => app.push(Act::Activate(t.id)),
                        None => app.push(Act::OpenTab(b.url.clone())),
                    }
                }
                y += size::ROW;
            }
        }
        y += SECTION_GAP;
    }
    if app.flag("show_chats") && !crate::store::private() {
    let ch = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 24.0));
    let (cres, chh) = app.hot(ui, ch.with_max_x(ch.right() - 28.0), "sb_chats", Sense::click());
    let open = app.flag("chats_open");
    let lr = text(ui, &pp, Pos2::new(ch.left() + 7.0, ch.center().y), Align2::LEFT_CENTER, "Chats", ty::SMALL, W::Medium, lerp_color(app.c(C::text_tertiary), app.c(C::text_secondary), chh), None);
    draw::icon_rot(ui, "chevron-down", Pos2::new(lr.right() + 9.0, ch.center().y + 0.5), 10.0, app.c(C::text_muted), if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 });
    if cres.clicked() {
        app.push(Act::Set("chats_open", if open { "0" } else { "1" }.into()));
    }
    let nc = Rect::from_center_size(Pos2::new(ch.right() - 12.0, ch.center().y), Vec2::splat(22.0));
    if app.icon_button(ui, nc, "sb_newchat", "square-pen", 13.0, "New chat", Some("Ctrl+Shift+O"), true) {
        app.push(Act::Toast("The assistant isn't part of this rebuild".into()));
    }
    y += 24.0;
    {
        // The newest conversations first, and any whose tab is open (its tab lives here, not in the list below);
        // folded, only the one you're on. A right click forgets one. shortcut: 12 newest, no "show more" yet.
        let active_url = app.tab(app.active).and_then(|t| t.chat.clone()).unwrap_or_default();
        let mut chats: Vec<crate::store::Bookmark> = app.chats.iter().rev().take(12).cloned().collect();
        for t in &app.tabs {
            if let Some(u) = t.chat.as_ref().filter(|u| !chats.iter().any(|c| &c.url == *u)) {
                chats.push(crate::store::Bookmark { url: u.clone(), title: t.title.clone(), ..Default::default() });
            }
        }
        if !open {
            chats.retain(|c| c.url == active_url);
        }
        if chats.is_empty() && open {
            text(ui, &pp, Pos2::new(ch.left() + 7.0, y + 12.0), Align2::LEFT_CENTER, "Chats you open with an AI show here", ty::SMALL, W::Regular, app.c(C::text_muted), Some(ch.width() - 14.0));
            y += 24.0;
        }
        for (i, c) in chats.iter().enumerate() {
            let cr = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), size::ROW));
            let key = format!("sb_chat{i}");
            let (res, h) = app.hot(ui, cr, &key, Sense::click());
            let on = active_url == c.url;
            let tab = app.tabs.iter().find(|t| t.chat.as_ref() == Some(&c.url)).map(|t| (t.id, t.icon.is_some()));
            pp.rect_filled(cr, draw::cr(radius::SM), if on { app.c(C::active) } else { fade(app.c(C::raised), h) });
            match tab.and_then(|(id, _)| app.tab(id).cloned()).filter(|t| t.icon.is_some()) {
                Some(t) => favicon(app, ui, &t, Pos2::new(cr.left() + 16.0, cr.center().y), 14.0),
                None => icon(ui, "message-circle", Pos2::new(cr.left() + 16.0, cr.center().y), 13.0, app.c(C::text_tertiary)),
            }
            let label = if c.title.is_empty() { crate::web::host(&c.url) } else { c.title.clone() };
            let show_x = tab.is_some() && (on || h > 0.01);
            text(ui, &pp, Pos2::new(cr.left() + 33.0, cr.center().y), Align2::LEFT_CENTER, &label, ty::BODY, if tab.is_some() { W::Medium } else { W::Regular }, if on || tab.is_some() { app.c(C::text) } else { app.c(C::text_tab) }, Some(cr.width() - 40.0 - if show_x { 20.0 } else { 0.0 }));
            // An open conversation closes from its row, as a tab does.
            let mut closed = false;
            if let (true, Some((id, _))) = (show_x, tab) {
                let xr = Rect::from_center_size(Pos2::new(cr.right() - 13.0, cr.center().y), Vec2::splat(18.0));
                let (xres, xh) = app.hot(ui, xr, &format!("{key}:x"), Sense::click());
                pp.rect_filled(xr, draw::cr(radius::SM - 1), fade(app.c(C::selected), xh));
                icon(ui, "x", xr.center(), 12.0, lerp_color(app.c(C::text_muted), app.c(C::text), xh));
                if xres.clicked() {
                    app.push(Act::Close(id));
                    closed = true;
                }
            }
            if res.clicked() && !closed {
                match tab {
                    Some((id, _)) => app.push(Act::Activate(id)),
                    None => app.push(Act::OpenTab(c.url.clone())),
                }
            }
            if res.secondary_clicked() {
                let at = Rect::from_min_size(ui.ctx().pointer_latest_pos().unwrap_or(cr.center()), Vec2::ZERO);
                let items = vec![
                    MItem::row("Open in new tab", Some("plus"), None, Act::OpenTab(c.url.clone())),
                    MItem::Sep,
                    MItem::Row(Row { danger: true, ..Row::new("Remove from Chats", Some("trash-2"), None, Act::ForgetChat(c.url.clone())) }),
                ];
                overlay::open_menu(app, &format!("chat_menu{i}"), at, true, items, size::MENU_W, false);
            }
            y += size::ROW;
        }
    }
    y += SECTION_GAP;
    }
    let dv = Rect::from_min_size(Pos2::new(inner.left() + 8.0, y), Vec2::new(inner.width() - 8.0, 20.0));
    let tw = draw::text_w(ui, "Archive", ty::SMALL, W::Regular) + 14.0 + 12.0;
    let tr = Rect::from_min_size(Pos2::new(dv.right() - tw, dv.top()), Vec2::new(tw, 20.0));
    pp.rect_filled(Rect::from_min_max(Pos2::new(dv.left(), dv.center().y), Pos2::new(tr.left() - 6.0, dv.center().y + 1.0)), 0.0, fade(app.c(C::text), 0.1));
    let (tres, th) = app.hot(ui, tr, "sb_archive", Sense::click());
    pp.rect_filled(tr, draw::cr(radius::SM), fade(app.c(C::raised), th));
    icon(ui, "archive", Pos2::new(tr.left() + 10.0, tr.center().y), 11.0, app.c(C::text_tertiary));
    text(ui, &pp, Pos2::new(tr.left() + 18.0, tr.center().y), Align2::LEFT_CENTER, "Archive", ty::SMALL, W::Regular, lerp_color(app.c(C::text_tertiary), app.c(C::text), th), None);
    app.tip.offer("sb_archive", tr, "Archive the tabs below", None, tres.hovered());
    if tres.clicked() {
        app.push(Act::ArchiveAsk);
    }
    y += 20.0 + 2.0;
    // The list scrolls between the pins and the foot; a space switch swipes it.
    let foot_h = 32.0;
    // The media player sits above the foot while a tab plays sound (the gpui build's: not in the original).
    let playing_tab = player_tab(app).and_then(|id| app.tabs.iter().find(|t| t.id == id)).cloned();
    let grow = app.a.to("player_grow", if playing_tab.is_some() { 1.0 } else { 0.0 }, motion::MEDIUM, OUT);
    let card_h = app.a.peek("player_h").unwrap_or(PLAYER_ROW);
    let player_h = (card_h + 4.0) * grow;
    // Ask's update pill, above the foot while an update waits.
    let update = crate::updates::ready();
    let pill_h = if update.is_some() { 34.0 + 6.0 } else { 0.0 };
    let list_r = Rect::from_min_max(Pos2::new(inner.left(), y), Pos2::new(inner.right(), inner.bottom() - foot_h - 4.0 - player_h - pill_h));
    let swipe = app.a.to("space_swipe", 0.0, 300.0, OUT);
    let alpha = 1.0 - (swipe.abs() / 28.0).min(1.0) * 0.8;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list_r));
    child.set_clip_rect(list_r.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical()
        .id_salt("sidebar_tabs")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut child, |ui| {
            let top = ui.cursor().top();
            let h = tab_list(app, ui, Rect::from_min_size(Pos2::new(list_r.left() + swipe, top), Vec2::new(list_r.width(), 10.0)), alpha);
            ui.allocate_space(Vec2::new(list_r.width(), h + 12.0));
        });
    let foot = Rect::from_min_size(Pos2::new(inner.left(), inner.bottom() - foot_h), Vec2::new(inner.width(), foot_h));
    relayout::mark(app, ui, Part::Foot);
    if let Some(ver) = &update {
        update_pill(app, ui, Rect::from_min_size(Pos2::new(inner.left(), foot.top() - 6.0 - 34.0), Vec2::new(inner.width(), 34.0)), ver);
    }
    let foot = foot.translate(Vec2::new(0.0, -pill_h));
    if let (Some(t), true) = (&playing_tab, grow > 0.01) {
        let pr = Rect::from_min_size(Pos2::new(inner.left(), foot.top() - 4.0 - card_h * grow), Vec2::new(inner.width(), card_h));
        let want = ui.scope(|ui| {
            // Room for the glass's shadow below it.
            ui.set_clip_rect(ui.clip_rect().intersect(Rect::from_min_max(Pos2::new(panel.left(), foot.top() - 4.0 - player_h), Pos2::new(panel.right(), foot.top() - 1.0))));
            ui.set_opacity(grow);
            media_player(app, ui, pr, t)
        }).inner;
        app.a.set("player_h", want);
    }
    let foot = foot.translate(Vec2::new(0.0, pill_h));
    sidebar_foot(app, ui, foot);
    // The resize gutter on the page side (200 to 400).
    if !floating && room > 1.0 {
        let gx = if right { panel.left() } else { panel.right() - 6.0 };
        let gr = Rect::from_min_size(Pos2::new(gx, panel.top() + 40.0), Vec2::new(6.0, panel.height() - 80.0));
        let res = ui.interact(gr, Id::new("sidebar_resize"), Sense::drag());
        let hot = app.a.to("resize_hot", if res.hovered() || res.dragged() { 1.0 } else { 0.0 }, 140.0, Ease::OutQuad);
        if res.hovered() || res.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if res.dragged() {
            let d = res.drag_delta().x * if right { -1.0 } else { 1.0 };
            app.list_w = (app.list_w + d).clamp(200.0, 400.0);
            app.a.set("resizing", 1.0);
        } else {
            app.a.set("resizing", 0.0);
        }
        if hot > 0.01 {
            let grip = Rect::from_center_size(gr.center(), Vec2::new(4.0, 32.0));
            ui.painter().rect_filled(grip, draw::cr(2), fade(app.c(C::line_strong), hot));
        }
    }
}

/// The window's background menu (sidebar/init.luau `sectionMenu`, the person's pictures 2–3): new things, the tab
/// list's actions, what shows in the sidebar, folding, the layouts and hiding the sidebar.
pub fn section_menu(app: &App) -> Vec<MItem> {
    let loose = app.listed().iter().filter(|t| t.group.is_none()).count();
    let any_open = app.groups.iter().any(|g| g.space == app.space && g.open) || app.flag("chats_open");
    let bookmarks = app.bookmarks.len();
    let mut v = vec![
        MItem::row("New tab", Some("plus"), Some("Ctrl+T"), Act::NewTab),
        MItem::row("New chat", Some("square-pen"), None, Act::Toast("The assistant isn't part of this rebuild".into())),
        MItem::row("New folder", Some("folder-plus"), None, Act::NewFolder),
        MItem::Sep,
        MItem::Row(Row { disabled: loose == 0, ..Row::new("Archive tabs", Some("archive"), None, Act::ArchiveAsk) }),
        MItem::Row(Row { danger: loose > 0, disabled: loose == 0, note: if loose == 0 { Some("No loose tabs".into()) } else { None }, ..Row::new("Clear tabs", Some("trash-2"), None, Act::ClearTabs) }),
        MItem::Row(Row { disabled: app.closed.is_empty(), ..Row::new("Reopen closed tabs", Some("rotate-ccw"), Some("Ctrl+Shift+T"), Act::ReopenClosed) }),
        archived_row(app),
        MItem::Sep,
        MItem::Header("Show in sidebar".into()),
        MItem::Row(Row { checked: app.flag("show_bookmarks"), ..Row::new("Bookmarks", Some("star"), Some(&bookmarks.to_string()), Act::Set("show_bookmarks", flip(app, "show_bookmarks"))) }),
        MItem::Row(Row { checked: app.flag("show_chats"), ..Row::new("Chats", Some("message-circle"), Some(&app.chats.len().to_string()), Act::Set("show_chats", flip(app, "show_chats"))) }),
        MItem::Sep,
        MItem::Row(Row { disabled: true, ..Row::new("Sort tabs", Some("arrow-down-up"), None, Act::None) }),
        MItem::row(if any_open { "Fold everything" } else { "Unfold everything" }, Some("chevrons-down-up"), None, Act::FoldAll(!any_open)),
        MItem::Row(Row { sub: Some(layout_menu(app)), ..Row::new("Layout", Some("layout-template"), None, Act::None) }),
        bookmarks_bar_menu(app),
    ];
    if !app.horizontal() {
        v.push(MItem::row(if app.flag("show_sidebar") { "Hide sidebar" } else { "Show sidebar" }, Some("panel-left"), Some("Ctrl+S"), Act::ToggleSidebar));
    }
    v.push(MItem::Sep);
    v.push(MItem::row("Settings", Some("settings"), Some("Ctrl+,"), Act::Settings("general")));
    v
}

fn flip(app: &App, k: &str) -> String { if app.flag(k) { "0" } else { "1" }.into() }

/// The Layout submenu: each layout's wireframe, name and what it does; Focus is coming (sidebar `LAYOUTS`).
fn layout_menu(app: &App) -> Vec<MItem> {
    let mut v: Vec<MItem> = [
        ("sidebar", "Sidebar", "Tabs, folders and the address bar down the left, the page beside them."),
        ("docked", "Tabs on top", "A tab strip across the top of the window, the address bar under it."),
        ("compact", "Compact", "The address bar and tabs share one bar, leaving the page the most room."),
        ("floating", "Focus", "Just the page. The tabs and address bar show when you point at the top."),
    ]
    .iter()
    .map(|(id, label, desc)| {
        MItem::Row(Row {
            checked: app.placement() == *id,
            disabled: *id == "floating",
            desc: Some(desc.to_string()),
            thumb: Some(id),
            ..Row::new(label, None, None, Act::Set("placement", id.to_string()))
        })
    })
    .collect();
    if app.horizontal() {
        v.push(MItem::Sep);
        v.push(MItem::Row(Row { checked: app.flag("scroll_tabs"), ..Row::new("Scroll tabs that don't fit", None, None, Act::Set("scroll_tabs", flip(app, "scroll_tabs"))) }));
    }
    v.push(MItem::Sep);
    v.push(MItem::row("Layout settings…", Some("settings"), None, Act::Settings("appearance")));
    v
}

fn sidebar_header(app: &mut App, ui: &Ui, r: Rect, floating: bool) {
    let cy = r.center().y;
    let b = size::ICON_BUTTON;
    let right = app.right_side();
    let x = r.left() + CORNER_PL;
    let mut xr = r.right() - CORNER_PL;
    // Windows' controls aren't here: with the bar in the sidebar they wait at the window's top right (hidden_controls).
    let tr = if right { Rect::from_min_size(Pos2::new(xr - b, cy - b / 2.0), Vec2::splat(b)) } else { Rect::from_min_size(Pos2::new(x, cy - b / 2.0), Vec2::splat(b)) };
    let tip = if floating { "Show sidebar" } else { "Hide sidebar" };
    if app.icon_button(ui, tr, "sb_toggle", if right { "panel-right" } else { "panel-left" }, 15.0, tip, Some("Ctrl+S"), true) {
        app.push(Act::ToggleSidebar);
    }
    // The space capsule at the header's end, before the history when the history is here.
    let hist_w = if app.nested() { 0.0 } else { 3.0 * b + 4.0 + 6.0 };
    let cap = if right { Rect::from_min_size(Pos2::new(r.left() + hist_w, cy - b / 2.0), Vec2::splat(b)) } else { Rect::from_min_size(Pos2::new(r.right() - hist_w - b, cy - b / 2.0), Vec2::splat(b)) };
    // Only where it fits after the toggle (at narrow widths the foot's space row stands in).
    let lead_end = if right { xr - b } else { x + b };
    let fits = if right { cap.right() + 6.0 <= lead_end - b } else { cap.left() - 6.0 >= lead_end };
    if fits {
        space_button(app, ui, cap, "sb_space", false);
    }
    if !app.nested() {
        // History at the header's other end.
        let mut hx = if right { r.left() } else { r.right() - 3.0 * b - 4.0 };
        for (key, ic, tip, act) in [("sb_back", "arrow-left", "Back", Act::Back), ("sb_fwd", "arrow-right", "Forward", Act::Forward), ("sb_reload", "rotate-cw", "Reload", Act::Reload)] {
            let br = Rect::from_min_size(Pos2::new(hx, cy - b / 2.0), Vec2::splat(b));
            let enabled = act != Act::Forward;
            let (res, h) = app.hot(ui, br, key, if enabled { Sense::click() } else { Sense::hover() });
            fill(ui.painter(), br, radius::CONTROL, fade(app.c(C::raised), h * enabled as u8 as f32));
            let ink = if enabled { lerp_color(app.c(C::text_secondary), app.c(C::text), h) } else { app.c(C::text_faint) };
            let angle = if ic == "rotate-cw" { spin_angle(app) } else { 0.0 };
            draw::icon_rot(ui, ic, br.center(), if ic == "rotate-cw" { 14.0 } else { 15.0 }, ink, angle);
            app.tip.offer(key, br, tip, if ic == "rotate-cw" { Some("Ctrl+R") } else { None }, res.hovered());
            if res.clicked() && enabled {
                app.push(act);
            }
            hx += b + 2.0;
        }
    }
}

/// The sidebar's address (pen "Sidebar · Site chip"): a 32-point pill, chip at rest, raised under the pointer.
fn sidebar_address(app: &mut App, ui: &Ui, r: Rect) {
    let (res, h) = app.hot(ui, r, "sb_addr", Sense::click());
    let p = ui.painter().clone();
    let focus = app.omni.is_some();
    p.rect_filled(r, draw::cr(16), if focus { app.c(C::selected) } else { lerp_color(app.c(C::chip), app.c(C::raised), h) });
    let t = app.active_tab().cloned();
    let cy = r.center().y;
    let x = r.left() + 11.0;
    let empty = t.as_ref().map(|t| t.kind == Kind::NewTab).unwrap_or(true);
    let label = match &t {
        Some(t) if crate::page_name(t.kind).is_some() => t.title.clone(),
        Some(t) if !empty => t.host.clone(),
        _ => "Search or type a URL".into(),
    };
    match &t {
        Some(t) if !empty => favicon(app, ui, t, Pos2::new(x + 7.0, cy), 14.0),
        _ => icon(ui, "search", Pos2::new(x + 7.0, cy), 13.0, app.c(C::text_muted)),
    }
    let color = if empty { app.c(C::text_muted) } else { app.c(C::text_body) };
    text(ui, &p, Pos2::new(x + 22.0, cy), Align2::LEFT_CENTER, &label, ty::BODY, W::Regular, color, Some(r.width() - 22.0 - 11.0 - 56.0));
    if !empty {
        for (i, (ic, tip)) in [("sliders-horizontal", "Site controls"), ("star", "Bookmark this page")].iter().enumerate() {
            let br = Rect::from_min_size(Pos2::new(r.right() - 4.0 - 24.0 * (2 - i) as f32, cy - 12.0), Vec2::splat(24.0));
            let (bres, bh) = app.hot(ui, br, &format!("sba{i}"), Sense::click());
            let crn = if i == 1 { CornerRadius { ne: 12, se: 12, nw: 6, sw: 6 } } else { draw::cr(6) };
            p.rect_filled(br, crn, fade(app.c(C::selected), bh));
            icon(ui, if *ic == "star" { app.star() } else { ic }, br.center(), 14.0, lerp_color(app.c(C::text_tertiary), app.c(C::text), bh));
            app.tip.offer(&format!("sba{i}"), br, tip, None, bres.hovered());
            if bres.clicked() {
                if i == 0 {
                    overlay::toggle_pop(app, "sitemenu", br);
                } else {
                    app.push(Act::Bookmark);
                }
            }
        }
    }
    address_extras(app, ui, &res, r, (!empty).then_some(Pos2::new(x + 7.0, cy)));
    if res.clicked() {
        app.omni_anchor(r);
        app.push(Act::Omnibox);
    }
}

/// Where a dragged tab goes to be pinned while there are no pins to drop it on: an outlined slot, lit under the pointer.
fn pin_drop(app: &mut App, ui: &Ui, r: Rect, words: bool) {
    let Some(held) = app.dragging else { return };
    let over = ui.ctx().pointer_latest_pos().is_some_and(|p| r.contains(p));
    let p = ui.painter();
    p.rect_filled(r, draw::cr(9), fade(app.c(C::raised), if over { 1.0 } else { 0.4 }));
    p.rect_stroke(r, draw::cr(9), Stroke::new(1.0, if over { app.c(C::line_focus) } else { app.c(C::line) }), StrokeKind::Inside);
    let ink = if over { app.c(C::text) } else { app.c(C::text_muted) };
    if words {
        icon(ui, "pin", Pos2::new(r.center().x - 50.0, r.center().y), 13.0, ink);
        text(ui, p, Pos2::new(r.center().x - 38.0, r.center().y), Align2::LEFT_CENTER, "Drop here to pin", ty::SMALL, W::Regular, ink, Some(r.width() - 40.0));
    } else {
        icon(ui, "pin", r.center(), 13.0, ink);
    }
    if over && ui.input(|i| i.pointer.primary_released()) {
        app.push(Act::Pin(held, true));
    }
}

fn pin_tile(app: &mut App, ui: &Ui, t: &Tab, r: Rect) {
    relayout::mark(app, ui, Part::Side { y: r.top(), pin: Some(r.left()) });
    let key = format!("pin{}", t.id);
    let (res, h) = app.hot(ui, r, &key, Sense::click_and_drag());
    let on = t.id == app.active;
    if app.a.now - t.born < 0.02 {
        app.a.kick(&format!("pinborn{}", t.id), 0.0, 1.0, motion::MEDIUM, OUT);
    }
    let fresh = app.a.to(&format!("pinborn{}", t.id), 1.0, motion::MEDIUM, OUT);
    let r2 = draw::scale(r, 0.9 + 0.1 * fresh);
    let p = ui.painter();
    p.rect_filled(r2, draw::cr(9), fade(lerp_color(app.c(C::panel), app.c(C::raised), h), fresh));
    if on {
        p.rect_stroke(r2, draw::cr(9), Stroke::new(1.0, app.c(C::line_focus)), StrokeKind::Inside);
    }
    favicon(app, ui, t, r2.center(), 17.0);
    // Sound from it, or muted: a speaker in a little round badge at the tile's top right; a click on it mutes.
    if t.audio || t.muted {
        let b = Rect::from_center_size(Pos2::new(r2.right() - 9.0, r2.top() + 9.0), Vec2::splat(16.0));
        let (bres, bh) = app.hot(ui, b, &format!("{key}:snd"), Sense::click());
        let p = ui.painter();
        p.circle_filled(b.center(), 8.0, lerp_color(app.c(C::raised), app.c(C::panel), bh));
        icon(ui, if t.muted { "volume-3" } else { "volume-2" }, b.center(), 10.0, if t.muted { app.c(C::text_tertiary) } else { app.c(C::audio) });
        app.tip.offer(&format!("{key}:snd"), b, if t.muted { "Unmute tab" } else { "Mute tab" }, None, bres.hovered());
        if bres.clicked() {
            app.push(Act::Mute(t.id));
        }
    }
    tab_behaviour(app, ui, t, &res, r);
}

/// New tab, the groups and the tabs (rows.luau): 28-point rows, 2 apart. Returns the height used.
fn tab_list(app: &mut App, ui: &mut Ui, r: Rect, alpha: f32) -> f32 {
    let mut y = r.top();
    let w = r.width();
    let below = app.opt("new_tab_button") == "bottom";
    if !below {
        new_tab_row(app, ui, Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(w, NEW_TAB_ROW)), alpha);
        y += NEW_TAB_ROW + ROW_GAP;
    }
    let list = app.listed();
    let mut i = 0;
    while i < list.len() {
        let t = &list[i];
        if let Some(gid) = t.group {
            let members: Vec<Tab> = list[i..].iter().take_while(|x| x.group == Some(gid)).cloned().collect();
            let n = members.len();
            if let Some(g) = app.groups.iter().find(|g| g.id == gid).cloned() {
                y += group_block(app, ui, &g, &members, Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(w, 0.0)), alpha) + ROW_GAP;
            }
            i += n;
            continue;
        }
        // A split's two tabs share one row, side by side, in a frame of their own.
        if let Some((a, b)) = app.split_pair(&list) {
            if (t.id == a || t.id == b) && list.get(i + 1).is_some_and(|n| n.id == a || n.id == b) {
                let row = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(w, size::ROW + 4.0));
                let p = ui.painter().clone();
                p.rect_filled(row, draw::cr(radius::MD + 1), fade(app.c(C::raised), 0.6 * alpha));
                let half = (w - 4.0 - 2.0) / 2.0;
                let other = list[i + 1].clone();
                tab_row(app, ui, t, Rect::from_min_size(row.min + Vec2::splat(2.0), Vec2::new(half, size::ROW)), alpha);
                tab_row(app, ui, &other, Rect::from_min_size(row.min + Vec2::new(4.0 + half, 2.0), Vec2::new(half, size::ROW)), alpha);
                y += size::ROW + 4.0 + ROW_GAP;
                i += 2;
                continue;
            }
        }
        if app.a.now - t.born < 0.02 {
            app.a.kick(&format!("rowborn{}", t.id), 0.0, 1.0, motion::MEDIUM, OUT);
        }
        let born = app.a.to(&format!("rowborn{}", t.id), 1.0, motion::MEDIUM, OUT);
        tab_row(app, ui, t, Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(w, size::ROW)), alpha * born);
        y += size::ROW * born + ROW_GAP;
        i += 1;
    }
    if below {
        new_tab_row(app, ui, Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(w, NEW_TAB_ROW)), alpha);
        y += NEW_TAB_ROW + ROW_GAP;
    }
    y - r.top()
}

/// The sidebar's New tab row, above or below the tabs as Settings › Appearance says.
fn new_tab_row(app: &mut App, ui: &mut Ui, nr: Rect, alpha: f32) {
    let (res, h) = app.hot(ui, nr, "sb_newtab", Sense::click());
    let p = ui.painter().clone();
    let press = app.a.to("press:sb_newtab", if res.is_pointer_button_down_on() { 0.985 } else { 1.0 }, 160.0, OUT);
    p.rect_filled(draw::scale(nr, press), draw::cr(radius::MD), fade(app.c(C::raised), h));
    icon(ui, "plus", Pos2::new(nr.left() + 9.0 + 7.0, nr.center().y), 14.0, fade(app.c(C::text_tertiary), alpha));
    text(ui, &p, Pos2::new(nr.left() + 9.0 + 14.0 + 9.0, nr.center().y), Align2::LEFT_CENTER, "New tab", ty::BODY, W::Regular, fade(app.c(C::text_tertiary), alpha), None);
    app.tip.offer("sb_newtab", nr, "New tab", Some("Ctrl+T"), res.hovered());
    if res.clicked() {
        app.push(Act::NewTab);
    }
}

/// A tab group's block (rows.luau Rows.group): p 4, r 8, a tint of its colour; its header folds it (300 ms).
fn group_block(app: &mut App, ui: &mut Ui, g: &crate::Group, members: &[Tab], r: Rect, alpha: f32) -> f32 {
    relayout::mark(app, ui, Part::Side { y: r.top(), pin: None });
    let col = crate::theme::hex(SWATCHES[g.color]);
    let open = app.a.to(&format!("gopen{}", g.id), if g.open { 1.0 } else { 0.0 }, 300.0, OUT);
    let mut inner_h = 0.0;
    for t in members {
        let k = if t.id == app.active { 1.0 } else { open };
        inner_h += (size::ROW + ROW_GAP) * k;
    }
    let h = 4.0 + 24.0 + if inner_h > 0.0 { 2.0 + inner_h - ROW_GAP } else { 0.0 } + 4.0;
    let block = Rect::from_min_size(r.min, Vec2::new(r.width(), h));
    let p = ui.painter().clone();
    p.rect_filled(block, draw::cr(radius::MD), fade(lerp_color(app.c(C::group), col, 0.10), alpha));
    let hr = Rect::from_min_size(block.min + Vec2::new(4.0, 4.0), Vec2::new(block.width() - 8.0, 24.0));
    let (res, hh) = app.hot(ui, hr, &format!("gh{}", g.id), Sense::click());
    let press = app.a.to(&format!("gpress{}", g.id), if res.is_pointer_button_down_on() { 0.985 } else { 1.0 }, 160.0, OUT);
    p.rect_filled(draw::scale(hr, press), draw::cr(radius::SM), fade(lerp_color(app.c(C::group), col, 0.2), hh));
    icon(ui, "folder", Pos2::new(hr.left() + 4.0 + 6.5, hr.center().y), 13.0, fade(col, alpha));
    let name_c = fade(lerp_color(app.c(C::text), col, 0.35), alpha);
    text(ui, &p, Pos2::new(hr.left() + 4.0 + 13.0 + 7.0, hr.center().y), Align2::LEFT_CENTER, &g.name, ty::BODY, W::Medium, name_c, Some(hr.width() - 60.0));
    text(ui, &p, Pos2::new(hr.right() - 24.0, hr.center().y), Align2::RIGHT_CENTER, &members.len().to_string(), ty::SECTION, W::Regular, app.c(C::text_muted), None);
    draw::icon_rot(ui, "chevron-down", Pos2::new(hr.right() - 10.0, hr.center().y), 12.0, app.c(C::text_muted), std::f32::consts::PI * (1.0 - open));
    if res.clicked() {
        app.push(Act::ToggleGroup(g.id));
    }
    if res.secondary_clicked() {
        let at = Rect::from_min_size(ui.ctx().pointer_latest_pos().unwrap_or(hr.center()), Vec2::ZERO);
        let items = vec![
            MItem::Header(g.name.clone()),
            MItem::row(if g.open { "Collapse" } else { "Expand" }, Some("chevron-down"), None, Act::ToggleGroup(g.id)),
            MItem::row("New tab", Some("plus"), None, Act::NewTab),
        ];
        overlay::open_menu(app, &format!("gmenu{}", g.id), at, true, items, size::MENU_W, false);
    }
    let mut y = hr.bottom() + 2.0;
    let clip = ui.clip_rect().intersect(Rect::from_min_max(block.min, Pos2::new(block.right(), block.bottom() - 2.0)));
    for t in members {
        let k = if t.id == app.active { 1.0 } else { open };
        if k < 0.01 {
            continue;
        }
        let row = Rect::from_min_size(Pos2::new(block.left() + 4.0 + 8.0, y), Vec2::new(block.width() - 16.0, size::ROW));
        ui.scope(|ui| {
            ui.set_clip_rect(clip);
            tab_row(app, ui, t, row, alpha * k);
        });
        y += (size::ROW + ROW_GAP) * k;
    }
    h
}

fn tab_row(app: &mut App, ui: &Ui, t: &Tab, r: Rect, alpha: f32) {
    relayout::mark(app, ui, Part::Side { y: r.top(), pin: None });
    let key = format!("tr{}", t.id);
    let on = t.id == app.active;
    let (res, h) = app.hot(ui, r, &key, Sense::click_and_drag());
    let a_on = app.a.to(&format!("on{}", t.id), if on { 1.0 } else { 0.0 }, motion::BASE, OUT);
    let p = ui.painter().clone();
    p.rect_filled(r, draw::cr(radius::SM), fade(app.c(C::raised), h * (1.0 - a_on) * alpha));
    if a_on > 0.0 {
        p.rect_filled(r, draw::cr(radius::MD), fade(app.c(C::active), a_on * alpha));
        p.rect_stroke(r, draw::cr(radius::MD), Stroke::new(1.0, fade(app.c(C::line_active), a_on * alpha)), StrokeKind::Inside);
    }
    let cy = r.center().y;
    favicon(app, ui, t, Pos2::new(r.left() + 7.0 + 9.0, cy), 14.0);
    let busy = on || h > 0.01;
    let trail = if busy { 22.0 } else if t.asleep || t.audio || t.muted { 16.0 } else { 0.0 };
    let color = if on { app.c(C::text) } else if t.asleep { app.c(C::text_asleep) } else { app.c(C::text_tab) };
    let tx = r.left() + 7.0 + 18.0 + 8.0;
    text(ui, &p, Pos2::new(tx, cy), Align2::LEFT_CENTER, &t.title, ty::BODY, if on { W::Medium } else { W::Regular }, fade(color, alpha), Some(r.right() - 7.0 - trail - tx));
    if !busy && t.asleep {
        icon(ui, "moon", Pos2::new(r.right() - 7.0 - 6.0, cy), 12.0, app.c(C::text_asleep));
    } else if !busy && (t.muted || t.audio) {
        icon(ui, if t.muted { "volume-3" } else { "volume-2" }, Pos2::new(r.right() - 7.0 - 6.0, cy), 12.0, if t.muted { app.c(C::text_tertiary) } else { app.c(C::audio) });
    }
    if busy {
        // Inline actions pull in 3 points each side (18-point boxes, 12-point glyphs).
        let cr_ = Rect::from_center_size(Pos2::new(r.right() - 7.0 + 3.0 - 9.0, cy), Vec2::splat(18.0));
        let (cres, ch) = app.hot(ui, cr_, &format!("{key}:x"), Sense::click());
        p.rect_filled(cr_, draw::cr(radius::SM - 1), fade(app.c(C::selected), ch));
        icon(ui, "x", cr_.center(), 12.0, fade(lerp_color(app.c(C::text_muted), app.c(C::text), ch), if on { 1.0 } else { h }));
        app.tip.offer(&format!("{key}:x"), cr_, "Close tab", Some("Ctrl+W"), cres.hovered());
        if cres.clicked() {
            app.push(Act::Close(t.id));
        }
    }
    tab_behaviour(app, ui, t, &res, r);
}

fn sidebar_foot(app: &mut App, ui: &mut Ui, r: Rect) {
    let cy = r.center().y;
    let b = size::ICON_BUTTON;
    let dl = Rect::from_min_size(Pos2::new(r.left(), cy - b / 2.0), Vec2::splat(b));
    if app.icon_button(ui, dl, "sb_dl", "dl", 15.0, "Downloads", Some("Ctrl+J"), true) {
        tool_click(app, "sb_dl", dl);
    }
    let add = Rect::from_min_size(Pos2::new(r.right() - b, cy - b / 2.0), Vec2::splat(b));
    if app.icon_button(ui, add, "sb_newspace", "plus", 15.0, "New space", None, true) {
        app.push(Act::NewSpace);
    }
    // Show spaces as › Row: every space's tile in its place, the current one filled; the fill slides between them.
    // More than fit between the two buttons scroll sideways (the wheel, either way), the current one kept in view.
    let n = app.spaces.len();
    let tile = 26.0;
    let total = n as f32 * tile + (n as f32 - 1.0) * 2.0;
    let view = Rect::from_min_max(Pos2::new(dl.right() + 6.0, r.top()), Pos2::new(add.left() - 6.0, r.bottom()));
    let overflow = (total - view.width()).max(0.0);
    let mut scroll = app.a.peek("space_scroll").unwrap_or(0.0);
    if overflow > 0.0 && ui.rect_contains_pointer(view) {
        let d = ui.input(|i| i.smooth_scroll_delta);
        scroll -= d.x + d.y;
    }
    if app.space_shown != app.space {
        // A switch scrolls the current tile in.
        app.space_shown = app.space;
        let at = app.space as f32 * (tile + 2.0);
        scroll = scroll.clamp(at + tile - view.width(), at);
    }
    let scroll = scroll.clamp(0.0, overflow);
    app.a.set("space_scroll", scroll);
    let x0 = if overflow > 0.0 { view.left() - scroll } else { r.center().x - total / 2.0 };
    let cur_x = x0 + app.space as f32 * (tile + 2.0) - r.left();
    let slide = app.a.to("space_pill", cur_x, motion::SLIDE, OUT);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(r));
    ui.set_clip_rect(ui.clip_rect().intersect(view.expand2(Vec2::new(0.0, 4.0))));
    let ui = &mut ui;
    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(r.left() + slide, cy - tile / 2.0), Vec2::splat(tile)), draw::cr(radius::CONTROL), app.c(C::active));
    for i in 0..n {
        let tr = Rect::from_min_size(Pos2::new(x0 + i as f32 * (tile + 2.0), cy - tile / 2.0), Vec2::splat(tile));
        if !tr.intersects(view) {
            continue;
        }
        let (res, h) = app.hot(ui, tr, &format!("space{i}"), Sense::click());
        if i != app.space {
            fill(ui.painter(), tr, radius::CONTROL, fade(app.c(C::raised), h));
        }
        let ic = app.spaces[i].icon;
        let ink = if i == app.space { app.c(C::text) } else { lerp_color(app.c(C::text_tertiary), app.c(C::text), h) };
        icon(ui, ic, tr.center(), 14.0, ink);
        let name = app.spaces[i].name.clone();
        app.tip.offer(&format!("space{i}"), tr, &name, None, res.hovered());
        if res.clicked() {
            app.push(Act::SwitchSpace(i));
        }
        if res.secondary_clicked() {
            let items = spaces_menu(app);
            overlay::open_menu(app, "spaces", tr, false, items, size::MENU_W, true);
        }
    }
}

/// Naming the song that plays (`song_id`): which tab it was asked for, and how far it got.
pub struct SongId {
    pub tab: u32,
    pub state: SongState,
}

pub enum SongState {
    Listening,
    Found(crate::song_id::Song),
    /// Why no song came, said for [`SAY_FOR`] seconds.
    Said(&'static str, std::time::Instant),
}

const SAY_FOR: f32 = 6.0;
/// How long the player stays once what it plays stops on its own (gpui's `LINGER`).
const LINGER: f64 = 5.0;
const PLAYER_ROW: f32 = 36.0;

/// The tab the player is for (gpui's `player`): the one playing, kept while it plays; else the first that plays; else
/// the last one, for a while after it stopped, or for good once paused from the player.
fn player_tab(app: &mut App) -> Option<u32> {
    let now = app.a.now;
    let audible = |app: &App, id: u32| app.tabs.iter().any(|t| t.id == id && t.audio);
    let cur = app.player.filter(|&(id, _)| app.tabs.iter().any(|t| t.id == id));
    app.player = match cur {
        Some((id, _)) if audible(app, id) => Some((id, now + LINGER)),
        _ => match app.tabs.iter().find(|t| t.audio) {
            Some(t) => Some((t.id, now + LINGER)),
            None => cur.filter(|&(_, until)| now < until),
        },
    };
    app.player.map(|(id, _)| id)
}

/// Ask's update pill (`updatePill`): "Update ready" on a chip, and Restart in ink, which quits, installs and starts
/// the new version.
fn update_pill(app: &mut App, ui: &Ui, r: Rect, version: &str) {
    let p = ui.painter().clone();
    let cy = r.center().y;
    p.rect_filled(r, draw::cr(17), app.c(C::chip));
    icon(ui, "arrow-down-to-line", Pos2::new(r.left() + 12.0 + 7.0, cy), 14.0, app.c(C::text_secondary));
    let restarting = app.a.peek("update_restarting").is_some();
    let label = "Restart";
    let bw = draw::text_w(ui, label, ty::BODY, W::Medium) + 20.0;
    let br = Rect::from_min_size(Pos2::new(r.right() - 6.0 - bw, cy - 12.0), Vec2::new(bw, 24.0));
    let tx = r.left() + 12.0 + 14.0 + 9.0;
    text(ui, &p, Pos2::new(tx, cy), Align2::LEFT_CENTER, if restarting { "Restarting…" } else { "Update ready" }, ty::BODY, W::Regular, app.c(C::text_body), Some(br.left() - 8.0 - tx));
    let (res, h) = app.hot(ui, br, "update_restart", Sense::click());
    p.rect_filled(br, draw::cr(12), lerp_color(app.c(C::ink), app.c(C::ink_hover), h));
    text(ui, &p, br.center(), Align2::CENTER_CENTER, label, ty::BODY, W::Medium, app.c(C::on_ink), None);
    app.tip.offer("update_restart", br, &crate::l10n::f("Restart to update to {}", &[&version]), None, res.hovered());
    if res.clicked() && !restarting {
        app.push(Act::RestartToUpdate);
    }
}

/// A point in a song, as players write it: 3:07, or 1:02:09 past an hour.
fn clock_text(seconds: f32) -> String {
    let s = seconds.max(0.0) as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// The player's height for what it shows: one row at rest; open, the header, the progress line when the media has
/// a length, and the buttons.
fn player_height(open: bool, has_length: bool) -> f32 {
    if !open {
        return PLAYER_ROW;
    }
    6.0 + 42.0 + 6.0 + if has_length { 16.0 + 6.0 } else { 0.0 } + 28.0 + 4.0
}

/// Starts listening for tab `id`'s song (gpui's `identify_song`): a few seconds of the computer's sound, asked of
/// Shazam on a thread of its own.
fn identify_song(app: &mut App, ui: &Ui, id: u32) {
    let mut song = app.song.lock().unwrap();
    if matches!(song.as_ref().map(|s| &s.state), Some(SongState::Listening)) {
        return;
    }
    *song = Some(SongId { tab: id, state: SongState::Listening });
    drop(song);
    let (slot, ctx) = (app.song.clone(), ui.ctx().clone());
    std::thread::spawn(move || {
        use crate::song_id::Outcome;
        let outcome = crate::song_id::identify();
        let mut song = slot.lock().unwrap();
        // Cleared, or asked for another tab, while it listened.
        let Some(s) = song.as_mut().filter(|s| s.tab == id) else { return };
        let say = |text| SongState::Said(text, std::time::Instant::now());
        s.state = match outcome {
            Ok(Outcome::Found(found)) => SongState::Found(found),
            Ok(Outcome::NoMatch) => say("No match. Try a part with singing"),
            Ok(Outcome::Silence) => say("Nothing to hear. Is it muted?"),
            Err(error) => {
                eprintln!("song recognition: {error}");
                say("Couldn't reach Shazam. Try again")
            }
        };
        drop(song);
        ctx.request_repaint();
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(SAY_FOR + 0.1));
    });
}

/// The glass the player sits on (gpui's `glass`): a faint wash, a hairline, a brighter top edge and a soft shadow.
fn glass(app: &App, p: &egui::Painter, r: Rect, rad: u8) {
    p.add(egui::epaint::Shadow { offset: [0, 2], blur: 6, spread: 0, color: Color32::from_black_alpha(if app.light { 0x14 } else { 0x1f }) }.as_shape(r, draw::cr(rad)));
    p.rect_filled(r, draw::cr(rad), app.c(C::wash));
    p.rect_stroke(r, draw::cr(rad), Stroke::new(1.0, fade(app.c(C::text), if app.light { 0.06 } else { 0.09 })), StrokeKind::Inside);
    let edge = Color32::from_white_alpha(if app.light { 0xb3 } else { 0x21 });
    p.hline(r.left() + rad as f32..=r.right() - rad as f32, r.top() + 1.5, Stroke::new(1.0, edge));
}

/// The sidebar's media player, the gpui build's (`render_media_controls`): one row at rest — the tab's icon, what
/// plays, play / pause, and Show Tab when the tab isn't on show — that opens out under the pointer into the song and
/// who sings it, Identify Song, where it is, and the tab, previous / play / next and mute buttons. `r`'s bottom is
/// where it ends; it says how tall it wants to be.
fn media_player(app: &mut App, ui: &Ui, r: Rect, t: &Tab) -> f32 {
    let m = t.media.clone();
    let playing = t.audio;
    let id = t.id;
    let on_show = app.active == id;
    let open = match app.demo.as_deref() {
        Some(d) if d.ends_with("playeropen") => true,
        Some(d) if d.ends_with("playerrest") => false,
        _ => ui.rect_contains_pointer(r),
    };
    let has_length = m.as_ref().is_some_and(|m| m.duration > 0.0);
    // What Shazam said fades after a while; a song for another tab isn't this one's.
    let state = {
        let mut song = app.song.lock().unwrap();
        if matches!(song.as_ref().map(|s| &s.state), Some(SongState::Said(_, at)) if at.elapsed().as_secs_f32() > SAY_FOR) {
            *song = None;
        }
        match song.as_ref().filter(|s| s.tab == id).map(|s| &s.state) {
            None => None,
            Some(SongState::Listening) => Some((true, None, None)),
            Some(SongState::Found(f)) => Some((false, Some(f.clone()), None)),
            Some(SongState::Said(text, _)) => Some((false, None, Some(*text))),
        }
    };
    let listening = state.as_ref().is_some_and(|s| s.0);
    let found = state.as_ref().and_then(|s| s.1.clone());
    // Only the clock and Shazam's note change with time: 4 frames a second covers them.
    app.live(ui.ctx(), listening, if (playing && open) || state.is_some() { 250 } else { 0 });
    let title = found
        .as_ref()
        .map(|f| f.title.clone())
        .or_else(|| m.as_ref().map(|m| m.title.clone()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| t.title.clone());
    let p = ui.painter().clone();
    glass(app, &p, r, radius::LG);
    let dim = app.c(C::text_secondary);
    let play_tip = if playing { "Pause" } else { "Play" };
    let play_icon = if playing { "player-pause" } else { "player-play" };
    let mut toggle = |app: &mut App| {
        app.web.media(id, "toggle", 0.0);
        // Paused from here, it stays until it's dismissed by another tab playing.
        if playing {
            app.player = Some((id, f64::INFINITY));
        }
    };

    if !open {
        let cy = r.center().y;
        let mut right = r.right() - 4.0;
        if !on_show {
            let br = Rect::from_min_size(Pos2::new(right - 28.0, cy - 14.0), Vec2::splat(28.0));
            if app.icon_button(ui, br, "pl_show", "arrow-right", 16.0, "Show Tab", None, true) {
                app.push(Act::Activate(id));
            }
            right = br.left() - 8.0;
        }
        let br = Rect::from_min_size(Pos2::new(right - 28.0, cy - 14.0), Vec2::splat(28.0));
        if app.icon_button(ui, br, "pl_play", play_icon, 16.0, play_tip, None, true) {
            toggle(app);
        }
        favicon(app, ui, t, Pos2::new(r.left() + 8.0 + 8.0, cy), 16.0);
        let tx = r.left() + 8.0 + 16.0 + 8.0;
        text(ui, &p, Pos2::new(tx, cy), Align2::LEFT_CENTER, &title, ty::BODY, W::Regular, dim, Some(br.left() - 8.0 - tx));
        return player_height(false, has_length);
    }

    // The header: the song and who sings it, Identify Song, and Clear Song once one is named.
    let top = r.top() + 6.0;
    let mut right = r.right() - 4.0;
    if found.is_some() {
        let br = Rect::from_min_size(Pos2::new(right - 28.0, top), Vec2::splat(28.0));
        if app.icon_button(ui, br, "pl_forget", "x", 16.0, "Clear Song", None, true) {
            *app.song.lock().unwrap() = None;
        }
        right = br.left() - 4.0;
    }
    let br = Rect::from_min_size(Pos2::new(right - 28.0, top), Vec2::splat(28.0));
    if app.icon_button(ui, br, "pl_identify", "music-search", 16.0, "Identify Song", None, !listening) {
        identify_song(app, ui, id);
    }
    let subtitle = match &state {
        Some((true, _, _)) => "Listening…".to_string(),
        Some((_, Some(f), _)) => f.artist.clone(),
        Some((_, _, Some(said))) => said.to_string(),
        _ => m.as_ref().map(|m| m.artist.clone()).filter(|a| !a.is_empty()).unwrap_or_else(|| t.host.trim_start_matches("www.").to_string()),
    };
    let tx = r.left() + 10.0;
    let tw = br.left() - 4.0 - tx;
    text(ui, &p, Pos2::new(tx, top + 4.0 + 10.0), Align2::LEFT_CENTER, &title, ty::BODY, W::Medium, app.c(C::text), Some(tw));
    text(ui, &p, Pos2::new(tx, top + 4.0 + 20.0 + 2.0 + 8.0), Align2::LEFT_CENTER, &subtitle, ty::SMALL, W::Regular, dim, Some(tw));
    let mut y = top + 42.0 + 6.0;

    // Where it is; a live stream has no end to measure against.
    if let Some(m) = m.as_ref().filter(|m| m.duration > 0.0) {
        let cy = y + 8.0;
        let a = text(ui, &p, Pos2::new(tx, cy), Align2::LEFT_CENTER, &clock_text(m.now()), ty::SMALL, W::Regular, dim, None);
        let b = text(ui, &p, Pos2::new(r.right() - 8.0, cy), Align2::RIGHT_CENTER, &clock_text(m.duration), ty::SMALL, W::Regular, dim, None);
        let bar = Rect::from_min_max(Pos2::new(a.right() + 8.0, cy - 1.5), Pos2::new(b.left() - 8.0, cy + 1.5));
        p.rect_filled(bar, draw::cr(2), fade(app.c(C::text), if app.light { 0.06 } else { 0.09 }));
        let f = (m.now() / m.duration).clamp(0.0, 1.0);
        p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * f, bar.height())), draw::cr(2), dim);
        y += 16.0 + 6.0;
    }

    // The buttons: the tab (Show Tab when it isn't on show), previous / play / next, mute.
    let cy = y + 14.0;
    let tab_r = Rect::from_min_size(Pos2::new(tx, y), Vec2::splat(28.0));
    if !on_show {
        let (res, h) = app.hot(ui, tab_r, "pl_tab", Sense::click());
        fill(&p, tab_r, radius::MD, fade(app.c(C::raised), h));
        app.tip.offer("pl_tab", tab_r, "Show Tab", None, res.hovered());
        if res.clicked() {
            app.push(Act::Activate(id));
        }
    }
    favicon(app, ui, t, tab_r.center(), 16.0);
    let muted = app.tabs.iter().any(|t| t.id == id && t.muted);
    let mr = Rect::from_min_size(Pos2::new(r.right() - 4.0 - 28.0, y), Vec2::splat(28.0));
    if app.icon_button(ui, mr, "pl_mute", if muted { "volume-3" } else { "volume" }, 16.0, if muted { "Unmute Tab" } else { "Mute Tab" }, None, true) {
        app.push(Act::Mute(id));
    }
    let (prev, next) = m.as_ref().map_or((false, false), |m| (m.prev, m.next));
    let n = 1.0 + prev as u8 as f32 + next as u8 as f32;
    let mut x = r.center().x - (n * 28.0 + (n - 1.0) * 4.0) / 2.0;
    let mut button = |app: &mut App, key: &str, icon: &str, tip: &str| {
        let br = Rect::from_min_size(Pos2::new(x, cy - 14.0), Vec2::splat(28.0));
        x += 28.0 + 4.0;
        app.icon_button(ui, br, key, icon, 16.0, tip, None, true)
    };
    if prev && button(app, "pl_prev", "player-track-prev", "Previous Track") {
        app.web.media(id, "prev", 0.0);
    }
    if button(app, "pl_play", play_icon, play_tip) {
        toggle(app);
    }
    if next && button(app, "pl_next", "player-track-next", "Next Track") {
        app.web.media(id, "next", 0.0);
    }
    player_height(true, has_length)
}

/// A section's folding header (bookmarks): its name, a chevron that turns as it folds.
fn section_head(app: &mut App, ui: &Ui, r: Rect, name: &str, key: &'static str) -> f32 {
    let (res, h) = app.hot(ui, r, &format!("head:{key}"), Sense::click());
    let open = app.flag(key);
    let p = ui.painter();
    let lr = text(ui, p, Pos2::new(r.left() + 7.0, r.center().y), Align2::LEFT_CENTER, name, ty::SMALL, W::Medium, lerp_color(app.c(C::text_tertiary), app.c(C::text_secondary), h), None);
    let turn = app.a.to(&format!("fold:{key}"), if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 }, 180.0, OUT);
    draw::icon_rot(ui, "chevron-down", Pos2::new(lr.right() + 9.0, r.center().y + 0.5), 10.0, app.c(C::text_muted), turn);
    if res.clicked() {
        app.push(Act::Set(key, flip(app, key)));
    }
    r.height()
}

impl App {
    pub fn omni_anchor(&mut self, r: Rect) {
        self.a.set("omni_x", r.left());
        self.a.set("omni_y", r.top());
        self.a.set("omni_w", r.width());
    }
}

/// The page's right-click menu (Ask's features/menus.luau `Menus.page`): a link's rows, an image's, else the page's
/// own (history, reload, print, source), then Inspect.
pub fn page_menu(app: &App, id: u32, m: &crate::web::PageMenu) -> Vec<MItem> {
    let mut v = vec![];
    if !m.link.is_empty() {
        let clean = crate::web::clean_link(&m.link);
        let text = [m.selection.trim(), m.title.trim()].into_iter().find(|s| !s.is_empty()).map(|s| s.replace(['[', ']'], "")).unwrap_or_else(|| clean.clone());
        v.push(MItem::row("Open Link in New Tab", Some("plus"), None, Act::OpenTab(m.link.clone())));
        v.push(MItem::Sep);
        v.push(MItem::row("Download Linked File", Some("arrow-down-to-line"), None, Act::Download(id, m.link.clone())));
        v.push(MItem::row("Copy Link Address", Some("link"), None, Act::CopyText(m.link.clone())));
        v.push(MItem::row("Copy Clean Link", Some("link"), None, Act::CopyText(clean.clone())));
        v.push(MItem::row("Copy as Markdown", Some("copy"), None, Act::CopyText(format!("[{text}]({clean})"))));
        v.push(MItem::Sep);
    }
    if !m.src.is_empty() {
        v.push(MItem::row("Open Image in New Tab", Some("image"), None, Act::OpenTab(m.src.clone())));
        v.push(MItem::row("Download Image", Some("arrow-down-to-line"), None, Act::Download(id, m.src.clone())));
        v.push(MItem::row("Copy Image", Some("copy"), None, Act::CopyImage(id, m.src.clone())));
        v.push(MItem::row("Copy Image Address", Some("link"), None, Act::CopyText(m.src.clone())));
        v.push(MItem::Sep);
    }
    if v.is_empty() {
        if !m.selection.trim().is_empty() {
            v.push(MItem::row("Copy", Some("copy"), Some("Ctrl+C"), Act::CopyText(m.selection.clone())));
            // Search the default engine for it in a new tab, as Chromium's menu does.
            let sel = m.selection.split_whitespace().collect::<Vec<_>>().join(" ");
            let short: String = if sel.chars().count() > 32 { sel.chars().take(32).collect::<String>() + "…" } else { sel.clone() };
            let engine = crate::search::engine(app.opt("search_engine"));
            let label = crate::l10n::f("Search {} for “{}”", &[&engine.1, &short]);
            v.push(MItem::row(&label, Some("search"), None, Act::OpenTab(crate::search::fill_template(engine.2, &sel))));
            v.push(MItem::Sep);
        }
        v.push(MItem::row("Back", Some("arrow-left"), Some("Alt+Left"), Act::Back));
        v.push(MItem::row("Forward", Some("arrow-right"), Some("Alt+Right"), Act::Forward));
        v.push(MItem::row("Reload", Some("rotate-cw"), Some("Ctrl+R"), Act::Reload));
        v.push(MItem::Sep);
        v.push(MItem::row("Print…", Some("printer"), Some("Ctrl+P"), Act::Print));
        v.push(MItem::row("View Page Source", Some("code"), Some("Ctrl+U"), Act::ViewSource));
        v.push(MItem::Sep);
    }
    v.push(MItem::row("Inspect", Some("square-dashed-mouse-pointer"), Some("F12"), Act::Inspect(id, m.x, m.y)));
    v
}
