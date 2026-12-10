//! The browser's own pages beside Settings: History (pages/history_all.luau) and Extensions (pages/extensions.luau),
//! each a 760-wide column under its title, a search box and its tools at the title's end.
use crate::draw::{self, icon, text, W};
use crate::overlay::{self, MItem, Row};
use crate::theme::{fade, lerp_color, radius, ty, C};
use crate::{Act, App};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

const COL: f32 = 760.0;
const TOP: f32 = 84.0;
/// The pages' controls are squarer than elsewhere (pen: r8 search, actions and pills).
const CORNER: u8 = 8;

/// The column's left edge and width in `rect`, and the wheel's scroll of it, kept under `key`.
fn column(app: &mut App, ui: &Ui, rect: Rect, key: &str) -> (f32, f32, f32) {
    let w = COL.min(rect.width() - 48.0);
    let x = rect.center().x - w / 2.0;
    let wheel = if app.menu.is_none() && app.pop.is_none() && ui.ctx().pointer_hover_pos().is_some_and(|p| rect.contains(p)) { ui.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
    let h = app.a.peek(&format!("{key}_h")).unwrap_or(0.0);
    let max = (h + TOP + 48.0 - rect.height()).max(0.0);
    let off = (app.a.peek(&format!("{key}_off")).unwrap_or(0.0) - wheel).clamp(0.0, max);
    app.a.set(&format!("{key}_off"), off);
    (x, w, off)
}

/// The search box at the title's end (r8, the control fill, the glyph, the field).
fn search_box(app: &mut App, ui: &mut Ui, r: Rect, which: &str, hint: &str) {
    let p = ui.painter().clone();
    p.rect_filled(r, draw::cr(CORNER), app.c(C::set_control));
    icon(ui, "search", Pos2::new(r.left() + 17.0, r.center().y), 14.0, app.c(C::text_tertiary));
    let mut q = if which == "hist" { app.hist_q.clone() } else { app.ext_q.clone() };
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(r.left() + 32.0, r.top() + 8.0), Pos2::new(r.right() - 10.0, r.bottom() - 6.0))));
    child.add(egui::TextEdit::singleline(&mut q).id(Id::new(("page_search", which))).frame(false).hint_text(egui::RichText::new(crate::l10n::t(hint)).color(app.c(C::text_muted))).font(draw::font(ty::BODY, W::Regular)).text_color(app.c(C::text)).desired_width(r.width() - 42.0));
    if which == "hist" { app.hist_q = q } else { app.ext_q = q }
}

/// A square r8 button holding a glyph.
fn glyph_button(app: &mut App, ui: &Ui, r: Rect, key: &str, ic: &str, tip: &str) -> bool {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    ui.painter().rect_filled(r, draw::cr(CORNER), lerp_color(app.c(C::set_control), app.c(C::set_control_hover), h));
    icon(ui, ic, r.center(), 15.0, app.c(C::text_secondary));
    if !tip.is_empty() {
        res.clone().on_hover_text(crate::l10n::t(tip));
    }
    res.clicked()
}

/// An r8 button with a glyph and a label (the page's actions).
fn action(app: &mut App, ui: &Ui, right: f32, y: f32, key: &str, ic: &str, label: &str) -> (Rect, bool) {
    let w = draw::text_w(ui, label, ty::BODY, W::Medium) + 20.0 + 22.0;
    let r = Rect::from_min_size(Pos2::new(right - w, y), Vec2::new(w, 30.0));
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let p = ui.painter();
    p.rect_filled(r, draw::cr(CORNER), lerp_color(app.c(C::set_control), app.c(C::set_control_hover), h));
    icon(ui, ic, Pos2::new(r.left() + 10.0 + 7.0, r.center().y), 14.0, app.c(C::text_secondary));
    text(ui, p, Pos2::new(r.left() + 32.0, r.center().y), Align2::LEFT_CENTER, label, ty::BODY, W::Medium, app.c(C::text), None);
    (r, res.clicked())
}

// ---------------------------------------------------------------- History

/// Seconds east of UTC here now (Windows' zone, with its daylight saving when it's on).
pub fn utc_offset() -> i64 {
    #[cfg(windows)]
    {
        use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        let mut z = TIME_ZONE_INFORMATION::default();
        let kind = unsafe { GetTimeZoneInformation(&mut z) };
        let extra = if kind == 2 { z.DaylightBias } else { z.StandardBias };
        return -((z.Bias + extra) as i64) * 60;
    }
    #[allow(unreachable_code)]
    0
}

/// Days since 1970-01-01 as (year, month, day) (Howard Hinnant's civil_from_days).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The heading over a day's pages: Today, Yesterday, or its date.
pub fn day_label(day: i64, today: i64) -> String {
    match today - day {
        0 => crate::l10n::t("Today").to_string(),
        1 => crate::l10n::t("Yesterday").to_string(),
        _ => {
            let (y, m, d) = civil(day);
            format!("{d:02}/{m:02}/{y}")
        }
    }
}

/// A host's icon as the profile keeps it, loaded once.
pub fn site_icon(app: &mut App, ctx: &egui::Context, host: &str) -> Option<egui::TextureHandle> {
    if let Some(t) = app.icon_cache.get(host) {
        return t.clone();
    }
    let tex = crate::store::load_icon(host).map(|(size, rgba)| ctx.load_texture(format!("site:{host}"), egui::ColorImage::from_rgba_unmultiplied(size, &rgba), egui::TextureOptions::LINEAR));
    app.icon_cache.insert(host.to_string(), tex.clone());
    tex
}

/// History (pages/history_all.luau): the pages opened, newest first, under a heading per day; each with its icon,
/// title, site and time, opening in a new tab, an × to forget it. Search filters by every word typed; Clear browsing
/// data takes it all.
pub fn history(app: &mut App, ui: &mut Ui, rect: Rect) {
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, app.c(C::page));
    let (x, w, off) = column(app, ui, rect, "hist");
    let top = rect.top() + TOP - off;
    text(ui, &p, Pos2::new(x, top), Align2::LEFT_TOP, "History", ty::PAGE_TITLE, W::Medium, app.c(C::text), None);
    let cw = draw::text_w(ui, &crate::l10n::t("Clear browsing data"), ty::BODY, W::Medium) + 24.0;
    let cr_ = Rect::from_min_size(Pos2::new(x + w - cw, top - 2.0), Vec2::new(cw, 32.0));
    let (cres, ch) = app.hot(ui, cr_, "hist_clear", Sense::click());
    p.rect_filled(cr_, draw::cr(CORNER), lerp_color(app.c(C::set_control), app.c(C::set_control_hover), ch));
    text(ui, &p, cr_.center(), Align2::CENTER_CENTER, "Clear browsing data", ty::BODY, W::Medium, app.c(C::text), None);
    if cres.clicked() {
        app.push(Act::ClearData);
    }
    let sr = Rect::from_min_size(Pos2::new(cr_.left() - 8.0 - 240.0, top - 2.0), Vec2::new(240.0, 32.0));
    search_box(app, ui, sr, "hist", "Search history");

    let words: Vec<String> = app.hist_q.to_lowercase().split_whitespace().map(str::to_string).collect();
    // shortcut: the newest 400, no paging; page it if history pages ever feel slow.
    let found = app.history.memo("page", &app.hist_q, |h| {
        let mut found: Vec<crate::store::Visit> = h
            .visits
            .iter()
            .filter(|v| {
                let hay = format!("{} {}", v.url.to_lowercase(), v.title.to_lowercase());
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .cloned()
            .collect();
        found.sort_by(|a, b| b.last.cmp(&a.last));
        found.truncate(400);
        found
    });
    let mut y = top + 29.0 + 36.0;
    if found.is_empty() {
        let msg = if words.is_empty() { "Pages you open show up here." } else { "No pages match." };
        text(ui, &p, Pos2::new(x + 2.0, y), Align2::LEFT_TOP, msg, ty::BODY, W::Regular, app.c(C::text_tertiary), None);
        app.a.set("hist_h", 100.0);
        return;
    }
    let shift = utc_offset();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let today = (now + shift).div_euclid(86_400);
    let row_h = 44.0;
    let ctx = ui.ctx().clone();
    let mut i = 0;
    while i < found.len() {
        let day = (found[i].last as i64 + shift).div_euclid(86_400);
        let end = found[i..].iter().position(|v| (v.last as i64 + shift).div_euclid(86_400) != day).map(|n| i + n).unwrap_or(found.len());
        text(ui, &p, Pos2::new(x + 2.0, y), Align2::LEFT_TOP, &day_label(day, today), ty::BODY, W::Medium, app.c(C::text_secondary), None);
        y += 16.0 + 10.0;
        let g = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, (end - i) as f32 * row_h));
        // Only the rows in view are drawn; the rest only take their room.
        if g.bottom() > rect.top() && g.top() < rect.bottom() {
            p.rect_filled(g, draw::cr(12), app.c(C::group));
            for (k, v) in found[i..end].iter().enumerate() {
                let rr = Rect::from_min_size(Pos2::new(x, y + k as f32 * row_h), Vec2::new(w, row_h));
                if rr.bottom() < rect.top() || rr.top() > rect.bottom() {
                    continue;
                }
                if k > 0 {
                    p.rect_filled(Rect::from_min_size(rr.min, Vec2::new(w, 1.0)), 0.0, app.c(C::line));
                }
                let xr = Rect::from_center_size(Pos2::new(rr.right() - 16.0 - 12.0, rr.center().y), Vec2::splat(24.0));
                let (res, hv) = app.hot(ui, rr.with_max_x(xr.left() - 2.0), &format!("hist_row{}", v.url), Sense::click());
                let over = ui.ctx().pointer_hover_pos().is_some_and(|pp| rr.contains(pp));
                p.rect_filled(rr.shrink(1.0), draw::cr(10), fade(app.c(C::group_hover), hv * 0.6));
                let host = crate::web::host(&v.url);
                let ic = Pos2::new(rr.left() + 16.0 + 8.0, rr.center().y);
                match site_icon(app, &ctx, &host) {
                    Some(tex) => { p.image(tex.id(), Rect::from_center_size(ic, Vec2::splat(16.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE); }
                    None => {
                        p.rect_filled(Rect::from_center_size(ic, Vec2::splat(16.0)), draw::cr(4), app.c(C::set_control_hover));
                        let letter: String = host.trim_start_matches("www.").chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                        text(ui, &p, ic, Align2::CENTER_CENTER, &letter, ty::NOTE, W::Medium, app.c(C::text_secondary), None);
                    }
                }
                let tx = rr.left() + 16.0 + 16.0 + 12.0;
                let title = if v.title.is_empty() { v.url.as_str() } else { v.title.as_str() };
                let tr = text(ui, &p, Pos2::new(tx, rr.center().y), Align2::LEFT_CENTER, title, ty::FIELD, W::Regular, app.c(C::text), Some(w * 0.6));
                let time = {
                    let t = (v.last as i64 + shift).rem_euclid(86_400);
                    format!("{:02}:{:02}", t / 3600, t / 60 % 60)
                };
                let tmr = text(ui, &p, Pos2::new(xr.left() - 8.0, rr.center().y), Align2::RIGHT_CENTER, &time, ty::NOTE, W::Regular, app.c(C::text_tertiary), None);
                text(ui, &p, Pos2::new(tr.right() + 10.0, rr.center().y), Align2::LEFT_CENTER, &host, ty::NOTE, W::Regular, app.c(C::text_muted), Some((tmr.left() - 12.0 - tr.right() - 10.0).max(1.0)));
                if over && app.icon_button(ui, xr, &format!("hist_x{}", v.url), "x", 13.0, "Remove from history", None, true) {
                    app.push(Act::ForgetVisit(v.url.clone()));
                }
                if res.clicked() {
                    app.push(Act::OpenTab(v.url.clone()));
                }
            }
        }
        y = g.bottom() + 28.0;
        i = end;
    }
    app.a.set("hist_h", y + off - rect.top() - TOP);
}

// ---------------------------------------------------------------- Extensions

/// The enable switch: 32×18, the ink when on, its knob easing across.
fn toggle(app: &mut App, ui: &Ui, r: Rect, key: &str, on: bool) -> bool {
    let res = ui.interact(r.expand(4.0), Id::new(("ext_switch", key)), Sense::click());
    let k = app.a.to(&format!("ext_sw:{key}"), if on { 1.0 } else { 0.0 }, 200.0, crate::anim::OUT);
    let p = ui.painter();
    p.rect_filled(r, draw::cr(9), lerp_color(app.c(C::set_control_hover), app.c(C::ink), k));
    let knob = r.height() - 4.0;
    let cx = r.left() + 2.0 + knob / 2.0 + (r.width() - 4.0 - knob) * k;
    p.circle_filled(Pos2::new(cx, r.center().y), knob / 2.0, lerp_color(app.c(C::text_secondary), app.c(C::on_ink), k));
    res.clicked()
}

/// The menu an extension's row opens: its options, the toolbar pin, Remove.
fn ext_menu(e: &crate::ext::Info) -> Vec<MItem> {
    let pinned = crate::ext::pinned().contains(&e.id);
    let options = e.options.as_ref().map(|o| Act::OpenTab(e.page(o)));
    vec![
        MItem::Header(e.name.clone()),
        MItem::Row(Row { disabled: options.is_none() || !e.enabled, ..Row::new("Options", Some("sliders-horizontal"), None, options.unwrap_or(Act::None)) }),
        MItem::row(if pinned { "Unpin from toolbar" } else { "Pin to toolbar" }, Some(if pinned { "pin-off" } else { "pin" }), None, Act::ExtPin(e.id.clone())),
        MItem::Sep,
        MItem::Row(Row { danger: true, ..Row::new("Remove from Perseus", Some("trash-2"), None, Act::ExtRemove(e.id.clone())) }),
    ]
}

/// Extensions (pages/extensions.luau): the title with the search, the Store and …; Load unpacked under them; a row per
/// extension (its tile, name, version, what it does, the switch) with one wash sliding to the row under the pointer;
/// a click or right-click opens its menu. Under the list, where they come from.
pub fn extensions(app: &mut App, ui: &mut Ui, rect: Rect) {
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, app.c(C::page));
    let (x, w, off) = column(app, ui, rect, "extp");
    let top = rect.top() + TOP - off;
    text(ui, &p, Pos2::new(x, top), Align2::LEFT_TOP, "Extensions", ty::PAGE_TITLE, W::Medium, app.c(C::text), None);
    let more = Rect::from_min_size(Pos2::new(x + w - 32.0, top - 2.0), Vec2::splat(32.0));
    let store = Rect::from_min_size(Pos2::new(more.left() - 6.0 - 32.0, more.top()), Vec2::splat(32.0));
    let sr = Rect::from_min_size(Pos2::new(store.left() - 6.0 - 240.0, more.top()), Vec2::new(240.0, 32.0));
    search_box(app, ui, sr, "ext", "Search extensions");
    if glyph_button(app, ui, store, "extp_store", "store", "Chrome Web Store") {
        app.push(Act::OpenTab(crate::ext::STORE_HOME.into()));
    }
    if glyph_button(app, ui, more, "extp_more", "ellipsis", "") {
        let mut items = vec![MItem::row("Load unpacked…", Some("folder-input"), None, Act::ExtFolder)];
        if app.ext_restart {
            items.push(MItem::row("Restart to apply changes", Some("rotate-cw"), None, Act::Restart));
        }
        items.push(MItem::Sep);
        items.push(MItem::row("Allow in private windows", Some("venetian-mask"), None, Act::Settings("extensions")));
        items.push(MItem::row("Chrome Web Store", Some("arrow-up-right"), None, Act::OpenTab(crate::ext::STORE_HOME.into())));
        overlay::open_menu(app, "extp_more", more, true, items, 240.0, true);
    }
    // The actions, at the column's end under the title.
    let ay = top + 29.0 + 22.0;
    let (lr, load) = action(app, ui, x + w, ay, "extp_load", "folder-input", "Load unpacked");
    if load {
        app.push(Act::ExtFolder);
    }
    if app.ext_restart {
        let (_, restart) = action(app, ui, lr.left() - 6.0, ay, "extp_restart", "rotate-cw", "Restart to apply changes");
        if restart {
            app.push(Act::Restart);
        }
    }
    let q = app.ext_q.to_lowercase();
    let list: Vec<crate::ext::Info> = app.exts.iter().filter(|e| q.trim().is_empty() || e.name.to_lowercase().contains(q.trim()) || e.description.to_lowercase().contains(q.trim())).cloned().collect();
    let mut y = ay + 30.0 + 26.0;
    let row_h = 66.0;
    if list.is_empty() {
        let msg = if app.exts.is_empty() { "No extensions yet." } else { "No extensions match." };
        text(ui, &p, Pos2::new(x + 12.0, y + 8.0), Align2::LEFT_TOP, msg, ty::BODY, W::Regular, app.c(C::text_tertiary), None);
        y += 40.0;
    }
    // The wash: it slides to the row under the pointer, and fades when there's none.
    let pointer = ui.ctx().pointer_hover_pos();
    let hovered = list.iter().enumerate().find(|(i, _)| pointer.is_some_and(|pp| Rect::from_min_size(Pos2::new(x, y + *i as f32 * row_h), Vec2::new(w, row_h)).contains(pp))).map(|(i, _)| i);
    let wash_y = app.a.to("extp_wash_y", y + hovered.unwrap_or(0) as f32 * row_h, 90.0, crate::anim::OUT);
    let wash_a = app.a.to("extp_wash_a", if hovered.is_some() && app.menu.is_none() { 1.0 } else { 0.0 }, 120.0, crate::anim::OUT);
    if wash_a > 0.01 {
        p.rect_filled(Rect::from_min_size(Pos2::new(x, wash_y), Vec2::new(w, row_h)), draw::cr(radius::LG), fade(app.c(C::group_hover), wash_a));
    }
    for (i, e) in list.iter().enumerate() {
        let rr = Rect::from_min_size(Pos2::new(x, y + i as f32 * row_h), Vec2::new(w, row_h));
        let dim = if e.enabled { 1.0 } else { 0.5 };
        let sw = Rect::from_min_size(Pos2::new(rr.right() - 16.0 - 32.0, rr.center().y - 9.0), Vec2::new(32.0, 18.0));
        let res = ui.interact(rr.with_max_x(sw.left() - 8.0), Id::new(("extp_row", &e.id)), Sense::click());
        let tile = Rect::from_min_size(Pos2::new(rr.left() + 12.0, rr.center().y - 20.0), Vec2::splat(40.0));
        p.rect_filled(tile, draw::cr(10), app.c(C::set_control));
        icon(ui, e.glyph(), tile.center(), if e.icon.is_some() { 24.0 } else { 18.0 }, fade(app.c(C::text_secondary), dim));
        let tx = tile.right() + 14.0;
        let nr = text(ui, &p, Pos2::new(tx, rr.center().y - 10.0), Align2::LEFT_CENTER, &e.name, ty::FIELD, W::Medium, fade(app.c(C::text), dim), Some(w * 0.55));
        if !e.version.is_empty() {
            text(ui, &p, Pos2::new(nr.right() + 8.0, rr.center().y - 10.0), Align2::LEFT_CENTER, &e.version, ty::NOTE, W::Regular, fade(app.c(C::text_tertiary), dim), None);
        }
        if !e.description.is_empty() {
            text(ui, &p, Pos2::new(tx, rr.center().y + 11.0), Align2::LEFT_CENTER, &e.description, ty::NOTE, W::Regular, fade(app.c(C::text_secondary), dim), Some(sw.left() - 24.0 - tx));
        }
        if toggle(app, ui, sw, &e.id, e.enabled) {
            app.push(Act::ExtToggle(e.id.clone()));
        }
        if res.clicked() || res.secondary_clicked() {
            let at = Rect::from_min_size(ui.ctx().pointer_latest_pos().unwrap_or(rr.center()), Vec2::ZERO);
            overlay::open_menu(app, &format!("extp_menu{}", e.id), at, true, ext_menu(e), 240.0, false);
        }
    }
    y += list.len() as f32 * row_h + 16.0;
    // Private windows: whether they load these (Settings › Extensions has the same switch).
    let card = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 60.0));
    p.rect_filled(card, draw::cr(12), app.c(C::group));
    text(ui, &p, Pos2::new(x + 16.0, card.center().y - 9.0), Align2::LEFT_CENTER, "Allow in private windows", ty::FIELD, W::Regular, app.c(C::text), None);
    text(ui, &p, Pos2::new(x + 16.0, card.center().y + 10.0), Align2::LEFT_CENTER, "New private windows load your extensions.", ty::NOTE, W::Regular, app.c(C::text_tertiary), Some(w - 90.0));
    crate::settings::switch(app, ui, Rect::from_min_size(Pos2::new(card.right() - 16.0 - 32.0, card.center().y - 9.0), Vec2::new(32.0, 18.0)), "private_extensions", false);
    y = card.bottom() + 28.0;
    // Where they come from, and the way there.
    let lead = text(ui, &p, Pos2::new(x + 12.0, y), Align2::LEFT_CENTER, "Perseus runs extensions from the Chrome Web Store.", ty::BODY, W::Regular, app.c(C::text_tertiary), None);
    let label = format!("{} →", crate::l10n::t("Explore the store"));
    let lw = draw::text_w(ui, &label, ty::BODY, W::Medium);
    let link = Rect::from_min_size(Pos2::new(lead.right() + 6.0, y - 10.0), Vec2::new(lw, 20.0));
    let (lres, lh) = app.hot(ui, link, "extp_explore", Sense::click());
    text(ui, &p, Pos2::new(link.left(), y), Align2::LEFT_CENTER, &label, ty::BODY, W::Medium, lerp_color(app.c(C::text_secondary), app.c(C::text), lh), None);
    if lres.clicked() {
        app.push(Act::OpenTab(crate::ext::STORE_HOME.into()));
    }
    let _ = (Stroke::NONE, StrokeKind::Inside);
    app.a.set("extp_h", y + 40.0 + off - rect.top() - TOP);
}

#[cfg(test)]
mod tests {
    #[test]
    fn days_turn_into_dates() {
        assert_eq!(super::civil(0), (1970, 1, 1));
        assert_eq!(super::civil(20_793), (2026, 12, 6));
        assert_eq!(super::civil(11_016), (2000, 2, 29));
        assert_eq!(super::day_label(5, 5), "Today");
    }
}
