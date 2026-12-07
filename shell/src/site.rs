//! The site panels hung from the address: its favicon opens the site's information (navbar/site.luau, the person's
//! picture 6) and the sliders button the site menu (sidebar/site_menu.luau, picture 8). Both are popovers (kit/popover):
//! one at a time, they rise in like a menu and close on a press outside or Esc.
use crate::anim::{EXIT, OUT};
use crate::draw::{self, icon, text, W};
use crate::overlay::{open_menu, place, screen, MItem};
use crate::theme::{fade, hex, lerp_color, motion, radius, size, ty, C};
use crate::{Act, App, Kind};
use eframe::egui::{self, Align2, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let Some(pop) = &app.pop else { return };
    let now = app.a.now;
    let (kind, anchor, opened, closing, born) = (pop.kind, pop.anchor, pop.opened, pop.closing, pop.born);
    let enter = ((now - opened) as f32 * 1000.0 / (180.0 * app.a.scale)).clamp(0.0, 1.0);
    let exit = closing.map(|c| ((now - c) as f32 * 1000.0 / (120.0 * app.a.scale)).clamp(0.0, 1.0));
    if exit == Some(1.0) {
        app.pop = None;
        return;
    }
    app.live(ctx, enter < 1.0 || exit.is_some(), 0);
    let (alpha, k) = match exit {
        Some(e) => (1.0 - EXIT.at(e, 0.12), 1.0 - 0.02 * e),
        None => (OUT.at(enter, 0.18), 0.98 + 0.02 * OUT.at(enter, 0.18)),
    };
    let info = kind == "siteinfo";
    let (w, h) = if info { (320.0, 12.0 + 40.0 + 8.0 + 34.0 + 3.0 * 46.0 + 34.0 + 10.0) } else { (300.0, 344.0) };
    let scr = screen(app);
    let x = if info { anchor.left() - 10.0 } else { anchor.right() - w + 8.0 };
    let r = place(scr, x, anchor.bottom() + 8.0, w, h, anchor.top() - 8.0);
    // It grows from its top edge, toward the address it came from.
    let shown = Rect::from_min_size(r.min + Vec2::new(r.width() * (1.0 - k) / 2.0, 0.0), r.size() * k);
    let mut close = false;
    egui::Area::new(Id::new("site_pop")).order(Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
        let p = ui.painter().clone();
        draw::shadow(&p, shown, draw::cr(radius::XL), &draw::sh_overlay(), alpha);
        p.rect_filled(shown, draw::cr(radius::XL), fade(app.c(C::elevated), alpha));
        p.rect_stroke(shown, draw::cr(radius::XL), Stroke::new(1.0, fade(app.c(C::line_strong), alpha)), StrokeKind::Inside);
        ui.allocate_rect(r, Sense::click());
        ui.set_opacity(alpha);
        close = if info { site_info(app, ui, r) } else { site_menu(app, ui, r) };
    });
    let pressed_out = ctx.input(|i| i.pointer.any_pressed()) && ctx.pointer_hover_pos().map(|p| !r.contains(p) && !anchor.contains(p)).unwrap_or(false);
    if let Some(p) = &mut app.pop {
        if (close || (pressed_out && !born) || ctx.input(|i| i.key_pressed(egui::Key::Escape))) && p.closing.is_none() {
            p.closing = Some(now);
        }
        p.born = false;
    }
}

fn host(app: &App) -> String { app.active_tab().map(|t| t.host.clone()).unwrap_or_default() }

/// A row with a glyph, a title, an optional line under it and a trailing glyph; returns whether it was clicked.
fn row(app: &mut App, ui: &Ui, r: Rect, key: &str, ic: &str, ink: egui::Color32, title: &str, sub: Option<&str>, trail: Option<&str>, disc: bool) -> bool {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let p = ui.painter().clone();
    p.rect_filled(r, draw::cr(radius::LG), fade(app.c(C::raised), h));
    let gc = egui::Pos2::new(r.left() + if disc { 22.0 } else { 18.0 }, r.center().y);
    if disc {
        p.circle_filled(gc, 14.0, app.c(C::raised));
    }
    icon(ui, ic, gc, 15.0, ink);
    let tx = r.left() + if disc { 46.0 } else { 38.0 };
    let tw = r.right() - 30.0 - tx;
    match sub {
        Some(s) => {
            text(ui, &p, Pos2::new(tx, r.center().y - 8.0), Align2::LEFT_CENTER, title, ty::FIELD, W::Medium, app.c(C::text), Some(tw));
            text(ui, &p, Pos2::new(tx, r.center().y + 9.0), Align2::LEFT_CENTER, s, ty::SMALL, W::Regular, app.c(C::text_muted), Some(tw));
        }
        None => {
            text(ui, &p, Pos2::new(tx, r.center().y), Align2::LEFT_CENTER, title, ty::FIELD, W::Medium, app.c(C::text), Some(tw));
        }
    }
    if let Some(t) = trail {
        icon(ui, t, Pos2::new(r.right() - 16.0, r.center().y), 13.0, lerp_color(app.c(C::text_muted), app.c(C::text), h));
    }
    res.clicked()
}

/// The site's information: who it is, whether the connection is private, what's blocked, its data, Boost and its
/// settings. Returns whether it should close.
fn site_info(app: &mut App, ui: &Ui, r: Rect) -> bool {
    let p = ui.painter().clone();
    let site = host(app);
    let short = site.trim_start_matches("www.").to_string();
    let mut close = false;
    // Head: the site's icon in a tile, its domain, close.
    let tile = Rect::from_min_size(r.min + Vec2::new(12.0, 12.0), Vec2::splat(32.0));
    p.rect_filled(tile, draw::cr(radius::MD), app.c(C::raised));
    p.rect_stroke(tile, draw::cr(radius::MD), Stroke::new(1.0, app.c(C::line)), StrokeKind::Inside);
    if let Some(t) = app.active_tab().cloned() {
        crate::shell::favicon(app, ui, &t, tile.center(), 16.0);
    }
    text(ui, &p, Pos2::new(tile.right() + 12.0, tile.center().y), Align2::LEFT_CENTER, &short, ty::HEADING - 1.0, W::Semi, app.c(C::text), Some(r.width() - 110.0));
    let xr = Rect::from_center_size(Pos2::new(r.right() - 24.0, tile.center().y), Vec2::splat(26.0));
    if app.icon_button(ui, xr, "si_close", "x", 14.0, "Close", None, true) {
        close = true;
    }
    let x0 = r.left() + 6.0;
    let w = r.width() - 12.0;
    let mut y = tile.bottom() + 12.0;
    let secure = app.active_tab().map(|t| t.kind == Kind::Web).unwrap_or(false);
    let rows: [(&str, &str, egui::Color32, &str, Option<String>, &str); 5] = [
        ("si_conn", "lock", if secure { app.c(C::done) } else { app.c(C::error) }, if secure { "Connection is secure" } else { "Connection is not secure" }, None, "chevron-right"),
        ("si_track", "shield-check", app.c(C::text_secondary), "Tracking protection", Some(if app.flag("block_trackers") { "Blocking ads and trackers".into() } else { "Off for this site".into() }), "chevron-right"),
        ("si_cookies", "cookie", app.c(C::text_secondary), "Cookies and site data", Some("Manage on-device site data".into()), "chevron-right"),
        ("si_boost", "zap", app.c(C::text_secondary), "Boost", Some("Your own CSS and JavaScript for this site".into()), "chevron-right"),
        ("si_settings", "sliders-horizontal", app.c(C::text_secondary), "Site settings", None, "external-link"),
    ];
    for (key, ic, ink, title, sub, trail) in rows {
        let hh = if sub.is_some() { 46.0 } else { 34.0 };
        let rr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(w, hh));
        if row(app, ui, rr, key, ic, ink, title, sub.as_deref(), Some(trail), false) {
            let act = match key {
                "si_conn" => Act::Toast(crate::l10n::f("Information you send to {} is encrypted on its way", &[&short])),
                "si_track" => Act::Set("block_trackers", if app.flag("block_trackers") { "0" } else { "1" }.into()),
                "si_cookies" => Act::Toast(crate::l10n::f("Cookies for {} cleared", &[&short])),
                "si_boost" => Act::Toast("Boost isn't part of this rebuild".into()),
                _ => Act::Settings("privacy"),
            };
            if key == "si_settings" || key == "si_cookies" {
                close = true;
            }
            app.push(act);
        }
        y += hh;
    }
    close
}

/// The site menu: quick actions, the extensions, what the site may do, and the connection at its foot.
fn site_menu(app: &mut App, ui: &Ui, r: Rect) -> bool {
    let p = ui.painter().clone();
    let site = host(app).trim_start_matches("www.").to_string();
    let mut close = false;
    let x0 = r.left() + 10.0;
    let w = r.width() - 20.0;
    let mut y = r.top() + 10.0;
    // Quick actions: copy link, share, screenshot, reader view.
    let url = format!("https://{}/", host(app));
    let tw = (w - 3.0 * 6.0) / 4.0;
    let acts: [(&str, &str, Act); 4] = [
        ("link", "Copy link", Act::Copy(url.clone())),
        ("share", "Share", Act::Toast("Sharing isn't in this rebuild yet".into())),
        ("camera", "Screenshot", Act::Screenshot),
        ("book-open", "Reader view", Act::Toast("Reader view needs the web engine".into())),
    ];
    for (i, (ic, tip, act)) in acts.into_iter().enumerate() {
        let br = Rect::from_min_size(Pos2::new(x0 + i as f32 * (tw + 6.0), y), Vec2::new(tw, 40.0));
        let key = format!("sm_q{i}");
        let (res, h) = app.hot(ui, br, &key, Sense::click());
        let k = app.a.to(&format!("press:{key}"), if res.is_pointer_button_down_on() { motion::PRESS_SCALE } else { 1.0 }, 160.0, OUT);
        p.rect_filled(draw::scale(br, k), draw::cr(radius::LG), lerp_color(app.c(C::raised), app.c(C::selected), h));
        icon(ui, ic, br.center(), 16.0, lerp_color(app.c(C::text_secondary), app.c(C::text), h));
        app.tip.offer(&key, br, tip, None, res.hovered());
        if res.clicked() {
            // The screenshot wants the page clear of this panel.
            close |= act == Act::Screenshot;
            app.push(act);
        }
    }
    y += 40.0 + 10.0;
    // Extensions.
    y += head(app, ui, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(w, 26.0)), "Extensions", "Manage", "sm_manage", &mut close, Act::Settings("extensions"));
    // The first three that are on, each its icon (a letter without one); a click opens its popup under its tile.
    let exts: Vec<_> = app.exts.iter().filter(|e| e.enabled).take(3).cloned().collect();
    for (i, e) in exts.iter().enumerate() {
        let er = Rect::from_min_size(Pos2::new(x0 + i as f32 * 50.0, y), Vec2::new(44.0, 34.0));
        let key = format!("sm_ext{i}");
        let (res, h) = app.hot(ui, er, &key, Sense::click());
        p.rect_filled(er, draw::cr(radius::MD), lerp_color(app.c(C::raised), app.c(C::selected), h));
        if e.icon.is_some() {
            icon(ui, e.glyph(), er.center(), 18.0, app.c(C::text));
        } else {
            p.rect_filled(Rect::from_center_size(er.center(), Vec2::splat(18.0)), draw::cr(4), app.c(C::text_secondary));
            let letter: String = e.name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            text(ui, &p, er.center(), Align2::CENTER_CENTER, &letter, ty::SMALL, W::Medium, hex("1A1A18"), None);
        }
        app.tip.offer(&key, er, &e.name, None, res.hovered());
        if res.clicked() {
            // As Chrome's: at the window's right, under the bar the address is in, not under this panel's button.
            let bar = app.pop.as_ref().map(|p| p.anchor).unwrap_or(er);
            let right = ui.ctx().content_rect().right() - 8.0;
            app.ext_anchor = Rect::from_min_max(Pos2::new(right, bar.top()), Pos2::new(right, bar.bottom()));
            app.push(Act::ExtOpen(e.id.clone()));
            close = true;
        }
    }
    let ar = Rect::from_min_size(Pos2::new(x0 + 3.0 * 50.0, y), Vec2::new(44.0, 34.0));
    if app.icon_button(ui, ar, "sm_ext_add", "plus", 15.0, "Add extensions", None, true) {
        app.push(Act::Settings("extensions"));
        close = true;
    }
    y += 34.0 + 10.0;
    // What the site may do.
    let title = if site.is_empty() { "This page".to_string() } else { site.clone() };
    y += head(app, ui, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(w, 26.0)), &title, "Show all", "sm_all", &mut close, Act::Settings("privacy"));
    let on = app.flag("block_trackers");
    let rows: [(&str, &str, &str, &str); 3] = [
        ("sm_ads", "shield-check", "Ad blocking", if on { "On" } else { "Off for this site" }),
        ("sm_boost", "zap", "Boost", "Your own CSS and JavaScript"),
        ("sm_dev", "code", "Developer tools", "Closed"),
    ];
    for (key, ic, t, sub) in rows {
        let rr = Rect::from_min_size(Pos2::new(x0 - 4.0, y), Vec2::new(w + 8.0, 44.0));
        let ink = if key == "sm_ads" && on { app.c(C::text) } else { app.c(C::text_secondary) };
        if row(app, ui, rr, key, ic, ink, t, Some(sub), None, true) {
            app.push(match key {
                "sm_ads" => Act::Set("block_trackers", if on { "0" } else { "1" }.into()),
                "sm_boost" => Act::Toast("Boost isn't part of this rebuild".into()),
                _ => Act::Toast("Developer tools need the web engine".into()),
            });
        }
        y += 44.0;
    }
    // Foot: the connection's pill and More.
    let fy = r.bottom() - 10.0 - 28.0;
    let secure = app.active_tab().map(|t| t.kind == Kind::Web).unwrap_or(false);
    let label = if secure { "Secure" } else { "Not secure" };
    let pw = draw::text_w(ui, label, ty::BODY, W::Medium) + 40.0;
    let pr = Rect::from_min_size(Pos2::new(x0, fy), Vec2::new(pw, 28.0));
    let (pres, ph) = app.hot(ui, pr, "sm_secure", Sense::click());
    p.rect_filled(pr, draw::cr(14), lerp_color(app.c(C::raised), app.c(C::selected), ph));
    icon(ui, "lock", Pos2::new(pr.left() + 16.0, pr.center().y), 13.0, app.c(C::text_secondary));
    text(ui, &p, Pos2::new(pr.left() + 28.0, pr.center().y), Align2::LEFT_CENTER, label, ty::BODY, W::Medium, app.c(C::text), None);
    if pres.clicked() {
        app.push(Act::Toast(if secure { crate::l10n::f("Connection to {} is secure", &[&site]) } else { "This page is part of the browser".into() }));
    }
    let mr = Rect::from_min_size(Pos2::new(r.right() - 10.0 - 28.0, fy), Vec2::splat(28.0));
    if app.icon_button(ui, mr, "sm_more", "ellipsis", 15.0, "More", None, true) {
        let items = vec![
            MItem::row("Copy address", Some("link"), None, Act::Copy(url)),
            MItem::row("Move to a new window", Some("app-window"), None, Act::Toast("One window in this rebuild".into())),
            MItem::Sep,
            MItem::row("All site settings…", Some("settings"), None, Act::Settings("privacy")),
        ];
        open_menu(app, "site_more", mr, true, items, size::MENU_W, true);
    }
    close
}

/// A section's head: its name, and a link at its end.
fn head(app: &mut App, ui: &Ui, r: Rect, name: &str, link: &str, key: &str, close: &mut bool, act: Act) -> f32 {
    let p = ui.painter().clone();
    text(ui, &p, Pos2::new(r.left() + 2.0, r.center().y), Align2::LEFT_CENTER, name, ty::SMALL, W::Medium, app.c(C::text_tertiary), Some(r.width() - 90.0));
    let lw = draw::text_w(ui, link, ty::SMALL, W::Regular) + 8.0;
    let lr = Rect::from_min_size(Pos2::new(r.right() - lw, r.top()), Vec2::new(lw, r.height()));
    let (res, h) = app.hot(ui, lr, key, Sense::click());
    text(ui, &p, Pos2::new(lr.right() - 2.0, r.center().y), Align2::RIGHT_CENTER, link, ty::SMALL, W::Regular, lerp_color(app.c(C::text_secondary), app.c(C::text), h), None);
    if res.clicked() {
        app.push(act);
        *close = true;
    }
    r.height() + 4.0
}
