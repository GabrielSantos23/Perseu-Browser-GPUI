//! Painting helpers: text roles, Lucide glyphs, shadows, window glyphs.
use crate::icons_data::ICONS;
use eframe::egui::{
    self, epaint::Shadow, text::LayoutJob, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect,
    Shape, Stroke, StrokeKind, TextFormat, Ui, Vec2,
};

#[derive(Clone, Copy, PartialEq)]
pub enum W {
    Regular,
    Medium,
    Semi,
}

// Settings › Text size (theme_engine.luau `textScale`: 0.92, 1, 1.08, 1.16), applied to every type role.
static TEXT_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F80_0000);
pub fn set_text_scale(k: f32) { TEXT_SCALE.store(k.to_bits(), std::sync::atomic::Ordering::Relaxed) }

pub fn font(size: f32, w: W) -> FontId {
    let fam = match w {
        W::Regular => FontFamily::Proportional,
        W::Medium => FontFamily::Name("m".into()),
        W::Semi => FontFamily::Name("sb".into()),
    };
    FontId::new(size * f32::from_bits(TEXT_SCALE.load(std::sync::atomic::Ordering::Relaxed)), fam)
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let add = |f: &mut egui::FontDefinitions, name: &str, bytes: &'static [u8]| {
        f.font_data.insert(name.into(), egui::FontData::from_static(bytes).into());
    };
    add(&mut f, "geist", include_bytes!("../assets/Geist-Regular.ttf"));
    add(&mut f, "geist-m", include_bytes!("../assets/Geist-Medium.ttf"));
    add(&mut f, "geist-sb", include_bytes!("../assets/Geist-SemiBold.ttf"));
    let fallback: Vec<String> = f.families[&FontFamily::Proportional].clone();
    let mut p = vec!["geist".to_string()];
    p.extend(fallback.clone());
    f.families.insert(FontFamily::Proportional, p);
    let mut m = vec!["geist-m".to_string()];
    m.extend(fallback.clone());
    f.families.insert(FontFamily::Name("m".into()), m);
    let mut s = vec!["geist-sb".to_string()];
    s.extend(fallback);
    f.families.insert(FontFamily::Name("sb".into()), s);
    ctx.set_fonts(f);
}

/// Lays out one line, cut with "…" past `max_w`.
pub fn galley(ui: &Ui, s: &str, size: f32, w: W, color: Color32, max_w: Option<f32>) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(crate::l10n::t(s).to_string(), TextFormat::simple(font(size, w), color));
    if let Some(m) = max_w {
        job.wrap = egui::text::TextWrapping::truncate_at_width(m.max(1.0));
    }
    ui.fonts_mut(|f| f.layout_job(job))
}

pub fn text(ui: &Ui, p: &Painter, pos: Pos2, align: Align2, s: &str, size: f32, w: W, color: Color32, max_w: Option<f32>) -> Rect {
    let g = galley(ui, s, size, w, color, max_w);
    let r = align.anchor_size(pos, g.size());
    p.galley(r.min, g, color);
    r
}

pub fn text_w(ui: &Ui, s: &str, size: f32, w: W) -> f32 { galley(ui, s, size, w, Color32::WHITE, None).size().x }

/// Wrapped paragraph; returns its height.
pub fn para(ui: &Ui, p: &Painter, pos: Pos2, s: &str, size: f32, color: Color32, width: f32) -> f32 {
    let mut job = LayoutJob::single_section(crate::l10n::t(s).to_string(), TextFormat::simple(font(size, W::Regular), color));
    job.wrap.max_width = width;
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let h = g.size().y;
    p.galley(pos, g, color);
    h
}

/// A glyph's SVG; `<name>-filled` is the glyph filled in (kit/base `B.filled`: a saved page's star).
pub fn svg(name: &str) -> Option<String> {
    let (base, fill) = match name.strip_suffix("-filled") {
        Some(b) => (b, "white"),
        None => (name, "none"),
    };
    ICONS.iter().find(|(n, _)| *n == base).map(|(_, body)| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="{fill}" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
        )
    })
}

/// A Lucide glyph, `size` points square, centred in `at`.
pub fn icon(ui: &Ui, name: &str, center: Pos2, size: f32, color: Color32) {
    icon_rot(ui, name, center, size, color, 0.0)
}

pub fn icon_rot(ui: &Ui, name: &str, center: Pos2, size: f32, color: Color32, angle: f32) {
    // An image of its own (an extension's icon): drawn as it is, not inked.
    if name.starts_with("file://") {
        egui::Image::from_uri(name.to_string()).fit_to_exact_size(Vec2::splat(size)).paint_at(ui, Rect::from_center_size(center, Vec2::splat(size)));
        return;
    }
    if name == "dl" {
        return crate::downloads::glyph(ui, center, size, color);
    }
    // Each glyph's uri and SVG made once and kept for the run (a fixed set), so drawing one allocates nothing.
    static MADE: std::sync::Mutex<Option<std::collections::HashMap<String, (&'static str, &'static [u8])>>> = std::sync::Mutex::new(None);
    let made = {
        let mut m = MADE.lock().unwrap();
        let m = m.get_or_insert_with(Default::default);
        match m.get(name) {
            Some(v) => *v,
            None => {
                let Some(src) = svg(name) else { return };
                let v: (&'static str, &'static [u8]) = (Box::leak(format!("bytes://icon/{name}.svg").into_boxed_str()), Box::leak(src.into_bytes().into_boxed_slice()));
                m.insert(name.to_string(), v);
                v
            }
        }
    };
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    let mut img = egui::Image::from_bytes(made.0, made.1).tint(color).fit_to_exact_size(Vec2::splat(size));
    if angle != 0.0 {
        img = img.rotate(angle, Vec2::splat(0.5));
    }
    img.paint_at(ui, rect);
}

/// Windows' caption glyphs (B.windowGlyph, 10 points).
pub fn window_glyph(p: &Painter, kind: &str, c: Pos2, color: Color32) {
    let s = Stroke::new(1.0, color);
    let h = 5.0;
    match kind {
        "minimize" => {
            p.line_segment([c + Vec2::new(-h, 0.0), c + Vec2::new(h, 0.0)], s);
        }
        "maximize" => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), CornerRadius::same(1), s, StrokeKind::Inside);
        }
        "restore" => {
            let r = Rect::from_min_size(c + Vec2::new(-5.0, -3.0), Vec2::splat(8.0));
            p.rect_stroke(r, CornerRadius::same(1), s, StrokeKind::Inside);
            p.line_segment([c + Vec2::new(-3.0, -5.0), c + Vec2::new(5.0, -5.0)], s);
            p.line_segment([c + Vec2::new(5.0, -5.0), c + Vec2::new(5.0, 3.0)], s);
        }
        _ => {
            p.line_segment([c + Vec2::new(-h, -h), c + Vec2::new(h, h)], s);
            p.line_segment([c + Vec2::new(h, -h), c + Vec2::new(-h, h)], s);
        }
    }
}

/// A stacked shadow (tokens.luau SHADOW lists: y, blur, colour).
pub fn shadow(p: &Painter, rect: Rect, r: CornerRadius, layers: &[(f32, f32, Color32)], alpha: f32) {
    for (y, blur, c) in layers {
        let sh = Shadow { offset: [0, *y as i8], blur: *blur as u8, spread: 0, color: crate::theme::fade(*c, alpha) };
        p.add(sh.as_shape(rect, r));
    }
}

pub fn sh_raised() -> [(f32, f32, Color32); 2] {
    [(12.0, 28.0, Color32::from_black_alpha(0x66)), (2.0, 6.0, Color32::from_black_alpha(0x40))]
}
pub fn sh_overlay() -> [(f32, f32, Color32); 2] {
    [(16.0, 40.0, Color32::from_black_alpha(0x80)), (2.0, 6.0, Color32::from_black_alpha(0x4D))]
}
pub fn sh_toast(light: bool) -> [(f32, f32, Color32); 2] {
    if light {
        [(12.0, 32.0, Color32::from_rgba_unmultiplied(0x1A, 0x1A, 0x18, 0x1F)), (1.0, 3.0, Color32::from_rgba_unmultiplied(0x1A, 0x1A, 0x18, 0x1A))]
    } else {
        [(12.0, 32.0, Color32::from_black_alpha(0x80)), (2.0, 6.0, Color32::from_black_alpha(0x40))]
    }
}

pub fn cr(r: u8) -> CornerRadius { CornerRadius::same(r) }

pub fn fill(p: &Painter, r: Rect, rad: u8, c: Color32) {
    if c.a() > 0 {
        p.rect_filled(r, cr(rad), c);
    }
}

pub fn edge(p: &Painter, r: Rect, rad: CornerRadius, c: Color32) {
    p.rect_stroke(r, rad, Stroke::new(1.0, c), StrokeKind::Inside);
}

/// Scales a rect about its centre (press squish, menu entrance).
pub fn scale(r: Rect, k: f32) -> Rect { Rect::from_center_size(r.center(), r.size() * k) }

pub fn circle(p: &Painter, c: Pos2, r: f32, col: Color32) { p.add(Shape::circle_filled(c, r, col)); }
