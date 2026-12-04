//! The downloads button, the menu it opens, and the notice when one ends.

use std::time::{Duration, Instant};

use gpui::{
    div, point, prelude::*, px, relative, rgba, Anchor, AnyElement, Context, FontWeight,
    KeyDownEvent, MouseButton, Role, SharedString, Stateful, Window,
};
use gpui_cef::{DownloadAction, DownloadState};

use super::{menu_item, BrowserWindow, ADDRESS_TITLEBAR_HEIGHT, PAGE_MARGIN};
use crate::{
    downloads::{format_bytes, Downloads, Item, Notice},
    style::*,
};

/// The menu's width in the top bar. In the sidebar it takes the sidebar's.
const MENU_WIDTH: f32 = 320.;
const MENU_LIST_MAX_HEIGHT: f32 = 380.;
/// A press on the button that closed the menu, by being outside it, must
/// not open it again on release.
const REOPEN_GUARD: Duration = Duration::from_millis(400);
/// A new download's icon flies from the page into the button, which then
/// glows for a moment.
const FLIGHT: Duration = Duration::from_millis(750);
const GLOW: Duration = Duration::from_millis(350);
/// How long a hidden sidebar or top bar is given to slide out first: the
/// sidebar's slow peek, and a beat.
const REVEAL_LEAD: Duration = Duration::from_millis(600);
/// How long it stays out after the icon lands, unless the pointer is on it.
const REVEAL_LINGER: Duration = Duration::from_millis(2500);

impl BrowserWindow {
    /// Keeps this window's button and menu up to date. Only the window in
    /// front says when a download ends.
    pub(super) fn watch_downloads(window: &mut Window, cx: &mut Context<Self>) {
        let downloads = Downloads::global(cx);
        cx.observe(&downloads, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(
            &downloads,
            window,
            |this, _, (notice, private), window, cx| {
                if !window.is_window_active() || *private != this.is_private() {
                    return;
                }
                match notice {
                    Notice::Started(_) => this.show_download_started(window, cx),
                    Notice::Finished(name) => this.show_toast(format!("{name} downloaded"), cx),
                    Notice::Failed(name) => {
                        this.show_toast(format!("{name} failed to download"), cx)
                    }
                }
            },
        )
        .detach();
    }

    fn control_download(&self, key: u64, action: DownloadAction, cx: &mut Context<Self>) {
        Downloads::global(cx).update(cx, |downloads, cx| downloads.control(key, action, cx));
    }

    fn toggle_downloads_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.downloads_open {
            self.close_downloads_menu(cx);
        } else if self
            .downloads_closed
            .is_none_or(|closed| closed.elapsed() > REOPEN_GUARD)
        {
            self.downloads_open = true;
            window.focus(&self.downloads_focus, cx);
            cx.notify();
        }
    }

    pub(super) fn close_downloads_menu(&mut self, cx: &mut Context<Self>) {
        if self.downloads_open {
            self.downloads_open = false;
            self.downloads_closed = Some(Instant::now());
            cx.notify();
        }
    }

    /// A download just started: its icon flies to the button, as in Zen.
    /// A sidebar or top bar that is hidden comes out for it, and goes back
    /// once it has landed unless the pointer is on it.
    fn show_download_started(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_page_fullscreen() {
            return;
        }
        let on_top = self.tabs_on_top();
        let top_hidden = on_top && crate::settings::current().auto_hide_top_bar && !self.top_bar;
        let side_hidden = !on_top && !self.sidebar_visible();
        if !on_top && self.has_no_sidebar() {
            // No button to fly to.
            return;
        }
        if top_hidden {
            self.top_bar = true;
        } else if side_hidden {
            self.set_peeking_slowly(true, cx);
        }
        let revealed = top_hidden || side_hidden;
        let lead = if revealed {
            REVEAL_LEAD
        } else {
            Duration::ZERO
        };
        let start = Instant::now() + lead;
        self.download_flight = Some(start);
        cx.notify();
        let done = lead + FLIGHT + GLOW;
        self.download_reveal = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(done).await;
            this.update(cx, |this, cx| {
                if this.download_flight == Some(start) {
                    this.download_flight = None;
                    cx.notify();
                }
            })
            .ok();
            if !revealed {
                return;
            }
            cx.background_executor().timer(REVEAL_LINGER).await;
            this.update_in(cx, |this, window, cx| {
                if this.downloads_open {
                    return;
                }
                let pointer = window.mouse_position();
                if top_hidden && f32::from(pointer.y) > ADDRESS_TITLEBAR_HEIGHT + PAGE_MARGIN {
                    this.top_bar = false;
                    cx.notify();
                } else if side_hidden && f32::from(pointer.x) > this.visible_sidebar_width + 24. {
                    this.set_peeking_slowly(false, cx);
                }
            })
            .ok();
        }));
    }

    /// From 0 as the icon sets off to 1 as it lands, then on to the end of
    /// the glow. `None` when nothing is flying.
    fn flight_progress(&self) -> Option<f32> {
        let start = self.download_flight?;
        let now = Instant::now();
        Some(if now < start {
            -1.
        } else {
            (now - start).as_secs_f32() / FLIGHT.as_secs_f32()
        })
    }

    /// The icon of a download that just started, on its way to the button.
    pub(super) fn render_download_flight(&self, window: &Window) -> Option<AnyElement> {
        let t = self.flight_progress()?;
        window.request_animation_frame();
        let target = self.downloads_button.get()?;
        if !(0. ..1.).contains(&t) {
            return None;
        }
        let viewport = window.viewport_size();
        let (sx, sy) = (
            f32::from(viewport.width) / 2.,
            f32::from(viewport.height) / 2.,
        );
        let end = target.center();
        let (ex, ey) = (f32::from(end.x), f32::from(end.y));
        // An arc over the straight line, as a thrown thing takes.
        let (cx_, cy) = ((sx + ex) / 2., sy.min(ey) - 120.);
        let e = t * t * (3. - 2. * t);
        let bezier =
            |a: f32, c: f32, b: f32| (1. - e) * (1. - e) * a + 2. * (1. - e) * e * c + e * e * b;
        let (x, y) = (bezier(sx, cx_, ex), bezier(sy, cy, ey));
        let size = 44. - 24. * e;
        let fade = ((1. - t) / 0.15).clamp(0., 1.);
        Some(
            gpui::deferred(
                gpui::anchored()
                    .position(point(px(x - size / 2.), px(y - size / 2.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(size))
                            .rounded_full()
                            .bg(rgba(colors().accent))
                            .opacity(fade)
                            .child(
                                gpui::svg()
                                    .path("icons/download.svg")
                                    .size(px(size * 0.5))
                                    .text_color(rgba(0xffffffff)),
                            ),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// The button at the left of the space switcher, or beside the address
    /// with the tabs on top: a dot
    /// while something downloads, and how far along it is when that is known.
    pub(super) fn render_downloads_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let downloads = Downloads::global(cx);
        let list = downloads.read(cx).list();
        let running: Vec<&Item> = list
            .for_window(self.is_private())
            .filter(|item| item.is_active())
            .collect();
        let (received, total) = running
            .iter()
            .filter(|item| item.total > 0)
            .fold((0, 0), |(r, t), item| (r + item.received, t + item.total));
        let progress = (total > 0).then(|| received as f32 / total as f32);
        let label = match running.len() {
            0 => "Downloads".to_string(),
            1 => "Downloads, 1 in progress".to_string(),
            n => format!("Downloads, {n} in progress"),
        };
        let busy = !running.is_empty();
        let open = self.downloads_open;
        // Brightest as the flying icon lands, then fading.
        let glow = self
            .flight_progress()
            .filter(|t| *t >= 0.9)
            .map(|t| (1. - (t - 1.) * FLIGHT.as_secs_f32() / GLOW.as_secs_f32()).clamp(0., 1.));
        div()
            .id("downloads-button")
            .role(Role::Button)
            .aria_label(SharedString::from(label))
            .aria_expanded(open)
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(rgba(colors().glass_hover)))
            .when(open, |button| button.bg(rgba(colors().glass_active)))
            // Inside a drag handle, a press on a button must not move the window.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.toggle_downloads_menu(window, cx)
            }))
            .children(glow.map(|strength| {
                let alpha = (strength * 96.) as u32;
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(8.))
                    .bg(rgba((colors().accent & 0xffffff00) | alpha))
            }))
            .child({
                let place = self.downloads_button.clone();
                gpui::canvas(move |bounds, _, _| place.set(Some(bounds)), |_, _, _, _| {})
                    .absolute()
                    .size_full()
            })
            .child(icon(
                "download",
                rgba(if busy {
                    colors().accent
                } else {
                    colors().text_dim
                }),
            ))
            .when(busy, |button| {
                button.child(
                    div()
                        .absolute()
                        .top(px(4.))
                        .right(px(4.))
                        .size(px(6.))
                        .rounded_full()
                        .bg(rgba(colors().accent)),
                )
            })
            .children(progress.map(|done| {
                div()
                    .absolute()
                    .bottom(px(3.))
                    .left(px(7.))
                    .w(px(14.))
                    .h(px(2.))
                    .rounded(px(1.))
                    .bg(rgba(colors().stroke))
                    .child(
                        div()
                            .h_full()
                            .w(relative(done))
                            .rounded(px(1.))
                            .bg(rgba(colors().accent)),
                    )
            }))
            .into_any_element()
    }

    /// With the tabs on top, the menu hangs from the button beside the
    /// address. The sidebar's is drawn in the space switcher instead.
    pub(super) fn render_top_downloads_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.downloads_open || !self.tabs_on_top() {
            return None;
        }
        let button = self.downloads_button.get()?;
        Some(
            gpui::deferred(
                gpui::anchored()
                    .anchor(Anchor::TopRight)
                    .position(button.bottom_right() + point(px(0.), px(6.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.render_downloads_menu(cx).w(px(MENU_WIDTH))),
            )
            .into_any_element(),
        )
    }

    /// Everything this window has downloaded, newest first, with what can
    /// be done to each.
    pub(super) fn render_downloads_menu(&self, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let items: Vec<Item> = Downloads::global(cx)
            .read(cx)
            .list()
            .for_window(self.is_private())
            .cloned()
            .collect();
        let any_finished = items.iter().any(|item| !item.is_active());
        let header = div()
            .flex()
            .items_center()
            .gap_1()
            .h(px(28.))
            .pl_2()
            .child(
                div()
                    .flex_1()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgba(colors().text_faint))
                    .child("Downloads"),
            )
            .when(any_finished, |header| {
                header.child(
                    div()
                        .id("downloads-clear")
                        .role(Role::Button)
                        .aria_label("Clear completed")
                        .px_2()
                        .py(px(2.))
                        .rounded(px(6.))
                        .text_xs()
                        .text_color(rgba(colors().text_dim))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgba(colors().glass_hover)))
                        .on_click(cx.listener(|_, _, _, cx| {
                            Downloads::global(cx)
                                .update(cx, |downloads, cx| downloads.forget_finished(cx))
                        }))
                        .child("Clear completed"),
                )
            });
        let empty = items.is_empty();
        menu_surface()
            .id("downloads-menu")
            .role(Role::Dialog)
            .aria_label("Downloads")
            .occlude()
            .track_focus(&self.downloads_focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close_downloads_menu(cx);
                    this.focus_page(window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_downloads_menu(cx)))
            .child(self.measure_menu())
            .child(header)
            .when(empty, |menu| {
                menu.child(
                    div()
                        .px_2()
                        .py_1()
                        .text_sm()
                        .text_color(rgba(colors().text_dim))
                        .child("Nothing downloaded yet"),
                )
            })
            .child(
                div()
                    .id("downloads-list")
                    .role(Role::List)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .max_h(px(MENU_LIST_MAX_HEIGHT))
                    .overflow_y_scroll()
                    .children(items.iter().map(|item| self.render_download(item, cx))),
            )
            .child(div().h(px(1.)).mx_2().my_1().bg(rgba(colors().stroke)))
            .child(
                menu_item(
                    "downloads-page",
                    "external-link",
                    "Open downloads page",
                    false,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_downloads_menu(cx);
                    this.open_own_page("downloads", window, cx);
                })),
            )
    }

    fn render_download(&self, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let key = item.key;
        let complete = item.state == DownloadState::Complete;
        let id = |name: &'static str| SharedString::from(format!("download-{name}-{key}"));
        let mut controls = Vec::new();
        if item.is_active() {
            let paused = item.state == DownloadState::Paused;
            let (name, action, label) = if paused {
                ("player-play", DownloadAction::Resume, "Resume download")
            } else {
                ("player-pause", DownloadAction::Pause, "Pause download")
            };
            controls.push(
                self.icon_button(id("pause"), name, true, cx, move |this, _, cx| {
                    this.control_download(key, action, cx)
                })
                .aria_label(label),
            );
            controls.push(
                self.icon_button(id("cancel"), "x", true, cx, move |this, _, cx| {
                    this.control_download(key, DownloadAction::Cancel, cx)
                })
                .aria_label("Cancel download"),
            );
        } else {
            if complete {
                controls.push(
                    self.icon_button(id("open"), "external-link", true, cx, move |_, _, cx| {
                        Downloads::global(cx).read(cx).open(key, cx)
                    })
                    .aria_label("Open file"),
                );
                controls.push(
                    self.icon_button(id("reveal"), "folder", true, cx, move |_, _, cx| {
                        Downloads::global(cx).read(cx).reveal(key, cx)
                    })
                    .aria_label("Show in folder"),
                );
            }
            controls.push(
                self.icon_button(id("remove"), "trash", true, cx, move |_, _, cx| {
                    Downloads::global(cx).update(cx, |downloads, cx| downloads.forget(key, cx))
                })
                .aria_label("Remove from list"),
            );
        }
        let failed = matches!(item.state, DownloadState::Failed | DownloadState::Cancelled);
        div()
            .id(id("row"))
            .role(Role::ListItem)
            .aria_label(SharedString::from(format!(
                "{}, {}",
                item.name(),
                detail(item)
            )))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .px_2()
            .py_1()
            .rounded(px(8.))
            .hover(|style| style.bg(rgba(colors().glass_hover)))
            // A finished file opens from anywhere on its row.
            .when(complete, |row| {
                row.cursor_pointer().on_click(
                    cx.listener(move |_, _, _, cx| Downloads::global(cx).read(cx).open(key, cx)),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon("file", rgba(colors().text_dim)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .text_color(rgba(colors().text))
                                    .child(SharedString::from(item.name())),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(rgba(if failed {
                                        colors().danger
                                    } else {
                                        colors().text_faint
                                    }))
                                    .child(SharedString::from(detail(item))),
                            ),
                    )
                    .children(controls),
            )
            .children(item.is_active().then(|| {
                let done = item.progress().unwrap_or(0.);
                div()
                    .mt_1()
                    .h(px(3.))
                    .w_full()
                    .rounded(px(2.))
                    .bg(rgba(colors().stroke))
                    .child(
                        div()
                            .h_full()
                            .w(relative(done))
                            .rounded(px(2.))
                            .bg(rgba(colors().accent)),
                    )
            }))
            .into_any_element()
    }
}

/// The line under a download's name: its size, and its speed while it runs.
fn detail(item: &Item) -> String {
    match item.state {
        DownloadState::InProgress if item.speed > 0 => {
            format!("{} \u{b7} {}/s", item.status(), format_bytes(item.speed))
        }
        _ => item.status(),
    }
}
