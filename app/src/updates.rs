//! Updates. The macOS build updates itself through Sparkle; this Windows
//! build has no updater yet, so Check for Updates says so and points at a
//! new release.

use gpui::{actions, App, PromptLevel};

actions!(orbit_browser, [CheckForUpdates]);

const OFF: &str = concat!(
    "This copy of ",
    crate::brand::short_name!(),
    " does not update itself yet. Install a newer release to update it."
);

pub fn start() {
    log::info!("updates are off: {OFF}");
}

pub fn check_for_updates(_: &CheckForUpdates, cx: &mut App) {
    let Some(window) = cx.active_window() else {
        return;
    };
    let answer = window.update(cx, |_, window, cx| {
        window.prompt(PromptLevel::Info, "Updates are off", Some(OFF), &["OK"], cx)
    });
    if let Err(error) = answer {
        log::warn!("could not say why updates are off: {error}");
    }
}
