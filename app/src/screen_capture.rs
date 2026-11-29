//! What the system has to offer for sharing: screens, windows and small
//! pictures of them. What this reports is shown in the picker, and the id of
//! what was picked goes to Chromium, which does the capturing itself.
//!
//! shortcut: Windows lists no sources yet, so the picker offers nothing; the
//! listing and thumbnails need EnumWindows and Windows.Graphics.Capture.
#![allow(dead_code)]

/// Windows smaller than this are palettes and helpers, not something to share.
const MIN_WINDOW_WIDTH: f64 = 120.;
const MIN_WINDOW_HEIGHT: f64 = 80.;
/// Below this an untitled window is more likely a helper than an app's main
/// window. macOS lists plenty of those.
const MIN_UNTITLED_WIDTH: f64 = 320.;
const MIN_UNTITLED_HEIGHT: f64 = 240.;
/// How big a thumbnail is, at most.
pub const THUMBNAIL_WIDTH: u32 = 320;
pub const THUMBNAIL_HEIGHT: u32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    /// A `CGDirectDisplayID`.
    Screen(u32),
    /// A `CGWindowID`.
    Window(u32),
}

impl SourceKind {
    /// The source in the form Chromium's `DesktopMediaID::Parse` reads, which
    /// is what `chromeMediaSourceId` is handed to.
    pub fn media_id(self) -> String {
        match self {
            Self::Screen(id) => format!("screen:{id}:0"),
            Self::Window(id) => format!("window:{id}:0"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub kind: SourceKind,
    pub name: String,
}

/// A window as macOS lists it.
#[derive(Clone, Debug, Default)]
pub struct ListedWindow {
    pub id: u32,
    pub owner: String,
    pub title: String,
    pub layer: i64,
    pub alpha: f64,
    pub width: f64,
    pub height: f64,
}

/// A small picture in the pixel order gpui draws: BGRA, row by row.
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Picks out what a person would call a window. Layer 0 is where ordinary
/// windows live: the menu bar, the Dock and Orbit's own panels are above it.
pub fn shareable_windows(windows: Vec<ListedWindow>) -> Vec<Source> {
    windows
        .into_iter()
        .filter(|window| {
            let big_enough = if window.title.is_empty() {
                window.width >= MIN_UNTITLED_WIDTH && window.height >= MIN_UNTITLED_HEIGHT
            } else {
                window.width >= MIN_WINDOW_WIDTH && window.height >= MIN_WINDOW_HEIGHT
            };
            window.layer == 0 && window.alpha > 0. && !window.owner.is_empty() && big_enough
        })
        .map(|window| Source {
            kind: SourceKind::Window(window.id),
            name: if window.title.is_empty() {
                window.owner
            } else {
                format!("{}: {}", window.owner, window.title)
            },
        })
        .collect()
}

/// The size to draw a `width` by `height` picture at, keeping its shape.
pub fn thumbnail_size(width: u32, height: u32) -> Option<(u32, u32)> {
    if width == 0 || height == 0 {
        return None;
    }
    let scale = (f64::from(THUMBNAIL_WIDTH) / f64::from(width))
        .min(f64::from(THUMBNAIL_HEIGHT) / f64::from(height))
        .min(1.);
    let fitted = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    Some((fitted(width), fitted(height)))
}

pub use other::{has_access, request_access, sources, thumbnail};

mod other {
    use super::{Source, SourceKind, Thumbnail};

    pub fn has_access() -> bool {
        true
    }
    pub fn request_access() {}
    pub fn sources() -> Vec<Source> {
        Vec::new()
    }
    pub fn thumbnail(_kind: SourceKind) -> Option<Thumbnail> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(title: &str, width: f64, height: f64) -> ListedWindow {
        ListedWindow {
            id: 7,
            owner: "Figma".into(),
            title: title.into(),
            layer: 0,
            alpha: 1.,
            width,
            height,
        }
    }

    #[test]
    fn a_source_is_named_the_way_chromium_reads_it() {
        assert_eq!(SourceKind::Window(123).media_id(), "window:123:0");
        assert_eq!(SourceKind::Screen(69733632).media_id(), "screen:69733632:0");
    }

    #[test]
    fn a_window_reads_as_its_app_and_title() {
        let sources = shareable_windows(vec![window("Roadmap", 800., 600.)]);
        assert_eq!(
            sources,
            vec![Source {
                kind: SourceKind::Window(7),
                name: "Figma: Roadmap".into(),
            }]
        );
    }

    #[test]
    fn a_big_untitled_window_goes_by_its_app() {
        let sources = shareable_windows(vec![window("", 800., 600.)]);
        assert_eq!(sources[0].name, "Figma");
    }

    #[test]
    fn what_nobody_would_call_a_window_is_left_out() {
        let menu_bar = ListedWindow {
            layer: 24,
            ..window("Menubar", 1440., 24.)
        };
        let invisible = ListedWindow {
            alpha: 0.,
            ..window("Hidden", 800., 600.)
        };
        let helper = window("", 200., 200.);
        let tiny = window("Palette", 40., 40.);
        let nameless = ListedWindow {
            owner: String::new(),
            ..window("Ghost", 800., 600.)
        };
        assert!(shareable_windows(vec![menu_bar, invisible, helper, tiny, nameless]).is_empty());
    }

    #[test]
    fn a_thumbnail_keeps_its_shape_and_fits() {
        assert_eq!(thumbnail_size(3200, 2000), Some((320, 200)));
        assert_eq!(thumbnail_size(1600, 2000), Some((160, 200)));
        assert_eq!(thumbnail_size(6400, 400), Some((320, 20)));
    }

    #[test]
    fn a_small_picture_is_not_blown_up() {
        assert_eq!(thumbnail_size(100, 50), Some((100, 50)));
    }

    #[test]
    fn a_picture_of_nothing_has_no_thumbnail() {
        assert_eq!(thumbnail_size(0, 100), None);
        assert_eq!(thumbnail_size(100, 0), None);
    }

    #[test]
    fn an_extreme_shape_still_has_pixels() {
        assert_eq!(thumbnail_size(100_000, 1), Some((320, 1)));
    }
}
