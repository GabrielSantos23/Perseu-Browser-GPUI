//! What the page card shows: a web page (CEF's window, placed after the frame), or the shell's own new tab and
//! Settings.
use crate::draw::{self, icon, text, W};
use crate::theme::{fade, lerp_color, radius, ty, C};
use crate::{settings, Act, App, Kind};
use eframe::egui::{Align2, Color32, Id, Pos2, Rect, Sense, Ui, Vec2};

pub fn draw(app: &mut App, ui: &mut Ui, rect: Rect, r: u8, round_top: bool) {
    let kind = app.active_tab().map(|t| t.kind).unwrap_or(Kind::NewTab);
    let mut child = ui.new_child(eframe::egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect.shrink2(Vec2::new(0.0, 1.0)).intersect(ui.clip_rect()));
    match kind {
        Kind::Settings => settings::draw(app, &mut child, rect),
        Kind::NewTab => new_tab(app, &mut child, rect),
        Kind::Web => web(app, &mut child, rect, r, round_top),
    }
}

/// The new tab (features/newtab; the person's pictures 4–6): a dithered orb over the large field (pill, "Search" and
/// "Ask" chips, the mic), the toolbar's tools at the top right, the Appearance button at the bottom right.
fn new_tab(app: &mut App, ui: &mut Ui, rect: Rect) {
    if crate::store::private() {
        return private_new_tab(app, ui, rect);
    }
    let p = ui.painter().clone();
    // The orb: dots on a grid inside a disc, dense and bright at its top, sparse below (kit/orb's dither, estimated).
    let c = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.36);
    let rad: f32 = 62.0;
    let t = app.a.now as f32;
    let step: f32 = 4.0;
    let mut yy = -rad;
    while yy <= rad {
        let mut xx = -rad;
        let row = ((yy + rad) / step) as i32;
        let off = if row % 2 == 0 { 0.0 } else { step / 2.0 };
        while xx <= rad {
            let (px, py) = (xx + off, yy);
            let d = (px * px + py * py).sqrt();
            if d <= rad {
                let lit = (0.5 - py / rad * 0.5).clamp(0.0, 1.0); // 1 at the top, 0 at the bottom
                let shade = (1.0 - (d / rad).powf(3.0)).max(0.0);
                let keep = lit * 0.8 + 0.2;
                let hash = (((px * 12.9898 + py * 78.233).sin() * 43758.547).fract()).abs();
                if hash < keep {
                    let a = (0.25 + 0.75 * lit) * (0.35 + 0.65 * shade) * (0.9 + 0.1 * (t * 1.3 + px * 0.05).sin());
                    p.circle_filled(c + Vec2::new(px, py), 0.9 + 0.35 * lit, fade(app.c(C::text), a));
                }
            }
            xx += step;
        }
        yy += step;
    }
    app.a.busy = true;
    // The field.
    let w = (rect.width() - 80.0).min(634.0);
    let field = Rect::from_center_size(Pos2::new(rect.center().x, c.y + rad + 94.0), Vec2::new(w, 46.0));
    let (res, h) = app.hot(ui, field, "nt_field", Sense::click());
    draw::shadow(&p, field, draw::cr(23), &[(10.0, 30.0, Color32::from_black_alpha(0x59))], 1.0);
    p.rect_filled(field, draw::cr(23), lerp_color(app.c(C::panel), app.c(C::raised), h * 0.6));
    p.rect_stroke(field, draw::cr(23), eframe::egui::Stroke::new(1.0, app.c(C::line)), eframe::egui::StrokeKind::Inside);
    text(ui, &p, Pos2::new(field.left() + 16.0, field.center().y), Align2::LEFT_CENTER, "Search or type a URL", ty::FIELD, W::Regular, app.c(C::text_muted), None);
    let ask_w = draw::text_w(ui, "Ask", ty::LABEL, W::Medium) + 30.0;
    let search_w = draw::text_w(ui, "Search", ty::LABEL, W::Medium) + 32.0;
    let ar = Rect::from_min_size(Pos2::new(field.right() - 8.0 - ask_w, field.center().y - 13.0), Vec2::new(ask_w, 26.0));
    let sr = Rect::from_min_size(Pos2::new(ar.left() - 4.0 - search_w, ar.top()), Vec2::new(search_w, 26.0));
    p.rect_filled(sr, draw::cr(13), app.c(C::raised));
    icon(ui, "search", Pos2::new(sr.left() + 13.0, sr.center().y), 12.0, app.c(C::text));
    text(ui, &p, Pos2::new(sr.left() + 22.0, sr.center().y), Align2::LEFT_CENTER, "Search", ty::LABEL, W::Medium, app.c(C::text), None);
    icon(ui, "sparkles", Pos2::new(ar.left() + 12.0, ar.center().y), 12.0, app.c(C::text_secondary));
    text(ui, &p, Pos2::new(ar.left() + 21.0, ar.center().y), Align2::LEFT_CENTER, "Ask", ty::LABEL, W::Medium, app.c(C::text_secondary), None);
    icon(ui, "mic", Pos2::new(sr.left() - 18.0, field.center().y), 14.0, app.c(C::text_tertiary));
    if res.clicked() {
        app.omni_anchor(field);
        app.push(Act::Omnibox);
    }
    // With no bar over it, the toolbar's tools sit at the page's top right.
    let mut x = rect.right() - 14.0 - 26.0;
    for (key, ic, tip) in crate::shell::toolbar(app, false).into_iter().rev() {
        let br = Rect::from_min_size(Pos2::new(x, rect.top() + 10.0), Vec2::splat(26.0));
        let k = if key == "bar_dl" { "nt_dl" } else if key == "bar_ext" { "nt_ext" } else { key };
        if app.icon_button(ui, br, k, ic, 15.0, tip, None, true) {
            crate::shell::tool_click(app, k, br);
        }
        x -= 30.0;
    }
    let pal = Rect::from_min_size(Pos2::new(rect.right() - 14.0 - 26.0, rect.bottom() - 14.0 - 26.0), Vec2::splat(26.0));
    // The Appearance tray (newtab/appearance.luau) rises from it.
    if app.icon_button(ui, pal, "nt_palette", "palette", 15.0, "Appearance", None, true) {
        crate::overlay::toggle_pop(app, "appearance", pal);
    }
}

/// What a private window does, as its new tab says it (features/private `FEATURES`, the ones this browser keeps).
fn private_features(app: &App) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut v = vec![
        ("history", "Forgets everything", "No history, cookies, logins or cache"),
        ("puzzle", "No extensions", "None of them run in this window"),
        ("video", "Camera and microphone ask", "Every time, site by site"),
    ];
    if !app.flag("allow_screenshots") {
        v.push(("eye-off", "No screen capture", "Hidden from screenshots and screen sharing"));
    }
    v
}

/// A private window's new tab (features/newtab + features/private): the mask in its violet circle, "Private window"
/// and what it promises where the orb would be, the field, then the panel: Hide My Location and what this window
/// does. It arrives as Ask's does: out of nothing over 900 ms, 120 ms in (the original also comes into focus from a
/// 12-point blur; here it rises into place instead).
fn private_new_tab(app: &mut App, ui: &mut Ui, rect: Rect) {
    let p = ui.painter().clone();
    // Its progress moves on with each frame shown, a frame counting for at most 1/20 s: by the clock, the window's
    // first slow frames (CEF starting, the fonts) used the whole 900 ms before anything was on screen.
    let key = format!("nt_private_in:{}", app.active);
    let dt = ui.input(|i| i.unstable_dt).min(1.0 / 20.0);
    // From 120 ms before 0: the delay, then the 900.
    let t = (app.a.peek(&key).unwrap_or(-0.12) + dt).min(0.9);
    app.a.set(&key, t);
    if t < 0.9 {
        app.a.busy = true;
    }
    let k = crate::anim::OUT.at((t / 0.9).max(0.0), 0.9);
    // The swoop crosses behind it all, from the page's first frame, over 2 s of frames.
    let skey = format!("nt_swoop:{}", app.active);
    let st = (app.a.peek(&skey).unwrap_or(0.0) + dt).min(crate::swoop::SECONDS);
    app.a.set(&skey, st);
    if st < crate::swoop::SECONDS {
        app.a.busy = true;
        let ink = |h: &str| crate::theme::private_tint(crate::theme::hex(h));
        crate::swoop::paint(&p, rect, st / crate::swoop::SECONDS, ink("292926"), ink("383733"));
    }
    let panel_k = ((k - 0.2) / 0.8).clamp(0.0, 1.0);
    let accent = crate::theme::hex(crate::theme::PRIVATE_ACCENT);
    let w = (rect.width() - 80.0).min(634.0);
    let feats = private_features(app);
    let rows = feats.len().div_ceil(2) as f32;
    let block_h = 150.0 + 46.0 + 32.0 + 56.0 + 18.0 + 24.0 + rows * 40.0;
    let top = (rect.center().y - block_h / 2.0).max(rect.top() + 36.0);
    let rise = 10.0 * (1.0 - k);
    // The mark and its words.
    let mc = Pos2::new(rect.center().x, top + 22.0 + rise);
    p.circle_filled(mc, 22.0 * (0.92 + 0.08 * k), fade(fade(accent, 0.16), k));
    icon(ui, "venetian-mask", mc, 20.0, fade(accent, k));
    text(ui, &p, Pos2::new(mc.x, top + 44.0 + 12.0 + 18.0 + rise), Align2::CENTER_CENTER, "Private window", ty::DISPLAY, W::Medium, fade(app.c(C::text), k), None);
    text(ui, &p, Pos2::new(mc.x, top + 44.0 + 12.0 + 44.0 + rise), Align2::CENTER_CENTER, "Nothing here is saved. Close the window and it's all gone.", ty::BODY, W::Regular, fade(app.c(C::text_tertiary), k), Some(w));
    // The field.
    let field = Rect::from_min_size(Pos2::new(rect.center().x - w / 2.0, top + 150.0), Vec2::new(w, 46.0));
    let (res, h) = app.hot(ui, field, "nt_field", Sense::click());
    draw::shadow(&p, field, draw::cr(23), &[(10.0, 30.0, Color32::from_black_alpha(0x59))], 1.0);
    p.rect_filled(field, draw::cr(23), lerp_color(app.c(C::panel), app.c(C::raised), h * 0.6));
    p.rect_stroke(field, draw::cr(23), eframe::egui::Stroke::new(1.0, app.c(C::line)), eframe::egui::StrokeKind::Inside);
    icon(ui, "search", Pos2::new(field.left() + 20.0, field.center().y), 14.0, app.c(C::text_tertiary));
    text(ui, &p, Pos2::new(field.left() + 36.0, field.center().y), Align2::LEFT_CENTER, "Search privately or type a URL", ty::FIELD, W::Regular, app.c(C::text_muted), None);
    if res.clicked() {
        app.omni_anchor(field);
        app.push(Act::Omnibox);
    }
    // Hide My Location, in its card.
    let card = Rect::from_min_size(Pos2::new(field.left(), field.bottom() + 32.0 + 8.0 * (1.0 - panel_k)), Vec2::new(w, 56.0));
    let (cres, ch) = app.hot(ui, card, "nt_hide_location", Sense::click());
    p.rect_filled(card, draw::cr(radius::LG), fade(lerp_color(app.c(C::elevated), app.c(C::raised), ch * 0.5), panel_k));
    p.rect_stroke(card, draw::cr(radius::LG), eframe::egui::Stroke::new(1.0, fade(app.c(C::line_subtle), panel_k)), eframe::egui::StrokeKind::Inside);
    let tile = Rect::from_min_size(Pos2::new(card.left() + 14.0, card.center().y - 15.0), Vec2::splat(30.0));
    p.rect_filled(tile, draw::cr(radius::MD), fade(app.c(C::raised), panel_k));
    icon(ui, "map-pin-off", tile.center(), 15.0, fade(app.c(C::text_secondary), panel_k));
    let tx = tile.right() + 12.0;
    let tw = card.right() - 14.0 - 32.0 - 12.0 - tx;
    text(ui, &p, Pos2::new(tx, card.top() + 19.0), Align2::LEFT_CENTER, "Hide My Location", ty::BODY, W::Medium, fade(app.c(C::text), panel_k), Some(tw));
    text(ui, &p, Pos2::new(tx, card.top() + 37.0), Align2::LEFT_CENTER, "No location, and every tab reports UTC time and US English. Your IP address stays visible.", ty::LABEL, W::Regular, fade(app.c(C::text_tertiary), panel_k), Some(tw));
    settings::switch(app, ui, Rect::from_min_size(Pos2::new(card.right() - 14.0 - 32.0, card.center().y - 9.0), Vec2::new(32.0, 18.0)), "hide_location", false);
    if cres.clicked() {
        app.push(Act::Set("hide_location", if app.flag("hide_location") { "0" } else { "1" }.into()));
    }
    // What this window does, in two columns.
    let sy = card.bottom() + 18.0;
    text(ui, &p, Pos2::new(card.left() + 4.0, sy + 6.0), Align2::LEFT_CENTER, "THIS WINDOW", ty::SECTION, W::Medium, fade(app.c(C::text_muted), panel_k), None);
    let col_w = (w - 8.0 - 24.0) / 2.0;
    for (i, (ic, title, desc)) in feats.iter().enumerate() {
        let x = card.left() + 4.0 + (i % 2) as f32 * (col_w + 24.0);
        let y = sy + 24.0 + (i / 2) as f32 * 40.0;
        let t = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(26.0));
        p.rect_filled(t, draw::cr(radius::MD), fade(app.c(C::raised), panel_k));
        icon(ui, ic, t.center(), 13.0, fade(app.c(C::text_secondary), panel_k));
        text(ui, &p, Pos2::new(t.right() + 10.0, y + 6.0), Align2::LEFT_CENTER, title, ty::BODY, W::Medium, fade(app.c(C::text_body), panel_k), Some(col_w - 36.0));
        text(ui, &p, Pos2::new(t.right() + 10.0, y + 21.0), Align2::LEFT_CENTER, desc, ty::LABEL, W::Regular, fade(app.c(C::text_tertiary), panel_k), Some(col_w - 36.0));
    }
    // The toolbar's tools, as on the usual new tab.
    let mut x = rect.right() - 14.0 - 26.0;
    for (key, ic, tip) in crate::shell::toolbar(app, false).into_iter().rev() {
        let br = Rect::from_min_size(Pos2::new(x, rect.top() + 10.0), Vec2::splat(26.0));
        let k = if key == "bar_dl" { "nt_dl" } else if key == "bar_ext" { "nt_ext" } else { key };
        if app.icon_button(ui, br, k, ic, 15.0, tip, None, true) {
            crate::shell::tool_click(app, k, br);
        }
        x -= 30.0;
    }
}

/// A web page: CEF's window goes on this rect once the frame is drawn (`web::Web::layout`); until it paints, or while
/// the tab sleeps, the card shows its own colour. In split view the two tabs share it, a handle between them that
/// drags, the active one ringed.
fn web(app: &mut App, ui: &mut Ui, rect: Rect, r: u8, round_top: bool) {
    const GAP: f32 = 8.0;
    let p = ui.painter().clone();
    ui.interact(rect, Id::new("page_bg"), Sense::hover());
    let split = app.split.filter(|(a, b, _)| app.active == *a || app.active == *b);
    let sides = match split {
        None => vec![(app.active, rect)],
        Some((a, b, share)) => {
            let x = rect.left() + rect.width() * share;
            let bar = Rect::from_min_max(Pos2::new(x - GAP / 2.0, rect.top()), Pos2::new(x + GAP / 2.0, rect.bottom()));
            p.rect_filled(bar, 0.0, app.c(C::window));
            let res = ui.interact(bar, Id::new("split_bar"), Sense::drag());
            if let Some(at) = res.interact_pointer_pos().filter(|_| res.dragged()) {
                app.split = Some((a, b, ((at.x - rect.left()) / rect.width()).clamp(0.2, 0.8)));
            }
            let h = app.a.to("hot:split_bar", if res.hovered() || res.dragged() { 1.0 } else { 0.0 }, crate::theme::motion::FAST, crate::anim::OUT);
            if h > 0.0 {
                ui.ctx().set_cursor_icon(eframe::egui::CursorIcon::ResizeHorizontal);
            }
            p.rect_filled(Rect::from_center_size(bar.center(), Vec2::new(3.0, 40.0)), draw::cr(2), lerp_color(app.c(C::line_strong), app.c(C::text_tertiary), h));
            let left = Rect::from_min_max(rect.min, Pos2::new(bar.left(), rect.bottom()));
            let right = Rect::from_min_max(Pos2::new(bar.right(), rect.top()), rect.max);
            let ring = if app.active == a { left } else { right };
            p.rect_stroke(ring.expand(1.0), draw::cr(r), eframe::egui::Stroke::new(1.5, app.c(C::line_focus)), eframe::egui::StrokeKind::Outside);
            vec![(a, left), (b, right)]
        }
    };
    for (id, side) in sides {
        if let Some(v) = app.tab(id).and_then(|t| t.veil.clone()) {
            app.a.busy = true;
            let f = v.focus(app.a.now);
            // inOutSine.
            let e = 0.5 - 0.5 * (std::f32::consts::PI * f).cos();
            let scale = 1.04 - 0.04 * e;
            let rr = side.expand(0.0);
            // Cover: the picture's middle at the card's shape, cropped tighter while it's scaled up.
            let tex = v.sharp.size_vec2();
            let (ta, ra) = (tex.x / tex.y.max(1.0), rr.width() / rr.height().max(1.0));
            let (mut uw, mut uh) = if ta > ra { (ra / ta, 1.0) } else { (1.0, ta / ra) };
            uw /= scale;
            uh /= scale;
            // The page's top is what it showed: crop from the top, not the middle.
            let uv = Rect::from_min_size(Pos2::new((1.0 - uw) / 2.0, 0.0), Vec2::new(uw, uh));
            let img = |t: &eframe::egui::TextureHandle, a: f32| {
                eframe::egui::Image::from_texture(eframe::egui::load::SizedTexture::from_handle(t)).uv(uv).corner_radius(draw::cr(r)).tint(crate::theme::fade(Color32::WHITE, a)).paint_at(ui, rr);
            };
            img(&v.sharp, 1.0);
            img(&v.soft, 1.0 - e);
        } else if app.tab(id).is_some_and(|t| t.asleep) {
            let note = Rect::from_center_size(side.center(), Vec2::new(260.0, 44.0));
            p.rect_filled(note, draw::cr(radius::XL), app.c(C::elevated));
            text(ui, &p, note.center(), Align2::CENTER_CENTER, "This tab was asleep — it wakes as you open it", ty::LABEL, W::Regular, app.c(C::text_secondary), None);
        }
        app.page_rects.push((id, side, r as f32, round_top));
    }
}
