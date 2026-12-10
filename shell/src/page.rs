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
        Kind::History => crate::pages::history(app, &mut child, rect),
        Kind::Extensions => crate::pages::extensions(app, &mut child, rect),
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
    // Arriving, once per tab (newtab/init.luau `enter`): the wind swoops across behind it all over 2 s, and the orb comes
    // out of a 12-point blur over 900 ms, 120 ms in, nothing moving; the field is whole from the first frame. Both move
    // on with each frame shown, at most 1/20 s a frame, so a slow first frame doesn't use them up unseen.
    let dt = ui.input(|i| i.unstable_dt).min(1.0 / 20.0);
    let reduced = app.flag("reduce_motion");
    let skey = format!("nt_swoop:{}", app.active);
    let st = if reduced { crate::swoop::SECONDS } else { (app.a.peek(&skey).unwrap_or(0.0) + dt).min(crate::swoop::SECONDS) };
    app.a.set(&skey, st);
    if st < crate::swoop::SECONDS {
        let (bg, text_c) = (app.c(C::page), app.c(C::text));
        crate::swoop::paint(&p, rect, st / crate::swoop::SECONDS, lerp_color(bg, text_c, 0.04), lerp_color(bg, text_c, 0.1));
    }
    let okey = format!("nt_orb_in:{}", app.active);
    let ot = if reduced { 0.9 } else { (app.a.peek(&okey).unwrap_or(-0.12) + dt).min(0.9) };
    app.a.set(&okey, ot);
    let orb_k = crate::anim::OUT.at((ot / 0.9).max(0.0), 0.9);
    // The blur, as dots grown soft and faint that sharpen into place.
    let soft = 1.0 - orb_k;
    // Where the orb was, Perseus's helmeted head (the app's mark) in the orb's dither: dots on a staggered grid, as many
    // as the figure fills each cell, brighter toward the light. The light circles slowly, so the shading turns over it.
    let c = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.36);
    let rad: f32 = 70.0;
    let t = app.a.now as f32;
    let step: f32 = 3.0;
    let mask = mark_mask();
    let (lx, ly) = ((t * 0.35).cos(), (t * 0.35).sin());
    let mut yy = -rad;
    while yy <= rad {
        let mut xx = -rad;
        let row = ((yy + rad) / step) as i32;
        let off = if row % 2 == 0 { 0.0 } else { step / 2.0 };
        while xx <= rad {
            let (px, py) = (xx + off, yy);
            let (u, v) = (px / rad * 0.5 + 0.5, py / rad * 0.5 + 0.5);
            let m = if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) { mask[(v * (MASK - 1) as f32).round() as usize * MASK + (u * (MASK - 1) as f32).round() as usize] } else { 0.0 };
            if m > 0.08 {
                let top = (0.5 - py / rad * 0.5).clamp(0.0, 1.0);
                let side = (0.5 + 0.5 * (px * lx + py * ly) / rad).clamp(0.0, 1.0);
                let lit = 0.55 * top + 0.45 * side;
                let keep = m * (0.6 + 0.4 * lit);
                let hash = (((px * 12.9898 + py * 78.233).sin() * 43758.547).fract()).abs();
                if hash < keep {
                    let a = (0.45 + 0.55 * lit) * (0.9 + 0.1 * (t * 1.3 + px * 0.05).sin());
                    p.circle_filled(c + Vec2::new(px, py), (0.7 + 0.35 * lit) * (1.0 + 1.6 * soft), fade(app.c(C::text), a * orb_k / (1.0 + 2.0 * soft)));
                }
            }
            xx += step;
        }
        yy += step;
    }
    // The light turns slowly: after the entrance, 10 frames a second is enough, and none when unfocused or still.
    let focused = ui.input(|i| i.viewport().focused).unwrap_or(true);
    app.live(ui.ctx(), st < crate::swoop::SECONDS || ot < 0.9, if focused && !reduced { 100 } else { 0 });
    // The field.
    let w = (rect.width() - 80.0).min(634.0);
    let field = Rect::from_center_size(Pos2::new(rect.center().x, c.y + rad + 86.0), Vec2::new(w, 46.0));
    crate::overlay::new_tab_field(app, ui, field);
    // Report bug, at the page's bottom left (feedback's button, newtab/quiet's look): Send feedback, as a bug.
    let label = crate::l10n::t("Report bug").to_string();
    let bw = draw::text_w(ui, &label, ty::LABEL, W::Medium) + 36.0;
    let br = Rect::from_min_size(Pos2::new(rect.left() + 14.0, rect.bottom() - 14.0 - 28.0), Vec2::new(bw, 28.0));
    let (bres, bh) = app.hot(ui, br, "nt_report_bug", Sense::click());
    p.rect_filled(br, draw::cr(8), fade(app.c(C::raised), 0.55 + 0.45 * bh));
    icon(ui, "bug", Pos2::new(br.left() + 16.0, br.center().y), 13.0, app.c(C::text_secondary));
    text(ui, &p, Pos2::new(br.left() + 28.0, br.center().y), Align2::LEFT_CENTER, &label, ty::LABEL, W::Medium, lerp_color(app.c(C::text_secondary), app.c(C::text), bh), None);
    if bres.clicked() {
        app.push(Act::Feedback);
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

/// The new tab's mark as a picture for the zgx shell (ui/newtab.luau shows it as `host:nt_mark`): `new_tab`'s dots,
/// the same figure, light and entrance (`orb_k` 0 to 1), in a 150-point square at `scale` pixels a point. On a light
/// page (`light`) the dark dots are fainter to the eye than light ones on dark: they come out bigger and denser.
#[allow(dead_code)]
pub fn mark_rgba(t: f32, orb_k: f32, ink: Color32, scale: f32, light: bool) -> (u32, u32, Vec<u8>) {
    let (a_k, r_k) = if light { (1.5, 1.2) } else { (1.0, 1.0) };
    let side = (150.0 * scale).round() as u32;
    let mut px_buf = vec![0u8; (side * side * 4) as usize];
    let [ir, ig, ib, ia] = ink.to_srgba_unmultiplied();
    let soft = 1.0 - orb_k;
    let (rad, step, mask) = (70.0f32, 3.0f32, mark_mask());
    let (lx, ly) = ((t * 0.35).cos(), (t * 0.35).sin());
    let mut yy = -rad;
    while yy <= rad {
        let row = ((yy + rad) / step) as i32;
        let off = if row % 2 == 0 { 0.0 } else { step / 2.0 };
        let mut xx = -rad;
        while xx <= rad {
            let (px, py) = (xx + off, yy);
            let (u, v) = (px / rad * 0.5 + 0.5, py / rad * 0.5 + 0.5);
            let m = if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) { mask[(v * (MASK - 1) as f32).round() as usize * MASK + (u * (MASK - 1) as f32).round() as usize] } else { 0.0 };
            if m > 0.08 {
                let top = (0.5 - py / rad * 0.5).clamp(0.0, 1.0);
                let lit_side = (0.5 + 0.5 * (px * lx + py * ly) / rad).clamp(0.0, 1.0);
                let lit = 0.55 * top + 0.45 * lit_side;
                let keep = m * (0.6 + 0.4 * lit);
                let hash = (((px * 12.9898 + py * 78.233).sin() * 43758.547).fract()).abs();
                if hash < keep {
                    let a = a_k * (0.45 + 0.55 * lit) * (0.9 + 0.1 * (t * 1.3 + px * 0.05).sin()) * orb_k / (1.0 + 2.0 * soft);
                    let r = r_k * (0.7 + 0.35 * lit) * (1.0 + 1.6 * soft) * scale;
                    let (cx, cy) = ((75.0 + px) * scale, (75.0 + py) * scale);
                    let (x0, x1) = ((cx - r - 1.0).max(0.0) as u32, ((cx + r + 1.0) as u32).min(side - 1));
                    let (y0, y1) = ((cy - r - 1.0).max(0.0) as u32, ((cy + r + 1.0) as u32).min(side - 1));
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                            let cov = (r - d + 0.5).clamp(0.0, 1.0) * a.clamp(0.0, 1.0) * ia as f32;
                            let i = ((y * side + x) * 4) as usize;
                            if cov > px_buf[i + 3] as f32 {
                                px_buf[i..i + 4].copy_from_slice(&[ir, ig, ib, cov as u8]);
                            }
                        }
                    }
                }
            }
            xx += step;
        }
        yy += step;
    }
    (side, side, px_buf)
}

/// The mark's grid: how much of each cell of the logo the white figure covers (its pixels box-averaged).
const MASK: usize = 64;

fn mark_mask() -> &'static [f32] {
    static M: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        let mut m = vec![0.0; MASK * MASK];
        let Ok(img) = image::load_from_memory(include_bytes!("../assets/perseus.png")).map(|i| i.to_rgba8()) else { return m };
        let (bx, by) = (img.width() as usize / MASK, img.height() as usize / MASK);
        for gy in 0..MASK {
            for gx in 0..MASK {
                let mut s = 0.0;
                for y in 0..by {
                    for x in 0..bx {
                        let px = img.get_pixel((gx * bx + x) as u32, (gy * by + y) as u32);
                        s += (px[0] as f32 + px[1] as f32 + px[2] as f32) / 765.0 * px[3] as f32 / 255.0;
                    }
                }
                m[gy * MASK + gx] = s / (bx * by).max(1) as f32;
            }
        }
        m
    })
}

#[test]
fn the_mark_is_the_logos_figure() {
    let m = mark_mask();
    let covered = m.iter().filter(|v| **v > 0.5).count();
    assert!(covered > MASK * MASK / 8 && covered < MASK * MASK * 7 / 8, "{covered}");
}

/// What a private window does, as its new tab says it (features/private `FEATURES`, the ones this browser keeps).
fn private_features(app: &App) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut v = vec![
        ("history", "Forgets everything", "No history, cookies, logins or cache"),
        if app.flag("private_extensions") { ("puzzle", "Extensions run", "As Settings › Extensions allows") } else { ("puzzle", "No extensions", "None of them run in this window") },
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
