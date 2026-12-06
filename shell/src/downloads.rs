//! Downloads (features/navbar/downloads.luau): the dropdown, each file's tile, the button's glyph and a new download's
//! flight to it.
//!
//! The dropdown: a head (Downloads, Clear, the folder), what's under way (pause or resume, cancel, a bar), a rule, then
//! the finished ones with their age, which hover to the folder and a more menu. The file that finished since it was last
//! open (or as it's watched) opens expanded with Open and Show in folder. The foot opens the downloads folder.
//!
//! The button's glyph: the download arrow and its tray at rest; a ring of the running downloads' progress round an arrow
//! while any runs; a dot once something lands while the dropdown was shut (ink for a file, red for a failure).
//!
//! A download that starts while a button shows flies in: its tile lifts off the page where it was clicked and is tossed
//! in an arc to the button, folding into the download arrow, which drops into the button's tray (a ring of light
//! spreading from it). With the dropdown open it flies into its row. Reduce motion: nothing flies.
//! shortcut: no motion blur on the flying tile, and its glyph stays upright while the tile tilts.
use crate::anim::Ease;
use crate::draw::{self, icon, text, W};
use crate::theme::{fade, hex, lerp_color, ty, C};
use crate::web::{self, DlState, Download};
use crate::{Act, App};
use eframe::egui::{self, emath::Rot2, Align2, Color32, ColorImage, Id, Mesh, Order, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

const TILE: f32 = 32.0;
pub const PANEL_W: f32 = 380.0;

fn e_out(p: f32, t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powf(p) }
fn e_in(p: f32, t: f32) -> f32 { t.clamp(0.0, 1.0).powf(p) }
fn e_inout(p: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { (2.0 * t).powf(p) / 2.0 } else { 1.0 - (2.0 - 2.0 * t).powf(p) / 2.0 }
}
fn spring(bounce: f32, ms: f32, t: f32) -> f32 { Ease::Spring { bounce }.at(t / ms, ms / 1000.0) }

// ---------------------------------------------------------------- what a file is

fn kind_of(d: &Download) -> &'static str {
    let ext = d.name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "pdf" => "pdf",
        "xls" | "xlsx" | "xlsm" | "csv" | "ods" => "sheet",
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" => "archive",
        "js" | "mjs" | "ts" | "tsx" | "jsx" | "json" | "py" | "rs" | "html" | "css" | "c" | "cpp" | "h" | "java" | "go" | "sh" => "code",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "avif" | "heic" => "image",
        "mp4" | "mov" | "m4v" | "mkv" | "webm" | "avi" => "video",
        "mp3" | "wav" | "m4a" | "aac" | "flac" | "ogg" | "opus" => "audio",
        "exe" | "msi" | "msix" | "dmg" | "pkg" | "mpkg" | "appx" => "app",
        _ => "other",
    }
}

/// Each kind's glyph and inks (pen Icon set): (glyph, dark, light, light paper).
fn tile_look(kind: &str) -> (Option<&'static str>, Option<(&'static str, &'static str, &'static str)>) {
    match kind {
        "pdf" => (Some("file-text"), Some(("E8A898", "B4432C", "FEE6DD"))),
        "sheet" => (Some("file-spreadsheet"), Some(("C3CEB2", "5E7A45", "EDF2E6"))),
        "image" => (Some("image"), Some(("A9BABF", "4F6F78", "E6EEF0"))),
        "video" => (Some("film"), Some(("B9A8E0", "7158B0", "EEE9F8"))),
        "audio" => (Some("music"), Some(("E0A8C8", "9C4A7A", "F8E8F1"))),
        "archive" => (Some("archive"), None),
        "code" => (Some("file-code"), None),
        "app" => (None, None),
        _ => (Some("file"), None),
    }
}

fn type_ink(app: &App, kind: &str) -> Color32 {
    match tile_look(kind).1 {
        Some((dark, light, _)) => hex(if app.light { light } else { dark }),
        None => app.c(C::text_secondary),
    }
}

/// A file's own seed (0..100): its name and id hashed, so two PDFs dither differently and a row keeps its texture.
fn seed_of(d: &Download) -> f32 {
    let mut h: u64 = 5381;
    for b in d.name.bytes() {
        h = (h * 33 + b as u64) % 1000003;
    }
    h = (h * 33 + d.id as u64) % 1000003;
    (h % 10000) as f32 / 100.0
}

fn fract(x: f32) -> f32 { x - x.floor() }
fn t_hash(p: (f32, f32), s: f32) -> f32 { fract(((p.0 * 127.1 + p.1 * 311.7) + s * 17.13).sin() * 43758.5453) }
fn t_noise(p: (f32, f32), s: f32) -> f32 {
    let (ix, iy) = (p.0.floor(), p.1.floor());
    let (mut fx, mut fy) = (p.0 - ix, p.1 - iy);
    fx = fx * fx * (3.0 - 2.0 * fx);
    fy = fy * fy * (3.0 - 2.0 * fy);
    let a = t_hash((ix, iy), s) + (t_hash((ix + 1.0, iy), s) - t_hash((ix, iy), s)) * fx;
    let b = t_hash((ix, iy + 1.0), s) + (t_hash((ix + 1.0, iy + 1.0), s) - t_hash((ix, iy + 1.0), s)) * fx;
    a + (b - a) * fy
}
fn t_ss(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn bayer2(x: f32, y: f32) -> f32 { fract(x.floor() * 0.5 + y.floor() * y.floor() * 0.75) }
fn bayer4(x: f32, y: f32) -> f32 { bayer2(0.5 * x, 0.5 * y) * 0.25 + bayer2(x, y) }
fn bayer8(x: f32, y: f32) -> f32 { bayer4(0.5 * x, 0.5 * y) * 0.25 + bayer2(x, y) }

/// Coverage of a rounded square of `n` pixels with corner radius `r` at pixel (x, y).
fn round_mask(x: usize, y: usize, n: usize, r: f32) -> f32 {
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let h = n as f32 / 2.0;
    let (qx, qy) = ((px - h).abs() - (h - r), (py - h).abs() - (h - r));
    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
    (0.5 - d).clamp(0.0, 1.0)
}

/// The tile's ground (the file-tile dither, ported from its shader): the type's paper with a patch of its ink dithered
/// in, in the 8×8 Bayer order, densest where the seeded angle points, a clear zone round the centre for the glyph; an
/// app's tile is a dithered sphere lit from a seeded side.
fn dither_image(kind: &str, seed: f32, light: bool, text: Color32, text_secondary: Color32, n: usize, scale: f32) -> ColorImage {
    let rgba = |c: Color32, a: f32| [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, a];
    let (ink, paper) = match tile_look(kind).1 {
        _ if kind == "app" => (rgba(hex("EDEBE5"), 1.0), rgba(hex("121211"), 1.0)),
        Some((dark, l, p)) => if light { (rgba(hex(l), 0.3), rgba(hex(p), 1.0)) } else { (rgba(hex(dark), 0.55), rgba(hex(dark), 0.12)) },
        None => (rgba(text_secondary, if light { 0.3 } else { 0.35 }), rgba(text, if light { 0.05 } else { 0.06 })),
    };
    let app = kind == "app";
    let (a2, clear) = if app { ([200.0, 0.95, 0.0, 1.4], 0.0) } else { ([45.0, 0.7, 1.1, 1.6], 0.24) };
    let cell = (scale + 0.5).floor().max(1.0);
    let res = n as f32;
    let mut px = vec![Color32::TRANSPARENT; n * n];
    for y in 0..n {
        for x in 0..n {
            let id = ((x as f32 / cell).floor(), (y as f32 / cell).floor());
            let uv = ((id.0 + 0.5) * cell / res, (id.1 + 0.5) * cell / res);
            let mut v = 0.0;
            if !app {
                let a = (a2[0] + (t_hash((3.7, 9.1), seed) - 0.5) * 300.0f32).to_radians();
                let dir = (a.sin(), a.cos());
                let along = ((uv.0 - 0.5) * dir.0 + (uv.1 - 0.5) * dir.1) / (dir.0.abs() + dir.1.abs()) + 0.5;
                let ramp = a2[1] * (1.0 - ((1.0 - along) / a2[2]).clamp(0.0, 1.0)).max(0.0001).powf(a2[3]);
                let o = (t_hash((1.3, 2.9), seed) * 40.0, t_hash((5.1, 0.7), seed) * 40.0);
                let nz = t_noise((uv.0 * 2.6 + o.0, uv.1 * 2.6 + o.1), seed) * 0.65 + t_noise((uv.0 * 5.5 + o.1, uv.1 * 5.5 + o.0), seed) * 0.35;
                v = ramp * t_ss(0.25, 0.75, nz) * 1.5 + a2[1] * t_ss(0.62, 0.9, nz) * 0.6;
                v *= t_ss(clear, clear + 0.14, ((uv.0 - 0.5).powi(2) + (uv.1 - 0.5).powi(2)).sqrt());
            } else {
                let q = ((uv.0 - 0.5) / 0.36, (uv.1 - 0.5) / 0.36);
                let r2 = q.0 * q.0 + q.1 * q.1;
                if r2 < 1.0 {
                    let a = (a2[0] + t_hash((3.7, 9.1), seed) * 90.0f32).to_radians();
                    let l = (a.cos(), -a.sin(), 0.9f32);
                    let ll = (l.0 * l.0 + l.1 * l.1 + l.2 * l.2).sqrt();
                    let lam = ((q.0 * l.0 + q.1 * l.1 + (1.0 - r2).sqrt() * l.2) / ll).max(0.0);
                    let nz = t_noise((uv.0 * 4.0 + seed, uv.1 * 4.0 + seed * 0.37), seed);
                    v = a2[1] * lam.max(0.0001).powf(a2[3]) + (nz - 0.5) * 0.25;
                }
            }
            let on = if bayer8(id.0, id.1) + 0.5 / 64.0 <= v.clamp(0.0, 1.0) { 1.0 } else { 0.0 };
            let ia = ink[3] * on;
            let oa = ia + paper[3] * (1.0 - ia);
            if oa <= 0.0 {
                continue;
            }
            let ch = |i: usize| (ink[i] * ia + paper[i] * paper[3] * (1.0 - ia)) / oa;
            let m = round_mask(x, y, n, 9.0 * scale);
            px[y * n + x] = Color32::from_rgba_unmultiplied((ch(0) * 255.0) as u8, (ch(1) * 255.0) as u8, (ch(2) * 255.0) as u8, (oa * m * 255.0) as u8);
        }
    }
    ColorImage { size: [n, n], pixels: px, source_size: Vec2::splat(n as f32) }
}

/// A finished picture's own image, cropped to fill its tile.
fn thumb_image(path: &str, n: usize, scale: f32) -> Option<ColorImage> {
    let img = image::open(path).ok()?.resize_to_fill(n as u32, n as u32, image::imageops::FilterType::Triangle).to_rgba8();
    let mut px = Vec::with_capacity(n * n);
    for (i, p) in img.pixels().enumerate() {
        let m = round_mask(i % n, i / n, n, 9.0 * scale);
        // On an opaque ground, so a transparent image doesn't show through.
        let a = p[3] as f32 / 255.0;
        let g = 31.0 * (1.0 - a);
        px.push(Color32::from_rgba_unmultiplied((p[0] as f32 * a + g) as u8, (p[1] as f32 * a + g) as u8, (p[2] as f32 * a + g) as u8, (m * 255.0) as u8));
    }
    Some(ColorImage { size: [n, n], pixels: px, source_size: Vec2::splat(n as f32) })
}

// ---------------------------------------------------------------- the button's glyph

/// What every downloads button's glyph shows this frame, and its moments (seconds on the app's clock; long past: none).
struct Glyph {
    now: f64,
    running: bool,
    progress: f32,
    badge: Option<Color32>,
    busy_on: f64,
    busy_off: f64,
    duck: f64,
    catch: f64,
    catch_running: bool,
    pulse: f64,
    dot: f64,
    text: Color32,
    text_body: Color32,
    track: Color32,
    ground: Color32,
    /// Where the glyphs were drawn this frame: a flight lands on the first.
    drawn: Vec<Pos2>,
}

static GLYPH: Mutex<Glyph> = Mutex::new(Glyph {
    now: 0.0, running: false, progress: 0.0, badge: None, busy_on: -10.0, busy_off: -10.0, duck: -10.0, catch: -10.0,
    catch_running: false, pulse: -10.0, dot: -10.0, text: Color32::WHITE, text_body: Color32::WHITE, track: Color32::GRAY,
    ground: Color32::BLACK, drawn: Vec::new(),
});

/// A point of the 24-point download glyph, at `c` in a 15·`s` box.
fn gp(c: Pos2, s: f32, x: f32, y: f32) -> Pos2 { Pos2::new(c.x + (x / 24.0 * 15.0 - 7.5) * s, c.y + (y / 24.0 * 15.0 - 7.5) * s) }

/// The arrow (its shaft and head), `dy` points down.
fn arrow(p: &egui::Painter, c: Pos2, s: f32, dy: f32, ink: Color32) {
    let st = Stroke::new(1.25 * s, ink);
    let o = Vec2::new(0.0, dy);
    p.line_segment([gp(c, s, 12.0, 15.0) + o, gp(c, s, 12.0, 3.0) + o], st);
    p.add(Shape::line(vec![gp(c, s, 7.0, 10.0) + o, gp(c, s, 12.0, 15.0) + o, gp(c, s, 17.0, 10.0) + o], st));
}

/// The tray, squashed about its foot's middle.
fn tray(p: &egui::Painter, c: Pos2, s: f32, sx: f32, sy: f32, ink: Color32) {
    let foot = gp(c, s, 12.0, 24.0);
    let mut pts = vec![(21.0, 15.0), (21.0, 19.0)];
    for i in 0..=4 {
        let a = std::f32::consts::FRAC_PI_2 * i as f32 / 4.0;
        pts.push((19.0 + 2.0 * a.cos(), 19.0 + 2.0 * a.sin()));
    }
    for i in 0..=4 {
        let a = std::f32::consts::FRAC_PI_2 * (1.0 + i as f32 / 4.0);
        pts.push((5.0 + 2.0 * a.cos(), 19.0 + 2.0 * a.sin()));
    }
    pts.push((3.0, 15.0));
    let pts = pts.into_iter().map(|(x, y)| {
        let q = gp(c, s, x, y);
        Pos2::new(foot.x + (q.x - foot.x) * sx, foot.y + (q.y - foot.y) * sy)
    }).collect();
    p.add(Shape::line(pts, Stroke::new(1.25 * s, ink)));
}

/// Draws a downloads button's glyph (`draw::icon` "dl"), `size` its 15-point box.
pub fn glyph(ui: &Ui, c: Pos2, size: f32, ink: Color32) {
    let mut g = GLYPH.lock().unwrap();
    g.drawn.push(c);
    let s = size / 15.0;
    let ms = |t: f64| ((g.now - t) * 1000.0) as f32;
    let p = ui.painter();
    // The last download landing: the glyph drops into place with a spring.
    let k = ms(g.busy_off);
    let (gy, gs) = if k < 600.0 { let sp = spring(0.45, 600.0, k); (-6.0 * (1.0 - sp), 0.82 + 0.18 * sp) } else { (0.0, 1.0) };
    let cg = c + Vec2::new(0.0, gy);
    let s = s * gs;
    if g.running {
        // The ring of the running downloads' progress, from the top, clockwise.
        let r = 9.0 * s - 0.75;
        p.circle_stroke(cg, r, Stroke::new(1.5, g.track));
        let n = (g.progress * 48.0).ceil() as usize;
        if n > 0 {
            let pts = (0..=n).map(|i| {
                let a = std::f32::consts::TAU * g.progress * i as f32 / n as f32;
                cg + Vec2::new(a.sin(), -a.cos()) * r
            }).collect();
            p.add(Shape::line(pts, Stroke::new(1.5, g.text)));
        }
        // Its arrow drops in as a download starts, or lands.
        let t = ms(g.busy_on).min(if g.catch_running { ms(g.catch) } else { f32::MAX });
        let (dy, a) = if t < 460.0 { let sp = spring(0.35, 460.0, t); (-8.0 * (1.0 - sp), sp.clamp(0.0, 1.0)) } else { (0.0, 1.0) };
        icon(ui, "arrow-down", cg + Vec2::new(0.0, dy), 10.0 * s, fade(g.text, a));
    } else {
        let ink = if g.badge.is_some() { g.text_body } else { ink };
        // A file landing: its arrow drops into the tray, which takes the weight.
        let (mut dy, mut a, mut sx, mut sy) = (0.0, 1.0, 1.0, 1.0);
        let duck = ms(g.duck);
        if g.duck > g.catch && duck >= 0.0 {
            dy = -6.0 * e_in(2.0, duck / 120.0);
            a = 1.0 - e_in(2.0, duck / 120.0);
        }
        let t = ms(g.catch);
        if g.catch >= g.duck && t < 800.0 && !g.catch_running {
            a = (t / 40.0).min(1.0);
            dy = if t < 130.0 { 5.5 * e_in(2.0, t / 130.0) } else { 5.5 * (1.0 - spring(0.45, 520.0, t - 130.0)) };
            if t >= 110.0 && t < 180.0 {
                let q = e_out(2.0, (t - 110.0) / 70.0);
                sy = 1.0 - 0.22 * q;
                sx = 1.0 + 0.1 * q;
            } else if t >= 180.0 {
                let q = spring(0.45, 460.0, t - 180.0);
                sy = 0.78 + 0.22 * q;
                sx = 1.1 - 0.1 * q;
            }
        }
        tray(p, cg, s, sx, sy, ink);
        let top = gp(cg, s, 0.0, 0.0).y;
        let clip = Rect::from_min_max(Pos2::new(cg.x - 10.0 * s, top - 12.0 * s), Pos2::new(cg.x + 10.0 * s, top + 10.5 * s + 0.7));
        arrow(&p.with_clip_rect(p.clip_rect().intersect(clip)), cg, s, dy, fade(ink, a));
    }
    // A ring of light spreading from it.
    let t = ms(g.pulse);
    if (0.0..520.0).contains(&t) {
        let q = e_out(3.0, t / 520.0);
        p.circle_stroke(c, 9.0 * (0.7 + q) * size / 15.0, Stroke::new(1.5, fade(g.text, 0.55 * (1.0 - q))));
    }
    // The dot pops in.
    if let Some(b) = g.badge {
        let t = ms(g.dot);
        let k = if t < 420.0 { spring(0.5, 420.0, t).max(0.0) } else { 1.0 };
        let dc = c + Vec2::new(7.5, -5.5) * size / 15.0;
        p.circle_filled(dc, 5.0 * k, g.ground);
        p.circle_filled(dc, 3.5 * k, b);
    }
}

// ---------------------------------------------------------------- state

struct Toss {
    from: Pos2,
    to: Pos2,
    apex: f32,
    split: f32,
    d: f32,
    dir: f32,
    into_row: bool,
}

struct Flight {
    id: u32,
    from: Pos2,
    at: f64,
    toss: Option<Toss>,
}

#[derive(Default)]
pub struct State {
    /// When the dropdown was last open (seconds since 1970): what ends after it badges the button.
    seen: f64,
    /// The file shown expanded while the dropdown is open.
    fresh: u32,
    known: Option<HashSet<u32>>,
    states: HashMap<u32, DlState>,
    flights: Vec<Flight>,
    inflight: HashSet<u32>,
    tiles: HashMap<(u32, bool, u32), TextureHandle>,
    thumbs: HashMap<u32, TextureHandle>,
    asked: HashSet<u32>,
    loaded: Arc<Mutex<Vec<(u32, ColorImage)>>>,
    /// Each open row's tile, where a flight into the open dropdown lands.
    rows: HashMap<u32, Rect>,
    targets: Vec<Pos2>,
    busy: bool,
    badge: Option<Color32>,
    was_open: bool,
    /// The last press in a page (where a download's click was), and when.
    pub press: Option<(Pos2, f64)>,
    scroll: f32,
}

fn open(app: &App) -> bool { app.pop.as_ref().is_some_and(|p| p.kind == "downloads" && p.closing.is_none()) }

fn running(d: &Download) -> bool { d.state == DlState::Going }

fn when(d: &Download) -> f64 { if d.end > 0.0 { d.end } else { d.start } }

/// The frame's start: new downloads fly, flights move on and land, the glyph's look and moments.
pub fn tick(app: &mut App, ctx: &egui::Context) {
    let now = app.a.now;
    let unix = web::unix_now();
    let list = web::downloads();
    let is_open = open(app);
    {
        let mut g = GLYPH.lock().unwrap();
        app.dl.targets = std::mem::take(&mut g.drawn);
    }
    // Opened: the newest file to finish since it was last open shows expanded; closed: all of it seen.
    if is_open && !app.dl.was_open {
        app.dl.fresh = list.iter().filter(|d| d.state == DlState::Done && d.end > app.dl.seen).max_by(|a, b| a.end.total_cmp(&b.end)).map_or(0, |d| d.id);
        app.dl.seen = unix;
        app.dl.scroll = 0.0;
    } else if !is_open && app.dl.was_open {
        app.dl.seen = unix;
    }
    app.dl.was_open = is_open;
    if app.dl.seen == 0.0 {
        app.dl.seen = unix;
    }
    // New downloads: ids not in the list before, started just now.
    let ids: HashSet<u32> = list.iter().map(|d| d.id).collect();
    if let Some(known) = &app.dl.known {
        let fresh: Vec<Download> = list.iter().filter(|d| !known.contains(&d.id) && d.state != DlState::Cancelled && unix - d.start <= 5.0).cloned().collect();
        for d in fresh.iter().rev() {
            if !launch(app, d) {
                app.toast = Some((crate::l10n::f("Downloading {}", &[&d.name]), now));
            }
        }
    }
    app.dl.known = Some(ids);
    // A file finishing as the dropdown is watched expands.
    for d in &list {
        if d.state == DlState::Done && app.dl.states.get(&d.id) == Some(&DlState::Going) && is_open {
            app.dl.fresh = d.id;
        }
    }
    app.dl.states = list.iter().map(|d| (d.id, d.state.clone())).collect();
    // The flights.
    let mut landed = vec![];
    let row_target = |app: &App, id: u32| app.dl.rows.get(&id).copied().filter(|_| open(app));
    for i in 0..app.dl.flights.len() {
        let t = ((now - app.dl.flights[i].at) * 1000.0) as f32;
        if app.dl.flights[i].toss.is_none() && t >= 260.0 {
            let id = app.dl.flights[i].id;
            let row = row_target(app, id);
            let to = row.map(|r| r.center()).or_else(|| app.dl.targets.first().copied());
            let Some(to) = to else {
                landed.push((id, false));
                continue;
            };
            let f = &mut app.dl.flights[i];
            let from = f.from + Vec2::new(0.0, -10.0);
            let into_row = row.is_some();
            let d = (360.0 + from.distance(to) * 0.45).clamp(440.0, 760.0);
            let apex = (from.y.min(to.y) - if into_row { 16.0 } else { 34.0 }).max(4.0);
            let (up, down) = ((from.y - apex).abs(), (to.y - apex).abs());
            let split = (up / (up + down).max(1.0)).clamp(0.2, 0.6);
            f.toss = Some(Toss { from, to, apex, split, d, dir: if to.x >= from.x { 1.0 } else { -1.0 }, into_row });
            let still = list.iter().any(|x| x.id == id && running(x));
            if !into_row && !still {
                GLYPH.lock().unwrap().duck = now + ((d - 130.0).max(0.0) / 1000.0) as f64;
            }
        }
        let f = &app.dl.flights[i];
        if let Some(tz) = &f.toss {
            if t - 260.0 >= tz.d {
                landed.push((f.id, !tz.into_row));
            }
        } else if t > 2500.0 {
            landed.push((f.id, false));
        }
    }
    for (id, into_button) in landed {
        app.dl.flights.retain(|f| f.id != id);
        app.dl.inflight.remove(&id);
        if into_button {
            let still = list.iter().any(|x| x.id == id && running(x));
            let mut g = GLYPH.lock().unwrap();
            g.catch = now;
            g.catch_running = still;
            g.pulse = now + if still { 0.0 } else { 0.11 };
        }
    }
    // What the button shows: files in the air don't count until they land.
    let (mut got, mut total, mut busy, mut badge) = (0u64, 0u64, false, None);
    for d in list.iter().filter(|d| !app.dl.inflight.contains(&d.id)) {
        if running(d) {
            busy = true;
            got += d.received;
            total += d.total.max(d.received);
        }
        if !is_open && d.end > app.dl.seen {
            if d.state == DlState::Failed {
                badge = Some(app.c(C::error));
            } else if d.state == DlState::Done && badge.is_none() {
                badge = Some(app.c(C::ink));
            }
        }
    }
    if busy && badge == Some(app.c(C::ink)) {
        badge = None;
    }
    let reduced = app.flag("reduce_motion");
    let mut g = GLYPH.lock().unwrap();
    g.now = now;
    if busy != app.dl.busy && !reduced {
        if busy { g.busy_on = now } else { g.busy_off = now; g.pulse = now; }
    }
    if badge.is_some() && app.dl.badge.is_none() && !reduced {
        g.dot = now;
    }
    app.dl.busy = busy;
    app.dl.badge = badge;
    g.running = busy;
    g.progress = if total > 0 { got as f32 / total as f32 } else { 0.0 };
    g.badge = badge;
    g.text = app.c(C::text);
    g.text_body = app.c(C::text_body);
    g.track = app.c(C::wash_line);
    g.ground = app.c(C::window);
    let moving = [g.busy_on, g.busy_off, g.catch, g.pulse, g.dot, g.duck].iter().any(|t| now - t < 0.9);
    drop(g);
    if moving || !app.dl.flights.is_empty() {
        app.a.busy = true;
    }
    // Pictures loaded off the UI thread.
    for (id, img) in std::mem::take(&mut *app.dl.loaded.lock().unwrap()) {
        app.dl.thumbs.insert(id, ctx.load_texture(format!("dl_thumb{id}"), img, egui::TextureOptions::LINEAR));
    }
    if busy {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

/// A new download's flight, from where its click was (else the page's lower middle); false where nothing flies.
fn launch(app: &mut App, d: &Download) -> bool {
    if app.flag("reduce_motion") || (app.dl.targets.is_empty() && !open(app)) {
        return false;
    }
    let page = app.page_rects.iter().find(|r| r.0 == app.active).map(|r| r.1);
    let n = app.dl.flights.len();
    let side = ((n % 3) as f32 - 1.0) * 36.0;
    let from = match app.dl.press {
        Some((at, t)) if app.a.now - t < 10.0 => at + Vec2::new(if n > 0 { side } else { 0.0 }, 0.0),
        _ => match page {
            Some(p) => Pos2::new(p.center().x + side, p.bottom() - 72.0),
            None => return false,
        },
    };
    app.dl.inflight.insert(d.id);
    app.dl.flights.push(Flight { id: d.id, from, at: app.a.now, toss: None });
    true
}

// ---------------------------------------------------------------- tiles

fn tile_tex(app: &mut App, ctx: &egui::Context, d: &Download, ppp: f32) -> TextureHandle {
    let kind = kind_of(d);
    let key = (d.id, app.light, (ppp * 4.0) as u32);
    if let Some(t) = app.dl.tiles.get(&key) {
        return t.clone();
    }
    let n = (TILE * ppp).round() as usize;
    let img = dither_image(kind, seed_of(d), app.light, app.c(C::text), app.c(C::text_secondary), n, ppp);
    let t = ctx.load_texture(format!("dl_tile{}_{}", d.id, app.light), img, egui::TextureOptions::LINEAR);
    app.dl.tiles.insert(key, t.clone());
    t
}

/// A finished picture's own image, asked for once (loaded on a thread of its own).
fn thumb(app: &mut App, d: &Download, ppp: f32) -> Option<TextureHandle> {
    if d.state != DlState::Done || kind_of(d) != "image" {
        return None;
    }
    if let Some(t) = app.dl.thumbs.get(&d.id) {
        return Some(t.clone());
    }
    if app.dl.asked.insert(d.id) {
        let (path, id, out) = (d.path.clone(), d.id, app.dl.loaded.clone());
        let n = (TILE * ppp).round() as usize;
        std::thread::spawn(move || {
            if let Some(img) = thumb_image(&path, n, ppp) {
                out.lock().unwrap().push((id, img));
            }
        });
    }
    None
}

fn quad(p: &egui::Painter, tex: &TextureHandle, r: Rect, rot: f32, alpha: f32) {
    let mut m = Mesh::with_texture(tex.id());
    m.add_rect_with_uv(r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE.gamma_multiply(alpha));
    if rot != 0.0 {
        m.rotate(Rot2::from_angle(rot), r.center());
    }
    p.add(Shape::mesh(m));
}

/// The file's tile at `r` (32 points, r9, its glyph 16 in the middle; a finished picture its own image).
fn draw_tile(app: &mut App, ui: &Ui, p: &egui::Painter, d: &Download, r: Rect, rot: f32, alpha: f32) {
    let ppp = ui.ctx().pixels_per_point();
    if let Some(t) = thumb(app, d, ppp) {
        quad(p, &t, r, rot, alpha);
        return;
    }
    let t = tile_tex(app, ui.ctx(), d, ppp);
    quad(p, &t, r, rot, alpha);
    if let Some(g) = tile_look(kind_of(d)).0 {
        icon(ui, g, r.center(), 16.0 * r.width() / TILE, fade(type_ink(app, kind_of(d)), alpha));
    }
}

/// The flights, over the page and the chrome.
pub fn draw_flights(app: &mut App, ctx: &egui::Context) {
    if app.dl.flights.is_empty() {
        return;
    }
    let list = web::downloads();
    let now = app.a.now;
    let layer = egui::LayerId::new(Order::Tooltip, Id::new("dl_flights"));
    let ui = Ui::new(ctx.clone(), Id::new("dl_flights_ui"), egui::UiBuilder::new().layer_id(layer).max_rect(ctx.content_rect()));
    let p = ui.painter().clone();
    let flights: Vec<(u32, Pos2, f64, Option<(Pos2, Pos2, f32, f32, f32, f32, bool)>)> =
        app.dl.flights.iter().map(|f| (f.id, f.from, f.at, f.toss.as_ref().map(|t| (t.from, t.to, t.apex, t.split, t.d, t.dir, t.into_row)))).collect();
    for (id, from, at, toss) in flights {
        let Some(d) = list.iter().find(|d| d.id == id) else { continue };
        let t = ((now - at) * 1000.0) as f32;
        let (c, scale, rot, tile_k, tile_a, glyph_a, alpha) = match toss {
            None => {
                let k = e_out(3.0, t / 260.0);
                (from + Vec2::new(0.0, 28.0 - 38.0 * k), 0.9 + 0.16 * k, 0.0, 1.0, 1.0, 0.0, k)
            }
            Some((f0, to, apex, split, dur, dir, into_row)) => {
                let u = (t - 260.0).max(0.0);
                let x = f0.x + (to.x - f0.x) * e_inout(1.4, u / dur);
                let up = dur * split;
                let y = if u < up { f0.y + (apex - f0.y) * e_out(2.0, u / up) } else { apex + (to.y - apex) * e_in(2.0, (u - up) / (dur - up)) };
                let tilt = if into_row { 0.0 } else { dir * 9.0 };
                let rot = if u < dur * 0.45 { tilt * e_out(2.0, u / (dur * 0.45)) } else { tilt * (1.0 - e_inout(2.0, (u - dur * 0.45) / (dur * 0.55))) };
                let scale = 1.06 - 0.06 * e_in(1.6, u / dur);
                let (tk, ta, ga) = if into_row {
                    (1.0, 1.0, 0.0)
                } else {
                    (
                        if u < dur * 0.45 { 1.0 } else { 1.0 - 0.6 * e_in(2.0, (u - dur * 0.45) / (dur * 0.4)) },
                        if u < dur * 0.5 { 1.0 } else { 1.0 - e_in(1.5, (u - dur * 0.5) / (dur * 0.3)) },
                        if u < dur * 0.5 { 0.0 } else { e_out(2.0, (u - dur * 0.5) / (dur * 0.25)) },
                    )
                };
                (Pos2::new(x, y), scale, rot.to_radians(), tk, ta, ga, 1.0)
            }
        };
        let r = Rect::from_center_size(c, Vec2::splat(TILE * scale * tile_k));
        // Over a page, which is a window of its own above ours: it lets the tile through, where it was last frame too
        // (the page's window takes its new shape a frame late).
        let key = format!("dl_fly_last{id}");
        let last = Rect::from_min_size(Pos2::new(app.a.peek(&format!("{key}x")).unwrap_or(r.left()), app.a.peek(&format!("{key}y")).unwrap_or(r.top())), r.size());
        app.a.set(&format!("{key}x"), r.left());
        app.a.set(&format!("{key}y"), r.top());
        app.cover(r.union(last).expand(3.0), 9.0);
        let a = alpha * tile_a;
        if a > 0.0 {
            draw::shadow(&p, r, draw::cr(9), &draw::sh_raised(), a);
            draw_tile(app, &ui, &p, d, r, rot, a);
        }
        if glyph_a > 0.0 {
            arrow(&p, c, scale, 0.0, fade(app.c(C::text_body), glyph_a));
        }
    }
}

// ---------------------------------------------------------------- the dropdown

/// Sizes as the pen has them.
fn bytes(b: u64) -> (String, &'static str) {
    let units = [(1u64 << 30, "GB"), (1 << 20, "MB"), (1 << 10, "KB")];
    for (u, name) in units {
        if b >= u {
            let v = b as f64 / u as f64;
            let s = if v >= 100.0 { format!("{}", v.round()) } else { format!("{v:.1}") };
            return (if crate::l10n::is_pt() { s.replace('.', ",") } else { s }, name);
        }
    }
    (b.to_string(), "B")
}
fn size(b: u64) -> String { let (v, u) = bytes(b); format!("{v} {u}") }

fn part_of(received: u64, total: u64) -> String {
    let ((rv, ru), (tv, tu)) = (bytes(received), bytes(total));
    if ru == tu { crate::l10n::f("{} of {} {}", &[&rv, &tv, &tu]) } else { crate::l10n::f("{} of {}", &[&size(received), &size(total)]) }
}

/// A row's age: now, 5 min, 2 h, Yesterday, 3 d.
/// shortcut: hours up to a day ago rather than by the calendar's midnight; fine until the dropdown lists older files.
fn ago(t: f64) -> String {
    let s = (web::unix_now() - t).max(0.0);
    if s < 60.0 {
        crate::l10n::t("now").to_string()
    } else if s < 3600.0 {
        crate::l10n::f("{} min", &[&((s / 60.0) as u64)])
    } else if s < 86400.0 {
        crate::l10n::f("{} h", &[&((s / 3600.0) as u64)])
    } else if s < 2.0 * 86400.0 {
        crate::l10n::t("Yesterday").to_string()
    } else {
        crate::l10n::f("{} d", &[&((s / 86400.0).ceil() as u64)])
    }
}

/// The status line and its ink.
fn status(app: &App, d: &Download) -> (String, Color32) {
    let site = web::host(&d.url);
    let with = |s: String| if site.is_empty() { s } else { format!("{s} · {site}") };
    let quiet = app.c(C::text_tertiary);
    match d.state {
        DlState::Going if d.received == 0 => (crate::l10n::t("Starting…").to_string(), quiet),
        DlState::Going if d.paused => (crate::l10n::f("Paused · {}", &[&part_of(d.received, d.total)]), quiet),
        DlState::Going if d.total <= d.received => (size(d.received), quiet),
        DlState::Going => {
            let rest = d.total - d.received;
            let left = (d.speed > 0).then(|| {
                let s = rest.div_ceil(d.speed);
                if s < 60 { crate::l10n::f("{} s left", &[&s]) } else if s < 3600 { crate::l10n::f("{} min left", &[&s.div_ceil(60)]) } else { crate::l10n::f("{} h left", &[&s.div_ceil(3600)]) }
            });
            (part_of(d.received, d.total) + &left.map(|l| format!(" · {l}")).unwrap_or_default(), quiet)
        }
        DlState::Failed => (with(crate::l10n::t("Failed").to_string()), app.c(C::error)),
        DlState::Cancelled => (with(crate::l10n::t("Cancelled").to_string()), quiet),
        DlState::Done => (with(size(d.total.max(d.received))), quiet),
    }
}

enum Item {
    Row(Download),
    Rule,
}

/// What's under way first, a rule, then the rest, each newest first.
fn items() -> Vec<Item> {
    let list = web::downloads();
    let (mut now, mut rest): (Vec<Download>, Vec<Download>) = list.into_iter().partition(running);
    now.sort_by(|a, b| when(b).total_cmp(&when(a)));
    rest.sort_by(|a, b| when(b).total_cmp(&when(a)));
    let rule = !now.is_empty() && !rest.is_empty();
    let mut out: Vec<Item> = now.into_iter().map(Item::Row).collect();
    if rule {
        out.push(Item::Rule);
    }
    out.extend(rest.into_iter().map(Item::Row));
    out
}

fn row_h(app: &App, d: &Download) -> f32 {
    let line = if running(d) { 38.0 } else { 32.0 };
    16.0 + line + if d.state == DlState::Done && d.id == app.dl.fresh { 10.0 + 26.0 } else { 0.0 }
}

/// The dropdown's height for what it lists (head, rows or the empty state, foot), at most `room`.
pub fn height(app: &App, room: f32) -> f32 {
    let list = items();
    let rows: f32 = if list.is_empty() {
        32.0 + 36.0 + 12.0 + 16.0 + 36.0
    } else {
        list.iter().map(|i| match i { Item::Row(d) => row_h(app, d), Item::Rule => 9.0 }).sum::<f32>() + 2.0 * (list.len() as f32 - 1.0)
    };
    (6.0 + 36.0 + 2.0 + rows + 2.0 + 36.0 + 6.0).max(320.0).min(room)
}

/// The panel's ground (the pen's #282826 in dark; the elevated white in light).
pub fn ground(app: &App) -> Color32 { if app.light { app.c(C::elevated) } else { app.c(C::toast_card) } }

/// A round action (26 points, r13, glyph 14).
fn action(app: &mut App, ui: &Ui, p: &egui::Painter, r: Rect, key: &str, ic: &str, tip: &str, ink: Color32, bg: Option<Color32>, alpha: f32) -> bool {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let wash = fade(app.c(C::text), 0.06 * h);
    p.rect_filled(r, draw::cr(13), fade(bg.map_or(wash, |b| lerp_color(b, app.c(C::text), 0.06 * h)), alpha));
    icon(ui, ic, r.center(), 14.0, fade(lerp_color(ink, app.c(C::text), if bg.is_some() { 0.0 } else { h * 0.6 }), alpha));
    if !tip.is_empty() {
        app.tip.offer(key, r, tip, None, res.hovered());
    }
    res.clicked()
}

/// A pill (26 high, r13, 12/500): primary ink, or a wash.
fn pill(app: &mut App, ui: &Ui, p: &egui::Painter, at: Pos2, key: &str, label: &str, primary: bool, alpha: f32) -> (bool, f32) {
    let w = draw::text_w(ui, label, ty::LABEL, W::Medium) + 22.0;
    let r = Rect::from_min_size(at, Vec2::new(w, 26.0));
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let (bg, ink) = if primary {
        (lerp_color(app.c(C::ink), app.c(C::ink_hover), h), app.c(C::on_ink))
    } else {
        (fade(app.c(C::text), 0.07 + 0.04 * h), app.c(C::text))
    };
    p.rect_filled(r, draw::cr(13), fade(bg, alpha));
    text(ui, p, r.center(), Align2::CENTER_CENTER, label, ty::LABEL, W::Medium, fade(ink, alpha), None);
    (res.clicked(), w)
}

fn file_menu(d: &Download) -> Vec<crate::overlay::MItem> {
    use crate::overlay::MItem;
    let mut del = crate::overlay::Row::new("Delete file", Some("trash-2"), None, Act::DlOp(d.id, "delete"));
    del.danger = true;
    vec![
        MItem::row("Open", Some("external-link"), None, Act::DlOp(d.id, "open")),
        MItem::row("Show in folder", Some("folder"), None, Act::DlOp(d.id, "show")),
        MItem::Sep,
        MItem::row("Remove from list", Some("x"), None, Act::DlOp(d.id, "remove")),
        MItem::Row(del),
    ]
}

/// The dropdown's body in `shown`; true to close it.
pub fn panel(app: &mut App, ui: &Ui, shown: Rect, alpha: f32) -> bool {
    let p = ui.painter().clone();
    let mut close = false;
    let mut acts = vec![];
    let text_c = app.c(C::text);
    // Head (36 high): the title, Clear, the folder.
    let head = Rect::from_min_size(shown.min + Vec2::new(6.0, 6.0), Vec2::new(shown.width() - 12.0, 36.0));
    text(ui, &p, Pos2::new(head.left() + 10.0, head.center().y), Align2::LEFT_CENTER, "Downloads", ty::FIELD, W::Semi, fade(text_c, alpha), None);
    let fb = Rect::from_center_size(Pos2::new(head.right() - 2.0 - 13.0, head.center().y), Vec2::splat(26.0));
    if action(app, ui, &p, fb, "dl_folder", "folder", "Open downloads folder", app.c(C::text_secondary), None, alpha) {
        acts.push(Act::OpenDownloads);
        close = true;
    }
    let list = items();
    if list.iter().any(|i| matches!(i, Item::Row(d) if !running(d))) {
        let w = draw::text_w(ui, "Clear", ty::LABEL, W::Medium) + 20.0;
        let cr = Rect::from_min_size(Pos2::new(fb.left() - 2.0 - w, head.center().y - 13.0), Vec2::new(w, 26.0));
        let (res, h) = app.hot(ui, cr, "dl_clear", Sense::click());
        p.rect_filled(cr, draw::cr(13), fade(text_c, 0.06 * h * alpha));
        text(ui, &p, cr.center(), Align2::CENTER_CENTER, "Clear", ty::LABEL, W::Medium, fade(lerp_color(app.c(C::text_secondary), text_c, h), alpha), None);
        if res.clicked() {
            acts.push(Act::DlOp(0, "clear"));
        }
    }
    let foot = Rect::from_min_size(Pos2::new(shown.left() + 6.0, shown.bottom() - 6.0 - 36.0), Vec2::new(shown.width() - 12.0, 36.0));
    let area = Rect::from_min_max(Pos2::new(shown.left() + 6.0, head.bottom() + 2.0), Pos2::new(shown.right() - 6.0, foot.top() - 2.0));
    if list.is_empty() {
        let c = Pos2::new(area.center().x, area.top() + 32.0 + 18.0);
        p.circle_filled(c, 18.0, fade(text_c, 0.07 * alpha));
        icon(ui, "download", c, 15.0, fade(app.c(C::text_tertiary), alpha));
        text(ui, &p, Pos2::new(c.x, c.y + 18.0 + 12.0 + 8.0), Align2::CENTER_CENTER, "No downloads", ty::BODY, W::Regular, fade(app.c(C::text_secondary), alpha), None);
    }
    // The rows scroll between the head and the foot.
    let total: f32 = list.iter().map(|i| match i { Item::Row(d) => row_h(app, d), Item::Rule => 9.0 }).sum::<f32>() + 2.0 * (list.len().max(1) as f32 - 1.0);
    if ui.rect_contains_pointer(area) {
        app.dl.scroll -= ui.input(|i| i.smooth_scroll_delta.y);
    }
    app.dl.scroll = app.dl.scroll.clamp(0.0, (total - area.height()).max(0.0));
    let clip = p.clip_rect().intersect(area);
    let pc = p.with_clip_rect(clip);
    let mut y = area.top() - app.dl.scroll;
    app.dl.rows.clear();
    for item in &list {
        let d = match item {
            Item::Rule => {
                pc.rect_filled(Rect::from_min_size(Pos2::new(area.left() + 8.0, y + 4.0), Vec2::new(area.width() - 16.0, 1.0)), 0.0, fade(text_c, 0.06 * alpha));
                y += 9.0 + 2.0;
                continue;
            }
            Item::Row(d) => d,
        };
        let h = row_h(app, d);
        let rr = Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), h));
        y += h + 2.0;
        if !rr.intersects(area) {
            continue;
        }
        let key = format!("dlrow{}", d.id);
        let res = ui.interact(rr.intersect(area), Id::new(&key), Sense::click());
        let hov = app.a.to(&format!("hot:{key}"), if res.hovered() { 1.0 } else { 0.0 }, crate::theme::motion::FAST, crate::anim::OUT);
        let fresh = d.state == DlState::Done && d.id == app.dl.fresh;
        let more = format!("dlmore{}", d.id);
        let menu_open = app.menu.as_ref().is_some_and(|m| m.owner == more);
        let fill = if fresh || menu_open { 0.04 } else { 0.03 * hov };
        pc.rect_filled(rr, draw::cr(12), fade(text_c, fill * alpha));
        let line = if running(d) { 38.0 } else { 32.0 };
        let cy = rr.top() + 8.0 + line / 2.0;
        let tile = Rect::from_center_size(Pos2::new(rr.left() + 8.0 + TILE / 2.0, cy), Vec2::splat(TILE));
        app.dl.rows.insert(d.id, tile);
        // Hidden while its file flies into it.
        if !app.dl.inflight.contains(&d.id) {
            draw_tile(app, ui, &pc, d, tile, 0.0, alpha);
        }
        // What sits at the row's end.
        let mut right = rr.right() - 8.0;
        let b = |right: f32| Rect::from_min_size(Pos2::new(right - 26.0, cy - 13.0), Vec2::splat(26.0));
        let reveal = hov > 0.5 || menu_open;
        let mut buttons: Vec<(&str, &str, &str, Color32, Option<Color32>)> = vec![];
        let tertiary = app.c(C::text_tertiary);
        let secondary = app.c(C::text_secondary);
        match d.state {
            DlState::Going => {
                buttons.push(("x", "cancel", "Cancel", tertiary, None));
                if d.paused { buttons.push(("play", "resume", "Resume", secondary, None)) } else { buttons.push(("pause", "pause", "Pause", secondary, None)) }
            }
            DlState::Failed => {
                buttons.push(("x", "remove", "Remove from list", tertiary, None));
                buttons.push(("rotate-cw", "retry", "Retry", app.c(C::error), Some(fade(app.c(C::error), 0.14))));
            }
            DlState::Done if reveal && !fresh => {
                buttons.push(("ellipsis", "more", "More", secondary, None));
                buttons.push(("folder", "show", "Show in folder", secondary, None));
            }
            DlState::Cancelled if reveal => {
                buttons.push(("x", "remove", "Remove from list", tertiary, None));
                buttons.push(("rotate-cw", "retry", "Retry", secondary, None));
            }
            _ => {
                let age = ago(when(d));
                let r = text(ui, &pc, Pos2::new(right, cy), Align2::RIGHT_CENTER, &age, ty::NOTE, W::Regular, fade(tertiary, alpha), None);
                right = r.left();
            }
        }
        for (ic, op, tip, ink, bg) in buttons {
            let br = b(right);
            let bkey = if op == "more" { more.clone() } else { format!("dl_{op}{}", d.id) };
            if action(app, ui, &pc, br, &bkey, ic, tip, ink, bg, alpha) {
                if op == "more" {
                    crate::overlay::open_menu(app, &more, br, true, file_menu(d), crate::theme::size::MENU_W, true);
                } else {
                    acts.push(Act::DlOp(d.id, op));
                    close |= op == "show";
                }
            }
            right = br.left() - 2.0;
        }
        // The name, the status and the bar.
        let tx = tile.right() + 12.0;
        let tw = (right - 8.0 - tx).max(20.0);
        let top = cy - line / 2.0;
        text(ui, &pc, Pos2::new(tx, top + 7.5), Align2::LEFT_CENTER, &d.name, ty::BODY, W::Semi, fade(text_c, alpha), Some(tw));
        let (st, ink) = status(app, d);
        text(ui, &pc, Pos2::new(tx, top + 25.0), Align2::LEFT_CENTER, &st, ty::SMALL, W::Regular, fade(ink, alpha), Some(tw));
        if running(d) {
            let bar = Rect::from_min_size(Pos2::new(tx, top + 35.0), Vec2::new(rr.right() - 8.0 - tx, 3.0));
            pc.rect_filled(bar, draw::cr(2), fade(text_c, 0.08 * alpha));
            let k = if d.total > 0 { (d.received as f32 / d.total as f32).clamp(0.0, 1.0) } else { 0.0 };
            let k = app.a.to(&format!("dlbar{}", d.id), k, 600.0, crate::anim::OUT);
            let ink = if d.paused { tertiary } else { text_c };
            if d.received == 0 {
                // Nothing in yet: a segment sweeps along it.
                let s = ((app.a.now * 1000.0 % 1400.0) / 1400.0) as f32;
                let x = bar.left() - 60.0 + s * (bar.width() + 60.0);
                pc.with_clip_rect(clip.intersect(bar)).rect_filled(Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(60.0, 3.0)), draw::cr(2), fade(secondary, alpha));
                app.a.busy = true;
            } else {
                pc.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * k, 3.0)), draw::cr(2), fade(ink, alpha));
            }
        }
        // The one that just finished: its choices under it, in from the text's edge.
        let mut on_pill = false;
        if fresh {
            let py = cy + line / 2.0 + 10.0;
            let (open_c, w) = pill(app, ui, &pc, Pos2::new(tx, py), &format!("dl_open{}", d.id), "Open", true, alpha);
            let (show_c, _) = pill(app, ui, &pc, Pos2::new(tx + w + 6.0, py), &format!("dl_showp{}", d.id), "Show in folder", false, alpha);
            if open_c {
                acts.push(Act::DlOp(d.id, "open"));
                close = true;
            }
            if show_c {
                acts.push(Act::DlOp(d.id, "show"));
                close = true;
            }
            on_pill = open_c || show_c;
        }
        if res.clicked() && !on_pill && d.state == DlState::Done && !ui.ctx().is_being_dragged(Id::NULL) {
            let over_button = ui.ctx().pointer_interact_pos().is_some_and(|q| q.x > right);
            if !over_button {
                acts.push(Act::DlOp(d.id, "open"));
                close = true;
            }
        }
    }
    // Foot (36 high, r12): the downloads folder and its keys.
    let (ares, ah) = app.hot(ui, foot, "dl_all", Sense::click());
    p.rect_filled(foot, draw::cr(12), fade(text_c, 0.03 * ah * alpha));
    text(ui, &p, Pos2::new(foot.left() + 10.0, foot.center().y), Align2::LEFT_CENTER, "All downloads", ty::BODY, W::Regular, fade(app.c(C::text_body), alpha), None);
    let keys = "Ctrl+Alt+L";
    let kw = draw::text_w(ui, keys, ty::NOTE, W::Regular) + 12.0;
    let kr = Rect::from_min_size(Pos2::new(foot.right() - 8.0 - kw, foot.center().y - 10.0), Vec2::new(kw, 20.0));
    p.rect_filled(kr, draw::cr(6), fade(text_c, 0.06 * alpha));
    text(ui, &p, kr.center(), Align2::CENTER_CENTER, keys, ty::NOTE, W::Regular, fade(app.c(C::text_tertiary), alpha), None);
    if ares.clicked() {
        acts.push(Act::OpenDownloads);
        close = true;
    }
    for a in acts {
        app.acts_push(a);
    }
    close
}

#[test]
fn sizes_and_kinds_read_as_the_pen_has_them() {
    assert_eq!(size(14029), "13.7 KB");
    assert_eq!(size(512), "512 B");
    assert_eq!(size(250 * 1024 * 1024), "250 MB");
    let d = Download { id: 1, name: "a.JPG".into(), path: String::new(), received: 0, total: 0, state: DlState::Done, url: String::new(), start: 0.0, end: 0.0, speed: 0, paused: false };
    assert_eq!(kind_of(&d), "image");
    // The dither leaves the glyph's middle clear and fills a patch.
    let img = dither_image("pdf", 42.0, false, Color32::WHITE, Color32::GRAY, 64, 2.0);
    assert_eq!(img.pixels[32 * 64 + 32].a(), (0.12 * 255.0) as u8);
    assert!(img.pixels.iter().any(|p| p.a() > 60));
}
