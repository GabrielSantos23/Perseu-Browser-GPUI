//! Chrome extensions, ported in part from the gpui build (`app/src/extensions.rs`). Each one is kept unpacked under
//! the profile and handed to Chromium with `--load-extension` at start, as Chromium forgets extensions between runs.
//! They come from the Chrome Web Store (a CRX whose signature `crx.rs`, copied from there, checks) or from a folder.
//!
//! Not ported: the gpui build's DevTools pipe, which loads and unloads them live (so here installing, turning one on
//! or off and removing take a restart), and its bridge filling in `chrome.tabs`/`chrome.windows` for pages without a
//! tab strip (so an extension asking those about its tab gets little back; content scripts, request blocking and
//! popups work).
mod crx;

use base64::Engine as _;
use serde_json::{Map, Value};
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// Asks the Web Store for an extension's current package.
const STORE_DOWNLOAD: &str = "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=158.0.0.0&acceptformat=crx3&x=id%3D";
const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;
const DISABLED_FILE: &str = "disabled.txt";
pub fn root() -> PathBuf { crate::store::profile().join("extensions") }

/// The ad blocker that comes with Perseus, as Helium brings uBlock Origin: uBO Lite (the full uBlock is Manifest V2,
/// which this Chromium no longer loads), unpacked to `extensions/ubol` beside the exe by scripts/fetch-ubol.sh. It's
/// listed with the others, on while Settings › Block trackers and ads is, and in its place blocker.rs stands aside.
pub fn bundled_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("extensions").join("ubol");
    dir.join("manifest.json").is_file().then_some(dir)
}

pub fn is_bundled(info: &Info) -> bool { bundled_dir().is_some_and(|d| d == info.dir) }

/// Settings › Block trackers and ads, as saved (on unless switched off).
fn blocking() -> bool { crate::store::load_settings().into_iter().find(|(k, _)| k == "block_trackers").is_none_or(|(_, v)| v != "0") }

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    /// Chromium's id: from the manifest's key, else from the folder's path.
    pub id: String,
    pub dir: PathBuf,
    pub name: String,
    pub version: String,
    /// What it says it does (the manifest's description).
    pub description: String,
    /// The toolbar button's popup and the options page, as paths inside the extension.
    pub popup: Option<String>,
    pub options: Option<String>,
    pub enabled: bool,
    /// Its icon, as a file in the extension.
    pub icon: Option<PathBuf>,
}

impl Info {
    pub fn page(&self, path: &str) -> String { format!("chrome-extension://{}/{}", self.id, path.trim_start_matches('/')) }
}

/// A path inside an extension that stays inside it.
pub fn clean_path(path: &str) -> Option<String> {
    if path.is_empty() || path.contains(['\\', '\0']) {
        return None;
    }
    let parts: Vec<_> = path.split('/').filter(|part| *part != ".").collect();
    let climbs = parts.iter().any(|part| part.is_empty() || *part == "..");
    (!climbs && !parts.is_empty()).then(|| parts.join("/"))
}

pub fn is_extension_id(text: &str) -> bool { text.len() == 32 && text.bytes().all(|b| (b'a'..=b'p').contains(&b)) }

/// The extension a Web Store page is about.
pub fn store_id(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://chromewebstore.google.com/detail/").or_else(|| url.strip_prefix("https://chrome.google.com/webstore/detail/"))?;
    rest.split(['?', '#']).next()?.split('/').find(|part| is_extension_id(part)).map(str::to_string)
}

/// `__MSG_name__` read from the extension's default locale.
fn localized(dir: &Path, manifest: &Map<String, Value>, text: &str) -> String {
    let Some(key) = text.strip_prefix("__MSG_").and_then(|rest| rest.strip_suffix("__")) else { return text.to_string() };
    let locale = manifest.get("default_locale").and_then(Value::as_str).and_then(clean_path).unwrap_or_else(|| "en".into());
    std::fs::read_to_string(dir.join("_locales").join(locale).join("messages.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Map<String, Value>>(&text).ok())
        .and_then(|messages| messages.iter().find(|(name, _)| name.eq_ignore_ascii_case(key)).and_then(|(_, m)| m.get("message")?.as_str().map(str::to_string)))
        .unwrap_or_else(|| key.to_string())
}

/// Chromium's id for an unpacked extension without a key: the hash of its folder's path as UTF-16, drive letter in
/// capitals (`crx_file::id_util::GenerateIdForPath`).
fn id_for_path(dir: &Path) -> String {
    let mut path: Vec<u16> = dir.as_os_str().to_string_lossy().encode_utf16().collect();
    if path.len() > 1 && path[1] == b':' as u16 && (b'a' as u16..=b'z' as u16).contains(&path[0]) {
        path[0] -= 32;
    }
    crx::id_of_key(&path.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>())
}

fn read_manifest(dir: &Path) -> Result<Map<String, Value>, String> {
    let text = std::fs::read_to_string(dir.join("manifest.json")).map_err(|_| "there is no manifest.json in that folder".to_string())?;
    // Some manifests open with a byte-order mark, which serde refuses.
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("its manifest.json is not valid ({e})"))
}

fn disabled() -> Vec<String> { std::fs::read_to_string(root().join(DISABLED_FILE)).unwrap_or_default().lines().map(str::to_string).collect() }

pub fn info(dir: &Path) -> Result<Info, String> {
    let m = read_manifest(dir)?;
    let key = m.get("key").and_then(Value::as_str).and_then(|k| base64::engine::general_purpose::STANDARD.decode(k.trim()).ok());
    let id = key.map(|k| crx::id_of_key(&k)).unwrap_or_else(|| id_for_path(dir));
    let action = m.get("action").or_else(|| m.get("browser_action")).or_else(|| m.get("page_action"));
    let page = |v: Option<&Value>| v.and_then(Value::as_str).filter(|s| !s.is_empty()).and_then(|s| clean_path(s.trim_start_matches('/')));
    let folder = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Info {
        name: localized(dir, &m, m.get("name").and_then(Value::as_str).unwrap_or(&folder)),
        version: m.get("version").and_then(Value::as_str).unwrap_or("").to_string(),
        description: localized(dir, &m, m.get("description").and_then(Value::as_str).unwrap_or("")),
        popup: page(action.and_then(|a| a.get("default_popup"))),
        options: page(m.get("options_page")).or_else(|| page(m.get("options_ui").and_then(|o| o.get("page")))),
        enabled: !disabled().contains(&folder),
        icon: icon(dir, &m, action),
        dir: dir.to_path_buf(),
        id,
    })
}

/// The manifest's icon nearest 32 px and at least that, else its largest: from `icons`, else the toolbar button's.
fn icon(dir: &Path, m: &Map<String, Value>, action: Option<&Value>) -> Option<PathBuf> {
    let pick = |v: &Value| -> Option<String> {
        if let Some(s) = v.as_str() {
            return Some(s.to_string());
        }
        let mut sizes: Vec<(u32, &str)> = v.as_object()?.iter().filter_map(|(k, p)| Some((k.parse().ok()?, p.as_str()?))).collect();
        sizes.sort();
        sizes.iter().find(|(s, _)| *s >= 32).or(sizes.last()).map(|(_, p)| p.to_string())
    };
    let path = m.get("icons").and_then(pick).or_else(|| action.and_then(|a| a.get("default_icon")).and_then(pick))?;
    let file = dir.join(clean_path(path.trim_start_matches('/'))?);
    file.is_file().then_some(file)
}

/// What is installed, by name.
pub fn installed() -> Vec<Info> {
    let mut all: Vec<Info> = std::fs::read_dir(root())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && !is_staging(p))
        .inspect(|p| unbridge(p))
        .filter_map(|p| info(&p).ok())
        .inspect(|i| bridge_manager(i))
        .collect();
    all.sort_by_key(|i| i.name.to_lowercase());
    if let Some(mut ubol) = bundled_dir().and_then(|d| info(&d).ok()) {
        ubol.enabled = blocking();
        all.insert(0, ubol);
    }
    all
}

const SHIM_TAG: &[u8] = b"<script src=\"/orbit_bridge/shim.js\"></script>";

/// Takes out what the gpui build's extension bridge put into an extension it installed: a shim run first in every
/// page and in the service worker, which waits on a host page this browser doesn't have, so each `chrome.tabs` call
/// hung until its timeout (Bitwarden's popup never got its width). The manifest's other changes stay.
fn unbridge(dir: &Path) {
    let bridge = dir.join("orbit_bridge");
    if !bridge.is_dir() {
        return;
    }
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok());
    // The browser's own extension (orbit-core) has no original: it's left as it is.
    let (Some(mut now), Some(was)) = (read("manifest.json"), read("manifest.original.json")) else { return };
    let wrapper = now.pointer("/background/service_worker").and_then(Value::as_str).filter(|w| w.ends_with("orbit_worker.js")).and_then(clean_path);
    if let (Some(_), Some(worker)) = (&wrapper, was.pointer("/background/service_worker")) {
        now["background"]["service_worker"] = worker.clone();
    }
    if std::fs::write(dir.join("manifest.json"), now.to_string()).is_err() {
        return;
    }
    if let Some(w) = wrapper {
        let _ = std::fs::remove_file(dir.join(w));
    }
    fn pages(dir: &Path, skip: &Path, out: &mut Vec<PathBuf>) {
        for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if p.is_dir() {
                if p != skip {
                    pages(&p, skip, out);
                }
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("html") || x.eq_ignore_ascii_case("htm")) {
                out.push(p);
            }
        }
    }
    let mut found = vec![];
    pages(dir, &bridge, &mut found);
    for page in found {
        let Ok(html) = std::fs::read(&page) else { continue };
        if let Some(at) = html.windows(SHIM_TAG.len()).position(|w| w == SHIM_TAG) {
            let _ = std::fs::write(&page, [&html[..at], &html[at + SHIM_TAG.len()..]].concat());
        }
    }
    let _ = std::fs::remove_dir_all(&bridge);
    let _ = std::fs::remove_file(dir.join("manifest.original.json"));
}

fn is_staging(p: &Path) -> bool { p.file_name().is_some_and(|n| { let n = n.to_string_lossy(); n.starts_with("staging-") || n.starts_with("old-") }) }

/// The folders Chromium loads at start.
pub fn enabled_dirs() -> Vec<PathBuf> { installed().into_iter().filter(|i| i.enabled).map(|i| i.dir).chain(core_dir()).collect() }

/// Perseus' own extension, beside the installed ones (so not listed with them): its page is where the shell asks
/// Chromium for a page's tab id, which only an extension with `debugger` may (pipe.rs `tab_of`). Written at each start.
fn core_dir() -> Option<PathBuf> {
    let dir = crate::store::profile().join("perseus-core");
    std::fs::create_dir_all(&dir).ok()?;
    let files = [
        ("manifest.json", r#"{"manifest_version":3,"name":"Perseus","version":"1.0","permissions":["debugger"]}"#),
        ("core.html", "<!doctype html><title>Perseus</title>"),
    ];
    for (name, text) in files {
        if std::fs::read_to_string(dir.join(name)).ok().as_deref() != Some(text) {
            std::fs::write(dir.join(name), text).ok()?;
        }
    }
    Some(dir)
}

/// The address of Perseus' own extension's page.
pub fn core_page() -> Option<String> { core_dir().and_then(|d| info(&d).ok()).map(|i| i.page("core.html")) }

/// It captures a tab's sound or picture (`tabCapture`, as Shazam): its popup needs the tab granted and named
/// (`capture.js`).
pub fn captures(i: &Info) -> bool {
    read_manifest(&i.dir).is_ok_and(|m| m.get("permissions").and_then(Value::as_array).is_some_and(|p| p.iter().any(|p| p == "tabCapture")))
}

pub fn set_enabled(info: &Info, on: bool) {
    // The bundled one follows Settings › Block trackers and ads; whoever switches it saves that.
    if is_bundled(info) {
        return;
    }
    let folder = info.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut list: Vec<String> = disabled().into_iter().filter(|f| *f != folder).collect();
    if !on {
        list.push(folder);
    }
    let _ = std::fs::create_dir_all(root());
    let _ = std::fs::write(root().join(DISABLED_FILE), list.join("\n"));
}

pub fn remove(info: &Info) {
    if is_bundled(info) {
        return;
    }
    set_enabled(info, true);
    let _ = std::fs::remove_dir_all(&info.dir);
}

/// Where an install from the Store is (Ask's `ask.store_progress`, plus the question it asks between).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Downloading,
    /// Downloaded and checked, waiting on "Add extension" (`abilities`).
    Asking,
    Installed,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub id: String,
    pub name: String,
    pub stage: Stage,
    pub received: u64,
    /// 0 while the size is unknown.
    pub total: u64,
    /// What it can do, in Chromium's words, and the sites it asks for.
    pub abilities: Vec<String>,
    pub sites: Vec<String>,
    pub error: String,
}

impl Progress {
    pub fn new(id: &str, name: &str) -> Progress {
        Progress { id: id.into(), name: name.into(), stage: Stage::Downloading, received: 0, total: 0, abilities: vec![], sites: vec![], error: String::new() }
    }
}

/// What an extension's manifest asks for, as Chromium's install prompt words it: the abilities, then the sites (none
/// when it asks for every site, which is an ability of its own).
pub fn abilities(m: &Map<String, Value>) -> (Vec<String>, Vec<String>) {
    let strings = |v: Option<&Value>| -> Vec<String> { v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default() };
    let perms = strings(m.get("permissions"));
    let mut hosts = strings(m.get("host_permissions"));
    // Manifest v2 put hosts among the permissions; content scripts' matches reach sites too.
    hosts.extend(perms.iter().filter(|p| p.contains("://") || *p == "<all_urls>").cloned());
    if let Some(cs) = m.get("content_scripts").and_then(Value::as_array) {
        for s in cs {
            hosts.extend(strings(s.get("matches")));
        }
    }
    let all = hosts.iter().any(|h| h == "<all_urls>" || h.starts_with("*://*/") || h.starts_with("http://*/") || h.starts_with("https://*/") || h.starts_with("*://*"));
    let mut out = vec![];
    if all {
        out.push("Read and change all your data on all websites".to_string());
    }
    let has = |p: &str| perms.iter().any(|x| x == p);
    for (p, words) in [
        ("debugger", "Access the page debugger backend"),
        ("history", "Read and change your browsing history on all your signed-in devices"),
        ("tabs", "Read your browsing history"),
        ("bookmarks", "Read and change your bookmarks"),
        ("downloads", "Manage your downloads"),
        ("clipboardRead", "Read data you copy and paste"),
        ("clipboardWrite", "Modify data you copy and paste"),
        ("geolocation", "Detect your physical location"),
        ("management", "Manage your apps, extensions, and themes"),
        ("nativeMessaging", "Communicate with cooperating native applications"),
        ("notifications", "Display notifications"),
        ("privacy", "Change your privacy-related settings"),
        ("proxy", "Read and change all your data on all websites"),
        ("declarativeNetRequest", "Block content on any page"),
        ("topSites", "Read a list of your most frequently visited websites"),
        ("pageCapture", "Read and change all your data on all websites"),
        ("desktopCapture", "Capture content of your screen"),
        ("tabCapture", "Read and change all your data on all websites"),
    ] {
        if has(p) && !out.iter().any(|o| o == words) && !(p == "tabs" && has("history")) {
            out.push(words.to_string());
        }
    }
    let mut sites: Vec<String> = vec![];
    if !all {
        for h in &hosts {
            let site = h.split("://").nth(1).unwrap_or(h).split('/').next().unwrap_or("").trim_start_matches("*.").to_string();
            if !site.is_empty() && !sites.contains(&site) {
                sites.push(site);
            }
        }
    }
    (out, sites)
}

/// Downloads an extension from the Chrome Web Store, checks it is the one asked for and signed by its publisher, and
/// unpacks it to one side, its name and what it asks for read into `progress` (then `Stage::Asking`):
/// [`finish_store_install`] puts it in place, [`discard_store_install`] forgets it.
pub fn fetch_from_store(id: &str, progress: &std::sync::Mutex<Progress>) -> Result<(), String> {
    if !is_extension_id(id) {
        return Err("that is not an extension id".into());
    }
    let response = ureq::get(&format!("{STORE_DOWNLOAD}{id}%26uc")).call().map_err(|e| format!("the download failed ({e})"))?;
    progress.lock().unwrap().total = response.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut package = Vec::new();
    let mut reader = response.into_reader().take(MAX_DOWNLOAD);
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut chunk).map_err(|e| format!("the download failed ({e})"))?;
        if n == 0 {
            break;
        }
        package.extend_from_slice(&chunk[..n]);
        progress.lock().unwrap().received = package.len() as u64;
        crate::web::wake_ui();
    }
    let (key, zip) = crx::open_crx(&package, id)?;
    crx::check_zip(zip)?;
    let root = root();
    let staging = root.join(format!("staging-{id}"));
    let archive = root.join(format!("staging-{id}.zip"));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let done = std::fs::write(&archive, zip).map_err(|e| e.to_string()).and_then(|()| unzip(&archive, &staging)).and_then(|()| {
        // The key keeps the Store's id when Chromium loads the folder unpacked: without it the id comes from the path.
        let mut m = read_manifest(&staging)?;
        m.insert("key".into(), base64::engine::general_purpose::STANDARD.encode(key).into());
        std::fs::write(staging.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap_or_default()).map_err(|e| e.to_string())?;
        let (abilities, sites) = abilities(&m);
        let mut p = progress.lock().unwrap();
        let fallback = p.name.clone();
        p.name = localized(&staging, &m, m.get("name").and_then(Value::as_str).unwrap_or(&fallback));
        (p.abilities, p.sites, p.stage) = (abilities, sites, Stage::Asking);
        Ok(())
    });
    let _ = std::fs::remove_file(&archive);
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    done
}

/// Puts a fetched extension in place, over an older copy.
pub fn finish_store_install(id: &str) -> Result<Info, String> {
    let root = root();
    let staging = root.join(format!("staging-{id}"));
    // An update: Chromium lets go of the running copy's files first.
    if root.join(id).is_dir() && crate::pipe::ready() {
        let _ = crate::pipe::unload(id);
    }
    let done = put_in_place(&staging, &root.join(id));
    let _ = std::fs::remove_dir_all(&staging);
    done
}

pub fn discard_store_install(id: &str) {
    if is_extension_id(id) {
        let _ = std::fs::remove_dir_all(root().join(format!("staging-{id}")));
    }
}

/// The installs pinned to the toolbar, by id; read once, since the toolbar asks every frame and only `set_pinned` writes.
static PINNED: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);
pub fn pinned() -> Vec<String> {
    PINNED.lock().unwrap().get_or_insert_with(|| std::fs::read_to_string(root().join("pinned.txt")).unwrap_or_default().lines().filter(|l| !l.is_empty()).map(str::to_string).collect()).clone()
}

pub fn set_pinned(id: &str, on: bool) {
    let mut list: Vec<String> = pinned().into_iter().filter(|p| p != id).collect();
    if on {
        list.push(id.to_string());
    }
    let _ = std::fs::create_dir_all(root());
    let _ = std::fs::write(root().join("pinned.txt"), list.join("\n"));
    *PINNED.lock().unwrap() = Some(list);
}

/// Copies an extension's folder in (an unpacked one, in development), over an earlier copy of the same folder.
pub fn install_folder(source: &Path) -> Result<Info, String> {
    read_manifest(source)?;
    let name: String = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let root = root();
    let staging = root.join(format!("staging-{name}"));
    let _ = std::fs::remove_dir_all(&staging);
    let done = copy_tree(source, &staging).and_then(|()| put_in_place(&staging, &root.join(format!("unpacked-{name}"))));
    let _ = std::fs::remove_dir_all(&staging);
    done
}

fn put_in_place(staging: &Path, dest: &Path) -> Result<Info, String> {
    // Nothing to put in: the copy in place stays.
    if !staging.join("manifest.json").is_file() {
        return Err("the downloaded copy is gone; add it again".into());
    }
    // The old copy moves aside whole, then goes: deleting it in place stops partway at a file Chromium holds open,
    // and leaves a folder with some of its files (a `_locales` folder without its messages, which Chromium refuses).
    if dest.exists() {
        let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("old");
        let aside = dest.with_file_name(format!("old-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&aside);
        // Chromium lets go of an unloaded extension's files a moment later.
        let mut moved = std::fs::rename(dest, &aside);
        for _ in 0..10 {
            if moved.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            moved = std::fs::rename(dest, &aside);
        }
        moved.map_err(|e| format!("the earlier copy is in use ({e}); restart the browser and add it again"))?;
        let _ = std::fs::remove_dir_all(&aside);
    }
    std::fs::rename(staging, dest).map_err(|e| e.to_string())?;
    let i = info(dest)?;
    bridge_manager(&i);
    Ok(i)
}

/// Copies a tree, refusing links: one could reach outside the folder and hand the extension any file.
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(from).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let dest = to.join(entry.file_name());
        if kind.is_symlink() {
            return Err("the folder has a link in it".into());
        } else if kind.is_dir() {
            copy_tree(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), dest).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Unpacks with the `tar` Windows has had since Windows 10, which reads zip files too. By its full path, so no
/// other `tar` on the PATH is run.
fn unzip(archive: &Path, into: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let system = std::env::var_os("SystemRoot").ok_or("no Windows folder")?;
    let output = std::process::Command::new(PathBuf::from(system).join(r"System32\tar.exe"))
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("the package could not be unpacked".into());
    }
    Ok(())
}

/// Windows' folder picker, over the browser window.
pub fn pick_folder(owner: Option<isize>) -> Option<PathBuf> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};
    unsafe {
        // Already set up on the window's thread, most likely; then this only says so.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        dialog.Show(owner.map(|h| HWND(h as _))).ok()?;
        let name = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as _));
        path.map(PathBuf::from)
    }
}

/// Windows' file picker for one picture, over the browser window.
pub fn pick_image(owner: Option<isize>) -> Option<PathBuf> { pick_file(owner, "Images", "*.png;*.jpg;*.jpeg;*.webp;*.gif;*.bmp", None) }

/// Windows' file picker for one of `kinds` ("*.csv"), called `name`; with `save`, where to put one so called.
pub fn pick_file(owner: Option<isize>, name: &str, kinds: &str, save: Option<&str>) -> Option<PathBuf> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FileOpenDialog, FileSaveDialog, IFileDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileDialog = CoCreateInstance(if save.is_some() { &FileSaveDialog } else { &FileOpenDialog }, None, CLSCTX_INPROC_SERVER).ok()?;
        let (name, spec) = (HSTRING::from(name), HSTRING::from(kinds));
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }]).ok()?;
        let options = dialog.GetOptions().ok()? | FOS_FORCEFILESYSTEM;
        match save {
            Some(file) => {
                dialog.SetFileName(&HSTRING::from(file)).ok()?;
                dialog.SetDefaultExtension(&HSTRING::from(kinds.trim_start_matches("*."))).ok()?;
                dialog.SetOptions(options).ok()?;
            }
            None => dialog.SetOptions(options | FOS_FILEMUSTEXIST).ok()?,
        }
        dialog.Show(owner.map(|h| HWND(h as _))).ok()?;
        let name = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as _));
        path.map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_bridge_comes_out_and_the_rest_stays() {
        let dir = std::env::temp_dir().join(format!("perseus-unbridge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("orbit_bridge")).unwrap();
        std::fs::create_dir_all(dir.join("popup")).unwrap();
        std::fs::write(dir.join("orbit_bridge/shim.js"), "x").unwrap();
        std::fs::write(dir.join("orbit_worker.js"), "importScripts('/orbit_bridge/shim.js', '/bg.js');").unwrap();
        std::fs::write(dir.join("manifest.original.json"), r#"{"name":"A","background":{"service_worker":"bg.js"}}"#).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"name":"A","key":"K","background":{"service_worker":"orbit_worker.js"}}"#).unwrap();
        std::fs::write(dir.join("popup/index.html"), r#"<html><head><script src="/orbit_bridge/shim.js"></script><title>A</title></head></html>"#).unwrap();
        unbridge(&dir);
        let m: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(m["background"]["service_worker"], "bg.js");
        assert_eq!(m["key"], "K", "its other changes stay");
        assert_eq!(std::fs::read_to_string(dir.join("popup/index.html")).unwrap(), "<html><head><title>A</title></head></html>");
        assert!(!dir.join("orbit_bridge").exists() && !dir.join("orbit_worker.js").exists() && !dir.join("manifest.original.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_extension_gets_the_tabs_fix_and_only_managers_the_shim() {
        let dir = std::env::temp_dir().join(format!("perseus-bridge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"name":"A","background":{"service_worker":"sw.js","type":"module"}}"#).unwrap();
        bridge(&dir, false).unwrap();
        let worker = std::fs::read_to_string(dir.join(WRAPPER)).unwrap();
        assert!(worker.contains("import '/perseus/tabs.js';") && !worker.contains("shim.js") && worker.ends_with("import '/sw.js';\n"));
        bridge(&dir, true).unwrap();
        let worker = std::fs::read_to_string(dir.join(WRAPPER)).unwrap();
        assert!(worker.contains("import '/perseus/shim.js';") && worker.ends_with("import '/sw.js';\n"), "{worker}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_pages_name_their_extension() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        assert_eq!(store_id(&format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{id}?hl=en")).as_deref(), Some(id));
        assert_eq!(store_id("https://chromewebstore.google.com/category/extensions"), None);
        assert_eq!(clean_path("../x.html"), None);
        assert_eq!(clean_path("./popup/index.html").as_deref(), Some("popup/index.html"));
    }

    #[test]
    fn an_update_replaces_the_old_copy_whole() {
        let tmp = std::env::temp_dir().join(format!("perseus-ext-update-{}", std::process::id()));
        let (staging, dest) = (tmp.join("staging-x"), tmp.join("x"));
        for (dir, locale) in [(&dest, "mr"), (&staging, "en")] {
            std::fs::create_dir_all(dir.join("_locales").join(locale)).unwrap();
            std::fs::write(dir.join("_locales").join(locale).join("messages.json"), "{}").unwrap();
            std::fs::write(dir.join("manifest.json"), r#"{"name":"X","version":"1"}"#).unwrap();
        }
        // A file of the old copy held open, as Chromium holds a running extension's: refused, the old copy whole.
        let held = std::fs::File::open(dest.join("manifest.json")).unwrap();
        assert!(put_in_place(&staging, &dest).is_err());
        assert!(dest.join("_locales/mr/messages.json").is_file() && staging.is_dir());
        drop(held);
        put_in_place(&staging, &dest).unwrap();
        assert!(dest.join("_locales/en/messages.json").is_file() && !dest.join("_locales/mr").exists());
        assert!(!staging.exists());
        // A second go, its copy already moved in: refused, and what is in place stays.
        assert!(put_in_place(&staging, &dest).is_err());
        assert!(dest.join("manifest.json").is_file());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_tab_capturing_popup_gets_the_capture_script_first_once() {
        let dir = std::env::temp_dir().join(format!("perseus-capture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"name":"S","version":"1","permissions":["tabCapture"],"action":{"default_popup":"p.html"}}"#).unwrap();
        std::fs::write(dir.join("p.html"), "<!doctype html><html><HEAD lang=x><header></header><script src=a.js></script></head></html>").unwrap();
        let i = info(&dir).unwrap();
        assert!(captures(&i));
        bridge_capture(&i).unwrap();
        bridge_capture(&i).unwrap();
        let html = std::fs::read_to_string(dir.join("p.html")).unwrap();
        assert_eq!(html, format!("<!doctype html><html><HEAD lang=x>{CAPTURE_TAG}<header></header><script src=a.js></script></head></html>"));
        assert!(dir.join("perseus/capture.js").is_file());
        // Without tabCapture, nothing changes.
        std::fs::write(dir.join("manifest.json"), r#"{"name":"S","version":"1","action":{"default_popup":"q.html"}}"#).unwrap();
        std::fs::write(dir.join("q.html"), "<p>").unwrap();
        bridge_capture(&info(&dir).unwrap()).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("q.html")).unwrap(), "<p>");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_without_a_key_gets_its_id_from_its_path() {
        let a = id_for_path(Path::new(r"c:\ext\one"));
        assert_eq!(a, id_for_path(Path::new(r"C:\ext\one")), "the drive letter's case doesn't count");
        assert!(is_extension_id(&a));
        assert_ne!(a, id_for_path(Path::new(r"C:\ext\two")));
    }

    /// Over the network, into `%LOCALAPPDATA%\Perseus Shell`: run with LOCALAPPDATA set to a scratch folder, then start
    /// the browser on it and look for both ids in its Preferences, to see Chromium load them with the ids given here.
    #[test]
    #[ignore]
    fn installs_from_the_store_and_a_folder() {
        let progress = std::sync::Mutex::new(Progress::new("ddkjiahejlhfcafbddmgiahcphecmpfh", "uBlock Origin Lite"));
        fetch_from_store("ddkjiahejlhfcafbddmgiahcphecmpfh", &progress).unwrap();
        assert_eq!(progress.lock().unwrap().stage, Stage::Asking);
        let lite = finish_store_install("ddkjiahejlhfcafbddmgiahcphecmpfh").unwrap();
        assert_eq!(lite.id, "ddkjiahejlhfcafbddmgiahcphecmpfh", "the key put in its manifest keeps the Store's id");
        let src = std::env::temp_dir().join("shell-unpacked-demo");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("manifest.json"), r#"{"manifest_version":3,"name":"Demo","version":"1","action":{"default_popup":"p.html"}}"#).unwrap();
        std::fs::write(src.join("p.html"), "<p>Hello from the popup</p>").unwrap();
        let demo = install_folder(&src).unwrap();
        println!("unpacked id {}", demo.id);
        assert_eq!(installed().len(), 2);
    }

    #[test]
    fn the_install_question_words_what_a_manifest_asks_for() {
        let m = |s: &str| serde_json::from_str::<Map<String, Value>>(s).unwrap();
        let (a, sites) = abilities(&m(r#"{"permissions":["storage","tabs","declarativeNetRequest"],"host_permissions":["<all_urls>"]}"#));
        assert_eq!(a, ["Read and change all your data on all websites", "Read your browsing history", "Block content on any page"]);
        assert!(sites.is_empty());
        let (a, sites) = abilities(&m(r#"{"content_scripts":[{"matches":["https://*.github.com/*","https://example.com/*"]}]}"#));
        assert!(a.is_empty());
        assert_eq!(sites, ["github.com", "example.com"]);
    }

    #[test]
    fn a_manifest_names_its_popup_and_options() {
        let dir = std::env::temp_dir().join(format!("shell-ext-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("_locales/en")).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"name":"__MSG_n__","version":"1.2","default_locale":"en","action":{"default_popup":"/p.html"},"options_ui":{"page":"o.html"}}"#).unwrap();
        std::fs::write(dir.join("_locales/en/messages.json"), r#"{"N":{"message":"Blocker"}}"#).unwrap();
        let i = info(&dir).unwrap();
        assert_eq!((i.name.as_str(), i.version.as_str(), i.popup.as_deref(), i.options.as_deref()), ("Blocker", "1.2", Some("p.html"), Some("o.html")));
        assert_eq!(i.page("p.html"), format!("chrome-extension://{}/p.html", i.id));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// Perseus' bridge in an extension: a script first in its service worker, and a page the shell keeps hidden to hear
/// it (`ext_bridge/`). Every extension gets `tabs.js`, so its new tabs open; password managers also get the shim, for
/// their windows (unlocking, a passkey) to open in Perseus.
const BRIDGE_DIR: &str = "perseus";
/// The worker the manifest names once the bridge is in: it loads the shim, then the extension's own.
const WRAPPER: &str = "perseus_worker.js";
const BRIDGE_FILES: [(&str, &str); 4] = [
    ("shim.js", include_str!("ext_bridge/shim.js")),
    ("host.js", include_str!("ext_bridge/host.js")),
    ("host.html", include_str!("ext_bridge/host.html")),
    ("tabs.js", include_str!("ext_bridge/tabs.js")),
];

/// The hidden page the shell hears an extension's bridge through.
pub fn bridge_host(id: &str) -> String { format!("chrome-extension://{id}/{BRIDGE_DIR}/host.html") }

fn bridge_manager(i: &Info) {
    if let Err(e) = bridge(&i.dir, crate::passwords::manager_of(&i.name).is_some()).and_then(|_| bridge_capture(i)) {
        eprintln!("no bridge in {}: {e}", i.dir.display());
    }
}

const CAPTURE_TAG: &str = "<script src=\"/perseus/capture.js\"></script>";

/// Puts `capture.js` first in the popup of an extension that `captures`, right after its `<head>` (or first).
fn bridge_capture(i: &Info) -> Result<(), String> {
    let Some(popup) = i.popup.as_deref().filter(|_| captures(i)) else { return Ok(()) };
    let here = i.dir.join(BRIDGE_DIR);
    std::fs::create_dir_all(&here).map_err(|e| e.to_string())?;
    let script = include_str!("ext_bridge/capture.js");
    if std::fs::read_to_string(here.join("capture.js")).ok().as_deref() != Some(script) {
        std::fs::write(here.join("capture.js"), script).map_err(|e| e.to_string())?;
    }
    let page = i.dir.join(popup);
    let html = std::fs::read_to_string(&page).map_err(|e| e.to_string())?;
    if html.contains(CAPTURE_TAG) {
        return Ok(());
    }
    let lower = html.to_ascii_lowercase();
    // `<head>` or `<head …>`, not `<header>`.
    let head = lower.match_indices("<head").map(|(h, _)| h).find(|h| lower[h + 5..].starts_with(|c: char| c == '>' || c.is_ascii_whitespace()));
    let at = head.and_then(|h| html[h..].find('>').map(|e| h + e + 1)).unwrap_or(0);
    std::fs::write(&page, format!("{}{CAPTURE_TAG}{}", &html[..at], &html[at..])).map_err(|e| e.to_string())
}

/// Puts the bridge in `dir`, or brings it up to date: the manifest's worker becomes a wrapper that loads the shim, then
/// the extension's own worker (named in `perseus/original.txt` once the manifest names the wrapper).
fn bridge(dir: &Path, manager: bool) -> Result<(), String> {
    use sha2::Digest as _;
    let mut m = read_manifest(dir)?;
    let Some(worker) = m.get("background").and_then(|b| b.get("service_worker")).and_then(Value::as_str).map(str::to_string) else { return Ok(()) };
    let here = dir.join(BRIDGE_DIR);
    std::fs::create_dir_all(&here).map_err(|e| e.to_string())?;
    // Ours: the wrapper, or the one first put in the bridge's folder (which broke Bitwarden, below).
    let ours = |w: &str| w.ends_with(WRAPPER) || w == format!("{BRIDGE_DIR}/worker.js");
    let original = if ours(&worker) {
        std::fs::read_to_string(here.join("original.txt")).map_err(|e| e.to_string())?.trim().to_string()
    } else {
        std::fs::write(here.join("original.txt"), &worker).map_err(|e| e.to_string())?;
        worker.clone()
    };
    let original = clean_path(original.trim_start_matches('/')).ok_or("its worker's path is odd")?;
    // Beside the extension's own worker: a bundle finds its other files from the worker's address (Bitwarden's
    // security engine was looked for in perseus/ and never loaded, and its popup waited for good).
    let wrapper = match original.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/{WRAPPER}"),
        None => WRAPPER.to_string(),
    };
    let _ = std::fs::remove_file(here.join("worker.js"));
    let scripts: &[&str] = if manager { &["tabs.js", "shim.js"] } else { &["tabs.js"] };
    // Chromium keeps a worker's scripts until its own file changes: the scripts' hash on the first line makes it change.
    let mut digest = sha2::Sha256::new();
    for (name, text) in BRIDGE_FILES.iter().filter(|(name, _)| scripts.contains(name)) {
        digest.update(name.as_bytes());
        digest.update(text.as_bytes());
    }
    let hash: String = digest.finalize()[..8].iter().map(|b| format!("{b:02x}")).collect();
    let module = m.get("background").and_then(|b| b.get("type")).and_then(Value::as_str) == Some("module");
    let body = if module {
        let imports: String = scripts.iter().map(|s| format!("import '/{BRIDGE_DIR}/{s}';\n")).collect();
        format!("// Perseus' bridge {hash}\n{imports}import '/{original}';\n")
    } else {
        let list: Vec<String> = scripts.iter().map(|s| format!("'/{BRIDGE_DIR}/{s}'")).collect();
        format!("// Perseus' bridge {hash}\nimportScripts({}, '/{original}');\n", list.join(", "))
    };
    let files = BRIDGE_FILES.iter().map(|&(name, text)| (here.join(name), text)).chain([(dir.join(&wrapper), body.as_str())]);
    for (path, text) in files {
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
            std::fs::write(&path, text).map_err(|e| e.to_string())?;
        }
    }
    if worker != wrapper {
        m["background"]["service_worker"] = wrapper.into();
        std::fs::write(dir.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap_or_default()).map_err(|e| e.to_string())?;
    }
    Ok(())
}
