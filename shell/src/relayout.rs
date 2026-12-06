//! A layout change (features/launch.luau `Launch.relayout`): the chrome fades out (200 ms), the window's frame moves to
//! the new layout with the chrome veiled (420 ms), then the new chrome comes back in by where each part sits: down the
//! sidebar row by row (the pins along their row too, the foot after the last row), along the strip tab by tab, then
//! the bars. The page card never fades. Between docked and compact the strip's space button stays.
//! shortcut: no blur on the parts as they come in (egui has none), opacity alone.
use crate::anim::{EXIT, MOVE, OUT};
use crate::App;
use eframe::egui::{epaint::shape_transform::adjust_colors, layers::ShapeIdx, Color32, Rect, Shape, Ui};

const OUT_MS: f32 = 200.0;
const MOVE_MS: f32 = 420.0;
const LEAD: f32 = 100.0;
const SIDE_AT: f32 = 140.0;
const SIDE_IN: f32 = 640.0;
const SIDE_PITCH: f32 = 32.0;
const SIDE_STAGGER: f32 = 56.0;
const SIDE_STEPS: f32 = 64.0;
const SIDE_TOP: f32 = 36.0;
const PIN_PITCH: f32 = 60.0;
const PIN_STAGGER: f32 = 34.0;
const STRIP_AT: f32 = 120.0;
const STRIP_IN: f32 = 660.0;
const STRIP_PITCH: f32 = 110.0;
const STRIP_STAGGER: f32 = 64.0;
const STRIP_STEPS: f32 = 40.0;
const STRIP_LEFT: f32 = 60.0;
const BAR_AT: f32 = 300.0;
const BAR_IN: f32 = 640.0;

/// What a run of shapes is, from where it starts in the layer until the next mark.
#[derive(Clone, Copy)]
pub enum Part {
    /// Not chrome: the card, the page, the window's buttons.
    None,
    /// A sidebar row at `y` (a pin also at `pin` along its row).
    Side { y: f32, pin: Option<f32> },
    /// The sidebar's foot: the step after its last row.
    Foot,
    /// A strip part at `x`.
    Strip { x: f32 },
    /// The strip's space button, which stays between strip layouts.
    Space { x: f32 },
    /// The address bar and the bookmarks bar.
    Bar,
}

#[derive(Default)]
pub struct Relayout {
    at: Option<f64>,
    queue: Vec<(&'static str, String)>,
    keep: bool,
    from: Option<Rect>,
    card: Option<Rect>,
    /// (first shape, delay and length in ms; None: never fades).
    marks: Vec<(usize, Option<(f32, f32)>)>,
    last_side: f32,
    side: bool,
}

enum Phase {
    Idle,
    Out(f32),
    Move(f32),
    In(f32),
}

fn phase(r: &Relayout, now: f64) -> Phase {
    let Some(at) = r.at else { return Phase::Idle };
    let ms = ((now - at) * 1000.0) as f32;
    if ms < OUT_MS {
        Phase::Out(ms / OUT_MS)
    } else if ms < OUT_MS + MOVE_MS {
        Phase::Move((ms - OUT_MS) / MOVE_MS)
    } else {
        Phase::In(ms - OUT_MS - MOVE_MS)
    }
}

fn strip_layout(p: &str) -> bool { p == "compact" || p == "docked" }

/// A setting that changes the layout: queued until the chrome has faded, joined to a change under way.
pub fn change(app: &mut App, k: &'static str, v: String) {
    let now = app.a.now;
    match phase(&app.relayout, now) {
        Phase::Out(_) => app.relayout.queue.push((k, v)),
        Phase::Move(_) => {
            // The frame turns toward the newer choice from where it is.
            apply(app, vec![(k, v)]);
            app.relayout.at = Some(now - OUT_MS as f64 / 1000.0);
        }
        _ => {
            let to = if k == "placement" { v.as_str() } else { app.placement() };
            app.relayout.keep = strip_layout(app.placement()) && strip_layout(to);
            app.relayout.at = Some(now);
            app.relayout.queue = vec![(k, v)];
        }
    }
}

fn apply(app: &mut App, changes: Vec<(&'static str, String)>) {
    for (k, v) in changes {
        app.set.insert(k, v);
    }
    crate::store::save_settings(app.set.iter());
    app.relayout.from = app.relayout.card;
}

/// The frame's start: the queued change applies once the chrome has faded.
pub fn begin(app: &mut App, ui: &Ui) {
    app.relayout.marks.clear();
    app.relayout.last_side = 0.0;
    app.relayout.side = !strip_layout(app.placement());
    if let Phase::Idle = phase(&app.relayout, app.a.now) {
        return;
    }
    app.a.busy = true;
    if !app.relayout.queue.is_empty() && !matches!(phase(&app.relayout, app.a.now), Phase::Out(_)) {
        let q = std::mem::take(&mut app.relayout.queue);
        apply(app, q);
        app.relayout.side = !strip_layout(app.placement());
    }
    mark(app, ui, Part::None);
}

/// The page card's rect: through the move, eased from where it was to the new layout's.
pub fn card(app: &mut App, target: Rect) -> Rect {
    let r = match (phase(&app.relayout, app.a.now), app.relayout.from) {
        (Phase::Move(k), Some(from)) => {
            let t = MOVE.at(k, MOVE_MS / 1000.0);
            Rect::from_min_max(from.min.lerp(target.min, t), from.max.lerp(target.max, t))
        }
        _ => target,
    };
    app.relayout.card = Some(r);
    r
}

fn at(ms: f32) -> f32 { (ms - LEAD).max(0.0) }
fn step(along: f32, pitch: f32, steps: f32) -> f32 { (along.max(0.0) / pitch).floor().min(steps - 1.0) }

/// The shapes drawn from here on are `part`, until the next mark.
pub fn mark(app: &mut App, ui: &Ui, part: Part) {
    if app.relayout.at.is_none() {
        return;
    }
    let r = &mut app.relayout;
    let timing = match part {
        Part::None => None,
        Part::Side { y, pin } => {
            let t = at(SIDE_AT) + step(y - SIDE_TOP, SIDE_PITCH, SIDE_STEPS) * SIDE_STAGGER
                + pin.map_or(0.0, |x| step(x - 10.0, PIN_PITCH, 4.0) * PIN_STAGGER);
            r.last_side = r.last_side.max(t);
            Some((t, SIDE_IN * 0.8))
        }
        Part::Foot => Some((r.last_side + SIDE_STAGGER, SIDE_IN * 0.8)),
        Part::Space { .. } if r.keep => None,
        Part::Strip { x } | Part::Space { x } => {
            Some((at(STRIP_AT) + step(x - STRIP_LEFT, STRIP_PITCH, STRIP_STEPS) * STRIP_STAGGER, STRIP_IN * 0.8))
        }
        Part::Bar => Some((at(if r.side { SIDE_AT } else { BAR_AT }), BAR_IN * 0.8)),
    };
    let idx = ui.ctx().graphics(|g| g.get(ui.layer_id()).map_or(0, |l| l.next_idx().0));
    r.marks.push((idx, timing));
}

fn fade(s: &mut Shape, a: f32) {
    match s {
        Shape::Text(t) => t.opacity_factor *= a,
        Shape::Vec(v) => v.iter_mut().for_each(|s| fade(s, a)),
        _ => adjust_colors(s, move |c| {
            if *c != Color32::PLACEHOLDER {
                *c = c.gamma_multiply(a);
            }
        }),
    }
}

/// The frame's end: every marked run takes its part's opacity.
pub fn finish(app: &mut App, ui: &Ui) {
    let ph = phase(&app.relayout, app.a.now);
    if let Phase::Idle = ph {
        return;
    }
    let alpha = |t: Option<(f32, f32)>| -> f32 {
        let Some((delay, len)) = t else { return 1.0 };
        match ph {
            Phase::Idle => 1.0,
            Phase::Out(k) => 1.0 - EXIT.at(k, OUT_MS / 1000.0),
            Phase::Move(_) => 0.0,
            Phase::In(ms) => OUT.at((ms - delay) / len, len / 1000.0),
        }
    };
    let marks = std::mem::take(&mut app.relayout.marks);
    let mut all_in = matches!(ph, Phase::In(_));
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(ui.layer_id());
        let end = list.next_idx().0;
        for (i, &(start, t)) in marks.iter().enumerate() {
            let a = alpha(t);
            if a >= 1.0 {
                continue;
            }
            all_in = false;
            let stop = marks.get(i + 1).map_or(end, |m| m.0);
            for idx in start..stop {
                list.mutate_shape(ShapeIdx(idx), |cs| fade(&mut cs.shape, a));
            }
        }
    });
    if all_in {
        app.relayout.at = None;
        app.relayout.from = None;
    }
}

#[test]
fn the_cascade_goes_down_the_sidebar_and_along_the_strip() {
    // A lower row and a farther tab come in later; the header's band and the strip's first tab at once.
    assert_eq!(at(SIDE_AT) + step(20.0 - SIDE_TOP, SIDE_PITCH, SIDE_STEPS) * SIDE_STAGGER, 40.0);
    assert!(step(300.0 - SIDE_TOP, SIDE_PITCH, SIDE_STEPS) > step(100.0 - SIDE_TOP, SIDE_PITCH, SIDE_STEPS));
    assert_eq!(step(5000.0, STRIP_PITCH, STRIP_STEPS), STRIP_STEPS - 1.0);
    let mut r = Relayout::default();
    r.at = Some(1.0);
    assert!(matches!(phase(&r, 1.1), Phase::Out(_)));
    assert!(matches!(phase(&r, 1.3), Phase::Move(_)));
    assert!(matches!(phase(&r, 1.7), Phase::In(_)));
}
