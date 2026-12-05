//! Which tabs are making sound: a speaker on the row that mutes the tab, and
//! a player in the sidebar for what is playing, which opens out under the
//! pointer and can name the song.
//!
//! The page script `audio.js` reports for each frame what its media elements
//! are doing, and what the page says it is playing. Any script in the page can
//! post the same thing, so a report is only ever trusted for what the tab's
//! row and the player show.

mod song_id;

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use gpui::{
    div, prelude::*, px, relative, rgba, AnyElement, Context, ElementId, Entity, FontWeight,
    SharedString,
};
use gpui_cef::{Webview, WebviewEvent};
use serde_json::Value;

use super::{BrowserWindow, Tab};
use crate::style::*;
use song_id::{Outcome, Song};

/// What the script's messages start with, among a page's messages.
const MESSAGE_PREFIX: &str = "orbit-audio:";
/// The longest report the script sends, names and all, has room in this.
const MAX_REPORT: usize = 1024;
/// The longest song or artist name kept from a page.
const MAX_NAME: usize = 100;
/// How long the player says why it could not name a song.
const SAY_FOR: Duration = Duration::from_secs(6);
/// How long the player stays after what it plays pauses or ends on its own.
const LINGER: Duration = Duration::from_secs(5);
/// How often the open player's clock moves.
const TICK: Duration = Duration::from_millis(500);
const MAX_FRAME_ID: usize = 32;
/// How many frames of one tab are listened to. A page can make up any number.
const MAX_FRAMES: usize = 32;

/// Pauses what is playing, and marks it for [`RESUME`].
const PAUSE: &str = r#"document.querySelectorAll('video, audio').forEach(media => {
  if (!media.paused) { media.orbitPaused = true; media.pause(); }
})"#;
const RESUME: &str = r#"document.querySelectorAll('video, audio').forEach(media => {
  if (media.orbitPaused) { delete media.orbitPaused; media.play().catch(() => {}); }
})"#;

/// Has every frame say again what it is doing.
const REPORT_AGAIN: &str = "dispatchEvent(new Event('orbit-audio-again'))";

/// What one frame says about itself.
#[derive(Debug, PartialEq)]
struct AudioReport {
    frame: String,
    playing: bool,
    audible: bool,
    media: Option<MediaInfo>,
}

/// What a page says of the one thing it is playing.
#[derive(Debug, Clone, PartialEq, Default)]
struct MediaInfo {
    /// From the page's media session; empty when it named none.
    title: String,
    artist: String,
    /// Seconds in, and of the whole; 0 when it has no end, like a live stream.
    time: f64,
    duration: f64,
    rate: f64,
    /// The page set its own previous and next track.
    prev: bool,
    next: bool,
}

/// The media part of a report. A page that sends nonsense there still has its
/// sound reported.
fn parse_media(value: &Value) -> Option<MediaInfo> {
    value.is_object().then(|| {
        let text = |key| {
            value
                .get(key)
                .and_then(Value::as_str)
                .map(|text| text.trim().chars().take(MAX_NAME).collect())
                .unwrap_or_default()
        };
        let number = |key, max: f64| {
            value
                .get(key)
                .and_then(Value::as_f64)
                .filter(|number| (0. ..=max).contains(number))
                .unwrap_or(0.)
        };
        let flag = |key| value.get(key).and_then(Value::as_bool).unwrap_or(false);
        MediaInfo {
            title: text("title"),
            artist: text("artist"),
            time: number("time", 1e7),
            duration: number("duration", 1e7),
            rate: number("rate", 16.),
            prev: flag("prev"),
            next: flag("next"),
        }
    })
}

/// The report in a message from the page, if it is one and it makes sense.
fn parse_report(message: &str) -> Option<AudioReport> {
    let body = message.strip_prefix(MESSAGE_PREFIX)?;
    if body.len() > MAX_REPORT {
        return None;
    }
    let report: Value = serde_json::from_str(body).ok()?;
    let frame = report.get("frame")?.as_str()?;
    if frame.is_empty() || frame.len() > MAX_FRAME_ID {
        return None;
    }
    let playing = report.get("playing")?.as_bool()?;
    let audible = report.get("audible")?.as_bool()?;
    Some(AudioReport {
        frame: frame.to_string(),
        playing,
        audible: playing && audible,
        media: report.get("media").and_then(parse_media),
    })
}

#[derive(Default)]
struct TabAudio {
    /// The frames playing something, and whether each can be heard.
    frames: HashMap<String, bool>,
    /// Paused from the sidebar, so the sidebar keeps offering to resume it.
    paused_here: bool,
    /// When it last started playing, on `AudioState::clock`.
    started: u64,
    /// When something heard stopped on its own, so the player lingers for [`LINGER`].
    stopped: Option<Instant>,
    /// The last thing a frame said it was playing, and when.
    media: Option<(MediaInfo, Instant)>,
}

impl TabAudio {
    fn is_playing(&self) -> bool {
        !self.frames.is_empty()
    }

    fn is_audible(&self) -> bool {
        self.frames.values().any(|audible| *audible)
    }

    fn lingers(&self) -> bool {
        self.stopped.is_some_and(|at| at.elapsed() < LINGER)
    }
}

/// One window's tabs with something playing.
#[derive(Default)]
pub(super) struct AudioState {
    tabs: HashMap<u64, TabAudio>,
    /// Counts reports, which orders tabs by when they started.
    clock: u64,
    /// The player is open: the pointer is on it.
    expanded: bool,
    /// Which opening of the player the clock is ticking for.
    ticks_for: u64,
    /// Naming the song in a tab, or what came of it.
    song: Option<SongId>,
}

/// The player's Identify, for one tab.
struct SongId {
    tab: u64,
    state: SongState,
}

enum SongState {
    Listening,
    /// Shown in place of what the page says it plays, until it is cleared.
    Found(Song),
    /// Why there is no song, said for [`SAY_FOR`] from then.
    Said(&'static str, Instant),
}

impl AudioState {
    /// Takes in a report for `tab`. Says whether that changes anything shown.
    fn report(&mut self, tab: u64, report: AudioReport) -> bool {
        self.clock += 1;
        let clock = self.clock;
        let audio = self.tabs.entry(tab).or_default();
        let was_playing = audio.is_playing();
        let was_audible = audio.is_audible();
        let media_changed = match report.media {
            Some(media) if audio.media.as_ref().map(|(known, _)| known) != Some(&media) => {
                audio.media = Some((media, Instant::now()));
                true
            }
            _ => false,
        };
        let changed = if !report.playing {
            audio.frames.remove(&report.frame).is_some()
        } else if audio.frames.len() < MAX_FRAMES || audio.frames.contains_key(&report.frame) {
            audio.frames.insert(report.frame, report.audible) != Some(report.audible)
        } else {
            false
        } || media_changed;
        if audio.is_playing() {
            audio.paused_here = false;
            audio.stopped = None;
            if !was_playing {
                audio.started = clock;
            }
        } else if was_audible {
            audio.stopped = Some(Instant::now());
        } else if !audio.paused_here && !audio.lingers() {
            self.tabs.remove(&tab);
        }
        changed
    }

    fn is_playing(&self, tab: u64) -> bool {
        self.tabs.get(&tab).is_some_and(TabAudio::is_playing)
    }

    pub(super) fn is_audible(&self, tab: u64) -> bool {
        self.tabs.get(&tab).is_some_and(TabAudio::is_audible)
    }

    /// The tab was paused from the sidebar.
    fn paused_here(&mut self, tab: u64) {
        if let Some(audio) = self.tabs.get_mut(&tab) {
            audio.paused_here = true;
        }
    }

    /// The tab is on show, so it needs no controls of its own any more.
    pub(super) fn tab_shown(&mut self, tab: u64) {
        if let Some(audio) = self.tabs.get_mut(&tab) {
            audio.paused_here = false;
            audio.stopped = None;
        }
    }

    fn forget(&mut self, tab: u64) {
        self.tabs.remove(&tab);
        if self.song.as_ref().is_some_and(|song| song.tab == tab) {
            self.song = None;
        }
    }

    /// What the tab is playing, its clock moved on to now.
    fn media(&self, tab: u64) -> Option<MediaInfo> {
        let audio = self.tabs.get(&tab)?;
        let (media, at) = audio.media.as_ref()?;
        let mut media = media.clone();
        if audio.is_playing() {
            media.time += at.elapsed().as_secs_f64() * media.rate;
            if media.duration > 0. {
                media.time = media.time.min(media.duration);
            }
        }
        Some(media)
    }

    /// What the player's Identify is doing for `tab`.
    fn song(&self, tab: u64) -> Option<&SongState> {
        let song = self.song.as_ref().filter(|song| song.tab == tab)?;
        match song.state {
            SongState::Said(_, at) if at.elapsed() >= SAY_FOR => None,
            ref state => Some(state),
        }
    }

    /// The tab the sidebar's player is for, the one on show included: the last
    /// to start of those that can be heard, or else the last paused there,
    /// leaving out any `skip` says to. A video playing without sound gets none: pages stop
    /// those themselves once their tab is left, and the controls only showed
    /// for the moment that took.
    fn player(&self, skip: impl Fn(u64) -> bool) -> Option<u64> {
        self.tabs
            .iter()
            .filter(|(id, audio)| {
                !skip(**id) && (audio.is_audible() || audio.paused_here || audio.lingers())
            })
            .max_by_key(|(_, audio)| (audio.is_audible(), audio.started))
            .map(|(id, _)| *id)
    }
}

impl BrowserWindow {
    /// Follows what a new webview's media elements are doing.
    pub(super) fn watch_audio(tab_id: u64, webview: &Entity<Webview>, cx: &mut Context<Self>) {
        cx.subscribe(webview, move |this, _, event: &WebviewEvent, cx| {
            match event {
                WebviewEvent::Message(message) => {
                    if let Some(report) = parse_report(message) {
                        if this.page_ui.audio.report(tab_id, report) {
                            cx.notify();
                            // Lingering after it stopped, the player goes once that runs out.
                            if this
                                .page_ui
                                .audio
                                .tabs
                                .get(&tab_id)
                                .is_some_and(TabAudio::lingers)
                            {
                                cx.spawn(async move |this, cx| {
                                    cx.background_executor().timer(LINGER).await;
                                    this.update(cx, |_, cx| cx.notify()).ok();
                                })
                                .detach();
                            }
                        }
                    }
                }
                // A process that died told nobody it stopped playing.
                WebviewEvent::Crashed(_) => {
                    this.page_ui.audio.forget(tab_id);
                    cx.notify();
                }
                _ => {}
            }
        })
        .detach();
        cx.observe_release(webview, move |this, _, _| {
            this.page_ui.audio.forget(tab_id);
        })
        .detach();
    }

    /// A page came from another window, which is the one that heard from it.
    pub(super) fn ask_audio_again(webview: &Entity<Webview>, cx: &mut Context<Self>) {
        webview.read(cx).eval_in_all_frames(REPORT_AGAIN);
    }

    fn toggle_tab_muted(&mut self, tab_id: u64, cx: &mut Context<Self>) {
        let Some(page) = self.page_of(tab_id) else {
            return;
        };
        let page = page.read(cx);
        page.set_audio_muted(!page.is_audio_muted());
        cx.notify();
    }

    /// Mutes or unmutes every tab with a page. Sleeping tabs have no sound
    /// to mute.
    pub(super) fn set_all_muted(&mut self, muted: bool, cx: &mut Context<Self>) {
        for tab in self.all_tabs() {
            if let Some(page) = &tab.webview {
                page.read(cx).set_audio_muted(muted);
            }
        }
        cx.notify();
    }

    fn toggle_playback(&mut self, tab_id: u64, cx: &mut Context<Self>) {
        let Some(page) = self.page_of(tab_id) else {
            return;
        };
        if self.page_ui.audio.is_playing(tab_id) {
            page.read(cx).eval_in_all_frames(PAUSE);
            self.page_ui.audio.paused_here(tab_id);
        } else {
            page.read(cx).eval_in_all_frames(RESUME);
        }
        cx.notify();
    }

    /// The speaker on a tab's row, while the tab can be heard or is muted.
    /// Pressing it mutes the tab, or lets it be heard again.
    pub(super) fn render_audio_button(
        &self,
        tab: &Tab,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let muted = tab.webview.as_ref()?.read(cx).is_audio_muted();
        if !muted && !self.page_ui.audio.is_audible(tab.id) {
            return None;
        }
        let id = tab.id;
        Some(
            self.icon_button(
                ElementId::NamedInteger("mute-tab".into(), id),
                if muted { "volume-3" } else { "volume" },
                true,
                cx,
                move |this, _, cx| this.toggle_tab_muted(id, cx),
            )
            .aria_label(if muted { "Unmute Tab" } else { "Mute Tab" })
            .into_any_element(),
        )
    }

    /// The page's own previous or next track, which it set for the media keys.
    fn media_action(&mut self, tab_id: u64, action: &'static str, cx: &mut Context<Self>) {
        if let Some(page) = self.page_of(tab_id) {
            page.read(cx).eval_in_all_frames(&format!(
                "dispatchEvent(new CustomEvent('orbit-media-action', {{ detail: '{action}' }}))"
            ));
        }
    }

    /// The pointer came onto the player, or left it. While it is open and
    /// something plays, its clock moves.
    fn hover_player(&mut self, hovered: bool, cx: &mut Context<Self>) {
        let audio = &mut self.page_ui.audio;
        if audio.expanded == hovered {
            return;
        }
        audio.expanded = hovered;
        cx.notify();
        if !hovered {
            return;
        }
        audio.ticks_for += 1;
        let opening = audio.ticks_for;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(TICK).await;
            let open = this.update(cx, |this, cx| {
                let audio = &this.page_ui.audio;
                let open = audio.expanded && audio.ticks_for == opening;
                if open {
                    cx.notify();
                }
                open
            });
            if !open.unwrap_or(false) {
                break;
            }
        })
        .detach();
    }

    /// Listens to what is playing and asks Shazam what it is.
    fn identify_song(&mut self, tab_id: u64, cx: &mut Context<Self>) {
        let audio = &mut self.page_ui.audio;
        if matches!(
            audio.song.as_ref().map(|song| &song.state),
            Some(SongState::Listening)
        ) {
            return;
        }
        audio.song = Some(SongId {
            tab: tab_id,
            state: SongState::Listening,
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async { song_id::identify() })
                .await;
            let said = this.update(cx, |this, cx| {
                let audio = &mut this.page_ui.audio;
                // Cleared, or the tab went, while it listened.
                let Some(song) = audio.song.as_mut().filter(|song| song.tab == tab_id) else {
                    return false;
                };
                let say = |text| SongState::Said(text, Instant::now());
                song.state = match outcome {
                    Ok(Outcome::Found(found)) => SongState::Found(found),
                    Ok(Outcome::NoMatch) => say("No match. Try a part with singing"),
                    Ok(Outcome::Silence) => say("Nothing to hear. Is it muted?"),
                    Err(error) => {
                        log::warn!("song recognition: {error}");
                        say("Couldn't reach Shazam. Try again")
                    }
                };
                cx.notify();
                matches!(song.state, SongState::Said(..))
            });
            if said.unwrap_or(false) {
                cx.background_executor().timer(SAY_FOR).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            }
        })
        .detach();
    }

    fn forget_song(&mut self, cx: &mut Context<Self>) {
        self.page_ui.audio.song = None;
        cx.notify();
    }

    /// The player for what is playing, in any tab, the one on show included.
    /// It is one row at rest, and opens out under the pointer: the song and
    /// who sings it, where it is, its buttons, and Identify. A call has its
    /// own controls, in the call window.
    pub(super) fn render_media_controls(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let in_call = |id: u64| {
            self.all_tabs().any(|tab| {
                tab.id == id
                    && tab
                        .webview
                        .as_ref()
                        .is_some_and(|page| page.read(cx).media_access().any())
            })
        };
        // A tab moved to another window stays in `audio` until its page goes.
        let gone = |id: u64| !self.all_tabs().any(|tab| tab.id == id);
        let audio = &self.page_ui.audio;
        let id = audio.player(|id| in_call(id) || gone(id))?;
        let tab = self.all_tabs().find(|tab| tab.id == id)?;
        let playing = audio.is_playing(id);
        let on_show = self.active == Some(id);
        let media = audio.media(id);
        let song = audio.song(id);
        let found = match song {
            Some(SongState::Found(found)) => Some(found),
            _ => None,
        };
        let title = SharedString::from(
            found
                .map(|found| found.title.clone())
                .or_else(|| media.as_ref().map(|media| media.title.clone()))
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| tab.title(cx)),
        );
        let play_button = self
            .icon_button(
                "media-playback",
                if playing {
                    "player-pause"
                } else {
                    "player-play"
                },
                true,
                cx,
                move |this, _, cx| this.toggle_playback(id, cx),
            )
            .aria_label(if playing { "Pause" } else { "Play" });
        let card = glass(div())
            .id("media-player")
            .flex_shrink_0()
            .mb(px(4.))
            .rounded(px(10.))
            .text_color(rgba(colors().text_dim))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| this.hover_player(*hovered, cx)));

        if !audio.expanded {
            let row = card
                .flex()
                .items_center()
                .gap_2()
                .h(px(36.))
                .pl_2()
                .pr(px(4.))
                .text_sm()
                .child(Self::render_tab_icon(tab, rgba(colors().text_dim).into()))
                .child(div().flex_1().min_w_0().truncate().child(title))
                .child(play_button)
                .when(!on_show, |row| {
                    row.child(
                        self.icon_button(
                            "media-show-tab",
                            "arrow-right",
                            true,
                            cx,
                            move |this, window, cx| this.activate(id, window, cx),
                        )
                        .aria_label("Show Tab"),
                    )
                });
            return Some(row.into_any_element());
        }

        let listening = matches!(song, Some(SongState::Listening));
        let subtitle = SharedString::from(match song {
            Some(SongState::Listening) => "Listening…".to_string(),
            Some(SongState::Found(found)) => found.artist.clone(),
            Some(SongState::Said(text, _)) => text.to_string(),
            None => media
                .as_ref()
                .map(|media| media.artist.clone())
                .filter(|artist| !artist.is_empty())
                .unwrap_or_else(|| crate::url::display_host(&tab.url(cx))),
        });
        let header = div()
            .flex()
            .items_start()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pt(px(4.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgba(colors().text))
                            .truncate()
                            .child(title),
                    )
                    .child(div().text_xs().truncate().child(subtitle)),
            )
            .child(
                self.icon_button(
                    "media-identify",
                    "music-search",
                    !listening,
                    cx,
                    move |this, _, cx| this.identify_song(id, cx),
                )
                .aria_label("Identify Song"),
            )
            .when(found.is_some(), |header| {
                header.child(
                    self.icon_button("media-forget-song", "x", true, cx, |this, _, cx| {
                        this.forget_song(cx)
                    })
                    .aria_label("Clear Song"),
                )
            });

        // A live stream has no end to measure against.
        let progress = media
            .as_ref()
            .filter(|media| media.duration > 0.)
            .map(|media| {
                let clock =
                    |seconds: f64| div().text_xs().flex_shrink_0().child(clock_text(seconds));
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pr(px(4.))
                    .child(clock(media.time))
                    .child(
                        div()
                            .flex_1()
                            .h(px(3.))
                            .rounded_full()
                            .bg(rgba(colors().stroke))
                            .child(
                                div().h_full().rounded_full().bg(rgba(colors().text_dim)).w(
                                    relative((media.time / media.duration).clamp(0., 1.) as f32),
                                ),
                            ),
                    )
                    .child(clock(media.duration))
            });

        let muted = tab
            .webview
            .as_ref()
            .is_some_and(|page| page.read(cx).is_audio_muted());
        let mut track = |name: &'static str, icon: &'static str, label: &'static str, action| {
            self.icon_button(name, icon, true, cx, move |this, _, cx| {
                this.media_action(id, action, cx)
            })
            .aria_label(label)
        };
        let previous = media.as_ref().filter(|media| media.prev).map(|_| {
            track(
                "media-previous",
                "player-track-prev",
                "Previous Track",
                "previoustrack",
            )
        });
        let next = media
            .as_ref()
            .filter(|media| media.next)
            .map(|_| track("media-next", "player-track-next", "Next Track", "nexttrack"));
        let buttons =
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id("media-tab")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.))
                        .rounded(px(8.))
                        .child(Self::render_tab_icon(tab, rgba(colors().text_dim).into()))
                        .when(!on_show, |button| {
                            button
                                .role(gpui::Role::Button)
                                .aria_label("Show Tab")
                                .hover(|style| style.bg(rgba(colors().glass_hover)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.activate(id, window, cx)
                                }))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .children(previous)
                        .child(play_button)
                        .children(next),
                )
                .child(
                    self.icon_button(
                        "media-mute",
                        if muted { "volume-3" } else { "volume" },
                        true,
                        cx,
                        move |this, _, cx| this.toggle_tab_muted(id, cx),
                    )
                    .aria_label(if muted { "Unmute Tab" } else { "Mute Tab" }),
                );

        Some(
            card.flex()
                .flex_col()
                .gap(px(6.))
                .pt(px(6.))
                .pb(px(4.))
                .pl(px(10.))
                .pr(px(4.))
                .child(header)
                .children(progress)
                .child(buttons)
                .into_any_element(),
        )
    }
}

/// A point in a song, as players write it: 3:07, or 1:02:09 past an hour.
fn clock_text(seconds: f64) -> String {
    let seconds = seconds.max(0.) as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(frame: &str, playing: bool, audible: bool) -> AudioReport {
        AudioReport {
            frame: frame.into(),
            playing,
            audible,
            media: None,
        }
    }

    #[test]
    fn a_report_reads_back_from_its_message() {
        assert_eq!(
            parse_report(r#"orbit-audio:{"frame":"a1","playing":true,"audible":true}"#),
            Some(report("a1", true, true))
        );
    }

    #[test]
    fn someone_else_s_message_is_not_a_report() {
        assert_eq!(parse_report(r#"orbit-call:{"mic":true}"#), None);
        assert_eq!(parse_report("orbit-audio:"), None);
    }

    #[test]
    fn a_report_that_does_not_add_up_is_dropped() {
        for message in [
            "orbit-audio:not json",
            "orbit-audio:[1,2]",
            r#"orbit-audio:{"frame":"a"}"#,
            r#"orbit-audio:{"frame":1,"playing":true,"audible":true}"#,
            r#"orbit-audio:{"frame":"","playing":true,"audible":true}"#,
            r#"orbit-audio:{"frame":"a","playing":"yes","audible":true}"#,
        ] {
            assert_eq!(parse_report(message), None, "{message}");
        }
    }

    #[test]
    fn an_oversized_report_is_not_even_read() {
        let frame = "a".repeat(MAX_FRAME_ID + 1);
        let message = format!(r#"orbit-audio:{{"frame":"{frame}","playing":true,"audible":true}}"#);
        assert_eq!(parse_report(&message), None);
        let message = format!("orbit-audio:{}", " ".repeat(MAX_REPORT + 1));
        assert_eq!(parse_report(&message), None);
    }

    #[test]
    fn nothing_is_heard_from_what_is_not_playing() {
        let message = r#"orbit-audio:{"frame":"a","playing":false,"audible":true}"#;
        assert_eq!(parse_report(message), Some(report("a", false, false)));
    }

    #[test]
    fn a_tab_is_heard_while_any_of_its_frames_is() {
        let mut audio = AudioState::default();
        assert!(audio.report(1, report("a", true, true)));
        assert!(audio.report(1, report("b", true, false)));
        assert!(audio.is_audible(1));
        assert!(audio.report(1, report("a", false, false)));
        assert!(!audio.is_audible(1));
        assert!(audio.is_playing(1));
        assert!(audio.report(1, report("b", false, false)));
        assert!(!audio.is_playing(1));
    }

    #[test]
    fn saying_the_same_thing_again_changes_nothing() {
        let mut audio = AudioState::default();
        assert!(audio.report(1, report("a", true, true)));
        assert!(!audio.report(1, report("a", true, true)));
        assert!(!audio.report(2, report("z", false, false)));
    }

    #[test]
    fn a_page_cannot_make_up_frames_without_end() {
        let mut audio = AudioState::default();
        for frame in 0..MAX_FRAMES * 3 {
            audio.report(1, report(&frame.to_string(), true, true));
        }
        assert_eq!(audio.tabs[&1].frames.len(), MAX_FRAMES);
        // One already known can still say it stopped.
        assert!(audio.report(1, report("0", false, false)));
    }

    #[test]
    fn a_video_without_sound_gets_no_controls() {
        let mut audio = AudioState::default();
        audio.report(1, report("a", true, false));
        assert_eq!(audio.player(|_| false), None);
        audio.report(1, report("a", true, true));
        assert_eq!(audio.player(|_| false), Some(1));
    }

    #[test]
    fn the_sidebar_follows_the_last_tab_to_start() {
        let mut audio = AudioState::default();
        audio.report(1, report("a", true, true));
        audio.report(2, report("b", true, true));
        assert_eq!(audio.player(|_| false), Some(2));
        assert_eq!(audio.player(|id| id == 2), Some(1));
        assert_eq!(audio.player(|_| true), None);
    }

    #[test]
    fn a_tab_paused_on_its_own_leaves_the_sidebar() {
        let mut audio = AudioState::default();
        audio.report(1, report("a", true, true));
        audio.report(1, report("a", false, false));
        assert_eq!(audio.player(|_| false), Some(1));
        audio.tabs.get_mut(&1).unwrap().stopped = Some(Instant::now() - LINGER);
        assert_eq!(audio.player(|_| false), None);
    }

    #[test]
    fn a_tab_paused_from_the_sidebar_stays_there_to_be_resumed() {
        let mut audio = AudioState::default();
        audio.report(1, report("a", true, true));
        audio.paused_here(1);
        audio.report(1, report("a", false, false));
        assert_eq!(audio.player(|_| false), Some(1));
        audio.report(1, report("a", true, true));
        assert!(!audio.tabs[&1].paused_here);
    }

    #[test]
    fn something_playing_goes_ahead_of_something_paused() {
        let mut audio = AudioState::default();
        audio.report(1, report("a", true, true));
        audio.paused_here(1);
        audio.report(1, report("a", false, false));
        audio.report(2, report("b", true, true));
        audio.report(2, report("b", false, false));
        audio.report(3, report("c", true, true));
        assert_eq!(audio.player(|_| false), Some(3));
        audio.report(1, report("a", true, true));
        assert_eq!(audio.player(|_| false), Some(1));
    }

    #[test]
    fn a_report_carries_what_the_page_says_it_plays() {
        let message = r#"orbit-audio:{"frame":"a","playing":true,"audible":true,"media":{"title":" Song ","artist":"Band","time":12.5,"duration":200,"rate":1,"prev":false,"next":true}}"#;
        let media = parse_report(message).unwrap().media.unwrap();
        assert_eq!(media.title, "Song");
        assert_eq!(media.artist, "Band");
        assert_eq!((media.time, media.duration, media.rate), (12.5, 200., 1.));
        assert!(!media.prev && media.next);
    }

    #[test]
    fn nonsense_about_the_media_keeps_the_sound_and_drops_the_rest() {
        let message = r#"orbit-audio:{"frame":"a","playing":true,"audible":true,"media":"loud"}"#;
        let report = parse_report(message).unwrap();
        assert!(report.audible && report.media.is_none());
        let long = "x".repeat(MAX_NAME * 2);
        let message = format!(
            r#"orbit-audio:{{"frame":"a","playing":true,"audible":true,"media":{{"title":"{long}","time":-5,"rate":1e9}}}}"#
        );
        let media = parse_report(&message).unwrap().media.unwrap();
        assert_eq!(media.title.chars().count(), MAX_NAME);
        assert_eq!((media.time, media.rate), (0., 0.));
    }

    #[test]
    fn the_clock_runs_only_while_playing_and_stops_at_the_end() {
        let mut audio = AudioState::default();
        let mut playing = report("a", true, true);
        playing.media = Some(MediaInfo {
            time: 10.,
            duration: 10.,
            rate: 1.,
            ..Default::default()
        });
        audio.report(1, playing);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(audio.media(1).unwrap().time, 10.);
        audio.paused_here(1);
        audio.report(1, report("a", false, false));
        assert_eq!(audio.media(1).unwrap().time, 10.);
    }

    #[test]
    fn a_song_named_for_a_tab_goes_with_the_tab() {
        let mut audio = AudioState::default();
        audio.report(1, report("a", true, true));
        audio.song = Some(SongId {
            tab: 1,
            state: SongState::Listening,
        });
        assert!(audio.song(1).is_some() && audio.song(2).is_none());
        audio.forget(1);
        assert!(audio.song.is_none());
    }

    #[test]
    fn going_to_a_paused_tab_takes_it_off_the_sidebar() {
        let mut audio = AudioState::default();
        audio.report(1, report("a", true, true));
        audio.paused_here(1);
        audio.report(1, report("a", false, false));
        audio.tab_shown(1);
        assert_eq!(audio.player(|_| false), None);
    }
}
