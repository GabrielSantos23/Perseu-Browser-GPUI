//! Downloads: the list, where they go, and what is done to them.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum DlState {
    Going,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct Download {
    pub id: u32,
    pub name: String,
    pub path: String,
    pub received: u64,
    pub total: u64,
    pub state: DlState,
    /// Where it came from.
    pub url: String,
    /// From a private window: shown in those alone.
    pub private: bool,
    /// When it started, and when it ended (0 while it runs), in seconds since 1970.
    pub start: f64,
    pub end: f64,
    /// Bytes a second, as CEF last measured.
    pub speed: u64,
    pub paused: bool,
}

pub fn unix_now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// Pause, resume or cancel one under way.
pub fn download_op(id: u32, op: &str) {
    if let Some((_, cb)) = DL_CALLBACKS.lock().unwrap().iter().find(|(i, _)| *i == id) {
        match op {
            "pause" => cb.0.pause(),
            "resume" => cb.0.resume(),
            _ => cb.0.cancel(),
        }
    }
}

/// Takes one off the list (the file stays).
pub fn remove_download(id: u32) { DOWNLOADS.lock().unwrap().retain(|d| d.id != id) }

/// Takes every one that isn't running off the list (`downloads`' own).
pub fn clear_downloads() {
    let private = crate::store::private();
    DOWNLOADS.lock().unwrap().retain(|d| d.state == DlState::Going || d.private != private)
}

pub(super) static DOWNLOADS: Mutex<Vec<Download>> = Mutex::new(Vec::new());
pub(super) static DL_CALLBACKS: Mutex<Vec<(u32, AnyThread<DownloadItemCallback>)>> = Mutex::new(Vec::new());

/// This run's downloads, newest first: the private windows' in one, the others' in the rest.
pub fn downloads() -> Vec<Download> {
    let private = crate::store::private();
    DOWNLOADS.lock().unwrap().iter().rev().filter(|d| d.private == private).cloned().collect()
}

/// The downloads folder, `%USERPROFILE%\Downloads`.
/// Where downloads go: the folder Settings › General › Downloads picked (`download_dir`) while it's there, else Downloads.
pub fn download_dir() -> std::path::PathBuf {
    let picked = saved_setting("download_dir");
    if !picked.is_empty() && std::path::Path::new(&picked).is_dir() {
        return picked.into();
    }
    std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_default().join("Downloads")
}
/// `name` in `dir`, numbered " (2)", " (3)"… past files already there.
pub(super) fn unique_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let name = if name.trim().is_empty() { "download" } else { name };
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    let mut path = dir.join(name);
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    path
}

wrap_download_handler! {
    pub(super) struct PageDownloads {
        state: Shared,
    }

    impl DownloadHandler {
        /// cef-rs's default here says no; CEF's says yes.
        fn can_download(&self, _browser: Option<&mut Browser>, _url: Option<&CefString>, _method: Option<&CefString>) -> ::std::os::raw::c_int { 1 }

        /// Straight into the downloads folder, as browsers do now, unless Settings asks where each one goes.
        fn on_before_download(&self, _browser: Option<&mut Browser>, item: Option<&mut DownloadItem>, suggested_name: Option<&CefString>, callback: Option<&mut BeforeDownloadCallback>) -> ::std::os::raw::c_int {
            let (Some(item), Some(callback)) = (item, callback) else { return 0 };
            let dir = download_dir();
            let _ = std::fs::create_dir_all(&dir);
            let path = unique_path(&dir, &string(suggested_name));
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let url = userfree(&item.url());
            DOWNLOADS.lock().unwrap().push(Download { id: item.id(), name: name.clone(), path: path.to_string_lossy().into(), received: 0, total: 0, state: DlState::Going, url, private: self.state.lock().unwrap().private, start: unix_now(), end: 0.0, speed: 0, paused: false });
            // Settings › General › Ask where to save each file: Windows' Save As, starting there.
            callback.cont(Some(&path.to_string_lossy().as_ref().into()), (saved_setting("ask_download") == "1") as i32);
            push_from(&self.state, Event::DownloadStarted(name));
            1
        }

        fn on_download_updated(&self, _browser: Option<&mut Browser>, item: Option<&mut DownloadItem>, callback: Option<&mut DownloadItemCallback>) {
            let Some(item) = item else { return };
            let id = item.id();
            let state = if item.is_complete() != 0 { DlState::Done } else if item.is_canceled() != 0 { DlState::Cancelled } else if item.is_interrupted() != 0 { DlState::Failed } else { DlState::Going };
            {
                let mut cbs = DL_CALLBACKS.lock().unwrap();
                cbs.retain(|(i, _)| *i != id);
                if let (DlState::Going, Some(cb)) = (&state, callback) {
                    cbs.push((id, AnyThread(cb.clone())));
                }
            }
            if let Some(d) = DOWNLOADS.lock().unwrap().iter_mut().find(|d| d.id == id) {
                d.received = item.received_bytes().max(0) as u64;
                d.total = item.total_bytes().max(0) as u64;
                let path = userfree(&item.full_path());
                if !path.is_empty() {
                    d.path = path;
                }
                d.speed = item.current_speed().max(0) as u64;
                d.paused = item.is_paused() != 0;
                if state != DlState::Going && d.end == 0.0 {
                    d.end = unix_now();
                }
                d.state = state;
            }
            wake();
        }
    }
}

