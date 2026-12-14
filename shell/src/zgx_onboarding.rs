//! The first run in the zgx shell (onboarding.rs's setup; ui/onboarding.luau draws it): whether it's due, the
//! pictures it shows (its light, the mark, the browsers' marks) and the import of the browsers ticked, off the UI thread.
use crate::import::{self, Found, Source};
use std::sync::mpsc;

/// Setup's window, and the browser's once it's done (onboarding.rs).
pub const WINDOW: (f32, f32) = (880.0, 580.0);
pub const BROWSER: (f32, f32) = (1280.0, 860.0);

/// `--onboarding` shows it anyway; a private window never. A profile used before it was asked has had its first run.
pub fn due() -> bool {
    if std::env::args().any(|a| a == "--onboarding" || a.starts_with("--onboarding=")) {
        return true;
    }
    if crate::store::private() {
        return false;
    }
    let set = crate::store::load_settings();
    set.is_empty() || set.iter().any(|(k, v)| k == "onboarded" && v == "0")
}

/// The step to open on, `--onboarding=<page>`, for a look at one.
pub fn start_page() -> String {
    std::env::args().find_map(|a| a.strip_prefix("--onboarding=").map(str::to_string)).unwrap_or_else(|| "splash".into())
}

fn rgba(img: &eframe::egui::ColorImage) -> (u32, u32, Vec<u8>) {
    let px = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    (img.size[0] as u32, img.size[1] as u32, px)
}

/// Each browser's mark: Ask's picture of it, else its own program's icon (onboarding.rs `logo`).
pub fn mark(id: &str) -> Option<(u32, u32, Vec<u8>)> {
    // A channel (Chrome Beta, Edge Dev, Brave Nightly…) wears its browser's mark.
    let base = match id.split('_').next() {
        Some(b @ ("chrome" | "edge" | "brave")) => b,
        _ => id,
    };
    let bundled: Option<&[u8]> = match base {
        "chrome" => Some(include_bytes!("../assets/onboarding/chrome.png")),
        "edge" => Some(include_bytes!("../assets/onboarding/edge.png")),
        "brave" => Some(include_bytes!("../assets/onboarding/brave.png")),
        "vivaldi" => Some(include_bytes!("../assets/onboarding/vivaldi.png")),
        "firefox" => Some(include_bytes!("../assets/onboarding/firefox.png")),
        "arc" => Some(include_bytes!("../assets/onboarding/arc.png")),
        "helium" => Some(include_bytes!("../assets/onboarding/helium.png")),
        "comet" => Some(include_bytes!("../assets/onboarding/comet.png")),
        "zen" => Some(include_bytes!("../assets/onboarding/zen.png")),
        _ => None,
    };
    if let Some(png) = bundled {
        let img = image::load_from_memory(png).ok()?.to_rgba8();
        return Some((img.width(), img.height(), img.into_raw()));
    }
    crate::win::exe_icon(&import::exe(id)?, 64).map(|i| rgba(&i))
}

/// Setup's pictures: `spot`, the light falling from above the window's top (white, its strength in the alpha, a
/// little noise against banding), and the mark as a white figure, `mark` and `mark_happy`.
pub fn pictures() -> Vec<(&'static str, (u32, u32, Vec<u8>))> {
    let (w, h) = (WINDOW.0 as u32, WINDOW.1 as u32);
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    let mut seed = 0x9E37_79B9u32;
    for y in 0..h {
        for x in 0..w {
            let dx = (x as f32 - w as f32 / 2.0) / (w as f32 * 0.42);
            let dy = (y as f32 + h as f32 * 0.12) / (h as f32 * 0.62);
            let d = (dx * dx + dy * dy).sqrt();
            let glow = (1.0 - d).max(0.0).powf(1.8) * 0.13;
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let a = (glow * 255.0 + (seed % 100) as f32 / 100.0 - 0.5).clamp(0.0, 255.0) as u8;
            px.extend_from_slice(&[255, 255, 255, a]);
        }
    }
    let mut out = vec![("spot", (w, h, px))];
    for (name, png) in [("mark", &include_bytes!("../assets/mark.png")[..]), ("mark_happy", &include_bytes!("../assets/mark_happy.png")[..])] {
        if let Ok(img) = image::load_from_memory(png).map(|i| i.to_rgba8()) {
            out.push((name, (img.width(), img.height(), img.into_raw())));
        }
    }
    out
}

/// What an import says as it goes: `job` its row in setup, `None` from Settings; `got` none yet as it starts.
pub struct Heard {
    pub job: Option<usize>,
    pub name: &'static str,
    pub got: Option<Result<Found, String>>,
}

/// Reads the browsers given one after another, off the UI thread (the history and bookmarks are taken on it).
pub fn read(sources: Vec<Source>, setup: bool, tx: mpsc::Sender<Heard>) {
    std::thread::spawn(move || {
        for (i, s) in sources.iter().enumerate() {
            let job = setup.then_some(i);
            let _ = tx.send(Heard { job, name: s.name, got: None });
            crate::web::wake_ui();
            let _ = tx.send(Heard { job, name: s.name, got: Some(import::read(s)) });
            crate::web::wake_ui();
        }
    });
}

/// A row of setup's import (onboarding.rs `JobState`).
#[derive(Clone)]
pub struct Job {
    pub id: &'static str,
    pub name: &'static str,
    /// queued, active, done or failed.
    pub state: &'static str,
    pub pages: usize,
    pub marks: usize,
    pub error: String,
}

pub fn json(on: bool, page: &str, sources: &[Source], marked: &[&str], jobs: &[Job]) -> String {
    let sources: Vec<_> = sources.iter().map(|s| serde_json::json!({"id": s.id, "name": s.name, "mark": marked.contains(&s.id)})).collect();
    let jobs: Vec<_> = jobs.iter().map(|j| serde_json::json!({"id": j.id, "name": j.name, "state": j.state, "pages": j.pages, "marks": j.marks, "error": j.error, "mark": marked.contains(&j.id)})).collect();
    serde_json::json!({"on": on, "page": page, "sources": sources, "jobs": jobs, "system": crate::l10n::system()}).to_string()
}

/// A look at the import's rows (`--onboarding=importing`): one done, one going, the rest queued.
pub fn demo_jobs(sources: &[Source]) -> Vec<Job> {
    sources.iter().enumerate().map(|(i, s)| {
        let (state, pages, marks) = match i { 0 => ("done", 1284, 37), 1 => ("active", 0, 0), _ => ("queued", 0, 0) };
        Job { id: s.id, name: s.name, state, pages, marks, error: String::new() }
    }).collect()
}
