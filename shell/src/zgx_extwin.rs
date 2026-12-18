//! An extension's own window in the zgx shell (extwin.rs without the egui App): a password manager's unlock or passkey
//! page, asked for by its worker through the bridge (`ext_bridge/`) heard on its hidden page (`EXT_HOST`), shown over
//! the page's upper middle; ui/extwin.luau draws its frame where `frame` says.
use crate::web::Web;
use crate::{EXT_HOST, EXT_WINDOW};
use egui::{pos2, vec2, Rect};

pub const HEAD: f32 = 32.0;
pub const INSET: f32 = 4.0;
pub const BUTTON: f32 = 34.0;
/// The window's id when it's a peek: a link from another app shown over the tab (Settings › General › Open in).
const PEEK: i64 = -1;

#[derive(Default)]
pub struct ExtWin {
    /// The manager extension whose bridge page is open.
    host: Option<String>,
    /// The window: the extension's id for it, its page, the size it asked for.
    pub win: Option<(i64, String, f32, f32)>,
    looked: Option<std::time::Instant>,
}

impl ExtWin {
    /// Every couple of seconds: keeps the chosen manager's bridge page open, in the window that `leads` (wins.rs); and
    /// notices the window closing itself.
    pub fn tick(&mut self, web: &mut Web, manager: &str, leads: bool) {
        if self.win.is_some() && web.read(EXT_WINDOW, |s| s.closed) == Some(true) {
            self.close(web, true);
        }
        if self.looked.is_some_and(|t| t.elapsed().as_secs_f32() < 2.0) {
            return;
        }
        self.looked = Some(std::time::Instant::now());
        let want = (leads && !crate::store::private())
            .then(crate::ext::installed)
            .and_then(|exts| exts.into_iter().find(|e| e.enabled && crate::passwords::manager_of(&e.name) == Some(manager)))
            .filter(|e| e.dir.join("perseus").join("host.html").is_file())
            .map(|e| e.id);
        if want != self.host {
            if web.has(EXT_HOST) { web.close(EXT_HOST) }
            if let Some(id) = &want { web.open(EXT_HOST, &crate::ext::bridge_host(id)) }
            self.host = want;
            self.close(web, false);
        }
    }

    /// What the worker said: open a window of its own (its own pages only), or close it.
    pub fn heard(&mut self, web: &mut Web, json: &str) {
        let Some(host) = self.host.clone() else { return };
        let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
        let Some(win) = v["id"].as_i64() else { return };
        match v["kind"].as_str() {
            Some("open") => {
                let url = v["url"].as_str().unwrap_or_default();
                if !url.starts_with(&format!("chrome-extension://{host}/")) { return }
                if let Some(old) = self.win.take() {
                    if old.0 != win { tell(web, serde_json::json!({ "kind": "closed", "id": old.0 })) }
                }
                let n = |k: &str, d: f64| v[k].as_f64().unwrap_or(d) as f32;
                web.open(EXT_WINDOW, url);
                self.win = Some((win, url.to_string(), n("width", 400.0), n("height", 630.0)));
                tell(web, serde_json::json!({ "kind": "ack", "id": win }));
            }
            Some("close") if self.win.as_ref().is_some_and(|w| w.0 == win) => {
                self.win = None;
                web.close(EXT_WINDOW);
            }
            _ => {}
        }
    }

    /// A peek at `url` over the page, in place of any window open.
    pub fn peek(&mut self, web: &mut Web, url: &str) {
        self.close(web, true);
        web.open(EXT_WINDOW, url);
        self.win = Some((PEEK, url.to_string(), 0.0, 0.0));
    }

    /// Closes the window; `told`: the extension hears it closed (not when it closed it itself, or it went to a tab).
    pub fn close(&mut self, web: &mut Web, told: bool) {
        let Some(w) = self.win.take() else { return };
        web.close(EXT_WINDOW);
        if told && w.0 != PEEK { tell(web, serde_json::json!({ "kind": "closed", "id": w.0 })) }
    }

    /// The frame and the page in it, in the window `screen`: as big as asked, within the window, over the upper middle.
    /// A peek takes most of the page's card (`card`) instead, centred on it.
    pub fn frame(&self, screen: Rect, card: Rect) -> Option<(Rect, Rect)> {
        let (id, _, w, h) = self.win.as_ref()?;
        let screen = if *id == PEEK { card } else { screen };
        let size = if *id == PEEK {
            // A peek: most of the window, room left for its buttons.
            vec2((screen.width() - 2.0 * BUTTON - 60.0).clamp(320.0, 1100.0), (screen.height() - HEAD - 60.0).max(200.0))
        } else {
            vec2(w.clamp(300.0, 560.0), h.clamp(200.0, (screen.height() - HEAD - 120.0).max(200.0)))
        };
        let outer = vec2(size.x + 2.0 * INSET, size.y + HEAD + INSET);
        let top = if *id == PEEK { screen.top() + 24.0 } else { screen.top() + 90.0 };
        let at = pos2(screen.center().x - outer.x / 2.0 - BUTTON / 2.0, top.min(screen.bottom() - outer.y - 16.0).max(screen.top() + 8.0));
        let outer = Rect::from_min_size(at, outer);
        Some((outer, Rect::from_min_size(pos2(outer.left() + INSET, outer.top() + HEAD), size)))
    }
}

fn tell(web: &Web, message: serde_json::Value) { web.run_js(EXT_HOST, &format!("perseusSend({message})")) }
