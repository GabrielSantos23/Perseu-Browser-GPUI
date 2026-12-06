//! A first run, as Ask's setup (ui/features/onboarding): its own 880 × 580 window, before the browser. The splash (the
//! sky's eclipse alone), then the interface's language, the theme, where the tabs and the address go, the browsers to
//! bring history and bookmarks from, a few features worth switching on, and Ready with the planet at the right. Every
//! choice is shown on a small drawing of the browser that changes with it. Ask's sign-in, agent and password steps have
//! nothing to set here and are left out.
use crate::anim::{Ease, OUT};
use crate::draw::{self, text, W};
use crate::import::{self, Source};
use crate::theme::{fade, lerp_color, motion, Palette, C};
use crate::{store, win, Act, App};
use eframe::egui::{self, Align2, Color32, ColorImage, Id, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2};
use std::collections::HashMap;
use std::sync::mpsc;

/// Setup's window, and the browser's once it opens (app.luau, onboarding_exit.luau).
pub const WINDOW: Vec2 = Vec2::new(880.0, 580.0);
const BROWSER: Vec2 = Vec2::new(1280.0, 860.0);
/// The splash moves on by itself once its entrance has played and held a moment (welcome.luau `SPLASH_MS`).
const SPLASH_S: f64 = crate::sky::ENTER_S as f64 + 1.2;
/// A picked tile's fill (sources.luau `TILE_ON`).
const TILE_ON: Color32 = Color32::from_rgb(0x30, 0x2F, 0x2C);
/// anime's outQuint, the pages' slide.
const OUT_QUINT: Ease = Ease::Bezier(0.22, 1.0, 0.36, 1.0);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Splash,
    Language,
    Theme,
    Layout,
    Address,
    Browsers,
    Importing,
    Features,
    Ready,
}

/// The strip's steps in order; the import's two pages share one.
const STEPS: [Page; 7] = [Page::Language, Page::Theme, Page::Layout, Page::Address, Page::Browsers, Page::Features, Page::Ready];

impl Page {
    /// Its place in the title bar's strip (data.luau `D.steps`): 0 outside it.
    fn step(self) -> usize {
        let p = if self == Page::Importing { Page::Browsers } else { self };
        STEPS.iter().position(|s| *s == p).map_or(0, |i| i + 1)
    }
}

enum JobState {
    Queued,
    Active(f64),
    Done(usize, usize),
    Failed(String),
}

struct Job {
    id: &'static str,
    name: &'static str,
    state: JobState,
}

pub struct Onboarding {
    page: Page,
    /// 1 going forward, -1 back: which way pages slide.
    dir: f32,
    reached: usize,
    sources: Vec<Source>,
    picked: Vec<&'static str>,
    jobs: Vec<Job>,
    started: bool,
    found: Option<mpsc::Receiver<(usize, Option<Result<import::Found, String>>)>>,
    sky: [Option<TextureHandle>; 2],
    /// The splash's entrance, frame by frame (`sky::render_at`); its last is the settled splash, `sky[0]`.
    enter: Vec<Option<TextureHandle>>,
    /// When the entrance began: once all its frames are in, so it never stalls.
    enter_at: Option<f64>,
    /// The entrance's frames by number, and Ready's sky as frame `ENTER_FRAMES`.
    painted: mpsc::Receiver<(usize, ColorImage)>,
    /// Marks of browsers Ask has no picture of, from their own programs.
    icons: HashMap<&'static str, TextureHandle>,
    pal: Palette,
    born: f64,
    placed: bool,
    /// Open Perseus was pressed: the browser takes the window.
    done: bool,
}

/// Whether this launch is a first run: no settings yet, or a first run left unfinished. `--demo onboarding` shows it
/// anyway.
pub fn due(demo: Option<&str>) -> bool {
    if demo.is_some_and(|d| d.starts_with("onboarding")) {
        return true;
    }
    if store::private() || demo.is_some() {
        return false;
    }
    let set = store::load_settings();
    set.is_empty() || set.iter().any(|(k, v)| k == "onboarded" && v == "0")
}

impl Onboarding {
    /// `page`: a step to open on (`--demo onboarding:ready`), for a look at one.
    pub fn new(ctx: &egui::Context, page: Option<&str>) -> Onboarding {
        let ground = Palette::build(false, "stone", None)[C::window];
        let (tx, painted) = mpsc::channel();
        let repaint = ctx.clone();
        // The entrance's frames across a few threads (about 90 ms each), then Ready's sky.
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 8));
        let last = (crate::sky::ENTER_FRAMES - 1) as f32;
        for k in 0..threads {
            let (tx, repaint) = (tx.clone(), repaint.clone());
            std::thread::spawn(move || {
                for i in (k..crate::sky::ENTER_FRAMES).step_by(threads) {
                    let _ = tx.send((i, crate::sky::render_at(&crate::sky::SPLASH, WINDOW.x, WINDOW.y, ground, i as f32 / last)));
                    repaint.request_repaint();
                }
                if k == 0 {
                    let _ = tx.send((crate::sky::ENTER_FRAMES, crate::sky::render(&crate::sky::READY, WINDOW.x, WINDOW.y, ground)));
                    repaint.request_repaint();
                }
            });
        }
        let sources = import::sources();
        let icons = sources.iter().filter(|s| bundled(s.id).is_none())
            .filter_map(|s| Some((s.id, ctx.load_texture(format!("browser:{}", s.id), win::exe_icon(&import::exe(s.id)?, 64)?, egui::TextureOptions::LINEAR))))
            .collect();
        // Most people bring one browser: the first found starts ticked (state.luau `S.first_picks`).
        let picked = sources.first().map(|s| vec![s.id]).unwrap_or_default();
        let page = match page {
            Some("language") => Page::Language,
            Some("theme") => Page::Theme,
            Some("layout") => Page::Layout,
            Some("address") => Page::Address,
            Some("browsers") => Page::Browsers,
            Some("importing") => Page::Importing,
            Some("features") => Page::Features,
            Some("ready") => Page::Ready,
            _ => Page::Splash,
        };
        let mut o = Onboarding { page, dir: 1.0, reached: page.step(), sources, picked, jobs: vec![], started: false, found: None, sky: [None, None], enter: vec![None; crate::sky::ENTER_FRAMES], enter_at: None, painted, icons, pal: Palette::build(false, "stone", None), born: -10.0, placed: false, done: false };
        // A look at the import running starts it.
        if page == Page::Importing {
            o.start(ctx);
        }
        o
    }

    fn go(&mut self, app: &mut App, page: Page) {
        if page == self.page {
            return;
        }
        let forward = page.step() > self.page.step() || (page.step() == self.page.step() && page == Page::Importing);
        self.dir = if forward { 1.0 } else { -1.0 };
        self.page = page;
        self.reached = self.reached.max(page.step());
        app.a.kick("onb_page", 0.0, 1.0, 420.0, OUT_QUINT);
    }

    /// Starts the import of the ticked browsers, one after another, off the UI thread.
    fn start(&mut self, ctx: &egui::Context) {
        self.started = true;
        let picked: Vec<Source> = import::sources().into_iter().filter(|s| self.picked.contains(&s.id)).collect();
        self.jobs = picked.iter().map(|s| Job { id: s.id, name: s.name, state: JobState::Queued }).collect();
        let (tx, rx) = mpsc::channel();
        self.found = Some(rx);
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            for (i, s) in picked.iter().enumerate() {
                let _ = tx.send((i, None));
                repaint.request_repaint();
                let _ = tx.send((i, Some(import::read(s))));
                repaint.request_repaint();
            }
        });
    }

    /// How far the import is, 0 to 1. A source being read eases toward most of its share; the reader says nothing
    /// until it's done.
    fn progress(&self, now: f64) -> f32 {
        if self.jobs.is_empty() {
            return 1.0;
        }
        let each: f32 = self.jobs.iter().map(|j| job_progress(&j.state, now)).sum();
        each / self.jobs.len() as f32
    }

    fn import_done(&self) -> bool { self.started && self.jobs.iter().all(|j| matches!(j.state, JobState::Done(..) | JobState::Failed(_))) }
}

fn job_progress(s: &JobState, now: f64) -> f32 {
    match s {
        JobState::Queued => 0.0,
        JobState::Active(t0) => 0.9 * (1.0 - (-(now - t0) as f32 / 0.8).exp()),
        _ => 1.0,
    }
}

/// The browser comes in: the window grows to a browser's, round its centre, and setup is done for this profile.
fn finish(app: &mut App, o: &mut Onboarding, ctx: &egui::Context) {
    o.done = true;
    app.push(Act::Set("onboarded", "1".into()));
    resize_centred(ctx, BROWSER);
}

fn resize_centred(ctx: &egui::Context, size: Vec2) {
    let (outer, monitor) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().monitor_size));
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    let centre = match (outer, monitor) {
        (Some(o), _) if o.width() > 1.0 => o.center(),
        (_, Some(m)) => (m / 2.0).to_pos2(),
        _ => return,
    };
    let mut at = centre - size / 2.0;
    if let Some(m) = monitor {
        at = at.clamp(Pos2::ZERO, (m - size).max(Vec2::ZERO).to_pos2());
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(at));
}

/// The whole window while setup runs.
pub fn draw(app: &mut App, ui: &mut Ui) {
    let Some(mut o) = app.onboarding.take() else { return };
    let ctx = ui.ctx().clone();
    // Setup keeps Ask's dark theme, whatever the browser will wear.
    app.pal = o.pal.clone();
    if o.born < 0.0 {
        o.born = app.a.now;
        app.a.kick("onb_page", 0.0, 1.0, 420.0, OUT_QUINT);
    }
    if !o.placed {
        o.placed = true;
        resize_centred(&ctx, WINDOW);
    }
    while let Ok((i, img)) = o.painted.try_recv() {
        let tex = ctx.load_texture(format!("sky{i}"), img, egui::TextureOptions::NEAREST);
        match i.cmp(&(crate::sky::ENTER_FRAMES - 1)) {
            std::cmp::Ordering::Less => o.enter[i] = Some(tex),
            std::cmp::Ordering::Equal => {
                o.enter[i] = Some(tex.clone());
                o.sky[0] = Some(tex);
            }
            std::cmp::Ordering::Greater => o.sky[1] = Some(tex),
        }
    }
    if o.enter_at.is_none() && o.enter.iter().all(Option::is_some) {
        o.enter_at = Some(app.a.now);
    }
    take_found(app, &mut o);
    let full = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(full, 0.0, o.pal[C::window]);
    sky(app, ui, &o, full);

    // The splash moves on by itself, or on a press or Enter.
    let on_splash = o.page == Page::Splash;
    if on_splash && o.enter_at.is_some_and(|at| app.a.now - at > SPLASH_S) {
        o.go(app, Page::Language);
    }
    let k = app.a.peek("onb_page").unwrap_or(1.0);
    let shift = Vec2::new(o.dir * 18.0 * (1.0 - k), 0.0);
    let body = Rect::from_min_max(full.min + Vec2::new(0.0, 50.0), full.max - Vec2::new(0.0, 68.0)).translate(shift);
    let alpha = k.clamp(0.0, 1.0).sqrt();
    match o.page {
        Page::Splash => {
            app.a.busy = true;
            let r = ui.interact(full, Id::new("onb_splash"), Sense::click_and_drag());
            if r.drag_started() {
                win::os_drag(app.hwnd, 2);
            }
            if r.clicked() {
                o.go(app, Page::Language);
            }
        }
        Page::Language => language(app, ui, &o, body, alpha),
        Page::Theme => theme(app, ui, &o, body, alpha),
        Page::Layout => layout(app, ui, &o, body, alpha),
        Page::Address => address(app, ui, &o, body, alpha),
        Page::Browsers => browsers(app, ui, &mut o, body, alpha),
        Page::Importing => importing(app, ui, &o, body, alpha),
        Page::Features => features(app, ui, &o, body, alpha),
        Page::Ready => ready(app, ui, &o, body, alpha),
    }
    // The title bar and footer over every step but the splash.
    let chrome = app.a.to("onb_chrome", if on_splash { 0.0 } else { 1.0 }, 420.0, Ease::OutCubic);
    if chrome > 0.01 {
        title_bar(app, ui, &mut o, &ctx, full, chrome);
        footer(app, ui, &mut o, &ctx, full, chrome);
    }
    keys(app, &mut o, &ctx);
    if !o.done {
        app.onboarding = Some(o);
    }
}

fn take_found(app: &mut App, o: &mut Onboarding) {
    let Some(rx) = &o.found else { return };
    let now = app.a.now;
    while let Ok((i, got)) = rx.try_recv() {
        let Some(job) = o.jobs.get_mut(i) else { continue };
        job.state = match got {
            None => JobState::Active(now),
            Some(Ok(found)) => {
                let (pages, marks) = app.take_import(found);
                JobState::Done(pages, marks)
            }
            Some(Err(e)) => JobState::Failed(e),
        };
    }
    if !o.import_done() {
        app.a.busy = true;
    }
}

fn keys(app: &mut App, o: &mut Onboarding, ctx: &egui::Context) {
    let (enter, esc) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
    if enter {
        primary(app, o, ctx);
    } else if esc && o.page != Page::Splash {
        if let Some(back) = back_of(o) {
            o.go(app, back);
        }
    }
}

/// The sky under every step: the splash's eclipse, fading out past it, and Ready's with the planet at the right.
fn sky(app: &mut App, ui: &Ui, o: &Onboarding, full: Rect) {
    for (i, page) in [Page::Splash, Page::Ready].into_iter().enumerate() {
        let Some(tex) = &o.sky[i] else { continue };
        let on = o.page == page;
        let a = app.a.to(&format!("onb_sky{i}"), if on { 1.0 } else { 0.0 }, if on { 900.0 } else { 420.0 }, Ease::OutCubic);
        if a <= 0.01 {
            continue;
        }
        // The splash plays its entrance at the shader's 12 fps (it is its own fade in); Reduce motion fades the
        // settled picture in instead (sky.luau `ctl.enter`).
        let (tex, a) = match o.enter_at {
            Some(at) if i == 0 && !app.flag("reduce_motion") => {
                let n = ((app.a.now - at) * 12.0) as usize;
                if n < crate::sky::ENTER_FRAMES {
                    app.a.busy = true;
                }
                let frame = o.enter[n.min(crate::sky::ENTER_FRAMES - 1)].as_ref().unwrap_or(tex);
                (frame, if on { 1.0 } else { a })
            }
            _ => (tex, a),
        };
        let size = tex.size_vec2() * crate::sky::CELL;
        let r = Rect::from_center_size(full.center(), size);
        ui.painter().image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), fade(Color32::WHITE, a));
    }
}

fn title_bar(app: &mut App, ui: &Ui, o: &mut Onboarding, ctx: &egui::Context, full: Rect, alpha: f32) {
    let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), 50.0));
    let drag = ui.interact(bar, Id::new("onb_bar"), Sense::click_and_drag());
    if drag.drag_started() {
        win::os_drag(app.hwnd, 2);
    }
    let p = ui.painter();
    // Close, at the left.
    let close = Rect::from_center_size(Pos2::new(bar.left() + 14.0 + 13.0, bar.center().y), Vec2::splat(26.0));
    let (res, h) = app.hot(ui, close, "onb_close", Sense::click());
    p.rect_filled(close, draw::cr(crate::theme::radius::CONTROL), fade(o.pal[C::hover_wash], h * alpha));
    draw::icon(ui, "x", close.center(), 14.0, fade(o.pal[C::text_tertiary], alpha));
    if res.clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    // The strip: a segment a step, the current one brightest; a reached one goes back to it.
    let n = STEPS.len();
    let (seg_w, gap) = (20.0, 4.0);
    let x0 = bar.center().x - (n as f32 * seg_w + (n - 1) as f32 * gap) / 2.0;
    for i in 1..=n {
        let r = Rect::from_min_size(Pos2::new(x0 + (i - 1) as f32 * (seg_w + gap), bar.center().y - 1.5), Vec2::new(seg_w, 3.0));
        let col = if i == o.page.step() { C::text_tertiary } else if i <= o.reached { C::text_faint } else { C::line_strong };
        p.rect_filled(r, draw::cr(2), fade(o.pal[col], alpha));
        let hit = ui.interact(r.expand2(Vec2::new(gap / 2.0, 5.0)), Id::new(("onb_seg", i)), Sense::click());
        if hit.clicked() && i <= o.reached && i != o.page.step() {
            let to = match STEPS[i - 1] {
                Page::Browsers if o.started => Page::Importing,
                s => s,
            };
            o.go(app, to);
        }
    }
    // Skip setup, at the right, but on Ready.
    let skip_a = app.a.to("onb_skip", if o.page == Page::Ready { 0.0 } else { 1.0 }, motion::MEDIUM, OUT) * alpha;
    if skip_a > 0.01 {
        let label = crate::l10n::t("Skip setup");
        let w = draw::text_w(ui, label, 13.0, W::Regular) + 12.0;
        let r = Rect::from_min_size(Pos2::new(bar.right() - 14.0 - w, bar.center().y - 11.0), Vec2::new(w, 22.0));
        let (res, h) = app.hot(ui, r, "onb_skip_setup", Sense::click());
        p.rect_filled(r, draw::cr(5), fade(o.pal[C::hover_wash], h * skip_a));
        text(ui, p, r.center(), Align2::CENTER_CENTER, label, 13.0, W::Regular, fade(o.pal[C::text_muted], skip_a), None);
        if res.clicked() && o.page != Page::Ready {
            o.go(app, Page::Ready);
        }
    }
}

/// Where Back goes from a step.
fn back_of(o: &Onboarding) -> Option<Page> {
    match o.page {
        Page::Theme => Some(Page::Language),
        Page::Layout => Some(Page::Theme),
        Page::Address => Some(Page::Layout),
        Page::Browsers => Some(Page::Address),
        Page::Importing => Some(Page::Browsers),
        Page::Features => Some(if o.started { Page::Importing } else { Page::Browsers }),
        Page::Ready => Some(Page::Features),
        Page::Splash | Page::Language => None,
    }
}

/// The step's main action (nav.luau `N.primary`).
fn primary(app: &mut App, o: &mut Onboarding, ctx: &egui::Context) {
    let next = match o.page {
        Page::Splash => Page::Language,
        Page::Language => Page::Theme,
        Page::Theme => Page::Layout,
        Page::Layout => Page::Address,
        Page::Address => Page::Browsers,
        Page::Browsers if o.started => Page::Importing,
        Page::Browsers if o.sources.is_empty() => Page::Features,
        Page::Browsers => {
            if o.picked.is_empty() {
                return;
            }
            o.start(ctx);
            Page::Importing
        }
        Page::Importing => Page::Features,
        Page::Features => Page::Ready,
        Page::Ready => return finish(app, o, ctx),
    };
    o.go(app, next);
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Primary,
    Secondary,
    Ghost,
}

/// kit/button's text button: 32 high, 12 across, r 8; the primary in the board's ink.
fn button(app: &mut App, ui: &Ui, o: &Onboarding, right_or_left: (f32, bool), cy: f32, key: &str, label: &str, tone: Tone, enabled: bool, alpha: f32) -> (bool, f32) {
    let label = crate::l10n::t(label);
    let weight = if tone == Tone::Ghost { W::Regular } else { W::Medium };
    let w = draw::text_w(ui, label, 13.0, weight) + 24.0;
    let x = if right_or_left.1 { right_or_left.0 - w } else { right_or_left.0 };
    let r = Rect::from_min_size(Pos2::new(x, cy - 16.0), Vec2::new(w, 32.0));
    let (res, h) = app.hot(ui, r, key, if enabled { Sense::click() } else { Sense::hover() });
    let press = app.a.to(&format!("{key}_p"), if res.is_pointer_button_down_on() && enabled { 0.97 } else { 1.0 }, 120.0, OUT);
    let h = if enabled { h } else { 0.0 };
    let (bg, fg) = match tone {
        Tone::Primary => (lerp_color(o.pal[C::text], o.pal[C::text_body], h), o.pal[C::on_ink]),
        Tone::Secondary => (lerp_color(o.pal[C::raised], o.pal[C::selected], h), o.pal[C::text]),
        Tone::Ghost => (fade(o.pal[C::raised], h), o.pal[C::text_secondary]),
    };
    let a = alpha * if enabled { 1.0 } else { 0.4 };
    ui.painter().rect_filled(draw::scale(r, press), draw::cr(8), fade(bg, a));
    text(ui, ui.painter(), r.center(), Align2::CENTER_CENTER, label, 13.0, weight, fade(fg, a), None);
    (res.clicked() && enabled, w)
}

fn footer(app: &mut App, ui: &Ui, o: &mut Onboarding, ctx: &egui::Context, full: Rect, alpha: f32) {
    let cy = full.bottom() - 14.0 - 16.0;
    let (left, right) = (full.left() + 14.0, full.right() - 14.0);
    if let Some(back) = back_of(o) {
        if button(app, ui, o, (left, false), cy, "onb_back", "Back", Tone::Secondary, true, alpha).0 {
            o.go(app, back);
        }
    }
    let (label, enabled) = match o.page {
        Page::Browsers if o.started || o.sources.is_empty() => ("Continue", true),
        Page::Browsers => ("Import", !o.picked.is_empty()),
        Page::Ready => ("Open Perseus", true),
        _ => ("Continue", true),
    };
    let (go, w) = button(app, ui, o, (right, true), cy, "onb_primary", label, Tone::Primary, enabled, alpha);
    if go {
        primary(app, o, ctx);
        return;
    }
    // Skipping the import is the footer's Skip, beside the primary.
    if o.page == Page::Browsers && !o.started && !o.sources.is_empty() && button(app, ui, o, (right - w - 8.0, true), cy, "onb_skip", "Skip", Tone::Ghost, true, alpha).0 {
        o.go(app, Page::Features);
    }
    // The import's quiet status in the middle, while it runs and after, until Ready.
    if o.started && matches!(o.page, Page::Browsers | Page::Importing | Page::Features) {
        let now = app.a.now;
        let done = o.import_done();
        let pr = o.progress(now);
        let p = ui.painter();
        let label = crate::l10n::t(if done { "Imported" } else { "Importing" });
        let pct = format!("{}%", (pr * 100.0).round() as i32);
        let tw = draw::text_w(ui, label, 11.0, W::Regular);
        let pw = draw::text_w(ui, &pct, 10.0, W::Regular);
        let total = 56.0 + 8.0 + tw + 8.0 + pw;
        let x = full.center().x - total / 2.0;
        let track = Rect::from_min_size(Pos2::new(x, cy - 1.5), Vec2::new(56.0, 3.0));
        p.rect_filled(track, draw::cr(2), fade(o.pal[C::active], alpha));
        let fill = Rect::from_min_size(track.min, Vec2::new(56.0 * pr, 3.0));
        p.rect_filled(fill, draw::cr(2), fade(o.pal[if done { C::done } else { C::ink }], alpha));
        text(ui, p, Pos2::new(track.right() + 8.0, cy), Align2::LEFT_CENTER, label, 11.0, W::Regular, fade(o.pal[if done { C::done } else { C::text_tertiary }], alpha), None);
        text(ui, p, Pos2::new(track.right() + 16.0 + tw, cy), Align2::LEFT_CENTER, &pct, 10.0, W::Regular, fade(o.pal[C::text_muted], alpha), None);
    }
}

/// A step's heading (kit.luau `K.heading`): 24, semibold, and the line under it; where what follows starts.
fn heading(ui: &Ui, o: &Onboarding, at: Pos2, title: &str, body: Option<&str>, alpha: f32) -> f32 {
    let mut y = at.y + text(ui, ui.painter(), at, Align2::LEFT_TOP, title, 24.0, W::Semi, fade(o.pal[C::text], alpha), None).height();
    if let Some(b) = body {
        y += 8.0 + draw::para(ui, ui.painter(), Pos2::new(at.x, y + 8.0), b, 14.0, fade(o.pal[C::text_secondary], alpha), 540.0);
    }
    y + 22.0
}

/// The picture Ask has of a browser, if any.
fn bundled(id: &str) -> Option<&'static [u8]> {
    Some(match id {
        "chrome" => include_bytes!("../assets/onboarding/chrome.png"),
        "edge" => include_bytes!("../assets/onboarding/edge.png"),
        "brave" => include_bytes!("../assets/onboarding/brave.png"),
        "vivaldi" => include_bytes!("../assets/onboarding/vivaldi.png"),
        "firefox" => include_bytes!("../assets/onboarding/firefox.png"),
        "arc" => include_bytes!("../assets/onboarding/arc.png"),
        "helium" => include_bytes!("../assets/onboarding/helium.png"),
        "comet" => include_bytes!("../assets/onboarding/comet.png"),
        "zen" => include_bytes!("../assets/onboarding/zen.png"),
        _ => return None,
    })
}

/// A browser's mark (kit.luau `K.logo`): Ask's picture, Chrome's, Edge's and Arc's on a white plate; else the icon of
/// its own program; else its initial.
fn logo(ui: &Ui, o: &Onboarding, id: &str, name: &str, c: Pos2, size: f32, plate_ok: bool, alpha: f32) {
    let p = ui.painter();
    if let Some(tex) = o.icons.get(id) {
        p.image(tex.id(), Rect::from_center_size(c, Vec2::splat(size)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), fade(Color32::WHITE, alpha));
        return;
    }
    let Some(bytes) = bundled(id) else {
        p.circle_filled(c, size * 0.45, fade(o.pal[C::raised], alpha));
        let initial: String = name.chars().take(1).collect();
        text(ui, p, c, Align2::CENTER_CENTER, &initial, size * 0.45, W::Semi, fade(o.pal[C::text_secondary], alpha), None);
        return;
    };
    let mut inner = size;
    if plate_ok && matches!(id, "chrome" | "edge" | "arc") {
        let plate = (size * 0.79).floor();
        let r = Rect::from_center_size(c, Vec2::splat(plate));
        draw::shadow(p, r, draw::cr((plate * 0.24) as u8), &[(1.0, 3.0, Color32::from_black_alpha(0x4D))], alpha);
        p.rect_filled(r, draw::cr((plate * 0.24) as u8), fade(Color32::from_rgb(0xF6, 0xF6, 0xF6), alpha));
        inner = (plate * 0.68).floor();
    }
    let img = egui::Image::from_bytes(format!("bytes://onboarding/{id}.png"), bytes).tint(fade(Color32::WHITE, alpha));
    img.paint_at(ui, Rect::from_center_size(c, Vec2::splat(inner)));
}

// ---------------------------------------------------------------------------------------------------------------
// The drawing of the browser every choice is shown on
// ---------------------------------------------------------------------------------------------------------------

/// What the small browser shows. The features are 0 to 1, eased, so a switch fades its part in or out.
struct Mock<'a> {
    pal: &'a Palette,
    place: &'a str,
    /// The address in the sidebar (only with the sidebar).
    url_side: bool,
    bar: f32,
    chats: f32,
    /// Ads blocked: 0 the ads show, 1 they're gone and the shield says so.
    blocked: f32,
    sleep: f32,
    /// The page has ads (the features step); elsewhere a picture sits where they would.
    ads: bool,
    /// Tab titles to write, in a language, instead of bars.
    words: Option<[&'a str; 4]>,
}

impl<'a> Mock<'a> {
    fn of(pal: &'a Palette, place: &'a str, url_side: bool) -> Mock<'a> {
        Mock { pal, place, url_side, bar: 0.0, chats: 0.0, blocked: 0.0, sleep: 0.0, ads: false, words: None }
    }
}

/// Where the tabs are now, and whether the address is in the sidebar.
fn look(app: &App) -> (String, bool) { (app.placement().to_string(), app.placement() == "sidebar" && app.opt("sidebar_bar") != "page") }

fn mock(ui: &Ui, p: &Painter, r: Rect, m: &Mock, alpha: f32) {
    let c = |k: C| fade(m.pal[k], alpha);
    let s = r.height() / 190.0;
    let pill = |x: f32, y: f32, w: f32, h: f32, col: Color32| {
        p.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::new(w.max(1.0), h)), draw::cr(((h / 2.0) as u8).max(1)), col);
    };
    p.rect_filled(r, draw::cr((10.0 * s) as u8), c(C::window));
    p.rect_stroke(r, draw::cr((10.0 * s) as u8), Stroke::new(1.0, c(C::line)), StrokeKind::Inside);
    let g = 6.0 * s;
    let field = |x: f32, y: f32, w: f32| {
        let fr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 14.0 * s));
        p.rect_filled(fr, draw::cr((7.0 * s) as u8), c(C::chip));
        p.circle_filled(Pos2::new(fr.left() + 7.0 * s, fr.center().y), 2.2 * s, c(C::text_tertiary));
        pill(fr.left() + 13.0 * s, fr.center().y - 2.0 * s, w * 0.5, 4.0 * s, c(C::text_faint));
    };
    let moon = |at: Pos2, a: f32| {
        if a > 0.01 {
            draw::icon(ui, "moon", at, 8.0 * s, fade(m.pal[C::text_tertiary], alpha * a));
        }
    };
    let card;
    if m.place == "sidebar" {
        let sw = r.width() * 0.28;
        let (x, w) = (r.left() + g, sw - g * 1.5);
        let mut y = r.top() + 10.0 * s;
        if m.url_side {
            field(x, y, w);
            y += 22.0 * s;
        } else {
            // The window's buttons, where the address would be.
            for i in 0..3 {
                p.circle_filled(Pos2::new(x + 4.0 * s + i as f32 * 9.0 * s, y + 5.0 * s), 2.2 * s, c(C::text_faint));
            }
            y += 16.0 * s;
        }
        for i in 0..5 {
            let row = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 13.0 * s));
            // The last tabs go to sleep with the memory saver: they dim and a moon shows.
            let asleep = if i >= 3 { m.sleep } else { 0.0 };
            let a = 1.0 - 0.55 * asleep;
            if i == 1 {
                p.rect_filled(row, draw::cr((4.0 * s) as u8), c(C::selected));
            }
            p.rect_filled(Rect::from_center_size(Pos2::new(row.left() + 6.0 * s, row.center().y), Vec2::splat(6.0 * s)), draw::cr((2.0 * s) as u8), fade(m.pal[C::text_tertiary], alpha * a));
            match m.words {
                Some(words) if i < 4 => {
                    text(ui, p, Pos2::new(row.left() + 13.0 * s, row.center().y), Align2::LEFT_CENTER, words[i], 8.5 * s, W::Regular, fade(m.pal[if i == 1 { C::text } else { C::text_secondary }], alpha * a), Some(w - 16.0 * s));
                }
                _ => pill(row.left() + 13.0 * s, row.center().y - 2.0 * s, (w - 20.0 * s) * if i % 2 == 0 { 0.8 } else { 0.6 }, 4.0 * s, fade(m.pal[if i == 1 { C::text_secondary } else { C::text_faint }], alpha * a)),
            }
            moon(Pos2::new(row.right() - 6.0 * s, row.center().y), asleep);
            y += 16.0 * s;
        }
        // The chats folder, under the tabs.
        if m.chats > 0.01 {
            let a = alpha * m.chats;
            y += 4.0 * s;
            draw::icon(ui, "message-square", Pos2::new(x + 6.0 * s, y + 6.0 * s), 8.0 * s, fade(m.pal[C::text_secondary], a));
            pill(x + 13.0 * s, y + 4.0 * s, w * 0.4, 4.0 * s, fade(m.pal[C::text_tertiary], a));
            for i in 0..2 {
                let yy = y + (16.0 + i as f32 * 12.0) * s;
                p.circle_filled(Pos2::new(x + 13.0 * s, yy + 2.0 * s), 2.0 * s, fade(m.pal[C::info], a));
                pill(x + 18.0 * s, yy, w * 0.5, 4.0 * s, fade(m.pal[C::text_faint], a));
            }
        }
        card = Rect::from_min_max(Pos2::new(r.left() + sw, r.top() + g), r.max - Vec2::splat(g));
    } else {
        // The strip along the top: the address with the tabs in compact, the tabs alone when docked.
        let mut x = r.left() + g * 1.5;
        let y = r.top() + 5.0 * s;
        if m.place == "compact" {
            field(x, y, r.width() * 0.32);
            x += r.width() * 0.32 + g;
        }
        if m.chats > 0.01 {
            draw::icon(ui, "message-square", Pos2::new(x + 6.0 * s, y + 7.0 * s), 8.0 * s, fade(m.pal[C::text_secondary], alpha * m.chats));
            x += 16.0 * s * m.chats;
        }
        for i in 0..4 {
            let tw = r.width() * if m.place == "compact" { 0.11 } else { 0.15 };
            let tr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(tw, 14.0 * s));
            let asleep = if i >= 2 { m.sleep } else { 0.0 };
            let a = 1.0 - 0.55 * asleep;
            if i == 0 {
                p.rect_filled(tr, draw::cr((5.0 * s) as u8), c(C::selected));
            }
            match m.words {
                Some(words) => {
                    text(ui, p, Pos2::new(tr.left() + 5.0 * s, tr.center().y), Align2::LEFT_CENTER, words[i], 8.0 * s, W::Regular, fade(m.pal[if i == 0 { C::text } else { C::text_secondary }], alpha * a), Some(tw - 8.0 * s));
                }
                None => pill(tr.left() + 5.0 * s, tr.center().y - 2.0 * s, tw * 0.6, 4.0 * s, fade(m.pal[if i == 0 { C::text_secondary } else { C::text_faint }], alpha * a)),
            }
            moon(Pos2::new(tr.right() - 5.0 * s, tr.center().y), asleep);
            x += tw + 4.0 * s;
        }
        card = Rect::from_min_max(Pos2::new(r.left() + g, r.top() + 24.0 * s), r.max - Vec2::splat(g));
    }
    p.rect_filled(card, draw::cr((7.0 * s) as u8), c(C::page));
    p.rect_stroke(card, draw::cr((7.0 * s) as u8), Stroke::new(1.0, c(C::line)), StrokeKind::Inside);
    let inner = card.shrink(9.0 * s);
    let mut y = inner.top();
    if m.place == "docked" || (m.place == "sidebar" && !m.url_side) {
        field(inner.left(), y, inner.width() * 0.62);
        y += 20.0 * s;
    }
    // The bookmarks bar slides the page down as it comes in.
    if m.bar > 0.01 {
        for i in 0..4 {
            let bx = inner.left() + i as f32 * inner.width() * 0.2;
            draw::icon(ui, "star", Pos2::new(bx + 3.0 * s, y + 3.0 * s), 6.0 * s, fade(m.pal[C::text_tertiary], alpha * m.bar));
            pill(bx + 8.0 * s, y + 1.0 * s, inner.width() * 0.11, 4.0 * s, fade(m.pal[C::text_faint], alpha * m.bar));
        }
        y += 13.0 * s * m.bar;
    }
    // The page: a headline and lines on the left, an ad on the right and a banner under.
    let col = inner.width() * 0.66;
    pill(inner.left(), y + 2.0 * s, col * 0.7, 7.0 * s, c(C::text_tertiary));
    for i in 0..4 {
        pill(inner.left(), y + (16.0 + i as f32 * 9.0) * s, col * if i == 3 { 0.6 } else { 0.95 }, 4.0 * s, c(C::text_faint));
    }
    let side = Rect::from_min_max(Pos2::new(inner.left() + col + 8.0 * s, y), Pos2::new(inner.right(), (y + 52.0 * s).min(inner.bottom())));
    let banner = Rect::from_min_max(Pos2::new(inner.left(), (y + 58.0 * s).min(inner.bottom() - 12.0 * s)), Pos2::new(inner.left() + col, (y + 74.0 * s).min(inner.bottom())));
    // More of the article under it.
    for i in 0..3 {
        let ly = banner.bottom() + (10.0 + i as f32 * 9.0) * s;
        if ly + 4.0 * s < inner.bottom() {
            pill(inner.left(), ly, col * if i == 2 { 0.5 } else { 0.95 }, 4.0 * s, c(C::text_faint));
        }
    }
    if !m.ads {
        p.rect_filled(side, draw::cr((4.0 * s) as u8), c(C::chip));
        p.rect_filled(banner, draw::cr((4.0 * s) as u8), c(C::chip));
        return;
    }
    for (i, ad) in [side, banner].into_iter().enumerate() {
        if ad.height() < 4.0 * s {
            continue;
        }
        let shown = 1.0 - m.blocked;
        if shown > 0.01 {
            p.rect_filled(ad, draw::cr((4.0 * s) as u8), fade(m.pal[C::waiting], alpha * 0.85 * shown));
            text(ui, p, ad.center(), Align2::CENTER_CENTER, "AD", 8.0 * s, W::Semi, fade(m.pal[C::on_ink], alpha * shown), None);
        }
        if m.blocked > 0.01 {
            p.rect_stroke(ad, draw::cr((4.0 * s) as u8), Stroke::new(1.0, fade(m.pal[C::line_strong], alpha * m.blocked)), StrokeKind::Inside);
            if i == 0 {
                draw::icon(ui, "shield-check", ad.center(), 12.0 * s, fade(m.pal[C::done], alpha * m.blocked));
            }
        }
    }
}

/// A choice on a card: the drawing, a title and a line under it; picked, it fills and ticks.
fn choice(app: &mut App, ui: &Ui, o: &Onboarding, r: Rect, key: &str, on: bool, title: &str, detail: &str, alpha: f32, illo: &dyn Fn(&Painter, Rect)) -> bool {
    let (res, h) = app.hot(ui, r, key, Sense::click());
    let press = app.a.to(&format!("{key}_p"), if res.is_pointer_button_down_on() { 0.985 } else { 1.0 }, 120.0, OUT);
    let k = app.a.to(&format!("{key}_on"), if on { 1.0 } else { 0.0 }, motion::MEDIUM, OUT);
    let r = draw::scale(r, press);
    let p = ui.painter();
    p.rect_filled(r, draw::cr(14), fade(lerp_color(lerp_color(o.pal[C::elevated], o.pal[C::selected], h), TILE_ON, k), alpha));
    let pic = Rect::from_min_size(r.min + Vec2::splat(12.0), Vec2::new(r.width() - 24.0, r.height() - 24.0 - 44.0));
    illo(p, pic);
    if k > 0.01 {
        p.rect_stroke(pic.expand(2.0), draw::cr(12), Stroke::new(1.5, fade(o.pal[C::text], alpha * k)), StrokeKind::Outside);
    }
    let ty = pic.bottom() + 14.0;
    text(ui, p, Pos2::new(r.left() + 14.0, ty + 7.0), Align2::LEFT_CENTER, title, 13.0, W::Medium, fade(o.pal[C::text], alpha), Some(r.width() - 48.0));
    text(ui, p, Pos2::new(r.left() + 14.0, ty + 25.0), Align2::LEFT_CENTER, detail, 11.5, W::Regular, fade(o.pal[C::text_tertiary], alpha), Some(r.width() - 28.0));
    // The tick, at the title's right.
    let tick = Pos2::new(r.right() - 22.0, ty + 7.0);
    p.circle_filled(tick, 8.0, fade(o.pal[C::text], alpha * k));
    p.circle_stroke(tick, 8.0, Stroke::new(1.0, fade(o.pal[C::line_strong], alpha * (1.0 - k))));
    if k > 0.01 {
        draw::icon(ui, "check", tick, 11.0, fade(o.pal[C::on_ink], alpha * k));
    }
    res.clicked()
}

/// Cards side by side across the page, `h` high, from `y`.
fn cards(body: Rect, y: f32, n: usize, h: f32) -> Vec<Rect> {
    let x = body.left() + 72.0;
    let w = (body.width() - 144.0 - 12.0 * (n as f32 - 1.0)) / n as f32;
    (0..n).map(|i| Rect::from_min_size(Pos2::new(x + i as f32 * (w + 12.0), y), Vec2::new(w, h))).collect()
}

/// 01 Language: the interface in English or Portuguese, each card written in its own.
fn language(app: &mut App, ui: &Ui, o: &Onboarding, body: Rect, alpha: f32) {
    let y = heading(ui, o, Pos2::new(body.left() + 72.0, body.top() + 22.0), "Choose your language", Some("Websites keep their own language."), alpha);
    let langs = [
        ("en", "English", "The interface in English", ["New tab", "Bookmarks", "History", "Settings"]),
        ("pt", "Português", "A interface em português", ["Nova aba", "Favoritos", "Histórico", "Configurações"]),
    ];
    let place = app.placement().to_string();
    for (r, (id, name, detail, words)) in cards(body, y, 2, 270.0).into_iter().zip(langs) {
        let on = app.opt("language") == id;
        let m = Mock { words: Some(words), ..Mock::of(&o.pal, &place, true) };
        // Each card speaks its own language, whatever the interface's: its lines stay as they are written.
        let was = crate::l10n::is_pt();
        crate::l10n::set(id);
        let clicked = choice(app, ui, o, r, &format!("onb_lang:{id}"), on, name, detail, alpha, &|p, pic| mock(ui, p, pic, &m, alpha));
        crate::l10n::set(if was { "pt" } else { "en" });
        if clicked && !on {
            app.push(Act::Set("language", id.into()));
        }
    }
}

/// 02 Theme: dark, light or following Windows, each drawn in it; the tints under.
fn theme(app: &mut App, ui: &Ui, o: &Onboarding, body: Rect, alpha: f32) {
    let y = heading(ui, o, Pos2::new(body.left() + 72.0, body.top() + 22.0), "Pick a theme", Some("Change it any time in Settings › Appearance."), alpha);
    let tint = app.opt("tint").to_string();
    let (dark, light) = (Palette::build(false, &tint, None), Palette::build(true, &tint, None));
    let (place, side) = look(app);
    let opts = [("dark", "Dark", "Easy on the eyes at night"), ("light", "Light", "Bright and clear by day"), ("system", "System", "Follows Windows")];
    for (r, (id, name, detail)) in cards(body, y, 3, 222.0).into_iter().zip(opts) {
        let on = app.opt("theme") == id;
        let (md, ml) = (Mock::of(&dark, &place, side), Mock::of(&light, &place, side));
        let clicked = choice(app, ui, o, r, &format!("onb_theme:{id}"), on, name, detail, alpha, &|p, pic| match id {
            "dark" => mock(ui, p, pic, &md, alpha),
            "light" => mock(ui, p, pic, &ml, alpha),
            // Half and half, split down a slant.
            _ => {
                let mid = pic.center().x;
                mock(ui, &p.with_clip_rect(Rect::from_min_max(pic.min, Pos2::new(mid, pic.bottom()))), pic, &md, alpha);
                mock(ui, &p.with_clip_rect(Rect::from_min_max(Pos2::new(mid, pic.top()), pic.max)), pic, &ml, alpha);
            }
        });
        if clicked && !on {
            app.push(Act::Set("theme", id.into()));
        }
    }
    let ty = y + 222.0 + 26.0;
    text(ui, ui.painter(), Pos2::new(body.left() + 72.0, ty), Align2::LEFT_CENTER, "Tint", 13.0, W::Medium, fade(o.pal[C::text], alpha), None);
    crate::settings::tint_swatches(app, ui, Pos2::new(body.right() - 72.0, ty));
}

/// 03 Layout: the tabs down the side, along the top, or sharing one bar with the address.
fn layout(app: &mut App, ui: &Ui, o: &Onboarding, body: Rect, alpha: f32) {
    let y = heading(ui, o, Pos2::new(body.left() + 72.0, body.top() + 22.0), "Where your tabs live", Some("Down the side, or along the top."), alpha);
    let opts = [
        ("sidebar", "Sidebar", "Tabs and the address down the left."),
        ("docked", "Tabs on top", "A tab strip along the top."),
        ("compact", "Compact", "The address and tabs in one bar."),
    ];
    for (r, (id, name, detail)) in cards(body, y, 3, 222.0).into_iter().zip(opts) {
        let on = app.placement() == id;
        let m = Mock::of(&o.pal, id, id == "sidebar" && app.opt("sidebar_bar") != "page");
        if choice(app, ui, o, r, &format!("onb_layout:{id}"), on, name, detail, alpha, &|p, pic| mock(ui, p, pic, &m, alpha)) && !on {
            app.push(Act::Set("placement", id.into()));
        }
    }
}

/// 04 Address: with the tabs in the sidebar, or over the page as most browsers have it.
fn address(app: &mut App, ui: &Ui, o: &Onboarding, body: Rect, alpha: f32) {
    let y = heading(ui, o, Pos2::new(body.left() + 72.0, body.top() + 22.0), "Where the address goes", Some("In the sidebar with your tabs, or on top of the page."), alpha);
    let side = app.placement() == "sidebar" && app.opt("sidebar_bar") != "page";
    // On top keeps tabs along the top if they're there; in the sidebar needs the sidebar.
    let top_place = if app.placement() == "sidebar" { "sidebar" } else { app.placement() }.to_string();
    let opts = [("side", "In sidebar", "Above your tabs, always in reach."), ("top", "On top of the page", "Over the page, as most browsers have it.")];
    for (r, (id, name, detail)) in cards(body, y, 2, 270.0).into_iter().zip(opts) {
        let on = (id == "side") == side;
        let m = if id == "side" { Mock::of(&o.pal, "sidebar", true) } else { Mock::of(&o.pal, &top_place, false) };
        if choice(app, ui, o, r, &format!("onb_addr:{id}"), on, name, detail, alpha, &|p, pic| mock(ui, p, pic, &m, alpha)) && !on {
            if id == "side" {
                app.push(Act::Set("placement", "sidebar".into()));
                app.push(Act::Set("sidebar_bar", "sidebar".into()));
            } else {
                app.push(Act::Set("sidebar_bar", "page".into()));
            }
        }
    }
}

/// 05 Import: the browsers on this PC, three to a row; a press ticks one.
fn browsers(app: &mut App, ui: &Ui, o: &mut Onboarding, body: Rect, alpha: f32) {
    let x = body.left() + 72.0;
    let y = heading(ui, o, Pos2::new(x, body.top() + 22.0), "Bring your browsing with you", None, alpha) + 2.0;
    if o.sources.is_empty() {
        draw::para(ui, ui.painter(), Pos2::new(x, y), "No other browser found on this PC. You can import later from Settings.", 14.0, fade(o.pal[C::text_secondary], alpha), 540.0);
        return;
    }
    let per_row = 3.0;
    let width = body.width() - 144.0;
    let tile_w = (width - 8.0 * (per_row - 1.0)) / per_row;
    let sources: Vec<(&'static str, &'static str)> = o.sources.iter().map(|s| (s.id, s.name)).collect();
    for (i, (id, name)) in sources.into_iter().enumerate() {
        let (col, row) = ((i % 3) as f32, (i / 3) as f32);
        let r = Rect::from_min_size(Pos2::new(x + col * (tile_w + 8.0), y + row * 64.0), Vec2::new(tile_w, 56.0));
        let on = o.picked.contains(&id);
        let dim = o.started;
        let (res, h) = app.hot(ui, r, &format!("onb_tile:{id}"), if dim { Sense::hover() } else { Sense::click() });
        let press = app.a.to(&format!("onb_tile_p:{id}"), if res.is_pointer_button_down_on() && !dim { 0.98 } else { 1.0 }, 120.0, OUT);
        let a = alpha * if dim { 0.5 } else { 1.0 };
        let bg = if on { TILE_ON } else { lerp_color(o.pal[C::elevated], o.pal[C::selected], if dim { 0.0 } else { h }) };
        let r = draw::scale(r, press);
        ui.painter().rect_filled(r, draw::cr(14), fade(bg, a));
        logo(ui, o, id, name, Pos2::new(r.left() + 14.0 + 11.0, r.center().y), 22.0, false, a);
        let tx = r.left() + 14.0 + 22.0 + 12.0;
        text(ui, ui.painter(), Pos2::new(tx, r.center().y - 8.5), Align2::LEFT_CENTER, name, 13.0, W::Medium, fade(o.pal[C::text], a), None);
        let meta = if dim && on { "Importing now" } else { "History and bookmarks" };
        text(ui, ui.painter(), Pos2::new(tx, r.center().y + 9.0), Align2::LEFT_CENTER, meta, 11.5, W::Regular, fade(o.pal[C::text_tertiary], a), Some(r.right() - tx - 10.0));
        if res.clicked() && !dim {
            if on {
                o.picked.retain(|p| *p != id);
            } else {
                o.picked.push(id);
            }
        }
    }
}

/// The import running: a row a browser, with its progress and what came over.
fn importing(app: &mut App, ui: &Ui, o: &Onboarding, body: Rect, alpha: f32) {
    let x = body.left() + 72.0;
    let w = body.width() - 144.0;
    let mut y = heading(ui, o, Pos2::new(x, body.top() + 20.0), "Importing in the background", None, alpha) + 6.0;
    let now = app.a.now;
    let p = ui.painter();
    for (i, job) in o.jobs.iter().enumerate() {
        let row = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 72.0));
        logo(ui, o, job.id, job.name, Pos2::new(row.left() + 20.0, row.center().y), 40.0, true, alpha);
        let tx = row.left() + 40.0 + 14.0;
        let active = matches!(job.state, JobState::Active(_));
        // The name and the corner, the track while it works, the line under.
        let top = if active { row.center().y - 15.0 } else { row.center().y - 10.0 };
        text(ui, p, Pos2::new(tx, top), Align2::LEFT_CENTER, job.name, 14.0, W::Medium, fade(o.pal[C::text], alpha), None);
        let corner = Pos2::new(row.right(), top);
        match &job.state {
            JobState::Queued => {
                text(ui, p, corner, Align2::RIGHT_CENTER, "Queued", 12.0, W::Regular, fade(o.pal[C::text_muted], alpha), None);
            }
            JobState::Active(_) => {
                let pct = format!("{}%", (job_progress(&job.state, now) * 100.0).round() as i32);
                text(ui, p, corner, Align2::RIGHT_CENTER, &pct, 12.0, W::Regular, fade(o.pal[C::text_secondary], alpha), None);
            }
            JobState::Done(..) => {
                let lr = text(ui, p, corner, Align2::RIGHT_CENTER, "Done", 12.0, W::Regular, fade(o.pal[C::done], alpha), None);
                draw::icon(ui, "check", Pos2::new(lr.left() - 6.0 - 7.0, corner.y), 14.0, fade(o.pal[C::done], alpha));
            }
            JobState::Failed(_) => {
                text(ui, p, corner, Align2::RIGHT_CENTER, "Failed", 12.0, W::Regular, fade(o.pal[C::error], alpha), None);
            }
        }
        let mut line_y = top + 20.0;
        if active {
            let track = Rect::from_min_size(Pos2::new(tx, top + 15.0), Vec2::new(row.right() - tx, 3.0));
            p.rect_filled(track, draw::cr(2), fade(o.pal[C::active], alpha));
            p.rect_filled(Rect::from_min_size(track.min, Vec2::new(track.width() * job_progress(&job.state, now), 3.0)), draw::cr(2), fade(o.pal[C::ink], alpha));
            line_y = top + 30.0;
        }
        let detail = job_detail(&job.state);
        if !detail.is_empty() {
            text(ui, p, Pos2::new(tx, line_y), Align2::LEFT_CENTER, &detail, 12.0, W::Regular, fade(o.pal[C::text_tertiary], alpha), Some(row.right() - tx));
        }
        if i + 1 < o.jobs.len() {
            p.hline(row.x_range(), row.bottom(), egui::Stroke::new(1.0, fade(o.pal[C::line], alpha)));
        }
        y += 72.0;
    }
}

/// A job's line: what it's doing, what came over, or why it couldn't.
fn job_detail(s: &JobState) -> String {
    match s {
        JobState::Queued => String::new(),
        JobState::Active(_) => crate::l10n::t("Copying history and bookmarks").to_string(),
        JobState::Done(0, 0) => crate::l10n::t("Nothing new to bring over").to_string(),
        JobState::Done(pages, marks) => crate::l10n::f("{} pages of history · {} bookmarks", &[pages, marks]),
        JobState::Failed(e) => crate::l10n::f("Couldn't import: {}", &[e]),
    }
}

/// A switch (kit/toggle): 32 × 18, the accent when on, the knob sliding across.
fn toggle(app: &mut App, ui: &Ui, o: &Onboarding, r: Rect, key: &str, on: bool, alpha: f32) {
    let k = app.a.to(&format!("{key}_sw"), if on { 1.0 } else { 0.0 }, motion::MEDIUM, OUT);
    let p = ui.painter();
    p.rect_filled(r, draw::cr(9), fade(lerp_color(o.pal[C::active], o.pal[C::accent], k), alpha));
    let x = r.left() + 9.0 + k * (r.width() - 18.0);
    p.circle_filled(Pos2::new(x, r.center().y), 7.0, fade(lerp_color(o.pal[C::text_muted], o.pal[C::on_accent], k), alpha));
}

/// 06 Features: a few switches on the left, the browser on the right showing what each does as it turns on or off.
fn features(app: &mut App, ui: &Ui, o: &Onboarding, body: Rect, alpha: f32) {
    let x = body.left() + 72.0;
    let y = heading(ui, o, Pos2::new(x, body.top() + 22.0), "A few things worth turning on", Some("Each one is in Settings later."), alpha);
    let rows: [(&'static str, &str, &str, bool); 4] = [
        ("block_trackers", "Block ads and trackers", "Faster pages, less tracking.", app.flag("block_trackers")),
        ("bookmarks_bar", "Bookmarks bar", "Saved sites under the address.", app.opt("bookmarks_bar") != "never"),
        ("show_chats", "Chats folder", "AI conversations in the sidebar.", app.flag("show_chats")),
        ("memory_saver", "Memory saver", "Idle tabs free their memory.", app.flag("memory_saver")),
    ];
    let list_w = 330.0;
    for (i, (key, title, detail, on)) in rows.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(x, y + i as f32 * 62.0), Vec2::new(list_w, 56.0));
        let (res, h) = app.hot(ui, r, &format!("onb_feat:{key}"), Sense::click());
        let p = ui.painter();
        p.rect_filled(r, draw::cr(12), fade(lerp_color(o.pal[C::elevated], o.pal[C::selected], h), alpha));
        text(ui, p, Pos2::new(r.left() + 14.0, r.center().y - 9.0), Align2::LEFT_CENTER, title, 13.0, W::Medium, fade(o.pal[C::text], alpha), Some(list_w - 70.0));
        text(ui, p, Pos2::new(r.left() + 14.0, r.center().y + 9.0), Align2::LEFT_CENTER, detail, 11.5, W::Regular, fade(o.pal[C::text_tertiary], alpha), Some(list_w - 70.0));
        toggle(app, ui, o, Rect::from_min_size(Pos2::new(r.right() - 14.0 - 32.0, r.center().y - 9.0), Vec2::new(32.0, 18.0)), &format!("onb_feat:{key}"), *on, alpha);
        if res.clicked() {
            let v = match (*key, on) {
                ("bookmarks_bar", true) => "never",
                ("bookmarks_bar", false) => "always",
                (_, true) => "0",
                (_, false) => "1",
            };
            app.push(Act::Set(key, v.into()));
        }
    }
    // The browser, every part easing to its switch.
    let ease = |app: &mut App, k: &str, on: bool| app.a.to(&format!("onb_illo:{k}"), if on { 1.0 } else { 0.0 }, 420.0, Ease::OutCubic);
    let blocked = ease(app, "ads", rows[0].3);
    let bar = ease(app, "bar", rows[1].3);
    let chats = ease(app, "chats", rows[2].3);
    let sleep = ease(app, "sleep", rows[3].3);
    let pic = Rect::from_min_max(Pos2::new(x + list_w + 24.0, y), Pos2::new(body.right() - 72.0, y + 4.0 * 62.0 - 6.0));
    let (place, side) = look(app);
    let m = Mock { bar, chats, blocked, sleep, ads: true, ..Mock::of(&o.pal, &place, side) };
    mock(ui, ui.painter(), pic, &m, alpha);
}

/// Ready: the headline and a recap of what setup did on the left; the planet on the right.
fn ready(app: &mut App, ui: &Ui, o: &Onboarding, body: Rect, alpha: f32) {
    const W_: f32 = 392.0;
    let x = body.left() + 72.0;
    let done: Vec<&Job> = o.jobs.iter().filter(|j| matches!(j.state, JobState::Done(..))).collect();
    let rows = (done.len().max(1) + 2) as f32;
    let total = 50.0 + 30.0 + rows * 52.0;
    let mut y = body.center().y - total / 2.0;
    let p = ui.painter();
    text(ui, p, Pos2::new(x - 2.0, y + 25.0), Align2::LEFT_CENTER, "You're all set.", 48.0, W::Semi, fade(o.pal[C::text], alpha), None);
    y += 50.0 + 30.0;
    let row = |ui: &Ui, y: f32, lead: &dyn Fn(Pos2), title: &str, detail: &str| {
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(W_, 52.0));
        lead(Pos2::new(r.left() + 14.0, r.center().y));
        let tx = r.left() + 28.0 + 12.0;
        text(ui, ui.painter(), Pos2::new(tx, r.center().y - 8.0), Align2::LEFT_CENTER, title, 13.0, W::Medium, fade(o.pal[C::text], alpha), Some(r.right() - tx));
        text(ui, ui.painter(), Pos2::new(tx, r.center().y + 9.0), Align2::LEFT_CENTER, detail, 12.0, W::Regular, fade(o.pal[C::text_tertiary], alpha), Some(r.right() - tx));
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, fade(o.pal[C::line_subtle], alpha)));
    };
    let glyph = |c: Pos2, name: &str| {
        let r = Rect::from_center_size(c, Vec2::splat(28.0));
        ui.painter().rect_filled(r, draw::cr(8), fade(o.pal[C::group], alpha));
        draw::icon(ui, name, c, 14.0, fade(o.pal[C::text_secondary], alpha));
    };
    // The look picked: the theme and where the tabs are.
    let t = crate::l10n::t;
    let theme = t(match app.opt("theme") { "light" => "Light", "system" => "System", _ => "Dark" });
    let place = t(match app.placement() { "docked" => "Tabs on top", "compact" => "Compact", _ => "Sidebar" });
    row(ui, y, &|c| glyph(c, "palette"), &format!("{theme} · {place}"), "Change it any time in Settings › Appearance.");
    y += 52.0;
    let lang = if app.opt("language") == "pt" { "Português" } else { "English" };
    row(ui, y, &|c| glyph(c, "globe"), lang, "Websites keep their own language.");
    y += 52.0;
    if done.is_empty() {
        row(ui, y, &|c| glyph(c, "download"), "Nothing imported", "Settings › General imports from another browser any time");
    }
    for job in done {
        row(ui, y, &|c| logo(ui, o, job.id, job.name, c, 28.0, true, alpha), job.name, &job_detail(&job.state));
        y += 52.0;
    }
}
