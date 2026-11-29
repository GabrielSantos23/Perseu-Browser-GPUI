//! Moving in from another browser: finding the Chromium-family browsers, and
//! Firefox and Zen, on this Mac, saying what each profile has, and reading
//! what the user picks.
//!
//! What is read here becomes, once the user asks for it:
//! - bookmarks: one pinned folder per profile, in the space showing, with the
//!   bookmark folders inside it ([`bookmarks`]). Arc has no bookmarks to speak
//!   of, so its sidebar comes instead, as spaces, pins, folders and favorites
//!   ([`arc`]).
//! - history: a database of the browser's own that the command bar searches
//!   ([`history`]).
//! - extensions: the ids of those that came from the Chrome Web Store, to be
//!   fetched from there again ([`extensions`]).
//!
//! Firefox and Zen keep bookmarks and history in one database, read in
//! [`firefox`] into the same shapes, and have no extensions that can come.
//!
//! Safari's folder is closed to other apps, so it is always offered and read
//! from the file Safari exports when asked ([`safari`]).
//!
//! These files are private to each browser and change between versions, so
//! everything here expects the unexpected: what it cannot read becomes a
//! warning, and the rest carries on. Nothing here writes anything but the
//! history database, and only when asked. Reading these folders needs no Full
//! Disk Access, and no Keychain item is ever read: passwords and cookies stay
//! where they are.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};

pub mod arc;
pub mod bookmarks;
pub mod extensions;
pub mod firefox;
pub mod history;
pub mod plan;
pub mod safari;

/// How much of a title is worth keeping.
const MAX_TITLE: usize = 300;
/// The biggest `Bookmarks`, `Local State`, preferences or `profiles.ini` file
/// worth reading.
/// Real ones are a few megabytes at most.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// A browser this can import from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Browser {
    /// The start of a source's id.
    pub key: &'static str,
    /// What the user knows it as.
    pub name: &'static str,
    /// Its user data folder, under `~/Library/Application Support`.
    pub dir: &'static str,
    /// Arc keeps its sidebar beside the user data folder, and that is what
    /// comes over from it in place of bookmarks.
    pub is_arc: bool,
    /// Firefox, or a browser built on it: its profiles are listed in
    /// `profiles.ini` and keep everything in `places.sqlite` ([`firefox`]).
    pub is_firefox: bool,
}

/// The browsers looked for, in the order they are offered.
pub const BROWSERS: &[Browser] = &[
    Browser {
        key: "arc",
        name: "Arc",
        dir: "Arc/User Data",
        is_arc: true,
        is_firefox: false,
    },
    Browser {
        key: "chrome",
        name: "Google Chrome",
        dir: "Google/Chrome",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "dia",
        name: "Dia",
        dir: "Dia/User Data",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "brave",
        name: "Brave",
        dir: "BraveSoftware/Brave-Browser",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "edge",
        name: "Microsoft Edge",
        dir: "Microsoft Edge",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "vivaldi",
        name: "Vivaldi",
        dir: "Vivaldi",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "helium",
        name: "Helium",
        dir: "net.imput.helium",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "chromium",
        name: "Chromium",
        dir: "Chromium",
        is_arc: false,
        is_firefox: false,
    },
    // Opera keeps its one profile in the user data folder itself.
    Browser {
        key: "opera",
        name: "Opera",
        dir: "com.operasoftware.Opera",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "opera-gx",
        name: "Opera GX",
        dir: "com.operasoftware.OperaGX",
        is_arc: false,
        is_firefox: false,
    },
    // The less common of Chromium's family, and the early releases of the
    // common ones. Where each keeps its data is from what is known of it, not
    // from a copy on a Mac here: one that is somewhere else is never found,
    // and so never offered.
    Browser {
        key: "chrome-beta",
        name: "Chrome Beta",
        dir: "Google/Chrome Beta",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "chrome-dev",
        name: "Chrome Dev",
        dir: "Google/Chrome Dev",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "chrome-canary",
        name: "Chrome Canary",
        dir: "Google/Chrome Canary",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "comet",
        name: "Comet",
        dir: "Comet",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "brave-beta",
        name: "Brave Beta",
        dir: "BraveSoftware/Brave-Browser-Beta",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "brave-nightly",
        name: "Brave Nightly",
        dir: "BraveSoftware/Brave-Browser-Nightly",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "edge-beta",
        name: "Edge Beta",
        dir: "Microsoft Edge Beta",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "edge-dev",
        name: "Edge Dev",
        dir: "Microsoft Edge Dev",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "edge-canary",
        name: "Edge Canary",
        dir: "Microsoft Edge Canary",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "sidekick",
        name: "Sidekick",
        dir: "Sidekick",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "thorium",
        name: "Thorium",
        dir: "Thorium",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "yandex",
        name: "Yandex",
        dir: "Yandex/YandexBrowser",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "whale",
        name: "Whale",
        dir: "Naver/Whale",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "wavebox",
        name: "Wavebox",
        dir: "WaveboxApp",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "cent",
        name: "Cent Browser",
        dir: "CentBrowser",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "epic",
        name: "Epic Privacy Browser",
        dir: "Epic Privacy Browser",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "supermium",
        name: "Supermium",
        dir: "Supermium",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "avast",
        name: "Avast Secure Browser",
        dir: "AVAST Software/Browser",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "opera-beta",
        name: "Opera Beta",
        dir: "Opera Beta",
        is_arc: false,
        is_firefox: false,
    },
    Browser {
        key: "firefox",
        name: "Firefox",
        dir: "Firefox",
        is_arc: false,
        is_firefox: true,
    },
    Browser {
        key: "zen",
        name: "Zen",
        dir: "zen",
        is_arc: false,
        is_firefox: true,
    },
    // And of Firefox's.
    Browser {
        key: "librewolf",
        name: "LibreWolf",
        dir: "librewolf",
        is_arc: false,
        is_firefox: true,
    },
    Browser {
        key: "waterfox",
        name: "Waterfox",
        dir: "Waterfox",
        is_arc: false,
        is_firefox: true,
    },
    Browser {
        key: "floorp",
        name: "Floorp",
        dir: "Floorp",
        is_arc: false,
        is_firefox: true,
    },
    Browser {
        key: "mullvad",
        name: "Mullvad Browser",
        dir: "MullvadBrowser",
        is_arc: false,
        is_firefox: true,
    },
];

/// Safari, which is not looked for: it is on every Mac, and its own folder
/// cannot be read, so it is offered as a step of its own ([`safari`]).
pub const SAFARI: Browser = Browser {
    key: "safari",
    name: "Safari",
    dir: "",
    is_arc: false,
    is_firefox: false,
};

impl Browser {
    /// The browser's own icon, to show beside its name, as a PNG data URL:
    /// read from its executable, beside its profiles for a per-user install
    /// (which tells Chrome from Chrome Canary) or where Windows' App Paths
    /// say it is.
    pub fn icon(&self) -> Option<String> {
        use base64::Engine as _;
        let exe = self.exe()?;
        let beside = self
            .windows_dir()
            .and_then(|dir| Some(dir.parent()?.join("Application").join(exe)))
            .filter(|path| path.is_file());
        let png = win_icon::png(&beside.or_else(|| win_icon::app_path(exe))?)?;
        Some(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        ))
    }

    /// The name of the browser's executable.
    fn exe(&self) -> Option<&'static str> {
        Some(match self.key {
            "chrome" | "chrome-beta" | "chrome-dev" | "chrome-canary" | "chromium" | "cent"
            | "supermium" => "chrome.exe",
            "edge" | "edge-beta" | "edge-dev" | "edge-canary" => "msedge.exe",
            "brave" | "brave-beta" | "brave-nightly" => "brave.exe",
            "vivaldi" => "vivaldi.exe",
            "thorium" => "thorium.exe",
            "yandex" => "browser.exe",
            "whale" => "whale.exe",
            "helium" => "helium.exe",
            "comet" => "comet.exe",
            "sidekick" => "sidekick.exe",
            "wavebox" => "wavebox.exe",
            "epic" => "epic.exe",
            "avast" => "AvastBrowser.exe",
            "opera" | "opera-gx" | "opera-beta" => "opera.exe",
            "firefox" => "firefox.exe",
            "zen" => "zen.exe",
            "librewolf" => "librewolf.exe",
            "waterfox" => "waterfox.exe",
            "floorp" => "floorp.exe",
            _ => return None,
        })
    }

    /// Where the browser keeps its profiles on Windows, if it is one this
    /// knows the place of. Chromium's are `User Data` under the local app
    /// data; Firefox's are under the roaming one, where `profiles.ini` is.
    fn windows_dir(&self) -> Option<PathBuf> {
        let local = || std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let roaming = || std::env::var_os("APPDATA").map(PathBuf::from);
        let user_data = |path: &str| local().map(|local| local.join(path).join("User Data"));
        match self.key {
            "chrome" => user_data("Google/Chrome"),
            "chrome-beta" => user_data("Google/Chrome Beta"),
            "chrome-dev" => user_data("Google/Chrome Dev"),
            "chrome-canary" => user_data("Google/Chrome SxS"),
            "chromium" => user_data("Chromium"),
            "edge" => user_data("Microsoft/Edge"),
            "edge-beta" => user_data("Microsoft/Edge Beta"),
            "edge-dev" => user_data("Microsoft/Edge Dev"),
            "edge-canary" => user_data("Microsoft/Edge SxS"),
            "brave" => user_data("BraveSoftware/Brave-Browser"),
            "brave-beta" => user_data("BraveSoftware/Brave-Browser-Beta"),
            "brave-nightly" => user_data("BraveSoftware/Brave-Browser-Nightly"),
            "vivaldi" => user_data("Vivaldi"),
            "thorium" => user_data("Thorium"),
            "yandex" => user_data("Yandex/YandexBrowser"),
            "whale" => user_data("Naver/Naver Whale"),
            "helium" => user_data("imput/Helium"),
            "comet" => user_data("Perplexity/Comet"),
            "sidekick" => user_data("Sidekick"),
            "wavebox" => user_data("WaveboxApp"),
            "cent" => user_data("CentBrowser"),
            "epic" => user_data("Epic Privacy Browser"),
            "supermium" => user_data("Supermium"),
            "avast" => user_data("AVAST Software/Browser"),
            "opera-beta" => roaming().map(|roaming| roaming.join("Opera Software/Opera Beta")),
            // Opera keeps its one profile in the folder itself.
            "opera" => roaming().map(|roaming| roaming.join("Opera Software/Opera Stable")),
            "opera-gx" => roaming().map(|roaming| roaming.join("Opera Software/Opera GX Stable")),
            "firefox" => roaming().map(|roaming| roaming.join("Mozilla/Firefox")),
            "zen" => roaming().map(|roaming| roaming.join("zen")),
            "librewolf" => roaming().map(|roaming| roaming.join("librewolf")),
            "waterfox" => roaming().map(|roaming| roaming.join("Waterfox")),
            "floorp" => roaming().map(|roaming| roaming.join("Floorp")),
            // shortcut: Arc and the rest are not looked for on Windows; add
            // their folders here once someone has one to check against.
            _ => None,
        }
    }
}

/// A program's icon, read out of its executable.
mod win_icon {
    use std::path::{Path, PathBuf};

    use windows::{
        core::{HSTRING, PCWSTR},
        Win32::{
            Graphics::Gdi::{
                DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
                DIB_RGB_COLORS,
            },
            System::Registry::{
                RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
            },
            UI::WindowsAndMessaging::{
                DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO,
            },
        },
    };

    const SIZE: i32 = 64;

    /// Where `App Paths` says `exe` is, for this user or the machine.
    pub fn app_path(exe: &str) -> Option<PathBuf> {
        let key = HSTRING::from(format!(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}"
        ));
        [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .into_iter()
            .find_map(|root: HKEY| {
                let mut buffer = [0u16; 1024];
                let mut bytes = (buffer.len() * 2) as u32;
                // SAFETY: the buffer and its size in bytes go together.
                let found = unsafe {
                    RegGetValueW(
                        root,
                        &key,
                        PCWSTR::null(),
                        RRF_RT_REG_SZ,
                        None,
                        Some(buffer.as_mut_ptr().cast()),
                        Some(&mut bytes),
                    )
                };
                found.is_ok().then(|| {
                    let text = String::from_utf16_lossy(&buffer[..(bytes as usize / 2)]);
                    PathBuf::from(text.trim_end_matches('\0').trim_matches('"'))
                })
            })
            .filter(|path| path.is_file())
    }

    /// The executable's first icon at 64 pixels, as a PNG.
    pub fn png(exe: &Path) -> Option<Vec<u8>> {
        let mut name = [0u16; 260];
        let wide: Vec<u16> =
            std::os::windows::ffi::OsStrExt::encode_wide(exe.as_os_str()).collect();
        if wide.len() >= name.len() {
            return None;
        }
        name[..wide.len()].copy_from_slice(&wide);
        let mut icons = [HICON::default()];
        // SAFETY: plain calls on handles made here and freed before return.
        unsafe {
            if PrivateExtractIconsW(&name, 0, SIZE, SIZE, Some(&mut icons), None, 0) != 1
                || icons[0].is_invalid()
            {
                return None;
            }
            let mut info = ICONINFO::default();
            let read = GetIconInfo(icons[0], &mut info).is_ok();
            let _ = DestroyIcon(icons[0]);
            if !read {
                return None;
            }
            let mut header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: SIZE,
                    biHeight: -SIZE,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
            let dc = GetDC(None);
            let lines = GetDIBits(
                dc,
                info.hbmColor,
                0,
                SIZE as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut header,
                DIB_RGB_COLORS,
            );
            ReleaseDC(None, dc);
            let _ = DeleteObject(info.hbmColor.into());
            let _ = DeleteObject(info.hbmMask.into());
            if lines != SIZE {
                return None;
            }
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let image = image::RgbaImage::from_raw(SIZE as u32, SIZE as u32, pixels)?;
            let mut png = std::io::Cursor::new(Vec::new());
            image.write_to(&mut png, image::ImageFormat::Png).ok()?;
            Some(png.into_inner())
        }
    }
}

/// The icons of the browsers these sources are of, by the browser's key.
pub fn icons(sources: &[Source]) -> HashMap<&'static str, String> {
    let mut icons = HashMap::new();
    for source in sources {
        let key = source.browser.key;
        if !icons.contains_key(key) {
            if let Some(icon) = source.browser.icon() {
                icons.insert(key, icon);
            }
        }
    }
    icons
}

/// One profile of one browser, and what it has to bring.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// `chrome:Default`: the browser's key and the profile's folder.
    pub id: String,
    pub browser: Browser,
    /// The profile's name in that browser.
    pub profile: String,
    /// The profile's folder.
    pub dir: PathBuf,
    /// Bookmarks, or for Arc the pinned tabs and favorites.
    pub bookmarks: usize,
    pub history: bool,
    /// Extensions from the Web Store, which can come along. Always 0 for
    /// Firefox and Zen, whose add-ons are not Chrome extensions.
    pub extensions: usize,
    /// Arc's spaces in this profile. Always 0 for the others.
    pub spaces: usize,
}

impl Source {
    /// Safari: offered, but read from a file the user picks, never from here.
    pub fn is_guided(&self) -> bool {
        self.browser == SAFARI
    }

    /// What the onboarding page gets. The id is all it sends back, except
    /// for a guided source, which the page leads through its own step.
    pub fn to_json(&self) -> Value {
        let mut row = json!({
            "id": self.id,
            "key": self.browser.key,
            "browser": self.browser.name,
            "profile": self.profile,
            "bookmarks": self.bookmarks,
            "history": self.history,
            "extensions": self.extensions,
            "spaces": self.spaces,
        });
        if self.is_guided() {
            row["guided"] = true.into();
        }
        row
    }

    /// "Google Chrome", or "Google Chrome (Work)" when there is more than one
    /// profile to tell apart.
    pub fn label(&self, alone: bool) -> String {
        if alone {
            self.browser.name.to_string()
        } else {
            format!("{} ({})", self.browser.name, self.profile)
        }
    }
}

/// A title for showing: no control characters, and not endless.
pub(crate) fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_TITLE)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Only the web comes over: a browser's own pages, scripts and files stay.
pub(crate) fn is_web_address(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    let spotless = !url
        .trim()
        .chars()
        .any(|c| c.is_whitespace() || c.is_control());
    (lower.starts_with("https://") || lower.starts_with("http://")) && spotless
}

/// Reads a small file as text, or nothing if it is missing or far too big.
pub(crate) fn read_small(path: &Path) -> Option<String> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > MAX_FILE {
        log::warn!("{} is too big to import", path.display());
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// The names a browser's profiles go by, by folder, from Chromium's `Local
/// State`.
pub fn profile_names(local_state: &str) -> HashMap<String, String> {
    let Ok(root) = serde_json::from_str::<Value>(local_state) else {
        return HashMap::new();
    };
    let cache = root
        .get("profile")
        .and_then(|profile| profile.get("info_cache"))
        .and_then(Value::as_object);
    cache
        .into_iter()
        .flatten()
        .filter_map(|(dir, info)| Some((dir.clone(), clean(info.get("name")?.as_str()?))))
        .filter(|(_, name)| !name.is_empty())
        .collect()
}

/// The profile folders in a user data folder, in a steady order: `Default`
/// first, then `Profile 1`, `Profile 2` and so on by number. Guest and system
/// profiles hold nothing anyone chose to keep.
fn profile_dirs(user_data: &Path, names: &HashMap<String, String>) -> Vec<String> {
    let mut dirs: Vec<String> = names.keys().cloned().collect();
    for entry in std::fs::read_dir(user_data).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_profile = name == "Default" || name.starts_with("Profile ");
        if is_profile && entry.path().is_dir() && !dirs.contains(&name) {
            dirs.push(name);
        }
    }
    dirs.retain(|dir| {
        !dir.contains(['/', '\\'])
            && dir != ".."
            && dir != "Guest Profile"
            && dir != "System Profile"
            && user_data.join(dir).is_dir()
    });
    let order = |dir: &String| match dir.as_str() {
        "Default" => (0, 0, String::new()),
        other => match other.strip_prefix("Profile ").and_then(|n| n.parse().ok()) {
            Some(number) => (1, number, String::new()),
            None => (2, 0, other.to_string()),
        },
    };
    dirs.sort_by_key(order);
    dirs
}

/// Every profile of every browser found under `support`, laid out as macOS
/// has them, which is how the tests lay them out.
#[cfg(test)]
pub fn scan_in(support: &Path) -> Vec<Source> {
    scan_with(|browser| Some(support.join(browser.dir)))
}

/// Every profile of every browser, each looked for where `user_data_of`
/// says. Profiles with nothing to bring are left out. This reads bookmarks
/// and preferences, which are small, and only looks at whether there is a
/// history, so it is quick.
fn scan_with(user_data_of: impl Fn(&Browser) -> Option<PathBuf>) -> Vec<Source> {
    let mut sources = Vec::new();
    for browser in BROWSERS {
        let Some(user_data) = user_data_of(browser).filter(|dir| dir.is_dir()) else {
            continue;
        };
        if browser.is_firefox {
            sources.extend(scan_firefox(browser, &user_data));
            continue;
        }
        let names = read_small(&user_data.join("Local State"))
            .map(|text| profile_names(&text))
            .unwrap_or_default();
        let sidebar = browser
            .is_arc
            .then(|| arc::read_sidebar(&user_data).ok())
            .flatten();
        let mut dirs = profile_dirs(&user_data, &names);
        // Opera has no profile folders: its one profile is the folder itself.
        let flat = dirs.is_empty() && user_data.join("Preferences").is_file();
        if flat {
            dirs.push(String::new());
        }
        for dir in dirs {
            let path = if flat {
                user_data.clone()
            } else {
                user_data.join(&dir)
            };
            let id_dir = if flat { "Default" } else { dir.as_str() };
            let profile = names.get(&dir).cloned().unwrap_or_else(|| match id_dir {
                "Default" => "Default".to_string(),
                other => other.to_string(),
            });
            let (bookmarks, spaces) = match &sidebar {
                Some(sidebar) => {
                    let profile = arc::ArcProfile::from_dir(id_dir);
                    (sidebar.count_pins(&profile), sidebar.count_spaces(&profile))
                }
                None if browser.is_arc => (0, 0),
                None => (
                    bookmarks::read_profile(&path)
                        .and_then(Result::ok)
                        .map_or(0, |found| found.count),
                    0,
                ),
            };
            let source = Source {
                id: format!("{}:{id_dir}", browser.key),
                browser: *browser,
                profile,
                history: path.join("History").is_file(),
                extensions: extensions::read_profile(&path).ids.len(),
                dir: path,
                bookmarks,
                spaces,
            };
            if source.bookmarks > 0 || source.history || source.extensions > 0 || source.spaces > 0
            {
                sources.push(source);
            }
        }
    }
    sources
}

/// The profiles of Firefox or a browser built on it that have something to
/// bring. One that has a `places.sqlite` that cannot be read is still listed
/// as having history, so that importing it says why it could not.
fn scan_firefox(browser: &Browser, user_data: &Path) -> Vec<Source> {
    let mut sources = Vec::new();
    for profile in firefox::profiles(user_data) {
        let (bookmarks, history) = match firefox::read_profile(&profile.dir) {
            Some(Ok((found, history))) => (found.count, history),
            Some(Err(error)) => {
                log::warn!("could not read {}: {error}", profile.dir.display());
                (0, true)
            }
            None => (0, false),
        };
        if bookmarks > 0 || history {
            sources.push(Source {
                id: format!("{}:{}", browser.key, profile.id),
                browser: *browser,
                profile: profile.name,
                dir: profile.dir,
                bookmarks,
                history,
                extensions: 0,
                spaces: 0,
            });
        }
    }
    sources
}

/// Safari's one row. What it has is not known until its export is read.
#[cfg(test)]
pub fn safari_source() -> Source {
    Source {
        id: SAFARI.key.into(),
        browser: SAFARI,
        profile: SAFARI.name.into(),
        dir: PathBuf::new(),
        bookmarks: 0,
        history: false,
        extensions: 0,
        spaces: 0,
    }
}

/// Every browser profile on this computer with something to bring.
pub fn scan() -> Vec<Source> {
    scan_with(Browser::windows_dir)
}

/// What the user asked to bring.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub sources: Vec<String>,
    pub bookmarks: bool,
    pub history: bool,
    pub extensions: bool,
}

impl Choice {
    /// From the page's `import-run` request. Anything missing is a no.
    pub fn from_request(request: &Value) -> Self {
        let flag = |key: &str| request[key].as_bool().unwrap_or(false);
        Self {
            sources: request["sources"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
            bookmarks: flag("bookmarks"),
            history: flag("history"),
            extensions: flag("extensions"),
        }
    }
}

/// What a chosen profile has, read and ready to be planned.
#[derive(Clone, Debug, Default)]
pub struct Read {
    /// Each Chromium, Firefox or Zen profile's bookmarks, and the folder name
    /// they go under.
    pub bookmarks: Vec<(String, Vec<plan::Item>)>,
    /// Arc's sidebar, cut down to the profiles chosen.
    pub arc: Option<arc::Sidebar>,
    /// Arc's profile names, by folder.
    pub arc_names: HashMap<String, String>,
    /// Profile folders with a history to copy.
    pub history: Vec<HistoryFrom>,
    /// Web Store ids, each once.
    pub extensions: Vec<String>,
    pub warnings: Vec<String>,
}

/// A profile whose history is to be copied.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryFrom {
    pub dir: PathBuf,
    /// What to call it in warnings.
    pub label: String,
    /// For Arc, the Arc profile it is, whose Orbit profile the plan says.
    pub arc: Option<arc::ArcProfile>,
    /// Firefox or Zen, laid out otherwise.
    pub firefox: bool,
}

/// Reads what was chosen. Slow on a big profile, so keep it off the main
/// thread. Ids that are not among `sources` (the page sent something stale)
/// are a warning.
pub fn read_chosen(sources: &[Source], choice: &Choice) -> Read {
    let mut read = Read::default();
    let chosen: Vec<&Source> = choice
        .sources
        .iter()
        .filter_map(|id| {
            let found = sources.iter().find(|source| source.id == *id);
            if found.is_none() {
                read.warnings
                    .push("A browser profile that was picked is no longer there.".into());
            }
            // Safari has no folder to read: it comes from its export, by its
            // own request.
            found.filter(|source| !source.is_guided())
        })
        .collect();
    let alone = |source: &Source| {
        sources
            .iter()
            .filter(|other| other.browser == source.browser)
            .count()
            == 1
    };
    let mut arc_profiles = Vec::new();
    for source in &chosen {
        let label = source.label(alone(source));
        if choice.bookmarks && source.browser.is_arc {
            arc_profiles.push(arc::ArcProfile::from_dir(
                source.id.split_once(':').map_or("Default", |(_, dir)| dir),
            ));
        } else if choice.bookmarks && source.browser.is_firefox {
            match firefox::read_profile(&source.dir) {
                Some(Ok((found, _))) => {
                    read.warnings.extend(found.warnings);
                    if !found.items.is_empty() {
                        read.bookmarks
                            .push((bookmarks::folder_name(&label), found.items));
                    }
                }
                Some(Err(error)) => read.warnings.push(format!("{label}: {error}.")),
                None => {}
            }
        } else if choice.bookmarks {
            match bookmarks::read_profile(&source.dir) {
                Some(Ok(found)) => {
                    read.warnings.extend(found.warnings);
                    if !found.items.is_empty() {
                        read.bookmarks
                            .push((bookmarks::folder_name(&label), found.items));
                    }
                }
                Some(Err(error)) => read.warnings.push(format!("{label}: {error}.")),
                None => {}
            }
        }
        if choice.history && source.history {
            let arc_profile = source.browser.is_arc.then(|| {
                arc::ArcProfile::from_dir(source.id.split_once(':').map_or("Default", |(_, d)| d))
            });
            read.history.push(HistoryFrom {
                dir: source.dir.clone(),
                label: label.clone(),
                arc: arc_profile,
                firefox: source.browser.is_firefox,
            });
        }
        // Firefox's add-ons are not Chrome extensions: nothing to bring.
        if choice.extensions && !source.browser.is_firefox {
            let found = extensions::read_profile(&source.dir);
            for id in found.ids {
                if !read.extensions.contains(&id) {
                    read.extensions.push(id);
                }
            }
            read.warnings.extend(
                found
                    .skipped
                    .into_iter()
                    .map(|note| format!("{label}: {note}")),
            );
        }
    }
    if !arc_profiles.is_empty() {
        let arc = chosen
            .iter()
            .find(|source| source.browser.is_arc)
            .and_then(|source| source.dir.parent().map(Path::to_path_buf));
        match arc.map(|user_data| (arc::read_sidebar(&user_data), user_data)) {
            Some((Ok(sidebar), user_data)) => {
                read.arc = Some(sidebar.only(&arc_profiles));
                read.arc_names = read_small(&user_data.join("Local State"))
                    .map(|text| profile_names(&text))
                    .unwrap_or_default();
            }
            Some((Err(error), _)) => read.warnings.push(format!("{error}.")),
            None => {}
        }
    }
    read
}

#[cfg(test)]
mod tests;
