//! The app's icon, in the colors someone picked in Settings.
//!
//! They are all the same pixel drawing, on a ground of its own for each and
//! in the outline macOS gives an icon: the Dock shows what it is handed, so
//! one without that outline would stand there with square pixel corners.
//! Dark ones first, then light. The first is the one the app bundle
//! carries (`xtask` makes its .icns from the same file).
//!
//! The choice goes two places. The Dock is handed it each time the browser
//! starts, which lasts until it quits. And it is kept on the bundle the way
//! Finder keeps an icon pasted into Get Info, so the Dock, Finder and
//! Spotlight show it while the browser is not running too. That one sits
//! beside `Contents`, not in it: nothing the signature seals changes, the
//! app launches and updates as before, and only `codesign --verify --strict`
//! minds the extra file. An update brings a bundle without it, and the next
//! start puts it back.

/// One icon to choose: its id in `settings.json`, the name Settings shows,
/// and the drawing.
pub struct AppIcon {
    pub id: &'static str,
    pub name: &'static str,
    pub svg: &'static str,
}

macro_rules! icons {
    ($(($id:literal, $name:literal)),* $(,)?) => {
        &[$(AppIcon {
            id: $id,
            name: $name,
            svg: include_str!(concat!("../assets/app-icons/", $id, ".svg")),
        }),*]
    };
}

/// Every icon, the bundle's own first.
pub const ICONS: &[AppIcon] = icons![
    ("mono", "Mono"),
    ("pixel-color", "Pixel Color"),
    ("cyber", "Cyber"),
    ("ocean", "Ocean"),
    ("ember", "Ember"),
    ("vapor", "Vapor"),
    ("mono-light", "Mono Light"),
    ("candy", "Candy"),
    ("amber", "Amber"),
    ("ice", "Ice"),
    ("dawn", "Dawn"),
];

/// The icon the app bundle has.
pub const DEFAULT: &str = ICONS[0].id;

pub fn find(id: &str) -> Option<&'static AppIcon> {
    ICONS.iter().find(|icon| icon.id == id)
}

/// The file an icon is served as to the browser's own pages.
pub fn page_file(id: &str) -> String {
    format!("app-icon-{id}.svg")
}

/// Shows the chosen icon on the Dock, and keeps it on the bundle for when
/// the browser is closed. From the main thread only.
pub fn apply(id: &str) {
    // The bundle's own icon is sharper than a drawing scaled by the Dock,
    // and is what a build without a bundle falls back to as well.
    let icon = find(id).filter(|icon| icon.id != DEFAULT);
    if !native::set_dock_icon(icon.map(|icon| icon.svg.as_bytes())) {
        log::warn!("could not show the {id} icon on the Dock");
    }
    kept::keep(icon);
}

/// The icon on the bundle itself, which is what shows while the browser is
/// not running.
mod kept {
    use std::{
        path::{Path, PathBuf},
        sync::Mutex,
    };

    use super::{native, AppIcon};

    /// The last icon asked for, `None` for the bundle's own.
    static WANTED: Mutex<Option<&'static AppIcon>> = Mutex::new(None);
    /// Held while the bundle is written, so two changes in a row end with
    /// the later one.
    static WRITING: Mutex<()> = Mutex::new(());

    /// The bundle this runs from, if it runs from one.
    fn bundle() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        let bundle = exe.ancestors().nth(3)?;
        (bundle.extension()? == "app").then(|| bundle.to_path_buf())
    }

    /// Whether the bundle already shows what is wanted, going by the icon
    /// `marked` says this app last put there. With none of ours there and
    /// none wanted there is nothing to do, which also leaves alone an icon
    /// someone pasted in Finder themselves.
    pub(super) fn settled(marked: Option<&str>, wanted: Option<&str>) -> bool {
        marked == wanted
    }

    /// Makes the bundle show `icon` from now on, `None` for its own. Returns
    /// at once: writing an icon takes about half a second, so that happens
    /// on a thread of its own, and only when the bundle shows another.
    pub fn keep(icon: Option<&'static AppIcon>) {
        let Some(bundle) = bundle() else {
            return;
        };
        *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = icon;
        if settled(native::marked(&bundle).as_deref(), icon.map(|icon| icon.id)) {
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("app-icon".into())
            .spawn(move || write(&bundle));
        if let Err(error) = spawned {
            log::warn!("could not keep the app icon: {error}");
        }
    }

    fn write(bundle: &Path) {
        let _one_at_a_time = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let icon = *WANTED.lock().unwrap_or_else(|e| e.into_inner());
        if settled(native::marked(bundle).as_deref(), icon.map(|icon| icon.id)) {
            return;
        }
        // Fails where the bundle cannot be written: on a disk image, or
        // installed by another user. The Dock still has it while running.
        if !native::set_bundle_icon(bundle, icon) {
            log::warn!("could not keep the app icon on {}", bundle.display());
        }
    }
}

mod native {
    use std::path::Path;

    use super::AppIcon;

    pub fn set_dock_icon(_: Option<&[u8]>) -> bool {
        true
    }

    pub fn marked(_: &Path) -> Option<String> {
        None
    }

    pub fn set_bundle_icon(_: &Path, _: Option<&AppIcon>) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_drawing_with_its_own_id() {
        for (index, icon) in ICONS.iter().enumerate() {
            assert!(icon.svg.starts_with("<svg "), "{}", icon.id);
            // They go out as page files, where `{{` marks a placeholder.
            assert!(!icon.svg.contains("{{"), "{}", icon.id);
            assert!(ICONS[..index].iter().all(|other| other.id != icon.id));
        }
        assert!(find(DEFAULT).is_some());
        assert!(find("no-such-icon").is_none());
    }

    #[test]
    fn the_bundle_is_only_written_when_it_shows_another_icon() {
        // Its own icon wanted and none of ours there, which is also how an
        // icon someone pasted in Finder looks: left alone.
        assert!(kept::settled(None, None));
        assert!(kept::settled(Some("cyber"), Some("cyber")));
        assert!(!kept::settled(None, Some("cyber")));
        assert!(!kept::settled(Some("cyber"), Some("ocean")));
        // Back to the bundle's own: ours is taken away.
        assert!(!kept::settled(Some("cyber"), None));
    }
}
