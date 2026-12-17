//! Sites whose video needs DRM Chromium-without-Widevine can't play (PlayReady, Widevine): with Settings ›
//! "Windows WebView for DRM sites" on, their tabs open in WebView2 (ui/edge.luau) rather than CEF (web.rs).

/// The sites known to need it; the user adds others in Settings (`drm_sites_extra`).
pub const SITES: &[&str] = &[
    "netflix.com", "primevideo.com", "amazon.com/gp/video", "disneyplus.com", "max.com", "hbomax.com", "hulu.com",
    "tv.apple.com", "spotify.com", "globoplay.globo.com", "crunchyroll.com", "paramountplus.com", "peacocktv.com",
];

/// Whether this build can show pages in WebView2 (Settings shows the switch only then).
pub fn available() -> bool { cfg!(feature = "webview2") }

/// Before WebView2 starts: PlayReady decrypts in software, as Chrome's Widevine does, unless Settings' "Hardware
/// DRM" is on. In hardware (WebView2's own choice) a screenshot of the window, the shell and all, comes out black
/// while a protected video is on; in software only the video does, and Netflix's top resolution is the cost.
/// Arguments already set are kept.
pub fn prepare() {
    if crate::zgx_host::setting("drm_hardware") == "1" {
        return;
    }
    const KEY: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";
    let own = "--disable-features=HardwareSecureDecryption,HardwareSecureDecryptionExperiment";
    let args = std::env::var(KEY).map_or(own.to_string(), |set| format!("{set} {own}"));
    std::env::set_var(KEY, args);
}

/// Whether `url` opens in WebView2: the setting's on, the build has it, and its site is listed.
pub fn wants_edge(url: &str) -> bool {
    available()
        && crate::zgx_host::setting("drm_webview") == "1"
        && listed(url, &crate::zgx_host::setting("drm_sites_extra"))
}

/// `url`'s site is one of ours or of `extra` (Settings' list, space-separated), a subdomain included.
fn listed(url: &str, extra: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").split(':').next().unwrap_or("").to_ascii_lowercase();
    let path = &rest[rest.find('/').unwrap_or(rest.len())..];
    SITES.iter().copied().chain(extra.split([' ', ',']).map(str::trim)).filter(|s| !s.is_empty()).any(|site| {
        let (site_host, site_path) = site.split_once('/').map_or((site, ""), |(h, p)| (h, p));
        (host == site_host || host.ends_with(&format!(".{site_host}"))) && path.trim_start_matches('/').starts_with(site_path)
    })
}

#[cfg(test)]
mod tests {
    use super::listed;

    #[test]
    fn matches_sites_and_subdomains_only() {
        assert!(listed("https://www.netflix.com/browse", ""));
        assert!(listed("https://netflix.com", ""));
        assert!(listed("https://www.amazon.com/gp/video/detail/1", ""));
        assert!(!listed("https://www.amazon.com/dp/1", ""));
        assert!(!listed("https://notnetflix.com/", ""));
        assert!(!listed("https://example.org/", ""));
        assert!(listed("https://play.example.org/x", "a.com example.org"));
        assert!(!listed("about:blank", "example.org"));
    }
}
