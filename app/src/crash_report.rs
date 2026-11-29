//! Reporting a crash, when the user chooses to after the next launch.
//!
//! Nothing is sent by itself. Report opens a new mail to us in the user's
//! mail app with the crash report attached, so they see all of it before it
//! goes, and can say what they were doing. Without Mail set up, a `mailto:`
//! link opens whatever handles mail, and the report is shown in the Finder
//! to attach by hand.

use std::path::Path;

use gpui::App;

use crate::brand;

/// Where reports go.
pub const ADDRESS: &str = "hello@browsewithorbit.com";

fn subject() -> String {
    format!(
        "{} {} crash report",
        brand::SHORT_NAME,
        env!("CARGO_PKG_VERSION")
    )
}

fn body(system: &str, attached: bool) -> String {
    let attachment = if attached {
        "The crash report is attached."
    } else {
        "There was no crash report to attach."
    };
    format!(
        "What were you doing when it happened? (Optional)\n\n\n\n\
         ---\n{attachment}\n{} {}\n{system}\n",
        brand::SHORT_NAME,
        env!("CARGO_PKG_VERSION"),
    )
}

/// Starts a report, with `report` attached if there is one.
pub fn compose(report: Option<&Path>, cx: &App) {
    let system = platform::system_description();
    let body = body(&system, report.is_some());
    if platform::compose_in_mail(ADDRESS, &subject(), &body, report) {
        return;
    }
    log::info!("no mail compose service, falling back to mailto");
    cx.open_url(&mailto(ADDRESS, &subject(), &body));
    if let Some(report) = report {
        cx.reveal_path(report);
    }
}

/// "macOS 15.1 (Build 24B83), arm64".
pub fn system_description() -> String {
    platform::system_description()
}

/// Opens a new mail to us in Mail with `attachment` attached, and says
/// whether it could. False when Mail cannot, as when it has no account.
pub fn compose_in_mail(subject: &str, body: &str, attachment: Option<&Path>) -> bool {
    platform::compose_in_mail(ADDRESS, subject, body, attachment)
}

/// A `mailto:` link with its subject and body.
pub fn mailto(address: &str, subject: &str, body: &str) -> String {
    format!(
        "mailto:{address}?subject={}&body={}",
        percent_encode(subject),
        percent_encode(body)
    )
}

/// Everything but the unreserved characters of RFC 3986, as UTF-8 bytes.
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

mod platform {
    use std::path::Path;

    pub fn system_description() -> String {
        std::env::consts::OS.to_string()
    }

    pub fn compose_in_mail(_: &str, _: &str, _: &str, _: Option<&Path>) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mailto_link_keeps_its_text_whole() {
        let link = mailto("a@b.se", "Orbit 0.1 crash report", "line one\nå & ?=");
        assert_eq!(
            link,
            "mailto:a@b.se?subject=Orbit%200.1%20crash%20report\
             &body=line%20one%0A%C3%A5%20%26%20%3F%3D"
        );
    }

    #[test]
    fn the_body_says_whether_anything_is_attached_and_what_ran() {
        let with = body("macOS 15.1, arm64", true);
        assert!(with.contains("attached"));
        assert!(with.contains(env!("CARGO_PKG_VERSION")));
        assert!(with.contains("macOS 15.1, arm64"));
        assert!(body("macOS", false).contains("no crash report"));
    }
}
