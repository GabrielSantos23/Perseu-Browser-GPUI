//! The Appearance tray (features/newtab/appearance.luau; the person's pictures 4 and 5): the mode (Auto, Light,
//! Dark), the eight presets as little windows, the seed colours and a custom picker, and Customize (the picker field,
//! the colour's hex, text size). It rises from the new tab's palette button.
use crate::anim::{EXIT, OUT};
use crate::draw::{self, icon, text, W};
use crate::overlay::{place, screen};
use crate::theme::{fade, from_oklab, hex, lch, lerp_color, motion, oklab, Palette, C, PRESET_ORDER, SEEDS};
use crate::{Act, App};
use eframe::egui::{self, Align2, Color32, Id, Mesh, Order, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2};

const W_TRAY: f32 = 330.0;
const PAD: f32 = 14.0;
const FIELD_H: f32 = 180.0;

fn height(custom: bool) -> f32 {
    let presets = 2.0 * (44.0 + 6.0 + 16.0) + 10.0;
    PAD + 36.0 + 12.0 + if custom { 0.0 } else { presets + 14.0 } + 24.0 + 12.0 + 32.0 + if custom { 8.0 + FIELD_H + 10.0 + 34.0 + 14.0 + 30.0 } else { 0.0 } + 8.0 + 32.0 + PAD - 4.0
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let Some(pop) = &app.pop else { return };
    let now = app.a.now;
    let (anchor, opened, closing, born) = (pop.anchor, pop.opened, pop.closing, pop.born);
    let enter = ((now - opened) as f32 * 1000.0 / (motion::MEDIUM * app.a.scale)).clamp(0.0, 1.0);
    let exit = closing.map(|c| ((now - c) as f32 * 1000.0 / (120.0 * app.a.scale)).clamp(0.0, 1.0));
    if exit == Some(1.0) {
        app.pop = None;
        return;
    }
    app.live(ctx, enter < 1.0 || exit.is_some(), 0);
    let (alpha, rise) = match exit {
        Some(e) => (1.0 - EXIT.at(e, 0.12), 6.0 * e),
        None => (OUT.at(enter, 0.2), 8.0 * (1.0 - OUT.at(enter, 0.2))),
    };
    let scr = screen(app);
    let custom = app.tray_custom;
    let h = app.a.to("tray_h", height(custom), 260.0, OUT);
    let r = place(scr, anchor.right() - W_TRAY, anchor.top() - 10.0 - h, W_TRAY, h, anchor.top() - 10.0).translate(Vec2::new(0.0, rise));
    app.tray_rect = Some((r, now));
    let mut close = false;
    egui::Area::new(Id::new("tray")).order(Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
        let p = ui.painter().with_clip_rect(r.expand(30.0));
        draw::shadow(&p, r, draw::cr(18), &draw::sh_overlay(), alpha);
        p.rect_filled(r, draw::cr(18), fade(app.c(C::elevated), alpha));
        p.rect_stroke(r, draw::cr(18), Stroke::new(1.0, fade(app.c(C::line), alpha)), StrokeKind::Inside);
        ui.allocate_rect(r, Sense::click());
        ui.set_clip_rect(r);
        ui.set_opacity(alpha);
        let p = ui.painter().clone();
        let x0 = r.left() + PAD;
        let inner_w = W_TRAY - 2.0 * PAD;
        let mut y = r.top() + PAD;
        // Mode.
        mode(app, ui, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(inner_w, 36.0)));
        y += 36.0 + 12.0;
        // Presets, hidden while customizing (picture 5).
        if !custom {
            let tw = (inner_w - 3.0 * 8.0) / 4.0;
            for (i, (id, name)) in PRESET_ORDER.iter().enumerate() {
                let (row, col) = (i / 4, i % 4);
                let tr = Rect::from_min_size(Pos2::new(x0 + col as f32 * (tw + 8.0), y + row as f32 * (44.0 + 6.0 + 16.0 + 10.0)), Vec2::new(tw, 44.0));
                preset_tile(app, ui, tr, id, name);
            }
            y += 2.0 * (44.0 + 6.0 + 16.0) + 10.0 + 14.0;
        }
        // Seeds and the custom picker's swatch.
        let sw = seeds_w(20.0, 0.0) + 20.0;
        let gap = (inner_w - sw - 8.0) / 8.0;
        seeds(app, ui, Pos2::new(x0 + 2.0, y + 12.0), 20.0, gap);
        let rainbow = Pos2::new(x0 + 2.0 + 8.0 * (20.0 + gap) + 10.0, y + 12.0);
        rainbow_dot(app, ui, rainbow);
        y += 24.0 + 12.0;
        // Customize.
        let cr = Rect::from_min_size(Pos2::new(x0 - 6.0, y), Vec2::new(inner_w + 12.0, 32.0));
        let (cres, chh) = app.hot(ui, cr, "tray_custom", Sense::click());
        p.rect_filled(cr, draw::cr(10), fade(app.c(C::raised), chh));
        icon(ui, "sliders-horizontal", Pos2::new(cr.left() + 16.0, cr.center().y), 15.0, app.c(C::text_secondary));
        text(ui, &p, Pos2::new(cr.left() + 34.0, cr.center().y), Align2::LEFT_CENTER, "Customize", ty_body(), W::Medium, app.c(C::text), None);
        let turn = app.a.to("tray_chev", if custom { std::f32::consts::PI } else { 0.0 }, 200.0, OUT);
        draw::icon_rot(ui, "chevron-down", Pos2::new(cr.right() - 14.0, cr.center().y), 13.0, app.c(C::text_secondary), turn);
        if custom {
            let rr = Rect::from_min_size(Pos2::new(cr.right() - 76.0, cr.top() + 4.0), Vec2::new(48.0, 24.0));
            let (rres, rh) = app.hot(ui, rr, "tray_reset", Sense::click());
            text(ui, &p, rr.center(), Align2::CENTER_CENTER, "Reset", draw_small(), W::Regular, lerp_color(app.c(C::text_tertiary), app.c(C::text), rh), None);
            if rres.clicked() {
                app.push(Act::Set("tint", "stone".into()));
                app.push(Act::Set("text_size", "2".into()));
            }
        }
        if cres.clicked() && !ui.rect_contains_pointer(Rect::from_min_size(Pos2::new(cr.right() - 76.0, cr.top()), Vec2::new(48.0, 32.0)).intersect(if custom { cr } else { Rect::NOTHING })) {
            app.tray_custom = !custom;
        }
        y += 32.0;
        if custom {
            y += 8.0;
            let fr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(inner_w, FIELD_H));
            field(app, ui, fr);
            y += FIELD_H + 10.0;
            // The colour's hex.
            let hr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(inner_w, 34.0));
            p.rect_filled(hr, draw::cr(17), app.c(C::inset));
            let col = current_seed(app);
            p.circle_filled(Pos2::new(hr.left() + 17.0, hr.center().y), 8.0, col);
            let [rr, gg, bb, _] = col.to_srgba_unmultiplied();
            text(ui, &p, Pos2::new(hr.left() + 32.0, hr.center().y), Align2::LEFT_CENTER, &format!("#{rr:02X}{gg:02X}{bb:02X}"), ty_body(), W::Medium, app.c(C::text), None);
            y += 34.0 + 14.0;
            // Text size: four "Aa" from small to larger.
            text(ui, &p, Pos2::new(x0, y + 15.0), Align2::LEFT_CENTER, "Text", draw_small(), W::Regular, app.c(C::text_secondary), None);
            text_sizes(app, ui, Rect::from_min_size(Pos2::new(x0 + 76.0, y), Vec2::new(inner_w - 76.0, 30.0)));
            y += 30.0;
        }
        y += 8.0;
        // Appearance settings.
        let sr = Rect::from_min_size(Pos2::new(x0 - 6.0, y), Vec2::new(inner_w + 12.0, 32.0));
        let (sres, sh) = app.hot(ui, sr, "tray_settings", Sense::click());
        p.rect_filled(sr, draw::cr(10), fade(app.c(C::raised), sh));
        icon(ui, "settings", Pos2::new(sr.left() + 16.0, sr.center().y), 14.0, app.c(C::text_secondary));
        text(ui, &p, Pos2::new(sr.left() + 34.0, sr.center().y), Align2::LEFT_CENTER, "Appearance settings", ty_body(), W::Regular, app.c(C::text_secondary), None);
        let kw = draw::text_w(ui, "Ctrl ,", 10.5, W::Regular) + 12.0;
        let kr = Rect::from_min_size(Pos2::new(sr.right() - 8.0 - kw, sr.center().y - 9.0), Vec2::new(kw, 18.0));
        p.rect_stroke(kr, draw::cr(4), Stroke::new(1.0, app.c(C::line_strong)), StrokeKind::Inside);
        text(ui, &p, kr.center(), Align2::CENTER_CENTER, "Ctrl ,", 10.5, W::Regular, app.c(C::text_muted), None);
        if sres.clicked() {
            app.push(Act::Settings("appearance"));
            close = true;
        }
    });
    let pressed_out = ctx.input(|i| i.pointer.any_pressed()) && ctx.pointer_hover_pos().map(|p| !r.contains(p) && !anchor.contains(p)).unwrap_or(false);
    if let Some(p) = &mut app.pop {
        if (close || (pressed_out && !born) || ctx.input(|i| i.key_pressed(egui::Key::Escape))) && p.closing.is_none() {
            p.closing = Some(now);
        }
        p.born = false;
    }
}

fn ty_body() -> f32 { crate::theme::ty::BODY }
fn draw_small() -> f32 { crate::theme::ty::SMALL }

/// Auto / Light / Dark: a track with one sliding pill.
fn mode(app: &mut App, ui: &egui::Ui, r: Rect) {
    let p = ui.painter().clone();
    p.rect_filled(r, draw::cr(10), app.c(C::inset));
    let opts = [("system", "sun-moon", "Auto"), ("light", "sun", "Light"), ("dark", "moon", "Dark")];
    let w = (r.width() - 4.0) / 3.0;
    let cur = opts.iter().position(|o| o.0 == app.opt("theme")).unwrap_or(2);
    let x = app.a.to("tray_mode_x", cur as f32 * w, motion::MEDIUM, OUT);
    let pill = Rect::from_min_size(Pos2::new(r.left() + 2.0 + x, r.top() + 2.0), Vec2::new(w, r.height() - 4.0));
    p.rect_filled(pill, draw::cr(8), app.c(C::selected));
    for (i, (id, ic, label)) in opts.iter().enumerate() {
        let or = Rect::from_min_size(Pos2::new(r.left() + 2.0 + i as f32 * w, r.top() + 2.0), Vec2::new(w, r.height() - 4.0));
        let res = ui.interact(or, Id::new(("tray_mode", *id)), Sense::click());
        let on = i == cur;
        let ink = if on { app.c(C::text) } else if res.hovered() { app.c(C::text_secondary) } else { app.c(C::text_tertiary) };
        let tw = draw::text_w(ui, label, ty_body(), W::Medium) + 20.0;
        icon(ui, ic, Pos2::new(or.center().x - tw / 2.0 + 6.0, or.center().y), 13.0, ink);
        text(ui, &p, Pos2::new(or.center().x - tw / 2.0 + 20.0, or.center().y), Align2::LEFT_CENTER, label, ty_body(), W::Medium, ink, None);
        if res.clicked() && !on {
            app.push(Act::Set("theme", id.to_string()));
        }
    }
}

/// A preset as a little window in its own colours: a sidebar, the page, two lines and the accent's pill.
fn preset_tile(app: &mut App, ui: &egui::Ui, r: Rect, id: &'static str, name: &str) {
    let (light, window, page, accent) = Palette::seeds_of(id);
    let (res, h) = app.hot(ui, r.expand2(Vec2::new(0.0, 8.0)), &format!("tray_p{id}"), Sense::click());
    let on = app.opt("tint") == id && app.opt("seed").is_empty();
    let p = ui.painter().clone();
    let k = app.a.to(&format!("tray_pk{id}"), if res.is_pointer_button_down_on() { 0.96 } else { 1.0 }, 160.0, OUT);
    let r = draw::scale(r, k);
    p.rect_filled(r, draw::cr(10), window);
    let pg = Rect::from_min_max(Pos2::new(r.left() + r.width() * 0.3, r.top() + 4.0), r.max - Vec2::splat(4.0));
    p.rect_filled(pg, draw::cr(6), page);
    let ink = if light { Color32::from_rgb(0x1A, 0x1A, 0x18) } else { Color32::from_rgb(0xED, 0xEB, 0xE5) };
    p.rect_filled(Rect::from_min_size(pg.min + Vec2::new(6.0, 7.0), Vec2::new(pg.width() * 0.62, 3.0)), draw::cr(1), fade(ink, 0.45));
    p.rect_filled(Rect::from_min_size(pg.min + Vec2::new(6.0, 13.0), Vec2::new(pg.width() * 0.42, 3.0)), draw::cr(1), fade(ink, 0.3));
    p.rect_filled(Rect::from_min_size(pg.min + Vec2::new(6.0, 21.0), Vec2::new(pg.width() * 0.4, 7.0)), draw::cr(3), accent);
    let ring = app.a.to(&format!("tray_pr{id}"), if on { 1.0 } else { h * 0.4 }, motion::FAST, OUT);
    if ring > 0.01 {
        p.rect_stroke(r.expand(2.0), draw::cr(12), Stroke::new(1.5, fade(app.c(C::text), ring)), StrokeKind::Outside);
    }
    text(ui, &p, Pos2::new(r.center().x, r.bottom() + 6.0 + 8.0), Align2::CENTER_CENTER, name, draw_small(), if on { W::Semi } else { W::Regular }, if on { app.c(C::text) } else { app.c(C::text_secondary) }, None);
    if res.clicked() {
        app.push(Act::Set("tint", id.into()));
    }
}

pub fn seeds_w(d: f32, gap: f32) -> f32 { SEEDS.len() as f32 * d + (SEEDS.len() as f32 - 1.0) * gap }

/// The seed colours, left to right from `start` (its left centre): picking one generates the whole palette from it.
pub fn seeds(app: &mut App, ui: &egui::Ui, start: Pos2, d: f32, gap: f32) {
    let p = ui.painter().clone();
    for (i, s) in SEEDS.iter().enumerate() {
        let c = Pos2::new(start.x + d / 2.0 + i as f32 * (d + gap), start.y);
        let res = ui.interact(Rect::from_center_size(c, Vec2::splat(d + 4.0)), Id::new(("seed", i, start.y as i32)), Sense::click());
        let on = app.opt("seed").eq_ignore_ascii_case(s);
        let hk = app.a.to(&format!("seed_h{i}{}", start.y as i32), if res.hovered() { 1.0 } else { 0.0 }, motion::FAST, OUT);
        p.circle_filled(c, d / 2.0 * (1.0 + 0.08 * hk), hex(s));
        if on {
            p.circle_stroke(c, d / 2.0 + 3.0, Stroke::new(1.5, app.c(C::text)));
        }
        if res.clicked() {
            app.push(Act::Set("seed", s.to_string()));
        }
    }
}

/// The custom picker's swatch: a conic rainbow; it opens Customize.
fn rainbow_dot(app: &mut App, ui: &egui::Ui, c: Pos2) {
    let p = ui.painter();
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, Color32::WHITE);
    let n = 36;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(c + Vec2::new(a.cos(), a.sin()) * 10.0, lch(0.72, 0.15, a, 255));
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.add(Shape::mesh(mesh));
    let custom = !app.opt("seed").is_empty() && !SEEDS.iter().any(|s| app.opt("seed").eq_ignore_ascii_case(s));
    if custom || app.tray_custom {
        p.circle_stroke(c, 13.0, Stroke::new(1.5, app.c(C::text)));
    }
    let res = ui.interact(Rect::from_center_size(c, Vec2::splat(24.0)), Id::new("tray_rainbow"), Sense::click());
    if res.clicked() {
        app.tray_custom = true;
    }
}

fn current_seed(app: &App) -> Color32 {
    let s = app.opt("seed");
    if s.len() == 6 { hex(s) } else { app.c(C::accent) }
}

/// The picker: hue across (from red round to red), colourfulness down (grey at the top); the seed is the colour at
/// lightness 0.7 and chroma s·0.16 (theme_engine.luau `fromAppearance` hue tints).
fn field(app: &mut App, ui: &egui::Ui, r: Rect) {
    let p = ui.painter().clone();
    let (cols, rows) = (36, 6);
    let mut mesh = Mesh::default();
    let hue_at = |u: f32| (20.0 + 360.0 * u).to_radians();
    for j in 0..=rows {
        for i in 0..=cols {
            let (u, v) = (i as f32 / cols as f32, j as f32 / rows as f32);
            let col = lch(0.42 + 0.22 * v, 0.16 * v, hue_at(u), 255);
            mesh.colored_vertex(Pos2::new(r.left() + u * r.width(), r.top() + v * r.height()), col);
        }
    }
    let w = cols + 1;
    for j in 0..rows {
        for i in 0..cols {
            let a = (j * w + i) as u32;
            mesh.add_triangle(a, a + 1, a + w as u32);
            mesh.add_triangle(a + 1, a + w as u32 + 1, a + w as u32);
        }
    }
    p.add(Shape::mesh(mesh));
    p.rect_stroke(r, draw::cr(12), Stroke::new(6.0, app.c(C::elevated)), StrokeKind::Outside); // round the mesh's corners
    let res = ui.interact(r, Id::new("tray_field"), Sense::click_and_drag());
    if let Some(pp) = res.interact_pointer_pos() {
        let u = ((pp.x - r.left()) / r.width()).clamp(0.0, 1.0);
        let v = ((pp.y - r.top()) / r.height()).clamp(0.0, 1.0);
        let c = lch(0.7, 0.16 * v, hue_at(u), 255);
        let [rr, gg, bb, _] = c.to_srgba_unmultiplied();
        let s = format!("{rr:02X}{gg:02X}{bb:02X}");
        if s != app.opt("seed") {
            app.push(Act::Set("seed", s));
        }
    }
    // The knob where the seed lies.
    let seed = current_seed(app);
    let [sr, sg, sb, _] = seed.to_srgba_unmultiplied();
    let (_, a, b) = oklab(sr, sg, sb);
    let deg = b.atan2(a).to_degrees();
    let u = ((deg - 20.0).rem_euclid(360.0)) / 360.0;
    let v = ((a * a + b * b).sqrt() / 0.16).clamp(0.0, 1.0);
    let k = Pos2::new(r.left() + u * r.width(), r.top() + v * r.height());
    p.circle_filled(k, 9.0, Color32::WHITE);
    p.circle_filled(k, 7.0, seed);
    let _ = from_oklab;
}

/// Text size: four "Aa", each in its own size, one sliding pill.
fn text_sizes(app: &mut App, ui: &egui::Ui, r: Rect) {
    let p = ui.painter().clone();
    p.rect_filled(r, draw::cr(9), app.c(C::inset));
    let w = (r.width() - 4.0) / 4.0;
    let cur = app.opt("text_size").parse::<usize>().unwrap_or(2).clamp(1, 4) - 1;
    let x = app.a.to("tray_ts_x", cur as f32 * w, motion::MEDIUM, OUT);
    p.rect_filled(Rect::from_min_size(Pos2::new(r.left() + 2.0 + x, r.top() + 2.0), Vec2::new(w, r.height() - 4.0)), draw::cr(7), app.c(C::selected));
    for i in 0..4 {
        let or = Rect::from_min_size(Pos2::new(r.left() + 2.0 + i as f32 * w, r.top() + 2.0), Vec2::new(w, r.height() - 4.0));
        let res = ui.interact(or, Id::new(("tray_ts", i)), Sense::click());
        let size = [10.5, 12.5, 14.0, 16.0][i] / [0.92, 1.0, 1.08, 1.16][cur]; // shown at its own size whatever is chosen
        text(ui, &p, or.center(), Align2::CENTER_CENTER, "Aa", size, W::Medium, if i == cur { app.c(C::text) } else { app.c(C::text_secondary) }, None);
        if res.clicked() && i != cur {
            app.push(Act::Set("text_size", (i + 1).to_string()));
        }
    }
}
