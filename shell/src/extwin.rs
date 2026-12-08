//! An extension's own window (a password manager's unlock or passkey one), opened over the page as Ask opens it: the
//! page in a dark frame with its address on top, and round buttons beside it to close it, open it as a tab or beside
//! the page. Its requests come from the extension's worker through the bridge (`ext_bridge/`), heard on a hidden page
//! of the extension (`EXT_HOST`); closing the window tells the extension, as Chrome's would.
use crate::draw::{self, icon, text, W};
use crate::theme::{fade, lerp_color, ty, C};
use crate::{Act, App, EXT_HOST, EXT_WINDOW};
use eframe::egui::{self, Align2, Color32, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

pub struct ExtWindow {
    /// The extension's window id, as the extension knows it.
    pub win: i64,
    pub url: String,
    pub size: Vec2,
    pub opened: f64,
}

const HEAD: f32 = 32.0;
const INSET: f32 = 4.0;
const BUTTON: f32 = 34.0;

/// Keeps the chosen manager's hidden page open (the bridge speaks through it), and notices the window closing itself.
pub fn tick(app: &mut App) {
    let want = (!crate::store::private())
        .then(|| app.manager())
        .and_then(|m| app.exts.iter().find(|e| e.enabled && crate::passwords::manager_of(&e.name) == Some(m)))
        .filter(|e| e.dir.join("perseus").join("host.html").is_file())
        .map(|e| e.id.clone());
    if want != app.ext_host {
        if app.web.has(EXT_HOST) {
            app.web.close(EXT_HOST);
        }
        if let Some(id) = &want {
            app.web.open(EXT_HOST, &crate::ext::bridge_host(id));
        }
        app.ext_host = want;
        close(app, false);
    }
    if app.ext_window.is_some() && app.web.read(EXT_WINDOW, |s| s.closed) == Some(true) {
        close(app, true);
    }
}

/// What the extension's worker said, from its hidden page: open a window of its own, or close it.
pub fn heard(app: &mut App, json: &str) {
    let Some(host) = app.ext_host.clone() else { return };
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let Some(win) = v["id"].as_i64() else { return };
    match v["kind"].as_str() {
        Some("open") => {
            let url = v["url"].as_str().unwrap_or_default();
            // Its own pages only.
            if !url.starts_with(&format!("chrome-extension://{host}/")) {
                return;
            }
            if let Some(old) = app.ext_window.take() {
                if old.win != win {
                    tell(app, serde_json::json!({ "kind": "closed", "id": old.win }));
                }
            }
            let n = |k: &str, d: f64| v[k].as_f64().unwrap_or(d) as f32;
            app.web.open(EXT_WINDOW, url);
            app.ext_window = Some(ExtWindow { win, url: url.to_string(), size: Vec2::new(n("width", 400.0), n("height", 630.0)), opened: app.a.now });
            tell(app, serde_json::json!({ "kind": "ack", "id": win }));
        }
        Some("close") if app.ext_window.as_ref().is_some_and(|w| w.win == win) => {
            app.ext_window = None;
            app.web.close(EXT_WINDOW);
        }
        _ => {}
    }
}

fn tell(app: &App, message: serde_json::Value) { app.web.run_js(EXT_HOST, &format!("perseusSend({message})")); }

/// Closes the window; `told`: the extension hears it closed (not when it closed it itself).
fn close(app: &mut App, told: bool) {
    let Some(w) = app.ext_window.take() else { return };
    app.web.close(EXT_WINDOW);
    if told {
        tell(app, serde_json::json!({ "kind": "closed", "id": w.win }));
    }
}

/// The frame and the page in it: as big as the extension asked, within the window, over the page's upper middle.
pub fn frame(app: &App, screen: Rect) -> Option<(Rect, Rect)> {
    let w = app.ext_window.as_ref()?;
    let size = Vec2::new(w.size.x.clamp(300.0, 560.0), w.size.y.clamp(200.0, (screen.height() - HEAD - 120.0).max(200.0)));
    let outer = Vec2::new(size.x + 2.0 * INSET, size.y + HEAD + INSET);
    let at = Pos2::new(screen.center().x - outer.x / 2.0 - BUTTON / 2.0, (screen.top() + 90.0).min(screen.bottom() - outer.y - 16.0).max(screen.top() + 8.0));
    let outer = Rect::from_min_size(at, outer);
    Some((outer, Rect::from_min_size(Pos2::new(outer.left() + INSET, outer.top() + HEAD), size)))
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let Some((outer, page)) = frame(app, crate::overlay::screen(app)) else { return };
    let url = app.ext_window.as_ref().map(|w| w.url.clone()).unwrap_or_default();
    let k = crate::anim::OUT.at(((app.a.now - app.ext_window.as_ref().map(|w| w.opened).unwrap_or(0.0)) * 1000.0 / 160.0).min(1.0) as f32, 0.18);
    if k < 1.0 {
        ctx.request_repaint();
    }
    let dark = Color32::from_rgb(0x1e, 0x1e, 0x1f);
    let mut act = None;
    egui::Area::new(Id::new("ext_window")).order(Order::Foreground).fixed_pos(outer.min).show(ctx, |ui| {
        ui.allocate_rect(outer, Sense::click());
        let p = ui.painter().clone();
        draw::shadow(&p, outer, draw::cr(12), &draw::sh_overlay(), k);
        p.rect_filled(outer, draw::cr(12), dark);
        p.rect_stroke(outer, draw::cr(12), Stroke::new(1.0, Color32::from_white_alpha(22)), StrokeKind::Inside);
        let cy = outer.top() + HEAD / 2.0 + 1.0;
        icon(ui, "globe", Pos2::new(outer.left() + 18.0, cy), 13.0, Color32::from_white_alpha(150));
        // The address as Ask shows it: the host bright, the rest dim.
        let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(&url);
        let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, String::new()));
        let room = outer.width() - 30.0 - 40.0;
        let hr = text(ui, &p, Pos2::new(outer.left() + 32.0, cy), Align2::LEFT_CENTER, host, ty::NOTE, W::Medium, Color32::from_white_alpha(230), Some(room));
        if hr.width() < room - 20.0 {
            text(ui, &p, Pos2::new(hr.right(), cy), Align2::LEFT_CENTER, &path, ty::NOTE, W::Regular, Color32::from_white_alpha(120), Some(room - hr.width()));
        }
        let lr = Rect::from_center_size(Pos2::new(outer.right() - 20.0, cy), Vec2::splat(24.0));
        let (res, h) = app.hot(ui, lr, "ext_window_link", Sense::click());
        p.rect_filled(lr, draw::cr(6), Color32::from_white_alpha((h * 20.0) as u8));
        icon(ui, "link", lr.center(), 13.0, lerp_color(Color32::from_white_alpha(150), Color32::WHITE, h));
        if res.clicked() {
            act = Some(Act::Copy(url.clone()));
        }
        p.rect_filled(page.expand(0.5), draw::cr(9), Color32::from_rgb(0x12, 0x12, 0x14));
    });
    // The buttons, a column beside the frame (an area of their own, so the page under the gap stays).
    let col = Rect::from_min_size(Pos2::new(outer.right() + 10.0, outer.top()), Vec2::new(BUTTON, 4.0 * (BUTTON + 6.0)));
    let mut which = None;
    egui::Area::new(Id::new("ext_window_buttons")).order(Order::Foreground).fixed_pos(col.min).show(ctx, |ui| {
        ui.allocate_rect(Rect::from_min_size(col.min, Vec2::new(BUTTON, 3.0 * (BUTTON + 6.0))), Sense::hover());
        let p = ui.painter().clone();
        for (i, (glyph, tip)) in [("x", "Close"), ("maximize-2", "Open in a tab"), ("columns-2", "Open beside this page")].into_iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(col.left(), col.top() + i as f32 * (BUTTON + 6.0)), Vec2::splat(BUTTON));
            let (res, h) = app.hot(ui, r, &format!("ext_window_b{i}"), Sense::click());
            p.circle_filled(r.center(), BUTTON / 2.0, fade(lerp_color(Color32::from_rgb(0x26, 0x26, 0x28), Color32::from_rgb(0x3a, 0x3a, 0x3d), h), k));
            p.circle_stroke(r.center(), BUTTON / 2.0, Stroke::new(1.0, Color32::from_white_alpha(18)));
            icon(ui, glyph, r.center(), 15.0, fade(Color32::from_white_alpha(225), k));
            let res = res.on_hover_text(crate::l10n::t(tip));
            if res.clicked() {
                which = Some(i);
            }
        }
    });
    if let Some(a) = act {
        app.push(a);
    }
    match which {
        Some(0) => close(app, true),
        // As a tab the page goes on talking to the extension: the window it was in isn't said to be closed.
        Some(1) => {
            close(app, false);
            app.push(Act::OpenTab(url));
        }
        Some(2) => {
            let beside = app.active;
            close(app, false);
            app.push(Act::OpenTab(url));
            app.push(Act::Split(beside));
        }
        _ => {}
    }
}
