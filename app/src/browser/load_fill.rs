//! The address pill filling with dots while its page loads: a halftone that
//! sweeps in from the left, fills the pill as the page arrives, holds a
//! moment and dissolves, dot by dot.
//!
//! CEF tells the browser only that a page is loading, not how far along it
//! is, so the fill goes on time: fast at first, then ever slower towards
//! `WAITING`, and across the rest once the page is in.

use std::time::{Duration, Instant};

use gpui::{canvas, div, point, prelude::*, px, relative, size, AnyElement, Bounds, Hsla, Window};

use super::BrowserWindow;
use crate::style::colors;

/// How far the fill gets while the page is still loading, and how quickly.
const WAITING: f32 = 0.9;
const WAITING_PACE: f32 = 0.35;
/// The page is in: the fill runs the rest of the way, stays, and fades.
const FINISH: Duration = Duration::from_millis(200);
const HOLD: Duration = Duration::from_millis(300);
const FADE: Duration = Duration::from_millis(150);
/// The dots: one point each, on a grid this many points apart, about half
/// of them lit.
const PITCH: f32 = 3.;
/// How far in from the pill's edge the dots stay, clear of its corners.
const INSET: f32 = 3.;
const DOT_ALPHA: f32 = 0.32;

/// A fill under way, for one tab's load.
pub(super) struct LoadFill {
    tab: u64,
    started: Instant,
    /// When the page was in, and how far the fill had got by then.
    finished: Option<(Instant, f32)>,
}

impl LoadFill {
    /// How much of the pill is filled, from 0 to 1, and how much of it has
    /// dissolved, from 0 to 1; `None` once it has gone.
    fn at(&self, now: Instant) -> Option<(f32, f32)> {
        let Some((since, from)) = self.finished else {
            return Some((loading_progress(now - self.started), 0.));
        };
        let after = now.saturating_duration_since(since);
        if after >= FINISH + HOLD + FADE {
            return None;
        }
        let run = (after.as_secs_f32() / FINISH.as_secs_f32()).min(1.);
        let progress = from + (1. - from) * (1. - (1. - run).powi(3));
        let fading = after.saturating_sub(FINISH + HOLD).as_secs_f32() / FADE.as_secs_f32();
        Some((progress, fading.min(1.)))
    }
}

/// How far the fill gets in `elapsed` of loading.
fn loading_progress(elapsed: Duration) -> f32 {
    WAITING * (1. - (-elapsed.as_secs_f32() / WAITING_PACE).exp())
}

/// Whether the dot at column `x`, row `y` of the grid is lit, and how far
/// into the dissolve it stays: the same for every frame, so the pattern
/// holds still while the fill grows over it, and its dots go one by one.
fn dot(x: u32, y: u32) -> Option<f32> {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 1 == 0).then(|| ((h >> 8) & 0xff) as f32 / 256.)
}

impl BrowserWindow {
    /// Starts, finishes and forgets the active tab's fill. Runs on every
    /// render, and asks for the next frame while one shows.
    pub(super) fn sync_load_fill(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) {
        let now = Instant::now();
        let active = self.active;
        let loading = self
            .active_webview()
            .is_some_and(|page| page.read(cx).is_loading());
        let mut loaded = None;
        let fill = &mut self.load_fill;
        match (active, loading) {
            (Some(tab), true) => {
                let same = fill
                    .as_ref()
                    .is_some_and(|fill| fill.tab == tab && fill.finished.is_none());
                if !same {
                    *fill = Some(LoadFill {
                        tab,
                        started: now,
                        finished: None,
                    });
                }
            }
            _ => {
                if let Some(under_way) = fill.as_mut().filter(|fill| fill.finished.is_none()) {
                    // Another tab came to the front: its page is not this
                    // load's, and the fill just goes.
                    if active != Some(under_way.tab) {
                        *fill = None;
                    } else {
                        let reached = loading_progress(now - under_way.started);
                        under_way.finished = Some((now, reached));
                        loaded = Some(under_way.tab);
                    }
                }
            }
        }
        if fill.as_ref().is_some_and(|fill| fill.at(now).is_none()) {
            *fill = None;
        }
        if fill.is_some() {
            window.request_animation_frame();
        }
        // The page is in: a picture of it, for the next launch.
        if let Some(tab) = loaded {
            self.snapshot_soon(tab, cx);
        }
    }

    /// The dots for the address pill, laid over it under its text.
    pub(super) fn render_load_fill(&self) -> Option<AnyElement> {
        let fill = self.load_fill.as_ref()?;
        if Some(fill.tab) != self.active {
            return None;
        }
        let (progress, dissolved) = fill.at(Instant::now())?;
        let color: Hsla = gpui::rgba(colors().text).into();
        let ink = color.opacity(DOT_ALPHA);
        Some(
            div()
                .absolute()
                .top(px(INSET))
                .bottom(px(INSET))
                .left(px(INSET))
                .right(px(INSET))
                .overflow_hidden()
                .rounded(px(7.))
                .child(
                    div().h_full().w(relative(progress)).child(
                        canvas(
                            |_, _, _| (),
                            move |bounds: Bounds<gpui::Pixels>, _, window, _| {
                                let columns = (f32::from(bounds.size.width) / PITCH) as u32;
                                let rows = (f32::from(bounds.size.height) / PITCH) as u32;
                                for y in 0..=rows {
                                    for x in 0..=columns {
                                        if dot(x, y).is_some_and(|lasts| lasts >= dissolved) {
                                            let at = bounds.origin
                                                + point(
                                                    px(x as f32 * PITCH + 1.),
                                                    px(y as f32 * PITCH + 1.),
                                                );
                                            let one = Bounds::new(at, size(px(1.), px(1.)));
                                            window.paint_quad(gpui::fill(one, ink));
                                        }
                                    }
                                }
                            },
                        )
                        .size_full(),
                    ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fill_slows_towards_where_it_waits() {
        let at = |ms| loading_progress(Duration::from_millis(ms));
        assert!(at(0) < 0.01);
        assert!(at(300) > 0.4);
        assert!(at(300) - at(0) > at(3000) - at(300) - 0.2);
        assert!(at(10_000) <= WAITING && at(10_000) > WAITING - 0.01);
    }

    #[test]
    fn a_finished_fill_runs_full_holds_and_goes() {
        let start = Instant::now();
        let fill = LoadFill {
            tab: 1,
            started: start,
            finished: Some((start, 0.5)),
        };
        assert_eq!(fill.at(start), Some((0.5, 0.)));
        let (full, dissolved) = fill.at(start + FINISH + HOLD / 2).unwrap();
        assert!((full - 1.).abs() < 1e-6 && dissolved == 0.);
        let (_, dissolving) = fill.at(start + FINISH + HOLD + FADE / 2).unwrap();
        assert!(dissolving > 0. && dissolving < 1.);
        assert_eq!(fill.at(start + FINISH + HOLD + FADE), None);
    }

    #[test]
    fn about_half_the_dots_are_lit_and_they_go_a_few_at_a_time() {
        let cells: Vec<_> = (0..60)
            .flat_map(|x| (0..10).map(move |y| dot(x, y)))
            .collect();
        let lit = cells.iter().flatten().count();
        assert!((200..400).contains(&lit), "{lit}");
        // Halfway through the dissolve, about half of them are left.
        let left = cells
            .iter()
            .flatten()
            .filter(|&&lasts| lasts >= 0.5)
            .count();
        assert!(left > lit / 3 && left < lit * 2 / 3, "{left} of {lit}");
    }
}
