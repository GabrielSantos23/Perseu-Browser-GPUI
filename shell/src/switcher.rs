//! The tab switcher (Ask's features/tabswitcher.luau): Ctrl+Tab held shows a row of tab cards over the page, the
//! space's tabs from the last used, five at a time. The selection starts on the second card, so a tap of Ctrl+Tab
//! flips back to the last tab without the row showing at all. Tab and Shift+Tab step it, the pointer selects, a click
//! takes a card, Esc cancels, and letting go of Ctrl switches to the selected one.
use crate::anim::OUT;
use crate::draw::{self, text, W};
use crate::overlay::screen;
use crate::theme::{fade, lerp_color, radius, ty, C};
use crate::{Act, App, Kind};
use eframe::egui::{self, Align2, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

/// A Ctrl+Tab let go within this (seconds) switches without the row showing.
const TAP: f64 = 0.2;
/// How many cards show at once.
const SHOWN: usize = 5;
const CARD_W: f32 = 208.0;
const PIC_H: f32 = 130.0;
const GAP: f32 = 12.0;

pub struct Switcher {
    /// The space's tabs, the active one first, then by when they were last in front.
    pub order: Vec<u32>,
    pub sel: usize,
    pub opened: f64,
    /// Where the pointer was as the row opened: a card under a still pointer waits for it to move.
    pub pointer: Option<Pos2>,
    /// The first card shown: it moves only as far as keeps the selection in view, so a card picked by the pointer
    /// doesn't slide the row under it.
    pub first: usize,
    /// Frames the left button has been down for: a press that isn't on the row cancels it.
    pub pressed: u8,
}

/// Ctrl+Tab (back: with Shift): opens the switcher on the last tab used, or steps it.
pub fn step(app: &mut App, back: bool, pointer: Option<Pos2>) {
    if let Some(s) = &mut app.switcher {
        let n = s.order.len();
        s.sel = if back { (s.sel + n - 1) % n } else { (s.sel + 1) % n };
        return;
    }
    let mut order: Vec<&crate::Tab> = app.tabs.iter().filter(|t| t.space == app.space).collect();
    order.sort_by(|a, b| (b.id == app.active).cmp(&(a.id == app.active)).then(b.used.total_cmp(&a.used)));
    let order: Vec<u32> = order.into_iter().map(|t| t.id).collect();
    if order.len() < 2 {
        return;
    }
    let sel = if back { order.len() - 1 } else { 1 };
    app.switcher = Some(Switcher { order, sel, opened: app.a.now, pointer, first: 0, pressed: 0 });
}

fn held(vk: i32) -> bool { unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) as u16 & 0x8000 != 0 } }

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let Some(s) = &app.switcher else { return };
    let (order, mut sel, opened, still, first) = (s.order.clone(), s.sel, s.opened, s.pointer, s.first);
    // Ctrl and Esc are read from the keyboard itself: the page may hold the focus.
    if held(0x1B) {
        app.switcher = None;
        return;
    }
    if !held(0x11) {
        app.switcher = None;
        if let Some(&id) = order.get(sel) {
            app.push(Act::Activate(id));
        }
        return;
    }
    // Ctrl is still down: look again next frame.
    app.live(ctx, true, 0);
    let age = app.a.now - opened;
    if age < TAP {
        return;
    }
    let k = OUT.at(((age - TAP) * 1000.0 / 180.0).min(1.0) as f32, 0.18);
    let scr = screen(app);
    let n = order.len();
    let count = n.min(SHOWN).min(((scr.width() - 80.0) / (CARD_W + GAP)).floor().max(1.0) as usize);
    let first = window(first, sel, count, n);
    let row_w = count as f32 * CARD_W + (count - 1) as f32 * GAP;
    let card_h = PIC_H + 40.0;
    let body = Rect::from_center_size(scr.center(), Vec2::new(row_w + 2.0 * 16.0, card_h + 2.0 * 16.0));
    app.cover(body, radius::XL as f32 + 6.0);
    let pointer = ctx.pointer_hover_pos();
    // A click outside the row cancels it, the page's included: the page's window takes the press itself, so the
    // button is read from the mouse, and a press egui doesn't see on the row a frame later landed elsewhere.
    let pressed = if held(0x01) { app.switcher.as_ref().map_or(0, |s| s.pressed).saturating_add(1) } else { 0 };
    let on_row = ctx.input(|i| i.pointer.any_down() && i.pointer.interact_pos().is_some_and(|p| body.contains(p)));
    if pressed >= 2 && !on_row {
        app.switcher = None;
        return;
    }
    if let Some(s) = &mut app.switcher {
        s.pressed = pressed;
    }
    let moved = pointer.is_some() && pointer != still;
    let mut take = None;
    egui::Area::new(Id::new("tab_switcher")).order(Order::Tooltip).fixed_pos(body.min).show(ctx, |ui| {
        let p = ui.painter().clone();
        let shown = Rect::from_center_size(body.center(), body.size() * (0.97 + 0.03 * k));
        draw::shadow(&p, shown, draw::cr(radius::XL + 6), &draw::sh_overlay(), k);
        p.rect_filled(shown, draw::cr(radius::XL + 6), fade(app.c(C::elevated), k));
        p.rect_stroke(shown, draw::cr(radius::XL + 6), Stroke::new(1.0, fade(app.c(C::line_strong), k)), StrokeKind::Inside);
        ui.allocate_rect(body, Sense::click());
        ui.set_opacity(k);
        let x0 = body.left() + 16.0;
        // One plate slides between the cards.
        let goal = x0 + (sel - first) as f32 * (CARD_W + GAP);
        let px = app.a.to("switcher_plate", goal, 160.0, OUT);
        let plate = Rect::from_min_size(Pos2::new(px - 6.0, body.top() + 10.0), Vec2::new(CARD_W + 12.0, card_h + 12.0));
        p.rect_filled(plate, draw::cr(radius::XL), app.c(C::selected));
        for (slot, i) in (first..first + count).enumerate() {
            let Some(t) = app.tab(order[i]).cloned() else { continue };
            let cr = Rect::from_min_size(Pos2::new(x0 + slot as f32 * (CARD_W + GAP), body.top() + 16.0), Vec2::new(CARD_W, card_h));
            let res = ui.interact(cr, Id::new(("switcher_card", t.id)), Sense::click());
            if res.hovered() && moved {
                sel = i;
            }
            if res.clicked() {
                take = Some(t.id);
            }
            let pic = Rect::from_min_size(cr.min, Vec2::new(CARD_W, PIC_H));
            p.rect_filled(pic, draw::cr(radius::LG), lerp_color(app.c(C::page), t.fav, 0.22));
            let shot = if t.kind == Kind::Web && t.url.starts_with("http") { app.preview(ctx, &t.url) } else { None };
            match &shot {
                Some(tex) => {
                    // The page's top, at the card's shape.
                    let (ta, ra) = (tex.size_vec2().x / tex.size_vec2().y.max(1.0), pic.width() / pic.height());
                    let (uw, uh) = if ta > ra { (ra / ta, 1.0) } else { (1.0, ta / ra) };
                    let uv = Rect::from_min_size(Pos2::new((1.0 - uw) / 2.0, 0.0), Vec2::new(uw, uh));
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(tex)).uv(uv).corner_radius(draw::cr(radius::LG)).paint_at(ui, pic);
                }
                // No picture: its icon large on a wash of its colour.
                None => crate::shell::favicon(app, ui, &t, pic.center(), 32.0),
            }
            p.rect_stroke(pic, draw::cr(radius::LG), Stroke::new(1.0, app.c(C::line)), StrokeKind::Inside);
            crate::shell::favicon(app, ui, &t, Pos2::new(cr.left() + 9.0, pic.bottom() + 20.0), 14.0);
            let title = if t.title.is_empty() { t.host.clone() } else { t.title.clone() };
            let ink = if i == sel { app.c(C::text) } else { app.c(C::text_secondary) };
            text(ui, &p, Pos2::new(cr.left() + 24.0, pic.bottom() + 20.0), Align2::LEFT_CENTER, &title, ty::BODY, W::Medium, ink, Some(CARD_W - 28.0));
        }
        // More past either end: a fade says so.
        for (more, x) in [(first > 0, body.left() + 6.0), (first + count < n, body.right() - 6.0)] {
            if more {
                text(ui, &p, Pos2::new(x, body.center().y), Align2::CENTER_CENTER, "⋯", ty::BODY, W::Regular, app.c(C::text_muted), None);
            }
        }
    });
    if let Some(id) = take {
        app.switcher = None;
        app.push(Act::Activate(id));
        return;
    }
    if let Some(s) = &mut app.switcher {
        s.sel = sel;
        s.first = first;
    }
}

/// The first of `count` cards shown out of `n`, moved from `first` only as far as `sel` needs to be in view.
fn window(first: usize, sel: usize, count: usize, n: usize) -> usize {
    let first = if sel < first { sel } else if sel >= first + count { sel + 1 - count } else { first };
    first.min(n - count)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_row_moves_only_for_a_selection_out_of_view() {
        use super::window;
        assert_eq!(window(0, 3, 5, 9), 0); // a card in view (the pointer's) leaves the row where it is
        assert_eq!(window(0, 5, 5, 9), 1);
        assert_eq!(window(4, 2, 5, 9), 2);
        assert_eq!(window(0, 8, 5, 9), 4); // Shift+Tab to the last
        assert_eq!(window(6, 0, 5, 9), 0); // wrapping to the first
    }
}
