//! The overlay layer (kit/layer): menus and dropdowns (kit/menu), tooltips and preview cards (kit/tooltip),
//! dialogs (kit/dialog), the omnibox sheet (navbar/omnibox) and toasts (kit/toast). One menu at a time.
use crate::anim::{Ease, ENTER, EXIT, OUT};
use crate::draw::{self, icon, text, W};
use crate::theme::{fade, lerp_color, motion, radius, size, ty, C};
use crate::search::Bang;
use crate::{ext, Act, App, Kind};
use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

// kit/menu.luau
const ENTER_MS: f32 = 180.0;
const EXIT_MS: f32 = 120.0;
const HL_SLIDE: f32 = 70.0;
const ENTER_SCALE: f32 = 0.98;
const GUTTER: f32 = 8.0;

#[derive(Clone)]
pub enum MItem {
    Sep,
    Header(String),
    Row(Row),
}

#[derive(Clone)]
pub struct Row {
    pub label: String,
    pub icon: Option<&'static str>,
    pub keys: Option<String>,
    pub act: Act,
    pub danger: bool,
    pub checked: bool,
    pub current: bool,
    pub disabled: bool,
    pub note: Option<String>,
    pub sub: Option<Vec<MItem>>,
    /// More words under the label (kit/menu `desc`), and a layout's wireframe leading the row (the Layout submenu).
    pub desc: Option<String>,
    pub thumb: Option<&'static str>,
    /// Its icon in the waiting gold: an update to install (Restart to update).
    pub waiting: bool,
}

impl Row {
    pub fn new(label: &str, icon: Option<&'static str>, keys: Option<&str>, act: Act) -> Row {
        Row { label: label.into(), icon, keys: keys.map(|k| k.to_string()), act, danger: false, checked: false, current: false, disabled: false, note: None, sub: None, desc: None, thumb: None, waiting: false }
    }
}

impl MItem {
    pub fn row(label: &str, icon: Option<&'static str>, keys: Option<&str>, act: Act) -> MItem { MItem::Row(Row::new(label, icon, keys, act)) }
    fn h(&self) -> f32 {
        match self {
            MItem::Sep => size::MENU_SEP,
            MItem::Header(_) => size::MENU_HEADER,
            // kit/menu: a wireframe row is WIRE_H 38 + 16; a row with a description is TALL (46).
            MItem::Row(r) if r.thumb.is_some() => 54.0,
            MItem::Row(r) if r.desc.is_some() => 46.0,
            MItem::Row(_) => size::MENU_ROW,
        }
    }
}

fn content_h(items: &[MItem]) -> f32 { items.iter().map(|i| i.h()).sum::<f32>() + 2.0 * size::MENU_PAD }

pub struct Level {
    rect: Rect,
    items: Vec<MItem>,
    opened: f64,
    hl: Option<usize>,
}

pub struct Menu {
    pub owner: String,
    levels: Vec<Level>,
    closing: Option<f64>,
    hover: Option<(usize, usize, f64)>,
    born_frame: bool,
}

pub fn screen(app: &App) -> Rect { Rect::from_min_size(Pos2::ZERO, Vec2::new(app.a.peek("scr_w").unwrap_or(1440.0), app.a.peek("scr_h").unwrap_or(900.0))) }

/// Places a panel of `w`×`h` at `x, y`, flipping inside the 8-point gutter (kit/menu `place`).
pub fn place(scr: Rect, x: f32, y: f32, w: f32, h: f32, above_y: f32) -> Rect {
    let h = h.min(scr.height() * 0.7);
    let left = x.min(scr.right() - GUTTER - w).max(GUTTER);
    let top = if y + h > scr.bottom() - GUTTER && above_y - h >= GUTTER { above_y - h } else { y.min(scr.bottom() - GUTTER - h).max(GUTTER) };
    Rect::from_min_size(Pos2::new(left, top), Vec2::new(w, h))
}

/// Opens a menu beside `anchor` (below or above it); a zero-size anchor is the pointer (a context menu). With
/// `toggle`, the same owner's open menu closes instead.
pub fn open_menu(app: &mut App, owner: &str, anchor: Rect, below: bool, items: Vec<MItem>, w: f32, toggle: bool) {
    if toggle {
        if let Some(m) = &app.menu {
            if m.owner == owner && m.closing.is_none() {
                close_menu(app);
                return;
            }
        }
    }
    app.tip.clear();
    let h = content_h(&items);
    let scr = screen(app);
    let rect = if anchor.width() == 0.0 {
        place(scr, anchor.left(), anchor.top(), w, h, anchor.top())
    } else if below {
        let x = if anchor.center().x > scr.center().x { anchor.right() - w } else { anchor.left() };
        place(scr, x, anchor.bottom() + 6.0, w.max(anchor.width()), h, anchor.top() - 6.0)
    } else {
        place(scr, anchor.left(), anchor.top() - 6.0 - h, w, h, anchor.top() - 6.0)
    };
    app.menu = Some(Menu { owner: owner.into(), levels: vec![Level { rect, items, opened: app.a.now, hl: None }], closing: None, hover: None, born_frame: true });
}

pub fn close_menu(app: &mut App) {
    if let Some(m) = &mut app.menu {
        if m.closing.is_none() {
            m.closing = Some(app.a.now);
        }
    }
}

/// A press outside everything that floats (in a page): menus, popovers, the omnibox and command menu close.
pub fn dismiss(app: &mut App) {
    close_menu(app);
    let now = app.a.now;
    if let Some(p) = &mut app.pop {
        if p.closing.is_none() {
            p.closing = Some(now);
        }
    }
    if let Some(o) = &mut app.omni {
        if o.closing.is_none() {
            o.closing = Some(now);
        }
    }
}

pub fn menu_open_for(app: &App, owner: &str) -> bool { app.menu.as_ref().map(|m| m.owner == owner && m.closing.is_none()).unwrap_or(false) }

fn draw_menu(app: &mut App, ctx: &egui::Context) {
    let Some(mut menu) = app.menu.take() else { return };
    let now = app.a.now;
    let exit = menu.closing.map(|c| ((now - c) as f32 * 1000.0 / (EXIT_MS * app.a.scale)).clamp(0.0, 1.0));
    if exit == Some(1.0) {
        return;
    }
    let entering = menu.levels.iter().any(|l| ((now - l.opened) as f32 * 1000.0) < ENTER_MS * app.a.scale);
    // 50 ms keeps the hover-to-open-a-submenu timer on time with the pointer still.
    app.live(ctx, entering || exit.is_some(), 50);
    let pointer = ctx.pointer_hover_pos();
    let pressed = ctx.input(|i| i.pointer.any_pressed());
    let mut acts = vec![];
    let mut close = false;
    let mut open_sub: Option<(usize, Rect, Vec<MItem>)> = None;
    let over_any = pointer.map(|p| menu.levels.iter().any(|l| l.rect.contains(p))).unwrap_or(false);
    for li in 0..menu.levels.len() {
        let lv = &menu.levels[li];
        let enter = ((now - lv.opened) as f32 * 1000.0 / (ENTER_MS * app.a.scale)).clamp(0.0, 1.0);
        let (alpha, k) = match exit {
            Some(e) => (1.0 - EXIT.at(e, 0.12), 1.0 - (1.0 - ENTER_SCALE) * e),
            None => (OUT.at(enter, 0.18), ENTER_SCALE + (1.0 - ENTER_SCALE) * OUT.at(enter, 0.18)),
        };
        let rect = lv.rect;
        let items = lv.items.clone();
        let hl = lv.hl;
        let mut new_hl = None;
        egui::Area::new(Id::new(("menu_level", li))).order(Order::Foreground).fixed_pos(rect.min).interactable(true).show(ctx, |ui| {
            let shown = Rect::from_min_size(rect.min + rect.size() * (1.0 - k) * Vec2::new(0.5, 0.0), rect.size() * k);
            let p = ui.painter().clone();
            draw::shadow(&p, shown, draw::cr(radius::LG), &draw::sh_raised(), alpha);
            p.rect_filled(shown, draw::cr(radius::LG), fade(app.c(C::elevated), alpha));
            p.rect_stroke(shown, draw::cr(radius::LG), Stroke::new(1.0, fade(app.c(C::line_strong), alpha)), StrokeKind::Inside);
            ui.allocate_rect(rect, Sense::click());
            // A menu taller than its room (many spaces) scrolls inside its frame.
            let overflow = (content_h(&items) - rect.height()).max(0.0);
            let skey = format!("menu_scroll{li}");
            let mut scroll = if lv.opened == now { 0.0 } else { app.a.peek(&skey).unwrap_or(0.0) };
            if overflow > 0.0 && pointer.is_some_and(|q| rect.contains(q)) {
                scroll -= ui.input(|i| i.smooth_scroll_delta.y);
            }
            scroll = scroll.clamp(0.0, overflow);
            app.a.set(&skey, scroll);
            ui.set_clip_rect(ui.clip_rect().intersect(rect.shrink(1.0)));
            let p = ui.painter().clone();
            // Row places, from the known heights; nothing is measured.
            let mut y = rect.top() + size::MENU_PAD - scroll;
            let mut places = vec![];
            for it in &items {
                places.push(y);
                y += it.h();
            }
            // The one highlight slides between rows (70 ms).
            let target = hl.map(|i| places[i]).unwrap_or(-1.0);
            let hl_h = hl.map(|i| items[i].h()).unwrap_or(size::MENU_ROW);
            let hl_h = app.a.to(&format!("menu_hlh{li}"), hl_h, HL_SLIDE, OUT);
            let key = format!("menu_hl{li}");
            if hl.is_some() && app.a.peek(&key).map(|v| v < 0.0).unwrap_or(true) {
                app.a.set(&key, target);
            }
            let hy = if hl.is_some() { app.a.to(&key, target, HL_SLIDE, OUT) } else { -1.0 };
            let ha = app.a.to(&format!("menu_hla{li}"), if hl.is_some() { 1.0 } else { 0.0 }, motion::FAST, OUT);
            if hl.is_none() && ha < 0.01 {
                app.a.set(&key, -1.0);
            }
            if hy >= 0.0 && ha > 0.0 {
                let hr = Rect::from_min_size(Pos2::new(rect.left() + size::MENU_PAD, hy), Vec2::new(rect.width() - 2.0 * size::MENU_PAD, hl_h));
                p.rect_filled(hr, draw::cr(radius::SM), fade(app.c(C::selected), ha * alpha));
            }
            for (i, it) in items.iter().enumerate() {
                let y = places[i];
                let row_r = Rect::from_min_size(Pos2::new(rect.left() + size::MENU_PAD, y), Vec2::new(rect.width() - 2.0 * size::MENU_PAD, it.h()));
                match it {
                    MItem::Sep => {
                        p.rect_filled(Rect::from_min_size(Pos2::new(row_r.left(), y + 4.0), Vec2::new(row_r.width(), 1.0)), 0.0, fade(app.c(C::line), alpha));
                    }
                    MItem::Header(h) => {
                        text(ui, &p, Pos2::new(row_r.left() + 8.0, row_r.bottom() - 5.0), Align2::LEFT_BOTTOM, h, ty::SMALL, W::Regular, fade(app.c(C::text_tertiary), alpha), Some(row_r.width() - 16.0));
                    }
                    MItem::Row(r) => {
                        let res = ui.interact(row_r, Id::new(("menu_row", li, i)), Sense::click());
                        if res.hovered() && !r.disabled {
                            new_hl = Some(i);
                        }
                        if r.current {
                            p.rect_filled(row_r, draw::cr(radius::SM), fade(app.c(C::active), alpha));
                        }
                        if r.checked {
                            let bar = Rect::from_min_size(Pos2::new(row_r.left() - 3.0, row_r.center().y - 7.0), Vec2::new(2.0, 14.0));
                            p.rect_filled(bar, draw::cr(1), fade(app.c(C::ink), alpha));
                        }
                        let ink = if r.disabled { app.c(C::text_faint) } else if r.danger { app.c(C::error) } else { app.c(C::text) };
                        let glyph = if r.disabled { app.c(C::text_faint) } else if r.danger { app.c(C::error) } else { app.c(C::text_secondary) };
                        let mut x = row_r.left() + 8.0;
                        if let Some(id) = r.thumb {
                            let tr = Rect::from_min_size(Pos2::new(x, row_r.center().y - 19.0), Vec2::new(64.0, 38.0));
                            ui.scope(|ui| {
                                ui.set_opacity(alpha * if r.disabled { 0.45 } else { 1.0 });
                                crate::settings::wire(app, ui, tr, id, r.checked);
                            });
                            if r.checked {
                                p.rect_stroke(tr.expand(1.0), draw::cr(5), Stroke::new(1.0, fade(app.c(C::text), alpha)), StrokeKind::Outside);
                            }
                            x += 64.0 + 10.0;
                        }
                        if let (Some(ic), Some(_)) = (r.icon, &r.desc) {
                            icon(ui, ic, Pos2::new(x + 9.0, row_r.center().y), 18.0, fade(glyph, alpha));
                            x += 18.0 + 10.0;
                        }
                        if let Some(d) = &r.desc {
                            let lw = row_r.right() - 8.0 - x;
                            text(ui, &p, Pos2::new(x, row_r.top() + 7.0), Align2::LEFT_TOP, &r.label, ty::BODY, if r.checked { W::Medium } else { W::Regular }, fade(ink, alpha), Some(lw));
                            draw::para(ui, &p.with_clip_rect(row_r), Pos2::new(x, row_r.top() + 24.0), d, ty::SMALL - 0.5, fade(if r.disabled { app.c(C::text_faint) } else { app.c(C::text_muted) }, alpha), lw);
                        }
                        if let Some(ic) = r.icon.filter(|_| r.desc.is_none()) {
                            icon(ui, ic, Pos2::new(x + 7.0, row_r.center().y), 14.0, fade(if r.waiting { app.c(C::waiting) } else { glyph }, alpha));
                            x += 14.0 + 9.0;
                        }
                        let trail = r.keys.as_ref().map(|k| draw::text_w(ui, k, ty::KEYS, W::Regular) + 12.0).unwrap_or(0.0) + if r.sub.is_some() { 18.0 } else { 0.0 };
                        let label = if r.desc.is_some() { "" } else { r.label.as_str() };
                        let lr = text(ui, &p, Pos2::new(x, row_r.center().y), Align2::LEFT_CENTER, label, ty::BODY, if r.checked { W::Medium } else { W::Regular }, fade(ink, alpha), Some(row_r.right() - 8.0 - trail - x));
                        if let Some(n) = &r.note {
                            text(ui, &p, Pos2::new(lr.right() + 6.0, row_r.center().y), Align2::LEFT_CENTER, n, ty::SECTION, W::Regular, fade(app.c(C::text_tertiary), alpha), None);
                        }
                        let mut rx = row_r.right() - 8.0;
                        if r.sub.is_some() {
                            icon(ui, "chevron-right", Pos2::new(rx - 6.0, row_r.center().y), 12.0, fade(app.c(C::text_muted), alpha));
                            rx -= 18.0;
                        }
                        if let Some(k) = &r.keys {
                            text(ui, &p, Pos2::new(rx, row_r.center().y), Align2::RIGHT_CENTER, k, ty::KEYS, W::Regular, fade(app.c(C::text_muted), alpha), None);
                        }
                        if exit.is_none() && !r.disabled {
                            if let Some(sub) = &r.sub {
                                let since = match menu.hover {
                                    Some((l, j, t)) if l == li && j == i => t,
                                    _ if res.hovered() => {
                                        menu.hover = Some((li, i, now));
                                        now
                                    }
                                    _ => now,
                                };
                                // A submenu opens sideways after the 120 ms hover intent, or at once on a click.
                                if res.clicked() || (res.hovered() && (now - since) as f32 * 1000.0 >= motion::HOVER_OPEN) {
                                    open_sub = Some((li, row_r, sub.clone()));
                                }
                            } else if res.clicked() {
                                acts.push(r.act.clone());
                                close = true;
                            }
                        }
                    }
                }
            }
        });
        let has_sub = li + 1 < menu.levels.len();
        let lv = &mut menu.levels[li];
        if new_hl != lv.hl {
            lv.hl = new_hl.or(if over_any { None } else { lv.hl.filter(|_| has_sub) });
            if new_hl.is_some() {
                menu.hover = new_hl.map(|i| (li, i, now));
            }
        }
    }
    if let Some((li, row_r, items)) = open_sub {
        let already = menu.levels.len() > li + 1 && menu.levels[li].hl.map(|h| menu.levels[li].rect.top() + 1.0 < row_r.top() + 1.0 && h < usize::MAX).unwrap_or(false)
            && menu.levels[li + 1].items.len() == items.len();
        if !already {
            menu.levels.truncate(li + 1);
            let scr = screen(app);
            let w = if items.iter().any(|i| matches!(i, MItem::Row(r) if r.thumb.is_some())) { 340.0 } else { size::SUBMENU_W };
            let parent = menu.levels[li].rect;
            let x = if parent.right() - 4.0 + w > scr.right() - GUTTER { parent.left() + 4.0 - w } else { parent.right() - 4.0 };
            let h = content_h(&items);
            let rect = place(scr, x, row_r.top() - size::MENU_PAD - 1.0, w, h, row_r.bottom() + size::MENU_PAD);
            menu.levels.push(Level { rect, items, opened: now, hl: None });
        }
    } else if menu.levels.len() > 1 {
        // Hovering another row of the parent lets the submenu go after the same intent.
        let parent_hl = menu.levels[0].hl;
        let on_sub_row = parent_hl.map(|i| matches!(&menu.levels[0].items[i], MItem::Row(r) if r.sub.is_some())).unwrap_or(false);
        let in_sub = pointer.map(|p| menu.levels[1..].iter().any(|l| l.rect.contains(p))).unwrap_or(false);
        if !on_sub_row && !in_sub && parent_hl.is_some() {
            if let Some((_, _, t)) = menu.hover {
                if (now - t) as f32 * 1000.0 >= motion::HOVER_OPEN {
                    menu.levels.truncate(1);
                }
            }
        }
    }
    if pressed && !over_any && !menu.born_frame && menu.closing.is_none() {
        close = true;
    }
    menu.born_frame = false;
    if close && menu.closing.is_none() {
        menu.closing = Some(now);
    }
    app.menu = Some(menu);
    for a in acts {
        app.push(a);
    }
}

// ---------------------------------------------------------------- dropdowns (kit/dropdown)

/// The settings select (settings/components.luau C.Select): 28 high, pl 10 pr 8, r 7, the control wash; its menu
/// opens under it, at least as wide, the chosen option marked by the menu's bar.
pub fn dropdown(app: &mut App, ui: &egui::Ui, r: Rect, key: &'static str, options: &[(&str, &str)]) {
    let cur = app.opt(key).to_string();
    let open = menu_open_for(app, key);
    let (res, h) = app.hot(ui, r, &format!("dd:{key}"), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, draw::cr(radius::CONTROL), if open { app.c(C::set_control_hover) } else { lerp_color(app.c(C::set_control), app.c(C::set_control_hover), h) });
    let label = options.iter().find(|o| o.0 == cur).map(|o| o.1).unwrap_or(cur.as_str());
    text(ui, p, Pos2::new(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, label, ty::BODY, W::Regular, app.c(C::text), Some(r.width() - 34.0));
    icon(ui, "chevrons-up-down", Pos2::new(r.right() - 8.0 - 6.0, r.center().y), 12.0, app.c(C::text_muted));
    if res.clicked() {
        let items = options.iter().map(|(v, l)| MItem::Row(Row { checked: *v == cur, ..Row::new(l, None, None, Act::Set(key, v.to_string())) })).collect();
        open_menu(app, key, r, true, items, r.width().max(180.0), true);
    }
}

pub fn dropdown_w(ui: &egui::Ui, options: &[(&str, &str)]) -> f32 {
    options.iter().map(|o| draw::text_w(ui, o.1, ty::BODY, W::Regular)).fold(0.0, f32::max) + 10.0 + 8.0 + 12.0 + 8.0
}

// ---------------------------------------------------------------- tooltips (kit/tooltip)

#[derive(Default)]
pub struct TipState {
    now: f64,
    cur: Option<Tip>,
    offered: bool,
    last_shown: f64,
    card: Option<Tip>,
    card_offered: bool,
}

struct Tip {
    key: String,
    rect: Rect,
    text: String,
    keys: Option<String>,
    since: f64,
}

impl TipState {
    pub fn begin(&mut self, now: f64) {
        self.now = now;
        self.offered = false;
        self.card_offered = false;
    }
    pub fn clear(&mut self) {
        self.cur = None;
        self.card = None;
    }
    pub fn offer(&mut self, key: &str, rect: Rect, text: &str, keys: Option<&str>, hovered: bool) {
        if !hovered {
            return;
        }
        self.offered = true;
        if self.cur.as_ref().map(|t| t.key != key).unwrap_or(true) {
            self.cur = Some(Tip { key: key.into(), rect, text: text.into(), keys: keys.map(|k| k.into()), since: self.now });
        } else if let Some(t) = &mut self.cur {
            t.rect = rect;
        }
    }
    /// A page preview card (tabs) waits longer than a pill: 800 ms.
    pub fn offer_card(&mut self, key: &str, rect: Rect, title: &str, host: &str, hovered: bool) {
        if !hovered {
            return;
        }
        self.card_offered = true;
        if self.card.as_ref().map(|t| t.key != key).unwrap_or(true) {
            self.card = Some(Tip { key: key.into(), rect, text: title.into(), keys: Some(host.into()), since: self.now });
        } else if let Some(t) = &mut self.card {
            t.rect = rect;
        }
    }
    pub fn waiting(&self, now: f64) -> bool {
        self.cur.as_ref().map(|t| now - t.since < 1.0).unwrap_or(false) || self.card.as_ref().map(|t| now - t.since < 1.2).unwrap_or(false)
    }
}

fn draw_tips(app: &mut App, ctx: &egui::Context) {
    let now = app.a.now;
    if !app.tip.offered {
        if app.tip.cur.take().is_some_and(|t| now - t.since >= 0.5) {
            app.tip.last_shown = now;
        }
    }
    if !app.tip.card_offered {
        app.tip.card = None;
    }
    if app.menu.is_some() || app.dialog.is_some() || ctx.input(|i| i.pointer.any_down()) {
        return;
    }
    let scr = screen(app);
    // Another tooltip within 800 ms of the last shows at once.
    let warm = now - app.tip.last_shown < (motion::TOOLTIP_WARM / 1000.0) as f64;
    if let Some(card) = &app.tip.card {
        let wait = 0.8;
        let t = now - card.since;
        if t >= wait {
            let k = OUT.at(((t - wait) as f32 * 1000.0 / motion::TOOLTIP_ENTER).min(1.0), 0.12);
            let (cw, ch) = (288.0, 4.0 + 160.0 + 52.0);
            let side = card.rect.height() <= 30.0 && card.rect.width() > 120.0 && card.rect.left() < scr.width() * 0.4 && card.rect.top() > 60.0;
            let pos = if side { Pos2::new(card.rect.right() + 10.0, card.rect.top() - 4.0) } else { Pos2::new(card.rect.left(), card.rect.bottom() + 8.0) };
            let r = place(scr, pos.x, pos.y, cw, ch, card.rect.top() - 8.0);
            let (title, host) = (card.text.clone(), card.keys.clone().unwrap_or_default());
            let fav = app.tabs.iter().find(|x| x.title == title).map(|x| x.fav).unwrap_or(app.c(C::raised));
            let url = app.tabs.iter().find(|x| x.title == title).map(|x| x.url.clone()).unwrap_or_default();
            let shot = if url.starts_with("http") { app.preview(ctx, &url) } else { None };
            app.cover(r, 12.0);
            egui::Area::new(Id::new("tab_card")).order(Order::Tooltip).fixed_pos(r.min).interactable(false).show(ctx, |ui| {
                let p = ui.painter();
                draw::shadow(p, r, draw::cr(radius::XL), &draw::sh_raised(), k);
                p.rect_filled(r, draw::cr(radius::XL), fade(app.c(C::elevated), k));
                p.rect_stroke(r, draw::cr(radius::XL), Stroke::new(1.0, fade(app.c(C::line), k)), StrokeKind::Inside);
                let pic = Rect::from_min_size(r.min + Vec2::splat(4.0), Vec2::new(cw - 8.0, 160.0));
                p.rect_filled(pic, draw::cr(radius::MD), fade(lerp_color(app.c(C::page), fav, 0.18), k));
                if let Some(t) = &shot {
                    // The page's last picture, its top at the card's shape.
                    let (ta, ra) = (t.size_vec2().x / t.size_vec2().y.max(1.0), pic.width() / pic.height());
                    let (uw, uh) = if ta > ra { (ra / ta, 1.0) } else { (1.0, ta / ra) };
                    let uv = Rect::from_min_size(Pos2::new((1.0 - uw) / 2.0, 0.0), Vec2::new(uw, uh));
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(t)).uv(uv).corner_radius(draw::cr(radius::MD)).tint(fade(Color32::WHITE, k)).paint_at(ui, pic);
                } else {
                    // No picture yet (never shown, or private): blocks stand in.
                    for (i, wf) in [0.6f32, 0.85, 0.75, 0.5].iter().enumerate() {
                        let lr = Rect::from_min_size(pic.min + Vec2::new(14.0, 18.0 + i as f32 * 22.0), Vec2::new((pic.width() - 28.0) * wf, 10.0));
                        p.rect_filled(lr, draw::cr(3), fade(lerp_color(app.c(C::raised), fav, 0.25), k));
                    }
                }
                text(ui, p, Pos2::new(r.left() + 12.0, pic.bottom() + 16.0), Align2::LEFT_CENTER, &title, ty::BODY, W::Medium, fade(app.c(C::text), k), Some(cw - 24.0));
                text(ui, p, Pos2::new(r.left() + 12.0, pic.bottom() + 34.0), Align2::LEFT_CENTER, &host, ty::SMALL, W::Regular, fade(app.c(C::text_tertiary), k), Some(cw - 24.0));
            });
            app.a.busy |= k < 1.0;
            return;
        }
    }
    let Some(tip) = &app.tip.cur else { return };
    let delay = if warm { 0.0 } else { motion::TOOLTIP_DELAY / 1000.0 };
    let t = (now - tip.since) as f32;
    if t < delay {
        return;
    }
    let k = OUT.at(((t - delay) * 1000.0 / motion::TOOLTIP_ENTER).min(1.0), 0.12);
    app.a.busy |= k < 1.0;
    let ctx_ui_w = |s: &str, size: f32| ctx.fonts_mut(|f| f.layout_no_wrap(crate::l10n::t(s).to_string(), draw::font(size, W::Regular), Color32::WHITE).size().x);
    let tw = ctx_ui_w(&tip.text, ty::SMALL);
    let kw = tip.keys.as_ref().map(|k| ctx_ui_w(k, ty::KEYS) + 8.0).unwrap_or(0.0);
    let w = tw + kw + 16.0;
    let h = size::TOOLTIP;
    let below = tip.rect.bottom() + 6.0;
    let r = place(scr, tip.rect.center().x - w / 2.0, below, w, h, tip.rect.top() - 6.0);
    let lift = (1.0 - k) * if r.top() < tip.rect.top() { 3.0 } else { -3.0 };
    let r = r.translate(Vec2::new(0.0, lift));
    let (label, keys) = (tip.text.clone(), tip.keys.clone());
    app.cover(r, 6.0);
    egui::Area::new(Id::new("tooltip")).order(Order::Tooltip).fixed_pos(r.min).interactable(false).show(ctx, |ui| {
        let p = ui.painter();
        p.rect_filled(r, draw::cr(radius::SM), fade(app.c(C::ink), k));
        let lr = text(ui, p, Pos2::new(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, &label, ty::SMALL, W::Regular, fade(app.c(C::on_ink), k), None);
        if let Some(kk) = keys {
            text(ui, p, Pos2::new(lr.right() + 8.0, r.center().y), Align2::LEFT_CENTER, &kk, ty::KEYS, W::Regular, fade(app.c(C::on_ink), 0.6 * k), None);
        }
    });
}

// ---------------------------------------------------------------- dialogs (kit/dialog)

#[derive(Clone, PartialEq)]
pub enum DKind {
    Quit(usize),
    NewSpace,
    /// A site asks for a device or a power: ticket, host, what in words.
    Permission(u64, String, String),
    /// Settings › Spaces › Edit space, by the space's index.
    EditSpace(usize),
    /// The sidebar's Archive, with how many tabs it puts away.
    Archive(usize),
    /// A new folder on the bookmarks bar, with the bookmark (its address) to put in it, if any.
    NewFolder(Option<String>),
    /// A bookmarks bar folder's new name, by its old one.
    RenameFolder(String),
    /// A bookmark's name, by its address.
    RenameBookmark(String),
    /// Send feedback: its kind is in `search`, the message in `field`.
    Feedback,
    /// Settings › Saved passwords › Add: the site in `field`, the username in `search`, the password in `pass`.
    AddPassword,
}

pub struct Dialog {
    pub kind: DKind,
    pub opened: f64,
    pub closing: Option<f64>,
    pub dont_ask: bool,
    pub field: String,
    /// The space editor's icon search.
    pub search: String,
    pub pass: String,
}

impl Dialog {
    fn of(kind: DKind, now: f64, field: String) -> Dialog { Dialog { kind, opened: now, closing: None, dont_ask: false, field, search: String::new(), pass: String::new() } }
    pub fn add_password(now: f64) -> Dialog { Dialog::of(DKind::AddPassword, now, String::new()) }
    pub fn archive(now: f64, tabs: usize) -> Dialog { Dialog::of(DKind::Archive(tabs), now, String::new()) }
    pub fn quit(now: f64, tabs: usize) -> Dialog { Dialog::of(DKind::Quit(tabs), now, String::new()) }
    pub fn permission(now: f64, ticket: u64, host: String, what: String) -> Dialog { Dialog::of(DKind::Permission(ticket, host, what), now, String::new()) }
    pub fn new_space(now: f64, n: usize) -> Dialog { Dialog::of(DKind::NewSpace, now, crate::l10n::f("Space {}", &[&n])) }
    pub fn edit_space(now: f64, i: usize, name: &str) -> Dialog { Dialog::of(DKind::EditSpace(i), now, name.to_string()) }
    pub fn new_folder(now: f64, url: Option<String>) -> Dialog { Dialog::of(DKind::NewFolder(url), now, crate::l10n::t("New folder").to_string()) }
    pub fn rename_folder(now: f64, name: &str) -> Dialog { Dialog::of(DKind::RenameFolder(name.to_string()), now, name.to_string()) }
    pub fn rename_bookmark(now: f64, url: &str, title: &str) -> Dialog { Dialog::of(DKind::RenameBookmark(url.to_string()), now, title.to_string()) }
    pub fn feedback(now: f64) -> Dialog { Dialog { search: "bug".into(), ..Dialog::of(DKind::Feedback, now, String::new()) } }
}

// kit/dialog.luau: rise 10, grow from 96 %, critically damped over 300 ms; leave sinking 8 over 240 ms.
const D_ENTER: f32 = 300.0;
const D_EXIT: f32 = 240.0;

fn draw_dialog(app: &mut App, ctx: &egui::Context) {
    let Some(d) = &app.dialog else { return };
    let now = app.a.now;
    let kind = d.kind.clone();
    let (opened, closing) = (d.opened, d.closing);
    let enter = ((now - opened) as f32 * 1000.0 / (D_ENTER * app.a.scale)).clamp(0.0, 1.0);
    let exit = closing.map(|c| ((now - c) as f32 * 1000.0 / (D_EXIT * app.a.scale)).clamp(0.0, 1.0));
    if exit == Some(1.0) {
        app.dialog = None;
        return;
    }
    app.live(ctx, enter < 1.0 || exit.is_some(), 0);
    let spring = Ease::Spring { bounce: 0.0 }.at(enter, 0.3);
    let (alpha, dy, k) = match exit {
        Some(e) => {
            let q = EXIT.at(e, 0.24);
            (1.0 - q, 8.0 * q, 1.0 - 0.04 * q)
        }
        None => (OUT.at((enter * D_ENTER / motion::BASE).min(1.0), 0.14), 10.0 * (1.0 - spring), 0.96 + 0.04 * spring),
    };
    let scr = screen(app);
    // The scrim: only an ask about the app itself takes the whole window; it fades with the card.
    // A click on the scrim, outside the card, closes the dialog as Esc does.
    // A layer under the cards: in the same one, a click on it once brought it over them (dimmed, and every click closing).
    let outside = egui::Area::new(Id::new("dialog_scrim")).order(Order::Middle).fixed_pos(Pos2::ZERO).show(ctx, |ui| {
        ui.painter().rect_filled(scr, 0.0, fade(app.c(C::scrim), alpha));
        ui.allocate_rect(scr, Sense::click()).clicked()
    }).inner;
    if outside && closing.is_none() {
        app.push(Act::CloseDialog);
    }
    if let DKind::EditSpace(i) = kind {
        return space_editor(app, ctx, i, alpha, dy, k, enter < 1.0 && closing.is_none());
    }
    if let DKind::Feedback = kind {
        return feedback_dialog(app, ctx, alpha, dy, k, enter < 1.0 && closing.is_none(), closing.is_some());
    }
    let w = 360.0;
    let title = match &kind {
        DKind::Quit(_) => "Quit the browser?".to_string(),
        DKind::NewSpace => "New space".to_string(),
        DKind::NewFolder(_) => "New folder".to_string(),
        DKind::RenameFolder(_) => "Rename folder".to_string(),
        DKind::RenameBookmark(_) => "Rename bookmark".to_string(),
        DKind::AddPassword => "Add a password".to_string(),
        DKind::Permission(_, host, _) => crate::l10n::f("{} wants to", &[host]),
        DKind::EditSpace(_) | DKind::Feedback => String::new(),
        DKind::Archive(n) => if *n == 1 { crate::l10n::f("Archive 1 tab?", &[]) } else { crate::l10n::f("Archive {} tabs?", &[n]) },
    };
    let detail = match &kind {
        DKind::Quit(n) => crate::l10n::f("Every window and tab will close. {} tabs are open.", &[n]),
        DKind::NewSpace => "Spaces keep their own tabs, pins and look.".into(),
        DKind::NewFolder(_) => "It goes on the bookmarks bar; its bookmarks open from it.".into(),
        DKind::RenameFolder(_) => "Its bookmarks stay in it.".into(),
        DKind::RenameBookmark(_) => "Leave it empty to show only its icon on the bar.".into(),
        DKind::AddPassword => "Perseus fills it when you sign in on the site. It's kept on this computer, sealed to your Windows account.".into(),
        DKind::Permission(_, _, what) => crate::l10n::f("{}. You can change this later in the site's controls.", &[&crate::l10n::t(what)]),
        DKind::EditSpace(_) | DKind::Feedback => String::new(),
        DKind::Archive(_) => "Every tab below the line closes. They wait in Archived tabs, in the sidebar's menu, to open again.".into(),
    };
    let named = matches!(kind, DKind::NewSpace | DKind::NewFolder(_) | DKind::RenameFolder(_) | DKind::RenameBookmark(_) | DKind::AddPassword);
    let fields = if matches!(kind, DKind::AddPassword) { 3.0 } else { 1.0 };
    let field_h = if named { (34.0 + 12.0) * fields } else { 0.0 };
    let dh = ctx.fonts_mut(|f| {
        let mut job = egui::text::LayoutJob::single_section(crate::l10n::t(&detail).to_string(), egui::TextFormat::simple(draw::font(ty::BODY, W::Regular), Color32::WHITE));
        job.wrap.max_width = w - 16.0 - 42.0 - 16.0;
        f.layout_job(job).size().y
    });
    let head_h = (21.0 + dh).max(32.0);
    let h = 16.0 + head_h + 16.0 + field_h + 32.0 + 12.0;
    let base = Rect::from_center_size(scr.center() - Vec2::new(0.0, 40.0), Vec2::new(w, h));
    // From its foot: scale about the bottom centre.
    let r = Rect::from_min_max(Pos2::new(base.center().x - w * k / 2.0, base.bottom() - h * k), Pos2::new(base.center().x + w * k / 2.0, base.bottom())).translate(Vec2::new(0.0, dy));
    let mut act: Option<&str> = None;
    let mut dont_ask = app.dialog.as_ref().map(|d| d.dont_ask).unwrap_or(false);
    let mut field = app.dialog.as_ref().map(|d| d.field.clone()).unwrap_or_default();
    let mut user = app.dialog.as_ref().map(|d| d.search.clone()).unwrap_or_default();
    let mut pass = app.dialog.as_ref().map(|d| d.pass.clone()).unwrap_or_default();
    egui::Area::new(Id::new("dialog_card")).order(Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
        let p = ui.painter().clone();
        draw::shadow(&p, r, draw::cr(18), &draw::sh_toast(app.light), alpha);
        p.rect_filled(r, draw::cr(18), fade(app.c(C::toast_card), alpha));
        ui.allocate_rect(r, Sense::click());
        // Head: the lead (32, r 8, the wash), the title and its detail.
        let lead = Rect::from_min_size(r.min + Vec2::new(16.0, 16.0), Vec2::splat(32.0));
        p.rect_filled(lead, draw::cr(8), fade(app.c(C::dialog_wash), alpha));
        icon(ui, match kind { DKind::AddPassword => "key-round", DKind::NewSpace => "layout-grid", DKind::NewFolder(_) | DKind::RenameFolder(_) => "folder", DKind::RenameBookmark(_) => "bookmark", DKind::Permission(..) => "shield", DKind::Archive(_) => "archive", _ => "globe" }, lead.center(), 16.0, fade(app.c(C::text_secondary), alpha));
        let tx = lead.right() + 10.0;
        text(ui, &p, Pos2::new(tx, lead.top() + 1.0), Align2::LEFT_TOP, &title, ty::FIELD, W::Medium, fade(app.c(C::text), alpha), Some(r.right() - 16.0 - tx));
        draw::para(ui, &p, Pos2::new(tx, lead.top() + 21.0), &detail, ty::BODY, fade(app.c(C::text_secondary), alpha), r.right() - 16.0 - tx);
        let mut y = r.top() + 16.0 + head_h + 12.0;
        if named {
            let adding = matches!(kind, DKind::AddPassword);
            let hints: &[&str] = if adding { &["Site, like example.com", "Username or email", "Password"] } else { &[""] };
            let mut values = [&mut field, &mut user, &mut pass];
            for (n, hint) in hints.iter().enumerate() {
                let fr = Rect::from_min_size(Pos2::new(r.left() + 12.0, y), Vec2::new(w * k - 24.0, 34.0));
                p.rect_filled(fr, draw::cr(12), fade(app.c(C::dialog_field), alpha));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(fr.shrink2(Vec2::new(12.0, 8.0))));
                let mut te = egui::TextEdit::singleline(&mut *values[n]).frame(false).font(draw::font(ty::FIELD, W::Regular)).text_color(app.c(C::text)).desired_width(fr.width() - 24.0).password(adding && n == 2);
                if !hint.is_empty() {
                    te = te.hint_text(egui::RichText::new(crate::l10n::t(hint)).color(app.c(C::text_muted)));
                }
                let resp = child.add(te);
                if n == 0 && enter < 1.0 && closing.is_none() {
                    resp.request_focus();
                }
                y += 34.0 + 12.0;
            }
        }
        // Foot: the option at its start, the answers as r 14 pills at its end.
        let fy = y + 16.0;
        if let DKind::Quit(_) = kind {
            let br = Rect::from_center_size(Pos2::new(r.left() + 12.0 + 8.0 + 4.0, fy), Vec2::splat(16.0));
            let (res, _) = app.hot(ui, br.expand(4.0).union(Rect::from_min_size(br.min, Vec2::new(110.0, 16.0))), "dlg_opt", Sense::click());
            let on = app.a.to("dlg_opt_on", if dont_ask { 1.0 } else { 0.0 }, 60.0, OUT);
            p.rect_filled(br, draw::cr(5), fade(lerp_color(app.c(C::dialog_wash_hover), app.c(C::ink), on), alpha));
            if on > 0.01 {
                icon(ui, "check", br.center(), 12.0 * (0.5 + 0.5 * on), fade(app.c(C::on_ink), alpha * on));
            }
            text(ui, &p, Pos2::new(br.right() + 8.0, fy), Align2::LEFT_CENTER, "Don't ask again", ty::BODY, W::Regular, fade(app.c(C::text_secondary), alpha), None);
            if res.clicked() {
                dont_ask = !dont_ask;
            }
        }
        let primary = match kind { DKind::AddPassword => "Save", DKind::NewSpace | DKind::NewFolder(_) => "Create", DKind::RenameFolder(_) | DKind::RenameBookmark(_) => "Rename", DKind::Permission(..) => "Allow", DKind::Archive(_) => "Archive", _ => "Quit" };
        let cancel = if matches!(kind, DKind::Permission(..)) { "Block" } else { "Cancel" };
        let pw = draw::text_w(ui, primary, ty::BODY, W::Medium) + 28.0 + 16.0;
        let cw = draw::text_w(ui, cancel, ty::BODY, W::Medium) + 28.0;
        let pr = Rect::from_min_size(Pos2::new(r.right() - 12.0 - pw, fy - 16.0), Vec2::new(pw, 32.0));
        let cr_ = Rect::from_min_size(Pos2::new(pr.left() - 6.0 - cw, fy - 16.0), Vec2::new(cw, 32.0));
        let (cres, ch) = app.hot(ui, cr_, "dlg_cancel", Sense::click());
        let ck = app.a.to("dlg_cancel_p", if cres.is_pointer_button_down_on() { 0.97 } else { 1.0 }, 120.0, OUT);
        p.rect_filled(draw::scale(cr_, ck), draw::cr(14), fade(lerp_color(app.c(C::dialog_wash), app.c(C::dialog_wash_hover), ch), alpha));
        text(ui, &p, cr_.center(), Align2::CENTER_CENTER, cancel, ty::BODY, W::Medium, fade(app.c(C::text), alpha), None);
        let (pres, ph) = app.hot(ui, pr, "dlg_ok", Sense::click());
        let pk = app.a.to("dlg_ok_p", if pres.is_pointer_button_down_on() { 0.97 } else { 1.0 }, 120.0, OUT);
        p.rect_filled(draw::scale(pr, pk), draw::cr(14), fade(lerp_color(app.c(C::ink), app.c(C::ink_hover), ph), alpha));
        let lr = text(ui, &p, Pos2::new(pr.left() + 14.0, fy), Align2::LEFT_CENTER, primary, ty::BODY, W::Medium, fade(app.c(C::on_ink), alpha), None);
        text(ui, &p, Pos2::new(lr.right() + 6.0, fy), Align2::LEFT_CENTER, "↵", ty::KEYS, W::Regular, fade(app.c(C::on_ink), alpha * 0.6), None);
        if cres.clicked() {
            act = Some("cancel");
        }
        if pres.clicked() {
            act = Some("ok");
        }
    });
    if closing.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        act = Some("ok");
    }
    if let Some(d) = &mut app.dialog {
        d.dont_ask = dont_ask;
        d.field = field.clone();
        d.search = user.clone();
        d.pass = pass.clone();
    }
    match act {
        Some("ok") => {
            match kind {
                DKind::Quit(_) => {
                    if dont_ask {
                        app.set.insert("confirm_quit", "0".into());
                    }
                    app.push(Act::Quit);
                }
                DKind::NewSpace => {
                    let name = if field.trim().is_empty() { "New space".to_string() } else { field.trim().to_string() };
                    let color = app.spaces.len() % crate::theme::SPACE_COLORS.len();
                    app.spaces.push(crate::Space { name, icon: "sparkle", color });
                    app.save_spaces();
                    app.push(Act::SwitchSpace(app.spaces.len() - 1));
                    app.push(Act::NewTab);
                }
                DKind::Permission(ticket, ..) => crate::web::answer_permission(ticket, true),
                DKind::EditSpace(_) | DKind::Feedback => {}
                DKind::Archive(_) => app.push(Act::ArchiveTabs),
                DKind::NewFolder(url) => {
                    if !field.trim().is_empty() {
                        app.push(Act::Folder { op: "new", name: field.trim().to_string(), url });
                    }
                }
                DKind::RenameBookmark(url) => app.push(Act::RenameBookmark(url, field.trim().to_string())),
                DKind::AddPassword => app.push(Act::AddLogin(field.clone(), user.clone(), pass.clone())),
                DKind::RenameFolder(old) => {
                    if !field.trim().is_empty() {
                        app.push(Act::Folder { op: "rename", name: old, url: Some(field.trim().to_string()) });
                    }
                }
            }
            app.push(Act::CloseDialog);
        }
        Some(_) => app.push(Act::CloseDialog),
        None => {}
    }
}

/// Send feedback (features/feedback): the title and its ×, the kind (Bug, Idea, Other), what happened, a bug's note on
/// what it carries, and the foot: Ctrl+↵ sends, and Send. Sending opens the issue on GitHub in a new tab.
fn feedback_dialog(app: &mut App, ctx: &egui::Context, alpha: f32, dy: f32, k: f32, focus: bool, closing: bool) {
    const FW: f32 = 560.0;
    let kind = app.dialog.as_ref().map(|d| d.search.clone()).unwrap_or_default();
    let mut message = app.dialog.as_ref().map(|d| d.field.clone()).unwrap_or_default();
    let scr = screen(app);
    let bug = kind == "bug";
    let note = "Bug reports also include this device's details (processor, memory, Windows) and the browser's version. It opens as an issue on GitHub, ready to send.";
    let note_short = "It opens as an issue on GitHub, ready to send.";
    let note = if bug { note } else { note_short };
    let note_h = wrapped_h(ctx, note, ty::LABEL, FW - 40.0);
    let box_h = 220.0;
    let h = 20.0 + 24.0 + 16.0 + 30.0 + 12.0 + box_h + 12.0 + note_h + 16.0 + 32.0 + 20.0;
    let base = Rect::from_center_size(scr.center() - Vec2::new(0.0, 20.0), Vec2::new(FW, h));
    let r = Rect::from_min_max(Pos2::new(base.center().x - FW * k / 2.0, base.bottom() - h * k), Pos2::new(base.center().x + FW * k / 2.0, base.bottom())).translate(Vec2::new(0.0, dy));
    let mut send = false;
    let mut close = false;
    let mut pick: Option<&'static str> = None;
    egui::Area::new(Id::new("feedback_card")).order(Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
        let p = ui.painter().clone();
        draw::shadow(&p, r, draw::cr(18), &draw::sh_toast(app.light), alpha);
        p.rect_filled(r, draw::cr(18), fade(app.c(C::toast_card), alpha));
        ui.allocate_rect(r, Sense::click());
        let x0 = r.left() + 20.0;
        let iw = r.width() - 40.0;
        // Title and ×.
        let ty0 = r.top() + 20.0;
        text(ui, &p, Pos2::new(x0, ty0 + 12.0), Align2::LEFT_CENTER, "Send feedback", ty::FIELD, W::Semi, fade(app.c(C::text), alpha), None);
        let xr = Rect::from_center_size(Pos2::new(r.right() - 20.0 - 12.0, ty0 + 12.0), Vec2::splat(24.0));
        if app.icon_button(ui, xr, "feedback_close", "x", 13.0, "Close", None, true) {
            close = true;
        }
        // The kind: three segments on the wash.
        let seg = Rect::from_min_size(Pos2::new(x0, ty0 + 24.0 + 16.0), Vec2::new(iw, 30.0));
        p.rect_filled(seg, draw::cr(9), fade(app.c(C::dialog_field), alpha));
        let sw = (seg.width() - 4.0 - 4.0) / 3.0;
        for (i, (id, label, ic)) in crate::feedback::KINDS.iter().enumerate() {
            let sr = Rect::from_min_size(Pos2::new(seg.left() + 2.0 + i as f32 * (sw + 2.0), seg.top() + 2.0), Vec2::new(sw, 26.0));
            let on = kind == *id;
            let (res, hv) = app.hot(ui, sr, &format!("feedback_kind_{id}"), Sense::click());
            let fill = if on { app.c(C::dialog_wash_hover) } else { fade(app.c(C::dialog_wash), hv) };
            p.rect_filled(sr, draw::cr(7), fade(fill, alpha));
            let ink = if on { app.c(C::text) } else { app.c(C::text_secondary) };
            let tw = draw::text_w(ui, label, ty::BODY, W::Medium);
            let cx = sr.center().x - (tw + 18.0) / 2.0;
            icon(ui, ic, Pos2::new(cx + 6.0, sr.center().y), 13.0, fade(ink, alpha));
            text(ui, &p, Pos2::new(cx + 18.0, sr.center().y), Align2::LEFT_CENTER, label, ty::BODY, W::Medium, fade(ink, alpha), None);
            if res.clicked() {
                pick = Some(id);
            }
        }
        // What happened.
        let br = Rect::from_min_size(Pos2::new(x0, seg.bottom() + 12.0), Vec2::new(iw, box_h));
        p.rect_filled(br, draw::cr(10), fade(app.c(C::dialog_field), alpha));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(br.shrink2(Vec2::new(12.0, 10.0))));
        let hint = egui::RichText::new(crate::l10n::t(crate::feedback::placeholder(&kind))).color(app.c(C::text_muted));
        let te = egui::TextEdit::multiline(&mut message).frame(false).hint_text(hint).font(draw::font(ty::FIELD, W::Regular)).text_color(app.c(C::text)).desired_width(br.width() - 24.0).desired_rows(9);
        let resp = egui::ScrollArea::vertical().max_height(box_h - 20.0).show(&mut child, |ui| ui.add(te)).inner;
        if focus {
            resp.request_focus();
        }
        // What it carries, and where it goes.
        let ny = br.bottom() + 12.0;
        draw::para(ui, &p, Pos2::new(x0 + 2.0, ny), note, ty::LABEL, fade(app.c(C::text_tertiary), alpha), iw - 4.0);
        // Foot: the hint, and Send.
        let fy = ny + note_h + 16.0 + 16.0;
        let kr = Rect::from_min_size(Pos2::new(x0, fy - 10.0), Vec2::new(draw::text_w(ui, "Ctrl ↵", ty::KEYS, W::Regular) + 12.0, 20.0));
        p.rect_stroke(kr, draw::cr(5), Stroke::new(1.0, fade(app.c(C::line_strong), alpha)), StrokeKind::Inside);
        text(ui, &p, kr.center(), Align2::CENTER_CENTER, "Ctrl ↵", ty::KEYS, W::Regular, fade(app.c(C::text_secondary), alpha), None);
        text(ui, &p, Pos2::new(kr.right() + 8.0, fy), Align2::LEFT_CENTER, "send", ty::LABEL, W::Regular, fade(app.c(C::text_tertiary), alpha), None);
        let ready = !message.trim().is_empty();
        let sw = pill_w(ui, "Send", false);
        let sr = Rect::from_min_size(Pos2::new(r.right() - 20.0 - sw, fy - 16.0), Vec2::new(sw, 32.0));
        if kit_pill(app, ui, sr, "feedback_send", "Send", true, false, alpha * if ready { 1.0 } else { 0.45 }) && ready {
            send = true;
        }
        if ready && resp.has_focus() && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter)) {
            send = true;
        }
    });
    if closing {
        return;
    }
    if let Some(d) = &mut app.dialog {
        d.field = message.clone();
        if let Some(kd) = pick {
            d.search = kd.into();
        }
    }
    if send {
        let details = if kind == "bug" { crate::feedback::details() } else { String::new() };
        app.push(Act::OpenTab(crate::feedback::issue_url(&kind, &message, &details)));
        app.push(Act::Toast("Thanks — send it from the GitHub page that opened".into()));
        if let Some(d) = &mut app.dialog {
            d.field.clear();
        }
        app.push(Act::CloseDialog);
    } else if close {
        app.push(Act::CloseDialog);
    }
}

/// How tall `s` wraps at `width`.
fn wrapped_h(ctx: &egui::Context, s: &str, size: f32, width: f32) -> f32 {
    ctx.fonts_mut(|f| {
        let mut job = egui::text::LayoutJob::single_section(crate::l10n::t(s).to_string(), egui::TextFormat::simple(draw::font(size, W::Regular), Color32::WHITE));
        job.wrap.max_width = width;
        f.layout_job(job).size().y
    })
}

/// The dialog kit's answer: a 32-high r 14 pill, the wash or (primary) the ink, ↵ after a primary label that Enter takes.
fn kit_pill(app: &mut App, ui: &egui::Ui, r: Rect, key: &str, label: &str, primary: bool, enter: bool, alpha: f32) -> bool {
    let p = ui.painter().clone();
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let k = app.a.to(&format!("{key}_p"), if res.is_pointer_button_down_on() { 0.97 } else { 1.0 }, 120.0, OUT);
    let (bg, ink) = if primary { (lerp_color(app.c(C::ink), app.c(C::ink_hover), h), app.c(C::on_ink)) } else { (lerp_color(app.c(C::dialog_wash), app.c(C::dialog_wash_hover), h), app.c(C::text)) };
    p.rect_filled(draw::scale(r, k), draw::cr(14), fade(bg, alpha));
    if enter {
        let lr = text(ui, &p, Pos2::new(r.left() + 14.0, r.center().y), Align2::LEFT_CENTER, label, ty::BODY, W::Medium, fade(ink, alpha), None);
        text(ui, &p, Pos2::new(lr.right() + 6.0, r.center().y), Align2::LEFT_CENTER, "↵", ty::KEYS, W::Regular, fade(ink, alpha * 0.6), None);
    } else {
        text(ui, &p, r.center(), Align2::CENTER_CENTER, label, ty::BODY, W::Medium, fade(ink, alpha), None);
    }
    res.clicked()
}

fn pill_w(ui: &egui::Ui, label: &str, enter: bool) -> f32 { draw::text_w(ui, label, ty::BODY, W::Medium) + 28.0 + if enter { 16.0 } else { 0.0 } }

/// Adding from the Chrome Web Store (features/navbar/extensions.luau): the dialog kit's card hanging from the top of
/// the page, under the address, as Chrome's does. Downloading, the bar fills and Hide leaves it to finish unseen; then
/// "Add …?" with what it can do; added, the bar full, Pin to toolbar and Done; failed, why, and Close.
fn draw_install(app: &mut App, ctx: &egui::Context) {
    const W_: f32 = 400.0;
    let Some(inst) = &app.install else { return };
    let p = inst.job.lock().unwrap().clone();
    let (opened, closing, pin, seen, hidden) = (inst.opened, inst.closing, inst.pin, inst.seen, inst.hidden);
    // A question or the end brings a hidden card back.
    if p.stage != seen {
        let i = app.install.as_mut().unwrap();
        (i.seen, i.hidden) = (p.stage, false);
        if p.stage != ext::Stage::Downloading {
            i.opened = app.a.now;
        }
        return draw_install(app, ctx);
    }
    if hidden {
        return;
    }
    let now = app.a.now;
    let enter = ((now - opened) as f32 * 1000.0 / (D_ENTER * app.a.scale)).clamp(0.0, 1.0);
    let exit = closing.map(|c| ((now - c) as f32 * 1000.0 / (D_EXIT * app.a.scale)).clamp(0.0, 1.0));
    if exit == Some(1.0) {
        app.install = None;
        return;
    }
    app.live(ctx, enter < 1.0 || exit.is_some(), 250);
    let spring = Ease::Spring { bounce: 0.0 }.at(enter, 0.3);
    let (alpha, dy, k) = match exit {
        Some(e) => {
            let q = EXIT.at(e, 0.24);
            (1.0 - q, -8.0 * q, 1.0 - 0.04 * q)
        }
        None => (OUT.at((enter * D_ENTER / motion::BASE).min(1.0), 0.14), -10.0 * (1.0 - spring), 0.96 + 0.04 * spring),
    };
    let name = if p.name.is_empty() { "the extension".to_string() } else { p.name.clone() };
    let mb = |n: u64| format!("{:.1} MB", n as f64 / 1e6);
    let (title, detail) = match p.stage {
        ext::Stage::Downloading => (crate::l10n::f("Adding “{}”", &[&name]), "Downloading from the Chrome Web Store.".to_string()),
        ext::Stage::Asking => (crate::l10n::f("Add “{}”?", &[&name]), String::new()),
        ext::Stage::Installed => (crate::l10n::f("“{}” is added", &[&name]), if crate::pipe::ready() { "It's on. Manage it any time from Extensions in the toolbar." } else { "Restart Perseus to turn it on. Manage it any time from Extensions in the toolbar." }.to_string()),
        ext::Stage::Failed => (crate::l10n::f("Couldn't add “{}”", &[&name]), if p.error.is_empty() { "Something went wrong.".to_string() } else { p.error.clone() }),
    };
    // The question's lines: the lead-in, each ability, then the sites (three and "and N more").
    let mut lines: Vec<(bool, String)> = vec![];
    if p.stage == ext::Stage::Asking {
        let mut items: Vec<String> = p.abilities.clone();
        if !p.sites.is_empty() && p.abilities.is_empty() {
            items.push("Read and change your data on these sites".into());
        }
        lines.push((false, if items.is_empty() && p.sites.is_empty() { "It asks for no special access.".into() } else { "It can:".into() }));
        lines.extend(items.into_iter().map(|s| (true, s)));
        let shown = if p.sites.len() <= 4 { p.sites.len() } else { 3 };
        lines.extend(p.sites.iter().take(shown).map(|s| (false, format!("    {s}"))));
        if p.sites.len() > shown {
            lines.push((false, crate::l10n::f("    and {} more", &[&(p.sites.len() - shown)])));
        }
    }
    let text_w = W_ - 16.0 - 42.0 - 16.0;
    let dh = if detail.is_empty() { 0.0 } else { wrapped_h(ctx, &detail, ty::BODY, text_w) };
    let head_h = (21.0 + dh).max(32.0);
    let line_hs: Vec<f32> = lines.iter().map(|(b, s)| wrapped_h(ctx, s, ty::LABEL, W_ - 40.0 - if *b { 12.0 } else { 0.0 })).collect();
    let body_h = if lines.is_empty() { 0.0 } else { 12.0 + line_hs.iter().sum::<f32>() + 6.0 * (lines.len() - 1) as f32 };
    let bar_h = if matches!(p.stage, ext::Stage::Downloading | ext::Stage::Installed) { 16.0 + 4.0 } else { 0.0 };
    let h_goal = 16.0 + head_h + body_h + bar_h + 16.0 + 32.0 + 12.0;
    let h = app.a.to("install_h", h_goal, motion::BASE, OUT);
    // Under the address: the page's top left, in its card.
    let page = app.page_rects.iter().find(|r| r.0 == app.active).map(|r| r.1).unwrap_or_else(|| screen(app).shrink2(Vec2::new(12.0, 48.0)));
    let base = Rect::from_min_size(Pos2::new(page.left() + 12.0, page.top() + 10.0), Vec2::new(W_, h));
    let r = Rect::from_min_max(base.min, Pos2::new(base.left() + W_ * k, base.top() + h * k)).translate(Vec2::new(0.0, dy));
    app.cover(r, 18.0);
    let mut act: Option<Act> = None;
    let mut pin_now = pin;
    egui::Area::new(Id::new("install_card")).order(Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
        let pt = ui.painter().clone();
        draw::shadow(&pt, r, draw::cr(18), &draw::sh_toast(app.light), alpha);
        pt.rect_filled(r, draw::cr(18), fade(app.c(C::toast_card), alpha));
        ui.allocate_rect(r, Sense::click());
        let lead = Rect::from_min_size(r.min + Vec2::new(16.0, 16.0), Vec2::splat(32.0));
        pt.rect_filled(lead, draw::cr(8), fade(app.c(C::dialog_wash), alpha));
        icon(ui, "puzzle", lead.center(), 16.0, fade(app.c(C::text_secondary), alpha));
        let tx = lead.right() + 10.0;
        let ty_ = if detail.is_empty() { lead.center().y - 9.0 } else { lead.top() + 1.0 };
        text(ui, &pt, Pos2::new(tx, ty_), Align2::LEFT_TOP, &title, ty::FIELD, W::Medium, fade(app.c(C::text), alpha), Some(r.right() - 16.0 - tx));
        if !detail.is_empty() {
            draw::para(ui, &pt, Pos2::new(tx, lead.top() + 21.0), &detail, ty::BODY, fade(app.c(C::text_secondary), alpha), text_w);
        }
        let mut y = r.top() + 16.0 + head_h;
        if !lines.is_empty() {
            y += 12.0;
            for ((bullet, s), lh) in lines.iter().zip(&line_hs) {
                let x = r.left() + 20.0;
                if *bullet {
                    pt.circle_filled(Pos2::new(x + 2.0, y + 8.0), 2.0, fade(app.c(C::text_muted), alpha));
                }
                draw::para(ui, &pt, Pos2::new(x + if *bullet { 12.0 } else { 0.0 }, y), s, ty::LABEL, fade(app.c(C::text_secondary), alpha), W_ - 40.0);
                y += lh + 6.0;
            }
            y -= 6.0;
        }
        if bar_h > 0.0 {
            y += 16.0;
            let bar = Rect::from_min_size(Pos2::new(r.left() + 20.0, y), Vec2::new(r.width() - 40.0, 4.0));
            let goal = match p.stage {
                ext::Stage::Installed => 1.0,
                _ if p.total > 0 => (p.received as f32 / p.total as f32).clamp(0.0, 1.0),
                // Its size unknown: closer to full with each megabyte in, never there.
                _ => 0.9 * (1.0 - (-(p.received as f32) / 1.5e6).exp()),
            };
            let f = app.a.to("install_bar", goal, motion::BASE, OUT);
            pt.rect_filled(bar, draw::cr(2), fade(app.c(C::dialog_wash), alpha));
            pt.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * f, 4.0)), draw::cr(2), fade(app.c(C::text), alpha));
            y += 4.0;
        }
        // The foot.
        let fy = y + 16.0 + 16.0;
        let right = r.right() - 12.0;
        let pill = |ui: &egui::Ui, x_right: f32, label: &str, enter: bool| Rect::from_min_size(Pos2::new(x_right - pill_w(ui, label, enter), fy - 16.0), Vec2::new(pill_w(ui, label, enter), 32.0));
        match p.stage {
            ext::Stage::Downloading => {
                let said = if p.total > 0 { crate::l10n::f("{} of {}", &[&mb(p.received), &mb(p.total)]) } else if p.received > 0 { mb(p.received) } else { "Starting…".into() };
                text(ui, &pt, Pos2::new(r.left() + 20.0, fy), Align2::LEFT_CENTER, &said, ty::BODY, W::Regular, fade(app.c(C::text_tertiary), alpha), None);
                if kit_pill(app, ui, pill(ui, right, "Hide", false), "inst_hide", "Hide", false, false, alpha) {
                    act = Some(Act::InstallClose);
                }
            }
            ext::Stage::Asking => {
                let add = pill(ui, right, "Add extension", false);
                if kit_pill(app, ui, add, "inst_add", "Add extension", true, false, alpha) {
                    act = Some(Act::InstallAnswer(true));
                }
                if kit_pill(app, ui, pill(ui, add.left() - 6.0, "Cancel", false), "inst_cancel", "Cancel", false, false, alpha) {
                    act = Some(Act::InstallAnswer(false));
                }
            }
            ext::Stage::Installed => {
                let br = Rect::from_center_size(Pos2::new(r.left() + 12.0 + 8.0 + 4.0, fy), Vec2::splat(16.0));
                let (res, _) = app.hot(ui, br.expand(4.0).union(Rect::from_min_size(br.min, Vec2::new(130.0, 16.0))), "inst_pin", Sense::click());
                let on = app.a.to("inst_pin_on", if pin_now { 1.0 } else { 0.0 }, 60.0, OUT);
                pt.rect_filled(br, draw::cr(5), fade(lerp_color(app.c(C::dialog_wash_hover), app.c(C::ink), on), alpha));
                if on > 0.01 {
                    icon(ui, "check", br.center(), 12.0 * (0.5 + 0.5 * on), fade(app.c(C::on_ink), alpha * on));
                }
                text(ui, &pt, Pos2::new(br.right() + 8.0, fy), Align2::LEFT_CENTER, "Pin to toolbar", ty::BODY, W::Regular, fade(app.c(C::text_secondary), alpha), None);
                if res.clicked() {
                    pin_now = !pin_now;
                }
                if kit_pill(app, ui, pill(ui, right, "Done", true), "inst_done", "Done", true, true, alpha) {
                    act = Some(Act::InstallClose);
                }
            }
            ext::Stage::Failed => {
                if kit_pill(app, ui, pill(ui, right, "Close", false), "inst_close", "Close", true, false, alpha) {
                    act = Some(Act::InstallClose);
                }
            }
        }
    });
    if let Some(i) = &mut app.install {
        i.pin = pin_now;
    }
    // Keys while no dialog has them: Esc says no or hides, Enter takes Done.
    if closing.is_none() && app.dialog.is_none() {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            act = Some(if p.stage == ext::Stage::Asking { Act::InstallAnswer(false) } else { Act::InstallClose });
        } else if p.stage != ext::Stage::Downloading && p.stage != ext::Stage::Asking && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            act = Some(Act::InstallClose);
        }
    }
    if let Some(a) = act.filter(|_| closing.is_none()) {
        app.push(a);
    }
}

/// Settings › Spaces › Edit space: the space's tile and name (typed in place), its colour, and its icon from a grid
/// that a search narrows. Every change applies, and is saved, as it's made.
fn space_editor(app: &mut App, ctx: &egui::Context, i: usize, alpha: f32, dy: f32, k: f32, entering: bool) {
    use crate::theme::{hex, SPACE_COLORS, SPACE_ICONS};
    let Some(sp) = app.spaces.get(i) else {
        app.push(Act::CloseDialog);
        return;
    };
    let (icon_now, color_now) = (sp.icon, sp.color);
    let tint = hex(SPACE_COLORS[color_now]);
    let mut name = app.dialog.as_ref().map(|d| d.field.clone()).unwrap_or_default();
    let mut search = app.dialog.as_ref().map(|d| d.search.clone()).unwrap_or_default();
    let q = search.trim().to_lowercase();
    let icons: Vec<&'static str> = SPACE_ICONS.iter().copied().filter(|n| q.is_empty() || n.contains(q.as_str())).collect();
    const COLS: usize = 7;
    const CELL_H: f32 = 46.0;
    let w = 460.0;
    let rows = icons.len().div_ceil(COLS).max(1);
    let h = 20.0 + 40.0 + 24.0 + 18.0 + 12.0 + 28.0 + 16.0 + 1.0 + 16.0 + 18.0 + 12.0 + 36.0 + 12.0 + rows as f32 * CELL_H + 20.0;
    let scr = screen(app);
    let base = Rect::from_center_size(scr.center(), Vec2::new(w, h));
    let r = Rect::from_center_size(base.center() + Vec2::new(0.0, dy), base.size() * k);
    let mut picked_color = None;
    let mut picked_icon = None;
    let mut close = false;
    egui::Area::new(Id::new("dialog_card")).order(Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
        let p = ui.painter().clone();
        draw::shadow(&p, r, draw::cr(18), &draw::sh_toast(app.light), alpha);
        p.rect_filled(r, draw::cr(18), fade(app.c(C::toast_card), alpha));
        ui.allocate_rect(r, Sense::click());
        let (x0, x1) = (r.left() + 20.0, r.right() - 20.0);
        // Head: the tile in the space's colour, the name to type over, the close button.
        let mut y = r.top() + 20.0;
        let tile = Rect::from_min_size(Pos2::new(x0, y), Vec2::splat(40.0));
        p.rect_filled(tile, draw::cr(10), fade(tint.gamma_multiply(0.22), alpha));
        icon(ui, icon_now, tile.center(), 20.0, fade(tint, alpha));
        let xr = Rect::from_center_size(Pos2::new(x1 - 12.0, tile.center().y), Vec2::splat(24.0));
        if app.icon_button(ui, xr, "space_close", "x", 14.0, "Close", Some("Esc"), true) {
            close = true;
        }
        let fr = Rect::from_min_max(Pos2::new(tile.right() + 12.0, tile.top() + 6.0), Pos2::new(xr.left() - 8.0, tile.bottom() - 6.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(fr));
        let te = egui::TextEdit::singleline(&mut name).frame(false).font(draw::font(ty::PAGE_TITLE, W::Medium)).text_color(fade(app.c(C::text), alpha)).desired_width(fr.width()).hint_text(crate::l10n::t("Space name"));
        let res = child.add(te);
        if entering {
            res.request_focus();
        }
        y = tile.bottom() + 24.0;
        // Colour.
        text(ui, &p, Pos2::new(x0, y), Align2::LEFT_TOP, "Colour", ty::LABEL, W::Medium, fade(app.c(C::text_secondary), alpha), None);
        y += 18.0 + 12.0;
        for (ci, c) in SPACE_COLORS.iter().enumerate() {
            let sr = Rect::from_min_size(Pos2::new(x0 + ci as f32 * 40.0, y), Vec2::splat(28.0));
            let (sres, sh) = app.hot(ui, sr, &format!("space_color{ci}"), Sense::click());
            let col = hex(c);
            if ci == color_now {
                p.circle_stroke(sr.center(), 16.0, Stroke::new(1.5, fade(col, alpha)));
            }
            p.circle_filled(sr.center(), 14.0 - 1.0 * (1.0 - sh), fade(col, alpha));
            if ci == color_now {
                icon(ui, "check", sr.center(), 13.0, fade(Color32::from_rgb(0x1A, 0x1A, 0x18), alpha));
            }
            if sres.clicked() {
                picked_color = Some(ci);
            }
        }
        y += 28.0 + 16.0;
        p.rect_filled(Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + 1.0)), 0.0, fade(app.c(C::line), alpha));
        y += 1.0 + 16.0;
        // Icon: a search over the grid.
        text(ui, &p, Pos2::new(x0, y), Align2::LEFT_TOP, "Icon", ty::LABEL, W::Medium, fade(app.c(C::text_secondary), alpha), None);
        y += 18.0 + 12.0;
        let sr = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + 36.0));
        p.rect_filled(sr, draw::cr(10), fade(app.c(C::dialog_field), alpha));
        icon(ui, "search", Pos2::new(sr.left() + 18.0, sr.center().y), 14.0, fade(app.c(C::text_tertiary), alpha));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(sr.left() + 34.0, sr.top() + 9.0), Pos2::new(sr.right() - 12.0, sr.bottom() - 7.0))));
        child.add(egui::TextEdit::singleline(&mut search).frame(false).font(draw::font(ty::BODY, W::Regular)).text_color(fade(app.c(C::text), alpha)).hint_text(crate::l10n::t("Search icons")).desired_width(sr.width() - 46.0));
        y += 36.0 + 12.0;
        let cw = (x1 - x0) / COLS as f32;
        if icons.is_empty() {
            text(ui, &p, Pos2::new(r.center().x, y + CELL_H / 2.0), Align2::CENTER_CENTER, "No icon by that name", ty::BODY, W::Regular, fade(app.c(C::text_muted), alpha), None);
        }
        for (n, ic) in icons.iter().enumerate() {
            let cr_ = Rect::from_min_size(Pos2::new(x0 + (n % COLS) as f32 * cw, y + (n / COLS) as f32 * CELL_H), Vec2::new(cw, CELL_H)).shrink(2.0);
            let (cres, chh) = app.hot(ui, cr_, &format!("space_icon_{ic}"), Sense::click());
            let on = *ic == icon_now;
            let fill = if on { tint.gamma_multiply(0.22) } else { fade(app.c(C::dialog_wash_hover), chh) };
            p.rect_filled(cr_, draw::cr(10), fade(fill, alpha));
            let ink = if on { tint } else { lerp_color(app.c(C::text_secondary), app.c(C::text), chh) };
            icon(ui, ic, cr_.center(), 18.0, fade(ink, alpha));
            app.tip.offer(&format!("space_icon_{ic}"), cr_, &ic.replace('-', " "), None, cres.hovered());
            if cres.clicked() {
                picked_icon = Some(*ic);
            }
        }
    });
    let renamed = !name.trim().is_empty() && name.trim() != app.spaces[i].name;
    if renamed {
        app.spaces[i].name = name.trim().to_string();
    }
    if let Some(c) = picked_color {
        app.spaces[i].color = c;
    }
    if let Some(ic) = picked_icon {
        app.spaces[i].icon = ic;
    }
    if renamed || picked_color.is_some() || picked_icon.is_some() {
        app.save_spaces();
    }
    if let Some(d) = &mut app.dialog {
        d.field = name;
        d.search = search;
    }
    if close || ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        app.push(Act::CloseDialog);
    }
}

// ---------------------------------------------------------------- the omnibox (navbar/omnibox)

pub struct Omni {
    opened: f64,
    closing: Option<f64>,
    query: String,
    hl: usize,
    /// What's picked opens in a new tab (Ctrl+T's command menu).
    new_tab: bool,
    /// Centred over the page, whatever the address bar's setting.
    centred: bool,
    /// The bang a Space turned into a pill: what's typed after it searches its site.
    chip: Option<&'static Bang>,
    /// The address it opened with, selected; rows for the page show until it's changed.
    page_url: String,
    select_all: bool,
}

impl Omni {
    pub fn new(now: f64) -> Omni { Omni::command(now, false, String::new()) }

    /// The command menu (the gpui build's command bar): `url` is the page it opened over, if any.
    pub fn command(now: f64, new_tab: bool, url: String) -> Omni {
        Omni { opened: now, closing: None, query: url.clone(), hl: 0, new_tab, centred: true, chip: None, page_url: url, select_all: true }
    }
}

/// A row of the command menu: icon (or a tab's icon), label, its grey second label, what it says at its end, and
/// what Enter on it does.
struct ORow {
    icon: &'static str,
    tab: Option<u32>,
    label: String,
    second: String,
    meta: String,
    keys: Option<&'static str>,
    act: Act,
    /// A line above it, between kinds of rows.
    sep: bool,
}

fn orow(icon: &'static str, label: impl Into<String>, second: impl Into<String>, meta: impl Into<String>, act: Act) -> ORow {
    ORow { icon, tab: None, label: label.into(), second: second.into(), meta: meta.into(), keys: None, act, sep: false }
}

/// The rows for what is typed, as the gpui command bar orders them: the pill's site, a bang, the address, the
/// search and the engine's suggestions, then history and tabs.
fn omni_rows(app: &App, o: &Omni, suggested: &[String]) -> Vec<ORow> {
    let q = o.query.trim();
    let go = |url: String| if o.new_tab { Act::OpenTab(url) } else { Act::Go(url) };
    let engine = crate::search::engine(app.opt("search_engine"));
    let mut rows = vec![];
    let tab_row = |t: &crate::Tab| ORow { tab: Some(t.id), ..orow("panels-top-left", t.title.clone(), "", "Go to tab", Act::Activate(t.id)) };
    // Opened over a page and left alone: what can be done with the page, then the tabs.
    if o.chip.is_none() && (q.is_empty() || q == o.page_url) {
        if !o.page_url.is_empty() {
            rows.push(orow("sparkles", "Ask about this page", "", "", Act::Toast("The assistant isn't part of this build yet".into())));
            rows.push(ORow { keys: Some("Ctrl+Shift+S"), ..orow("link", "Copy link", "", "", Act::Copy(o.page_url.clone())) });
        }
        let mut first = true;
        for t in app.tabs.iter().filter(|t| t.id != app.active && t.kind != Kind::NewTab).take(6) {
            rows.push(ORow { sep: first && !rows.is_empty(), ..tab_row(t) });
            first = false;
        }
        return rows;
    }
    if let Some(b) = o.chip {
        rows.push(if q.is_empty() { orow("globe", b.home_url(), b.name, "Open", go(b.home_url())) } else { orow("search", q, crate::l10n::f("Search {}", &[&b.name]), "", go(b.search_url(q))) });
        for s in suggested.iter().filter(|s| s.as_str() != q).take(6) {
            rows.push(orow("search", s.clone(), b.name, "", go(b.search_url(s))));
        }
        return rows;
    }
    if let Some((b, words)) = crate::search::bang_search(q) {
        rows.push(orow("search", words, crate::l10n::f("Search {}", &[&b.name]), "", go(b.search_url(words))));
    } else if let Some(b) = crate::search::find_bang(q) {
        rows.push(orow("globe", b.home_url(), b.name, "Open", go(b.home_url())));
    }
    if crate::search::is_address(q) {
        let url = crate::search::to_url(q, app.opt("search_engine"));
        rows.push(orow("globe", url.clone(), "", "Open", go(url)));
    }
    if crate::search::bang_search(q).is_none() {
        rows.push(orow("search", q, crate::l10n::f("Search with {}", &[&engine.1]), "", go(crate::search::fill_template(engine.2, q))));
    }
    let lq = q.to_lowercase();
    let mut first = true;
    for t in app.tabs.iter().filter(|t| t.kind == Kind::Web && (t.title.to_lowercase().contains(&lq) || t.url.to_lowercase().contains(&lq))).take(3) {
        rows.push(ORow { sep: first, ..tab_row(t) });
        first = false;
    }
    let open: Vec<&str> = app.tabs.iter().map(|t| t.url.as_str()).collect();
    let mut first = true;
    for v in app.history.memo("omni", q, |h| h.matches(q, 4)).into_iter().filter(|v| !open.contains(&v.url.as_str())) {
        let second = crate::web::host(&v.url);
        rows.push(ORow { sep: first, ..orow("history", if v.title.is_empty() { v.url.clone() } else { v.title.clone() }, second, "", go(v.url.clone())) });
        first = false;
    }
    // The engine's suggestions after the pages already opened: sites visited come first.
    if crate::search::bang_search(q).is_none() {
        let mut first = rows.len() > 1;
        for s in suggested.iter().filter(|s| s.as_str() != q).take(5) {
            rows.push(ORow { sep: first, ..orow("search", s.clone(), "", "", go(crate::search::fill_template(engine.2, s))) });
            first = false;
        }
    }
    rows.truncate(12);
    rows
}

fn draw_omni(app: &mut App, ctx: &egui::Context) {
    let Some(o) = &app.omni else { return };
    let now = app.a.now;
    // navbar/model.luau OPEN: 280 ms opening, 150 ms closing.
    let enter = ((now - o.opened) as f32 * 1000.0 / (280.0 * app.a.scale)).clamp(0.0, 1.0);
    let exit = o.closing.map(|c| ((now - c) as f32 * 1000.0 / (150.0 * app.a.scale)).clamp(0.0, 1.0));
    if exit == Some(1.0) {
        app.omni = None;
        return;
    }
    app.a.busy |= enter < 1.0 || exit.is_some(); // the field's caret and suggestions ask for their own frames
    let m = match exit {
        Some(e) => 1.0 - EXIT.at(e, 0.15),
        None => ENTER.at(enter, 0.28),
    };
    let scr = screen(app);
    let centred = o.centred || app.opt("omnibox_style") == "floating";
    let aw = app.a.peek("omni_w").unwrap_or(400.0);
    let w = if centred { 720.0f32.min(scr.width() - 32.0) } else { aw.max(560.0).min(680.0).min(scr.width() - 2.0 * GUTTER) };
    let (x, y) = if centred {
        (scr.center().x - w / 2.0, scr.top() + scr.height() / 6.0)
    } else {
        (app.a.peek("omni_x").unwrap_or(100.0).min(scr.right() - GUTTER - w).max(GUTTER), app.a.peek("omni_y").unwrap_or(60.0) - 6.0)
    };
    // The engine's (or the pill's site's) suggestions, asked for off this thread.
    let q = o.query.trim().to_string();
    let chip = o.chip;
    let asks = app.flag("suggestions") && !q.is_empty() && q != o.page_url && !crate::search::is_address(&q) && (chip.is_some() || crate::search::bang_search(&q).is_none() && crate::search::find_bang(&q).is_none());
    let url = asks.then(|| match chip {
        Some(b) => b.suggestions_url(&q).unwrap_or_else(|| crate::search::fill_template(crate::search::engine(app.opt("search_engine")).3, &q)),
        None => crate::search::fill_template(crate::search::engine(app.opt("search_engine")).3, &q),
    });
    let key = format!("{}|{q}", chip.map(|b| b.trigger).unwrap_or(""));
    let ctx2 = ctx.clone();
    app.suggest.ask(&key, url, move || ctx2.request_repaint());
    let suggested = app.suggest.for_query(&key);
    let rows = omni_rows(app, app.omni.as_ref().unwrap(), &suggested);

    let row_h = 36.0;
    let field_h = 52.0;
    let seps = rows.iter().filter(|r| r.sep).count() as f32;
    let h = field_h + if rows.is_empty() { 0.0 } else { 6.0 + rows.len() as f32 * row_h + seps * 9.0 + 6.0 };
    let k = 0.98 + 0.02 * m;
    let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
    let shown = Rect::from_min_size(r.min, r.size() * Vec2::new(1.0, k));
    let mut close = false;
    let mut take: Option<Act> = None;
    let hl = app.omni.as_ref().unwrap().hl.min(rows.len().saturating_sub(1));
    let (up, down, enter_key, esc) = ctx.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
    let mut new_hl = hl;
    if !rows.is_empty() {
        if down {
            new_hl = (hl + 1) % rows.len();
        }
        if up {
            new_hl = (hl + rows.len() - 1) % rows.len();
        }
    }
    egui::Area::new(Id::new("omni_dim")).order(Order::Foreground).fixed_pos(Pos2::ZERO).show(ctx, |ui| {
        ui.painter().rect_filled(scr, 0.0, fade(app.c(C::scrim), 0.6 * m));
        if ui.allocate_rect(scr, Sense::click()).clicked() {
            close = true;
        }
    });
    let o = app.omni.as_ref().unwrap();
    let mut q_edit = o.query.clone();
    let mut chip_now = o.chip;
    let select_all = o.select_all;
    let backspace_on_empty = q_edit.is_empty() && ctx.input(|i| i.key_pressed(egui::Key::Backspace));
    egui::Area::new(Id::new("omni_sheet")).order(Order::Foreground).fixed_pos(shown.min).show(ctx, |ui| {
        let p = ui.painter().clone();
        draw::shadow(&p, shown, draw::cr(radius::XL + 4), &draw::sh_overlay(), m);
        p.rect_filled(shown, draw::cr(radius::XL + 4), fade(app.c(C::elevated), m));
        p.rect_stroke(shown, draw::cr(radius::XL + 4), Stroke::new(1.0, fade(app.c(C::line_strong), m)), StrokeKind::Inside);
        ui.allocate_rect(shown, Sense::click());
        let fr = Rect::from_min_size(shown.min, Vec2::new(w, field_h));
        let cy = fr.center().y;
        // Lead: the page's icon while its address is up, else the search glyph.
        let lead = Pos2::new(fr.left() + 22.0, cy);
        let page_tab = app.active_tab().cloned().filter(|t| t.kind == Kind::Web && !app.omni.as_ref().unwrap().page_url.is_empty() && q_edit == t.url);
        match &page_tab {
            Some(t) => crate::shell::favicon(app, ui, t, lead, 15.0),
            None => icon(ui, "search", lead, 15.0, fade(app.c(C::text_tertiary), m)),
        }
        // The pills at its end (the person's picture): Search (on), Ask, and the mic before them.
        let ask_w = draw::text_w(ui, "Ask", ty::LABEL, W::Medium) + 32.0;
        let search_w = draw::text_w(ui, "Search", ty::LABEL, W::Medium) + 34.0;
        let ar = Rect::from_min_size(Pos2::new(fr.right() - 10.0 - ask_w, cy - 14.0), Vec2::new(ask_w, 28.0));
        let sr = Rect::from_min_size(Pos2::new(ar.left() - 4.0 - search_w, ar.top()), Vec2::new(search_w, 28.0));
        let mr = Rect::from_center_size(Pos2::new(sr.left() - 20.0, cy), Vec2::splat(28.0));
        p.rect_filled(sr, draw::cr(14), fade(app.c(C::raised), m));
        icon(ui, "search", Pos2::new(sr.left() + 14.0, cy), 12.0, fade(app.c(C::text), m));
        text(ui, &p, Pos2::new(sr.left() + 24.0, cy), Align2::LEFT_CENTER, "Search", ty::LABEL, W::Medium, fade(app.c(C::text), m), None);
        let (ares, ah) = app.hot(ui, ar, "omni_ask", Sense::click());
        p.rect_filled(ar, draw::cr(14), fade(app.c(C::raised), ah * m));
        icon(ui, "sparkles", Pos2::new(ar.left() + 13.0, cy), 12.0, fade(app.c(C::text_secondary), m));
        text(ui, &p, Pos2::new(ar.left() + 23.0, cy), Align2::LEFT_CENTER, "Ask", ty::LABEL, W::Medium, fade(app.c(C::text_secondary), m), None);
        let (mres, mh) = app.hot(ui, mr, "omni_mic", Sense::click());
        p.rect_filled(mr, draw::cr(14), fade(app.c(C::raised), mh * m));
        icon(ui, "mic", mr.center(), 14.0, fade(app.c(C::text_tertiary), m));
        if ares.clicked() {
            take = Some(Act::Toast("The assistant isn't part of this build yet".into()));
        }
        if mres.clicked() {
            take = Some(Act::Toast("Voice search isn't part of this build yet".into()));
        }
        // The bang pill (the gpui command bar's chip), then the field.
        let mut tx = fr.left() + 40.0;
        if let Some(b) = chip_now {
            let pw = draw::text_w(ui, b.name, ty::LABEL, W::Medium) + 18.0;
            let pr = Rect::from_min_size(Pos2::new(tx, cy - 12.0), Vec2::new(pw, 24.0));
            p.rect_filled(pr, draw::cr(12), fade(app.c(C::accent), m));
            text(ui, &p, pr.center(), Align2::CENTER_CENTER, b.name, ty::LABEL, W::Medium, fade(app.c(C::on_accent), m), None);
            tx = pr.right() + 8.0;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(tx, fr.top() + 16.0), Pos2::new(mr.left() - 6.0, fr.bottom() - 14.0))));
        let hint = match chip_now { Some(b) => crate::l10n::f("Search {}", &[&b.name]), None => crate::l10n::t("Search, enter an address or type !bang").into() };
        let te = egui::TextEdit::singleline(&mut q_edit)
            .id(Id::new("omni_field"))
            .frame(false)
            .hint_text(egui::RichText::new(hint).color(app.c(C::text_muted)))
            .font(draw::font(ty::LEAD - 1.0, W::Regular))
            .text_color(app.c(C::text))
            .desired_width(mr.left() - 6.0 - tx);
        let mut out = te.show(&mut child);
        if exit.is_none() {
            out.response.request_focus();
        }
        if select_all && !q_edit.is_empty() {
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(q_edit.chars().count()));
            out.state.cursor.set_char_range(Some(all));
            out.state.store(ui.ctx(), out.response.id);
        }
        if !rows.is_empty() {
            p.rect_filled(Rect::from_min_size(Pos2::new(shown.left() + 1.0, fr.bottom()), Vec2::new(w - 2.0, 1.0)), 0.0, fade(app.c(C::line), m));
        }
        let mut y = fr.bottom() + 6.0;
        let mut hl_y = y;
        for (i, row) in rows.iter().enumerate() {
            if row.sep {
                y += 9.0;
            }
            if i == new_hl {
                hl_y = y;
            }
            y += row_h;
        }
        let hy = app.a.to("omni_hl", hl_y, HL_SLIDE, OUT);
        if !rows.is_empty() && shown.height() > field_h + 10.0 {
            p.rect_filled(Rect::from_min_size(Pos2::new(shown.left() + 6.0, hy), Vec2::new(w - 12.0, row_h)), draw::cr(radius::MD), fade(app.c(C::selected), m));
        }
        let mut y = fr.bottom() + 6.0;
        for (i, row) in rows.iter().enumerate() {
            if row.sep {
                p.rect_filled(Rect::from_min_size(Pos2::new(shown.left() + 1.0, y + 4.0), Vec2::new(w - 2.0, 1.0)), 0.0, fade(app.c(C::line), m));
                y += 9.0;
            }
            let rr = Rect::from_min_size(Pos2::new(shown.left() + 6.0, y), Vec2::new(w - 12.0, row_h));
            let res = ui.interact(rr, Id::new(("omni_row", i)), Sense::click());
            if res.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                new_hl = i;
            }
            let cy = rr.center().y;
            match row.tab.and_then(|id| app.tab(id).cloned()) {
                Some(t) => crate::shell::favicon(app, ui, &t, Pos2::new(rr.left() + 16.0, cy), 14.0),
                None => icon(ui, row.icon, Pos2::new(rr.left() + 16.0, cy), 14.0, fade(app.c(C::text_secondary), m)),
            }
            let lr = text(ui, &p, Pos2::new(rr.left() + 36.0, cy), Align2::LEFT_CENTER, &row.label, ty::FIELD, W::Medium, fade(app.c(C::text), m), Some(rr.width() * 0.62));
            if !row.second.is_empty() {
                text(ui, &p, Pos2::new(lr.right() + 8.0, cy), Align2::LEFT_CENTER, &row.second, ty::FIELD, W::Regular, fade(app.c(C::text_muted), m), Some((rr.right() - 140.0 - lr.right()).max(10.0)));
            }
            let mut ex = rr.right() - 10.0;
            if i == new_hl {
                // The Enter keycap, on the row Enter takes.
                let kr = Rect::from_min_size(Pos2::new(ex - 22.0, cy - 10.0), Vec2::new(22.0, 20.0));
                p.rect_filled(kr, draw::cr(radius::SM), fade(app.c(C::raised), m));
                text(ui, &p, kr.center(), Align2::CENTER_CENTER, "↵", ty::KEYS, W::Regular, fade(app.c(C::text_secondary), m), None);
                ex = kr.left() - 8.0;
            }
            let meta = row.keys.unwrap_or(&row.meta);
            if !meta.is_empty() {
                text(ui, &p, Pos2::new(ex, cy), Align2::RIGHT_CENTER, meta, ty::SMALL, W::Regular, fade(app.c(C::text_muted), m), None);
            }
            if res.clicked() || (enter_key && i == new_hl) {
                take = Some(row.act.clone());
            }
            y += row_h;
        }
        if enter_key && rows.is_empty() && !q_edit.trim().is_empty() {
            take = Some(Act::Navigate(q_edit.trim().to_string()));
        }
    });
    if let Some(a) = take {
        app.acts_push(a);
        close = true;
    }
    if let Some(o) = &mut app.omni {
        // A Space right after a leading "!bang" makes it a pill; Backspace in an empty field turns it back.
        if chip_now.is_none() {
            if let Some((b, rest)) = crate::search::chip_on_space(&o.query, &q_edit) {
                chip_now = Some(b);
                q_edit = rest.to_string();
            }
        } else if backspace_on_empty {
            q_edit = format!("!{}", chip_now.unwrap().trigger);
            chip_now = None;
        }
        if q_edit != o.query || chip_now.map(|b| b.trigger) != o.chip.map(|b| b.trigger) {
            new_hl = 0;
        }
        o.select_all = false;
        o.query = q_edit;
        o.chip = chip_now;
        o.hl = new_hl;
        if esc {
            close = true;
        }
        if close && o.closing.is_none() {
            o.closing = Some(now);
        }
    }
}

// ---------------------------------------------------------------- the new tab's field (newtab: the bar, its list)

/// What is typed in the new tab's own field, the row Enter takes, and the tab it last took the keyboard on.
#[derive(Default)]
pub struct NtField {
    pub query: String,
    hl: usize,
    focused_tab: u32,
}

/// The new tab's field, typed into in place (newtab/init.luau): the keyboard is in it as the tab opens; what is typed
/// lists the search, the engine's suggestions, open tabs and history under it, as the command menu does, in a panel
/// that drops in under the bar. Enter (or a click) opens the row in this tab.
pub fn new_tab_field(app: &mut App, ui: &mut egui::Ui, field: Rect) {
    let p = ui.painter().clone();
    let id = Id::new("nt_input");
    let focused = ui.memory(|m| m.has_focus(id));
    let (_, h) = app.hot(ui, field, "nt_field", Sense::hover());
    draw::shadow(&p, field, draw::cr(23), &[(10.0, 30.0, Color32::from_black_alpha(0x59))], 1.0);
    p.rect_filled(field, draw::cr(23), lerp_color(app.c(C::panel), app.c(C::raised), if focused { 0.35 } else { h * 0.6 }));
    p.rect_stroke(field, draw::cr(23), Stroke::new(1.0, app.c(if focused { C::line_strong } else { C::line })), StrokeKind::Inside);
    let cy = field.center().y;
    let typing = !app.nt.query.trim().is_empty();
    // The end of the bar: Search and Ask with the mic while it's empty; typing, the mic and a round Search that goes.
    let mut go_click = false;
    let end = if typing {
        let gr = Rect::from_center_size(Pos2::new(field.right() - 8.0 - 15.0, cy), Vec2::splat(30.0));
        let (gres, gh) = app.hot(ui, gr, "nt_go", Sense::click());
        p.circle_filled(gr.center(), 15.0, lerp_color(app.c(C::ink), app.c(C::ink_hover), gh));
        icon(ui, "search", gr.center(), 14.0, app.c(C::on_ink));
        go_click = gres.clicked();
        let mic = Pos2::new(gr.left() - 20.0, cy);
        icon(ui, "mic", mic, 14.0, app.c(C::text_tertiary));
        mic.x - 14.0
    } else {
        let ask_w = draw::text_w(ui, "Ask", ty::LABEL, W::Medium) + 30.0;
        let search_w = draw::text_w(ui, "Search", ty::LABEL, W::Medium) + 32.0;
        let ar = Rect::from_min_size(Pos2::new(field.right() - 8.0 - ask_w, cy - 13.0), Vec2::new(ask_w, 26.0));
        let sr = Rect::from_min_size(Pos2::new(ar.left() - 4.0 - search_w, ar.top()), Vec2::new(search_w, 26.0));
        p.rect_filled(sr, draw::cr(13), app.c(C::raised));
        icon(ui, "search", Pos2::new(sr.left() + 13.0, cy), 12.0, app.c(C::text));
        text(ui, &p, Pos2::new(sr.left() + 22.0, cy), Align2::LEFT_CENTER, "Search", ty::LABEL, W::Medium, app.c(C::text), None);
        icon(ui, "sparkles", Pos2::new(ar.left() + 12.0, cy), 12.0, app.c(C::text_secondary));
        text(ui, &p, Pos2::new(ar.left() + 21.0, cy), Align2::LEFT_CENTER, "Ask", ty::LABEL, W::Medium, app.c(C::text_secondary), None);
        icon(ui, "mic", Pos2::new(sr.left() - 18.0, cy), 14.0, app.c(C::text_tertiary));
        sr.left() - 32.0
    };
    // The keys it takes before the field sees them: the list's arrows, Enter and Esc.
    let (up, down, enter, esc) = if focused {
        ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
    } else {
        (false, false, false, false)
    };
    let mut q = app.nt.query.clone();
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(field.left() + 16.0, field.top() + 13.0), Pos2::new(end, field.bottom() - 11.0))));
    let te = egui::TextEdit::singleline(&mut q)
        .id(id)
        .frame(false)
        .hint_text(egui::RichText::new(crate::l10n::t("Search or type a URL")).color(app.c(C::text_muted)))
        .font(draw::font(ty::FIELD, W::Regular))
        .text_color(app.c(C::text))
        .desired_width(end - field.left() - 16.0);
    let resp = child.add(te);
    // The keyboard comes here as the tab opens (and as a window opens on it), unless something else is up.
    if app.nt.focused_tab != app.active && app.omni.is_none() && app.dialog.is_none() && app.menu.is_none() && app.onboarding.is_none() {
        app.nt.focused_tab = app.active;
        resp.request_focus();
    }
    if q != app.nt.query {
        app.nt.hl = 0;
    }
    app.nt.query = q;
    if esc {
        if app.nt.query.is_empty() {
            resp.surrender_focus();
        }
        app.nt.query.clear();
    }
    // The rows, as the command menu has them.
    let qt = app.nt.query.trim().to_string();
    let asks = app.flag("suggestions") && !qt.is_empty() && !crate::search::is_address(&qt) && crate::search::bang_search(&qt).is_none() && crate::search::find_bang(&qt).is_none();
    let url = asks.then(|| crate::search::fill_template(crate::search::engine(app.opt("search_engine")).3, &qt));
    let key = format!("|{qt}");
    let ctx = ui.ctx().clone();
    let ctx2 = ctx.clone();
    app.suggest.ask(&key, url, move || ctx2.request_repaint());
    let suggested = app.suggest.for_query(&key);
    let probe = Omni { query: qt.clone(), ..Omni::command(0.0, false, String::new()) };
    let rows = if focused && !qt.is_empty() { omni_rows(app, &probe, &suggested) } else { vec![] };
    let n = rows.len();
    if n > 0 {
        if down {
            app.nt.hl = (app.nt.hl + 1) % n;
        }
        if up {
            app.nt.hl = (app.nt.hl + n - 1) % n;
        }
    }
    let hl = app.nt.hl.min(n.saturating_sub(1));
    let mut take: Option<Act> = None;
    if (enter && focused || go_click) && !qt.is_empty() {
        take = Some(rows.get(hl).map(|r| r.act.clone()).unwrap_or_else(|| Act::Navigate(qt.clone())));
    }
    // The list drops in under the bar: it fades in and settles 6 down over 200 ms, and goes the same way.
    let shown = app.a.to("nt_list_in", if n > 0 { 1.0 } else { 0.0 }, 200.0, OUT);
    if n > 0 {
        app.a.set("nt_list_n", n as f32);
    }
    if shown > 0.01 && n > 0 {
        let row_h = 35.0;
        let seps = rows.iter().filter(|r| r.sep).count() as f32;
        let lh = 6.0 + n as f32 * row_h + seps * 9.0 + 6.0;
        let lr = Rect::from_min_size(Pos2::new(field.left(), field.bottom() + 8.0 - 6.0 * (1.0 - shown)), Vec2::new(field.width(), lh));
        egui::Area::new(Id::new("nt_list")).order(Order::Foreground).fixed_pos(lr.min).show(&ctx, |ui| {
            let p = ui.painter().clone();
            draw::shadow(&p, lr, draw::cr(18), &draw::sh_overlay(), shown);
            p.rect_filled(lr, draw::cr(18), fade(app.c(C::panel), shown));
            p.rect_stroke(lr, draw::cr(18), Stroke::new(1.0, fade(app.c(C::line), shown)), StrokeKind::Inside);
            let mut y = lr.top() + 6.0;
            let mut hl_y = y;
            for (i, row) in rows.iter().enumerate() {
                if row.sep {
                    y += 9.0;
                }
                if i == hl {
                    hl_y = y;
                }
                y += row_h;
            }
            let hy = app.a.to("nt_hl", hl_y, HL_SLIDE, OUT);
            p.rect_filled(Rect::from_min_size(Pos2::new(lr.left() + 6.0, hy), Vec2::new(lr.width() - 12.0, row_h)), draw::cr(radius::MD), fade(app.c(C::selected), shown));
            let mut y = lr.top() + 6.0;
            for (i, row) in rows.iter().enumerate() {
                if row.sep {
                    p.rect_filled(Rect::from_min_size(Pos2::new(lr.left() + 1.0, y + 4.0), Vec2::new(lr.width() - 2.0, 1.0)), 0.0, fade(app.c(C::line), shown));
                    y += 9.0;
                }
                let rr = Rect::from_min_size(Pos2::new(lr.left() + 6.0, y), Vec2::new(lr.width() - 12.0, row_h));
                let res = ui.interact(rr, Id::new(("nt_row", i)), Sense::click());
                if res.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                    app.nt.hl = i;
                }
                let cy = rr.center().y;
                match row.tab.and_then(|id| app.tab(id).cloned()) {
                    Some(t) => crate::shell::favicon(app, ui, &t, Pos2::new(rr.left() + 16.0, cy), 14.0),
                    None => icon(ui, row.icon, Pos2::new(rr.left() + 16.0, cy), 14.0, fade(app.c(C::text_tertiary), shown)),
                }
                let lab = text(ui, &p, Pos2::new(rr.left() + 36.0, cy), Align2::LEFT_CENTER, &row.label, ty::FIELD, W::Medium, fade(app.c(C::text), shown), Some(rr.width() * 0.62));
                // A search's grey second label: "— Search", as the original lists them.
                let second = if row.second.is_empty() && row.icon == "search" && row.tab.is_none() { format!("— {}", crate::l10n::t("Search")) } else { row.second.clone() };
                if !second.is_empty() {
                    text(ui, &p, Pos2::new(lab.right() + 8.0, cy), Align2::LEFT_CENTER, &second, ty::FIELD, W::Regular, fade(app.c(C::text_muted), shown), Some((rr.right() - 140.0 - lab.right()).max(10.0)));
                }
                if i == hl {
                    let kr = Rect::from_min_size(Pos2::new(rr.right() - 10.0 - 22.0, cy - 10.0), Vec2::new(22.0, 20.0));
                    p.rect_filled(kr, draw::cr(radius::SM), fade(app.c(C::raised), shown));
                    text(ui, &p, kr.center(), Align2::CENTER_CENTER, "↵", ty::KEYS, W::Regular, fade(app.c(C::text_secondary), shown), None);
                } else if !row.meta.is_empty() {
                    text(ui, &p, Pos2::new(rr.right() - 10.0, cy), Align2::RIGHT_CENTER, &row.meta, ty::SMALL, W::Regular, fade(app.c(C::text_muted), shown), None);
                }
                if res.clicked() {
                    take = Some(row.act.clone());
                }
                y += row_h;
            }
        });
    }
    if let Some(a) = take {
        app.nt.query.clear();
        app.acts_push(a);
    }
}

// ---------------------------------------------------------------- toasts (kit/toast)

fn draw_toast(app: &mut App, ctx: &egui::Context) {
    let Some((msg, at)) = app.toast.clone() else { return };
    let t = (app.a.now - at) as f32;
    let life = 2.6;
    if t > life + 0.24 {
        app.toast = None;
        return;
    }
    app.a.busy = true;
    let k = if t < life { OUT.at((t / 0.3).min(1.0), 0.3) } else { 1.0 - EXIT.at((t - life) / 0.24, 0.24) };
    let scr = screen(app);
    let w = ctx.fonts_mut(|f| f.layout_no_wrap(crate::l10n::t(&msg).to_string(), draw::font(ty::BODY, W::Medium), Color32::WHITE).size().x) + 28.0 + 24.0;
    let r = Rect::from_center_size(Pos2::new(scr.center().x, scr.bottom() - 40.0 + 10.0 * (1.0 - k)), Vec2::new(w, 40.0));
    app.cover(r, 14.0);
    egui::Area::new(Id::new("toast")).order(Order::Foreground).fixed_pos(r.min).interactable(false).show(ctx, |ui| {
        let p = ui.painter();
        draw::shadow(p, r, draw::cr(14), &draw::sh_toast(app.light), k);
        p.rect_filled(r, draw::cr(14), fade(app.c(C::toast_card), k));
        icon(ui, "check", Pos2::new(r.left() + 20.0, r.center().y), 14.0, fade(app.c(C::done), k));
        text(ui, p, Pos2::new(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, &msg, ty::BODY, W::Medium, fade(app.c(C::text), k), None);
    });
}

// ---------------------------------------------------------------- popovers (kit/popover): the downloads panel

pub struct Pop {
    pub kind: &'static str,
    pub anchor: Rect,
    pub opened: f64,
    pub closing: Option<f64>,
    pub born: bool,
}

/// navbar/downloads.luau: a 380-wide panel, r 18, hung under its button, its end aligned with the button's.
pub fn toggle_pop(app: &mut App, kind: &'static str, anchor: Rect) {
    if let Some(p) = &mut app.pop {
        if p.kind == kind && p.closing.is_none() {
            p.closing = Some(app.a.now);
            return;
        }
    }
    close_menu(app);
    app.pop = Some(Pop { kind, anchor, opened: app.a.now, closing: None, born: true });
}

fn draw_pop(app: &mut App, ctx: &egui::Context) {
    let Some(pop) = &app.pop else { return };
    match pop.kind {
        "appearance" => return crate::tray::draw(app, ctx),
        "siteinfo" | "sitemenu" | "passwords" => return crate::site::draw(app, ctx),
        _ => {}
    }
    let now = app.a.now;
    let (anchor, opened, closing, born) = (pop.anchor, pop.opened, pop.closing, pop.born);
    let enter = ((now - opened) as f32 * 1000.0 / (ENTER_MS * app.a.scale)).clamp(0.0, 1.0);
    let exit = closing.map(|c| ((now - c) as f32 * 1000.0 / (EXIT_MS * app.a.scale)).clamp(0.0, 1.0));
    if exit == Some(1.0) {
        app.pop = None;
        return;
    }
    app.live(ctx, enter < 1.0 || exit.is_some(), 0);
    let (alpha, k) = match exit {
        Some(e) => (1.0 - EXIT.at(e, 0.12), 1.0 - 0.02 * e),
        None => (OUT.at(enter, 0.18), ENTER_SCALE + (1.0 - ENTER_SCALE) * OUT.at(enter, 0.18)),
    };
    let scr = screen(app);
    let above = anchor.top() > scr.height() * 0.6;
    // The room on the side it opens toward (the sidebar's foot button opens it upward).
    let room = if above { anchor.top() - 8.0 - GUTTER } else { scr.height() - anchor.bottom() - 6.0 - GUTTER };
    let (w, h) = (crate::downloads::PANEL_W, crate::downloads::height(app, room).max(200.0));
    let x = if anchor.center().x > scr.center().x { anchor.right() - w } else { anchor.left() };
    let y = if above { anchor.top() - 8.0 - h } else { anchor.bottom() + 6.0 };
    let r = place(scr, x, y, w, h, anchor.top() - 8.0);
    let shown = Rect::from_center_size(r.center(), r.size() * k);
    let mut close = false;
    app.cover(r, 18.0);
    egui::Area::new(Id::new("pop")).order(Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
        let p = ui.painter().clone();
        draw::shadow(&p, shown, draw::cr(18), &draw::sh_overlay(), alpha);
        p.rect_filled(shown, draw::cr(18), fade(crate::downloads::ground(app), alpha));
        ui.allocate_rect(r, Sense::click());
        close = crate::downloads::panel(app, ui, shown, alpha);
    });
    let pressed_out = ctx.input(|i| i.pointer.any_pressed()) && ctx.pointer_hover_pos().map(|p| !r.contains(p) && !anchor.contains(p)).unwrap_or(false);
    if let Some(p) = &mut app.pop {
        if (close || (pressed_out && !born) || ctx.input(|i| i.key_pressed(egui::Key::Escape))) && p.closing.is_none() {
            p.closing = Some(now);
        }
        p.born = false;
    }
}

/// Find in page (Ctrl+F): a pill at the page's top right with the text, the match count, previous and next.
fn draw_find(app: &mut App, ctx: &egui::Context) {
    let Some(mut q) = app.find.clone() else { return };
    let Some(&(_, page, ..)) = app.page_rects.iter().find(|r| r.0 == app.active) else { return };
    let id = app.active;
    let (count, at) = app.web.read(id, |s| s.found).unwrap_or((0, 0));
    let r = Rect::from_min_size(Pos2::new(page.right() - 12.0 - 320.0, page.top() + 10.0), Vec2::new(320.0, 38.0));
    let mut step: Option<bool> = None;
    let mut close = false;
    let before = q.clone();
    app.cover(r, 19.0);
    egui::Area::new(Id::new("find_bar")).order(Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
        let p = ui.painter().clone();
        draw::shadow(&p, r, draw::cr(radius::XL), &draw::sh_overlay(), 1.0);
        p.rect_filled(r, draw::cr(radius::XL), app.c(C::elevated));
        p.rect_stroke(r, draw::cr(radius::XL), Stroke::new(1.0, app.c(C::line_strong)), StrokeKind::Inside);
        ui.allocate_rect(r, Sense::click());
        icon(ui, "search", Pos2::new(r.left() + 16.0, r.center().y), 13.0, app.c(C::text_tertiary));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(r.left() + 30.0, r.top() + 11.0), Pos2::new(r.right() - 130.0, r.bottom() - 9.0))));
        let resp = child.add(egui::TextEdit::singleline(&mut q).id(Id::new("find_field")).frame(false).hint_text(egui::RichText::new(crate::l10n::t("Find in page")).color(app.c(C::text_muted))).font(draw::font(ty::FIELD, W::Regular)).text_color(app.c(C::text)).desired_width(r.width() - 160.0));
        resp.request_focus();
        if !q.is_empty() {
            text(ui, &p, Pos2::new(r.right() - 96.0, r.center().y), Align2::RIGHT_CENTER, &format!("{at}/{count}"), ty::SMALL, W::Regular, app.c(C::text_muted), None);
        }
        for (i, (ic, fwd)) in [("chevron-up", false), ("chevron-down", true)].into_iter().enumerate() {
            let br = Rect::from_center_size(Pos2::new(r.right() - 80.0 + 26.0 * i as f32, r.center().y), Vec2::splat(24.0));
            if app.icon_button(ui, br, &format!("find{i}"), ic, 13.0, "", None, !q.is_empty()) {
                step = Some(fwd);
            }
        }
        if app.icon_button(ui, Rect::from_center_size(Pos2::new(r.right() - 20.0, r.center().y), Vec2::splat(24.0)), "find_x", "x", 13.0, "Close", Some("Esc"), true) {
            close = true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            step = Some(!ui.input(|i| i.modifiers.shift));
        }
    });
    if close {
        app.find = None;
        app.web.stop_finding(id);
        return;
    }
    if q != before {
        app.web.find(id, &q, true);
    } else if let Some(fwd) = step {
        app.web.find(id, &q, fwd);
    }
    app.find = Some(q);
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    draw_find(app, ctx);
    draw_grab(app, ctx);
    draw_pop(app, ctx);
    draw_menu(app, ctx);
    draw_omni(app, ctx);
    draw_dialog(app, ctx);
    draw_install(app, ctx);
    draw_toast(app, ctx);
    draw_tips(app, ctx);
    crate::switcher::draw(app, ctx);
    crate::mailcodes::draw(app, ctx);
    crate::extwin::draw(app, ctx);
}

// ---------------------------------------------------------------- region screenshot

/// The region screenshot: once the page's picture is in, it stands frozen over the page, dimmed; a drag lights the area
/// it covers and, let go, copies that area and saves it to Downloads. A click takes the whole page; Esc, a right
/// click or a press outside the page puts it away.
fn draw_grab(app: &mut App, ctx: &egui::Context) {
    let Some(g) = app.grab.as_mut() else { return };
    if g.tex.is_none() {
        match image::open(&g.path) {
            Ok(img) => {
                let img = img.to_rgba8();
                let c = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                g.tex = Some(ctx.load_texture("grab", c, egui::TextureOptions::LINEAR));
                g.img = Some(img);
            }
            Err(_) if app.a.now - g.asked > 10.0 => {
                app.grab = None;
                app.toast = Some(("Couldn't take the screenshot".into(), app.a.now));
                return;
            }
            Err(_) => {
                // The picture is written on another thread: look again next frame.
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
                return;
            }
        }
    }
    let (rect, tex, mut from) = (g.rect, g.tex.as_ref().unwrap().id(), g.from);
    app.cover(rect, 0.0);
    let id = Id::new("grab");
    let mut done: Option<Option<Rect>> = None;
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let outside = ctx.input(|i| i.pointer.primary_pressed() && i.pointer.press_origin().is_some_and(|p| !rect.contains(p)));
    egui::Area::new(id).order(Order::Foreground).fixed_pos(rect.min).interactable(true).show(ctx, |ui| {
        let res = ui.interact(rect, id.with("area"), Sense::click_and_drag());
        res.request_focus(); // the keyboard comes to the shell, for Esc
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        let p = ui.painter();
        let full = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        p.image(tex, rect, full, Color32::WHITE);
        p.rect_filled(rect, 0.0, Color32::from_black_alpha(120));
        if res.drag_started() {
            from = ctx.input(|i| i.pointer.press_origin()).map(|o| rect.clamp(o));
        }
        let sel = if res.dragged() || res.drag_stopped() { from.zip(ctx.pointer_latest_pos()).map(|(a, b)| Rect::from_two_pos(a, rect.clamp(b))) } else { None };
        match sel {
            Some(s) => {
                let uv = Rect::from_min_max(((s.min - rect.min) / rect.size()).to_pos2(), ((s.max - rect.min) / rect.size()).to_pos2());
                p.image(tex, s, uv, Color32::WHITE);
                p.rect_stroke(s, 0.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Outside);
                // Its size in the picture's pixels, under it (over it at the page's foot).
                let scale = g_scale(app, rect);
                let label = format!("{} × {}", (s.width() * scale.x).round(), (s.height() * scale.y).round());
                let lw = draw::text_w(ui, &label, ty::SMALL, W::Medium) + 14.0;
                let below = s.bottom() + 28.0 < rect.bottom();
                let lr = Rect::from_min_size(Pos2::new(s.left(), if below { s.bottom() + 6.0 } else { s.top() - 28.0 }), Vec2::new(lw, 22.0));
                p.rect_filled(lr, draw::cr(radius::SM), Color32::from_black_alpha(200));
                text(ui, p, lr.center(), Align2::CENTER_CENTER, &label, ty::SMALL, W::Medium, Color32::WHITE, None);
            }
            None => {
                let hint = "Drag to capture an area · Click for the whole page · Esc to cancel";
                let hw = draw::text_w(ui, hint, ty::BODY, W::Medium) + 28.0;
                let hr = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 34.0), Vec2::new(hw, 34.0));
                p.rect_filled(hr, draw::cr(radius::LG), Color32::from_black_alpha(200));
                text(ui, p, hr.center(), Align2::CENTER_CENTER, hint, ty::BODY, W::Medium, Color32::WHITE, None);
            }
        }
        if res.drag_stopped() {
            // A drag too small to mean an area: nothing taken, try again.
            from = None;
            if let Some(s) = sel.filter(|s| s.width() >= 4.0 && s.height() >= 4.0) {
                done = Some(Some(s));
            }
        } else if res.clicked() {
            done = Some(Some(rect));
        }
        if res.secondary_clicked() || esc || outside {
            done = Some(None);
        }
    });
    if let Some(g) = app.grab.as_mut() {
        g.from = from;
    }
    match done {
        Some(Some(s)) => take_grab(app, ctx, s),
        Some(None) => app.grab = None,
        None => {}
    }
}

/// The picture's pixels per point of the page (its device scale and zoom).
fn g_scale(app: &App, rect: Rect) -> Vec2 {
    let Some(img) = app.grab.as_ref().and_then(|g| g.img.as_ref()) else { return Vec2::splat(1.0) };
    Vec2::new(img.width() as f32 / rect.width(), img.height() as f32 / rect.height())
}

/// Copies area `s` (window points) of the frozen page and saves it to Downloads.
fn take_grab(app: &mut App, ctx: &egui::Context, s: Rect) {
    let Some(g) = app.grab.take() else { return };
    let Some(img) = g.img else { return };
    let (x, y, w, h) = grab_pixels(s, g.rect, img.width(), img.height());
    if w == 0 || h == 0 {
        return;
    }
    let part = image::imageops::crop_imm(&img, x, y, w, h).to_image();
    ctx.copy_image(egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], part.as_raw()));
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let host = g.host.trim_start_matches("www.").replace(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-', "");
    let path = crate::web::download_dir().join(format!("Screenshot {host} {secs}.png"));
    std::thread::spawn(move || {
        let _ = part.save(&path);
    });
    app.toast = Some(("Screenshot copied · saved to Downloads".into(), app.a.now));
}

/// Area `s` of a page at `page` (points) as pixels of its `iw`×`ih` picture: x, y, width, height, inside the picture.
fn grab_pixels(s: Rect, page: Rect, iw: u32, ih: u32) -> (u32, u32, u32, u32) {
    let (sx, sy) = (iw as f32 / page.width(), ih as f32 / page.height());
    let x0 = (((s.left() - page.left()) * sx).round().max(0.0) as u32).min(iw);
    let y0 = (((s.top() - page.top()) * sy).round().max(0.0) as u32).min(ih);
    let x1 = (((s.right() - page.left()) * sx).round().max(0.0) as u32).min(iw);
    let y1 = (((s.bottom() - page.top()) * sy).round().max(0.0) as u32).min(ih);
    (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
}

#[cfg(test)]
mod grab_tests {
    use eframe::egui::{Pos2, Rect};
    #[test]
    fn an_area_maps_to_the_pictures_pixels() {
        let page = Rect::from_min_max(Pos2::new(100.0, 50.0), Pos2::new(500.0, 350.0)); // 400×300 points
        // A 2× picture: 800×600.
        assert_eq!(super::grab_pixels(Rect::from_min_max(Pos2::new(110.0, 60.0), Pos2::new(210.0, 110.0)), page, 800, 600), (20, 20, 200, 100));
        // Running past the page's edge stops at the picture's.
        assert_eq!(super::grab_pixels(Rect::from_min_max(Pos2::new(450.0, 300.0), Pos2::new(900.0, 900.0)), page, 800, 600), (700, 500, 100, 100));
    }
}

impl App {
    pub fn acts_push(&mut self, a: Act) { self.push(a); }
}

#[allow(dead_code)]
fn _corner(_: CornerRadius) {}
