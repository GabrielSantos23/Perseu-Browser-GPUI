//! A picture of each page as it was, for the tabs a launch brings back: the
//! page shows blurred where it will be while it loads again, and clears as
//! it arrives, instead of an empty card.
//!
//! The picture is the page's own (DevTools' screenshot), taken a moment
//! after it loads and now and then while it shows, and kept as a JPEG named
//! by its address in the profile's `Snapshots` folder. A windowed page is a
//! native view above gpui with no opacity of its own, so it cannot fade in:
//! the blur clears into the sharp picture, which then gives way to the
//! page, the same thing by then.

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use base64::Engine as _;
use gpui::{
    div, img, prelude::*, px, AnyElement, Bounds, ImageSource, ObjectFit, Pixels, RenderImage,
    Window,
};

use super::BrowserWindow;

/// How long after a page loads its picture is taken: long enough for what
/// it draws after the load.
const AFTER_LOAD: Duration = Duration::from_millis(1200);
/// How often the page showing has its picture taken again, for where it was
/// scrolled to and what changed in it.
const EVERY: Duration = Duration::from_secs(20);
const QUALITY: u8 = 70;
/// The blurred picture is made this wide, and blurred, then drawn at the
/// page's size, which blurs it the rest of the way.
const BLURRED_WIDTH: u32 = 320;
const BLUR_SIGMA: f32 = 3.5;
/// The blur clearing as the page arrives.
const LIFT: Duration = Duration::from_millis(380);
/// A page still loading after this long shows anyway: some never stop.
const LONGEST_WAIT: Duration = Duration::from_secs(8);
/// Pictures not taken again in this long are of tabs long gone, or of
/// pages a tab has since left.
const KEPT_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The picture over a tab brought back by a launch, until its page is in.
pub(super) struct Veil {
    tab: u64,
    since: Instant,
    /// Sharp, then blurred; `None` while they are read.
    pictures: Option<(Arc<RenderImage>, Arc<RenderImage>)>,
    /// When the page was in and the blur began to clear.
    lifting: Option<Instant>,
    /// Whether a wake-up for the end of the longest wait is set.
    woken: bool,
    /// Whether its page has been seen loading: one just made has not begun.
    began: bool,
}

/// What a launch's tabs need: which have yet to show, and the picture over
/// the one showing.
#[derive(Default)]
pub(super) struct Snapshots {
    waiting: HashSet<u64>,
    veil: Option<Veil>,
    started: bool,
}

fn folder() -> Option<PathBuf> {
    Some(crate::prefs::profile_dir()?.join("Snapshots"))
}

/// The file for a page's address: FNV-1a, the same from launch to launch.
fn file_for(url: &str) -> Option<PathBuf> {
    let hash = url.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    Some(folder()?.join(format!("{hash:016x}.jpg")))
}

/// Whether a page's picture is worth keeping: a web page's, not one of the
/// browser's own.
fn worth_keeping(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// The sharp picture and the blurred one, as gpui draws them.
fn read_pictures(path: &PathBuf) -> Option<(Arc<RenderImage>, Arc<RenderImage>)> {
    let picture = image::open(path).ok()?.to_rgba8();
    let height = (picture.height() * BLURRED_WIDTH / picture.width().max(1)).max(1);
    let small = image::imageops::resize(
        &picture,
        BLURRED_WIDTH,
        height,
        image::imageops::FilterType::Triangle,
    );
    let blurred = image::imageops::blur(&small, BLUR_SIGMA);
    let render = |mut picture: image::RgbaImage| {
        // gpui takes BGRA.
        for pixel in picture.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Arc::new(RenderImage::new(vec![image::Frame::new(picture)]))
    };
    Some((render(picture), render(blurred)))
}

/// Forgets pictures of tabs long gone.
fn forget_old() {
    let Some(entries) = folder().and_then(|folder| std::fs::read_dir(folder).ok()) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > KEPT_FOR);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// How far the blur has cleared, from 0 to 1, `lifting` after it began.
fn lifted(lifting: Duration) -> f32 {
    let t = (lifting.as_secs_f32() / LIFT.as_secs_f32()).min(1.);
    1. - (1. - t).powi(3)
}

impl BrowserWindow {
    /// The tabs a launch brought back, before the first of them shows.
    pub(super) fn note_restored_tabs(&mut self) {
        let ids: Vec<u64> = self
            .spaces
            .iter()
            .flat_map(|space| {
                space
                    .tabs
                    .iter()
                    .chain(space.favorites.iter())
                    .map(|tab| tab.id)
            })
            .collect();
        self.snapshots.waiting.extend(ids);
    }

    /// Closed tabs need their pictures no more, unless another tab here
    /// shows the same page. A picture stays after its page loads: it is
    /// the next launch's, and is taken again while the tab shows.
    pub(super) fn forget_snapshots(&self, urls: Vec<String>, cx: &mut gpui::Context<Self>) {
        let open: HashSet<String> = self.all_tabs().map(|tab| tab.url(cx)).collect();
        let files: Vec<PathBuf> = urls
            .iter()
            .filter(|url| !open.contains(*url))
            .filter_map(|url| file_for(url))
            .collect();
        if files.is_empty() {
            return;
        }
        cx.background_executor()
            .spawn(async move {
                for file in files {
                    let _ = std::fs::remove_file(file);
                }
            })
            .detach();
    }

    fn keeps_snapshots(&self) -> bool {
        !self.is_private() && !self.is_agent()
    }

    /// Takes the picture of `tab`'s page, in the background, if it is still
    /// the one showing.
    pub(super) fn snapshot_tab(&self, tab: u64, cx: &mut gpui::Context<Self>) {
        if !self.keeps_snapshots() || self.active != Some(tab) {
            return;
        }
        let Some(page) = self.active_webview() else {
            return;
        };
        let page = page.read(cx);
        if page.is_loading() {
            return;
        }
        let url = page.url();
        let (Some(target), Some(path)) = (page.target_id(), file_for(&url)) else {
            return;
        };
        if !worth_keeping(&url) {
            return;
        }
        cx.background_executor()
            .spawn(async move {
                let data = gpui_cef::extensions::capture_page(&target, "jpeg", Some(QUALITY))?;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data)
                    .map_err(|error| error.to_string())?;
                if let Some(folder) = path.parent() {
                    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
                }
                std::fs::write(&path, bytes).map_err(|error| error.to_string())
            })
            .detach();
    }

    /// Pictures the page a moment after it loads.
    pub(super) fn snapshot_soon(&self, tab: u64, cx: &mut gpui::Context<Self>) {
        if !self.keeps_snapshots() {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AFTER_LOAD).await;
            this.update(cx, |this, cx| this.snapshot_tab(tab, cx)).ok();
        })
        .detach();
    }

    /// Runs on every render: starts the pictures now and then, puts the
    /// picture over a tab brought back as it first shows, and takes it away
    /// once its page is in.
    pub(super) fn sync_snapshots(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) {
        if !self.snapshots.started && self.keeps_snapshots() {
            self.snapshots.started = true;
            cx.background_executor()
                .spawn(async { forget_old() })
                .detach();
            cx.spawn_in(window, async move |this, cx| loop {
                cx.background_executor().timer(EVERY).await;
                let going = this.update_in(cx, |this, window, cx| {
                    if window.is_window_active() {
                        if let Some(tab) = this.active {
                            this.snapshot_tab(tab, cx);
                        }
                    }
                });
                if going.is_err() {
                    break;
                }
            })
            .detach();
        }
        let Some(active) = self.active else {
            self.snapshots.veil = None;
            return;
        };
        if self.snapshots.waiting.remove(&active) {
            let path = self
                .active_tab()
                .and_then(|tab| file_for(&tab.url(cx)))
                .filter(|path| path.exists());
            if let Some(path) = path {
                self.snapshots.veil = Some(Veil {
                    tab: active,
                    since: Instant::now(),
                    pictures: None,
                    lifting: None,
                    woken: false,
                    began: false,
                });
                cx.spawn(async move |this, cx| {
                    let pictures = cx
                        .background_executor()
                        .spawn(async move { read_pictures(&path) })
                        .await;
                    this.update(cx, |this, cx| {
                        let veil = this
                            .snapshots
                            .veil
                            .as_mut()
                            .filter(|veil| veil.tab == active);
                        match (veil, pictures) {
                            (Some(veil), Some(pictures)) => veil.pictures = Some(pictures),
                            (Some(_), None) => this.snapshots.veil = None,
                            _ => {}
                        }
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
        }
        let loading = self
            .active_webview()
            .is_none_or(|page| page.read(cx).is_loading());
        let split = self.partner_in_view(active).is_some();
        let Some(veil) = self.snapshots.veil.as_mut() else {
            return;
        };
        veil.began |= loading;
        let loading = loading || !veil.began;
        let now = Instant::now();
        let gone = veil.tab != active
            || split
            // Read too late to be any use: the page is in already.
            || (veil.pictures.is_none() && !loading)
            || veil.lifting.is_some_and(|since| now - since >= LIFT);
        if gone {
            self.snapshots.veil = None;
            // The page's hole goes: draw once more without it.
            cx.notify();
            return;
        }
        if veil.pictures.is_some()
            && veil.lifting.is_none()
            && (!loading || now - veil.since >= LONGEST_WAIT)
        {
            veil.lifting = Some(now);
            // Animation frames stop when the window is covered or idle: without
            // this wake-up the picture could stay over the live page.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LIFT).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        if veil.lifting.is_some() {
            window.request_animation_frame();
        } else if loading && !veil.woken {
            veil.woken = true;
            // To hear the end of the wait.
            let left = LONGEST_WAIT.saturating_sub(now - veil.since);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(left).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
    }

    /// Whether the picture is over the page: it then needs the whole page
    /// cut out of a windowed page, to show at all.
    pub(super) fn snapshot_hole(&self, radius: f32) -> Option<(Bounds<Pixels>, Pixels)> {
        self.snapshots.veil.as_ref()?.pictures.as_ref()?;
        Some((self.page_area(), px(radius)))
    }

    /// The picture over the page: blurred, then clearing.
    pub(super) fn render_snapshot(&self) -> Option<AnyElement> {
        let veil = self.snapshots.veil.as_ref()?;
        let (sharp, blurred) = veil.pictures.clone()?;
        let cleared = veil.lifting.map_or(0., |since| lifted(since.elapsed()));
        let picture = |image: Arc<RenderImage>| {
            img(ImageSource::Render(image))
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
        };
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .overflow_hidden()
                .child(picture(sharp))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .opacity(1. - cleared)
                        .child(picture(blurred))
                        // A little darker, so it reads as waiting.
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .bg(gpui::rgba(0x0000_0030)),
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
    fn an_address_has_the_same_file_every_launch() {
        let name = |url| file_for(url).map(|path| path.file_name().unwrap().to_owned());
        assert_eq!(name("https://example.com/"), name("https://example.com/"));
        assert_ne!(name("https://example.com/"), name("https://example.com/a"));
    }

    #[test]
    fn the_blur_clears_quickly_then_settles() {
        assert_eq!(lifted(Duration::ZERO), 0.);
        assert!(lifted(LIFT / 2) > 0.8);
        assert_eq!(lifted(LIFT * 2), 1.);
    }

    #[test]
    fn only_web_pages_are_pictured() {
        assert!(worth_keeping("https://example.com"));
        assert!(!worth_keeping("perseus://settings"));
    }
}
