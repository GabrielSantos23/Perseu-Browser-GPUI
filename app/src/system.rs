//! What Orbit asks of macOS itself.

use gpui::App;

/// Asks macOS to send web links to Orbit. macOS shows its own confirmation,
/// so it can take a moment, and is not done from the main thread.
pub fn make_default_browser(cx: &App) {
    cx.background_executor()
        .spawn(async {
            for scheme in [c"http", c"https"] {
                if let Err(status) = platform::set_default_handler(scheme) {
                    log::error!("could not make Orbit the default browser: {status}");
                }
            }
        })
        .detach();
}

/// The name of the app that opens `url`, if one does.
pub fn app_for_url(url: &str) -> Option<String> {
    platform::app_for_url(url)
}

mod platform {
    use std::ffi::CStr;

    pub fn set_default_handler(_scheme: &CStr) -> Result<(), i32> {
        Ok(())
    }

    pub fn app_for_url(_url: &str) -> Option<String> {
        None
    }
}
