//! What Orbit asks of macOS itself.

use gpui::App;

/// Asks Windows to send web links to Perseus (see `default_browser`), off
/// the main thread.
pub fn make_default_browser(cx: &App) {
    cx.background_executor()
        .spawn(async { crate::default_browser::make_default() })
        .detach();
}

/// The name of the app that opens `url`, if one does.
pub fn app_for_url(url: &str) -> Option<String> {
    platform::app_for_url(url)
}

mod platform {
    pub fn app_for_url(_url: &str) -> Option<String> {
        None
    }
}
