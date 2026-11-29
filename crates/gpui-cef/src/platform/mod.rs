//! The engine: Chromium, through CEF. This fork runs on Windows only.

#[path = "cef/mod.rs"]
mod imp;

pub use imp::{devtools_pipe as devtools, init, profile_ready, EphemeralStore, Runtime, Webview};

/// Puts the private DevTools line to Chromium in place, which
/// [`crate::extensions`] goes through. Call it first thing in `main`: the
/// first launch starts the browser again with the line in place, waits for
/// it, and exits with its code, so only that second one returns from here.
/// [`init`] calls it too, with [`crate::RuntimeOptions::extensions_enabled`],
/// for an application that does not.
pub fn open_devtools_pipe() -> crate::Result<()> {
    imp::devtools_pipe::open().map_err(crate::Error::Backend)
}

/// Whether sign-ins can be saved: the CEF in use is one built with the patches
/// in `patches/cef`, and [`Webview::password_prompt`] can have something to
/// say. Known once [`Runtime::start`] has returned.
pub fn saves_passwords() -> bool {
    imp::passwords::connected()
}

/// The engine's versions, CEF's and then Chromium's: `("156.0.31+ge603d97",
/// "156.0.8078.100")`. They are the ones the `cef` crate's bindings were made
/// for, which the framework in the bundle has to match to load at all. `None`
/// where the backend is not Chromium.
pub fn engine_version() -> Option<(&'static str, &'static str)> {
    std::ffi::CStr::from_bytes_until_nul(cef::sys::CEF_VERSION)
        .ok()
        .and_then(|version| version.to_str().ok())
        .and_then(split_cef_version)
}

/// `156.0.31+ge603d97+chromium-156.0.8078.100`, CEF's way of writing both, as
/// `("156.0.31+ge603d97", "156.0.8078.100")`.
fn split_cef_version(version: &str) -> Option<(&str, &str)> {
    let (cef, chromium) = version.split_once("+chromium-")?;
    (!cef.is_empty() && !chromium.is_empty()).then_some((cef, chromium))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cef_and_chromium_versions_come_apart() {
        assert_eq!(
            split_cef_version("156.0.31+ge603d97+chromium-156.0.8078.100"),
            Some(("156.0.31+ge603d97", "156.0.8078.100"))
        );
        assert_eq!(split_cef_version("156.0.31"), None);
        assert_eq!(split_cef_version("+chromium-1"), None);
    }
}
