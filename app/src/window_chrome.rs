//! The window's own controls, beyond what gpui exposes. Most of these were
//! macOS ones and do nothing on Windows; what Windows has is at the end.

use gpui::{div, prelude::*, px, rgba, InteractiveElement, IntoElement, Window, WindowControlArea};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::{
        Input::KeyboardAndMouse::ReleaseCapture,
        WindowsAndMessaging::{
            IsZoomed, PostMessageW, ShowWindowAsync, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
            WM_CLOSE, WM_SYSCOMMAND,
        },
    },
};

use crate::style::colors;

pub fn place_traffic_lights(_window: &Window, _offset: f32, _alpha: f32) {}

pub fn hold_size(_window: &Window, _size: Option<(f64, f64)>) {}

pub fn grow_to(_window: &Window, _width: f64, _height: f64) {}

pub fn set_shown(_window: &Window, _shown: bool) {}

pub fn set_traffic_lights_hidden(_window: &Window, _hidden: bool) {}

pub fn make_resizable(_window: &Window) {}

/// Where a window is on the screen, as AppKit has it.
#[derive(Clone, Copy)]
pub struct ScreenFrame;

pub fn screen_frame(_window: &Window) -> Option<ScreenFrame> {
    None
}

pub fn lay_over(_panel: &Window, _over: Option<ScreenFrame>, _cx: &gpui::App) {}

pub fn window_number(_window: &Window) -> Option<isize> {
    None
}

pub fn show_behind(_window: &Window, _front: Option<isize>, _cx: &gpui::App) {}

pub fn show_in_front_quietly(_window: &Window, _cx: &gpui::App) {}

/// Puts a pop-up above every window (`true`), or back among them, as for a
/// file picker that has to show over it. Async: this runs inside gpui's
/// update, and moving a window sends it messages there and then.
pub fn float_over_everything(window: &Window, over: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE,
    };
    let Some(hwnd) = hwnd(window) else { return };
    let after = if over { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: a live window of ours.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

pub fn tell_the_screen_now() {}

pub fn set_ground(_window: &Window, _color: Option<u32>) {}

/// Where the pointer is in the window's client area, wherever it is: over a
/// page's own window or a caption button, gpui hears of no move. `None`
/// outside the window.
pub fn pointer_in(window: &Window) -> Option<gpui::Point<gpui::Pixels>> {
    use windows::Win32::{
        Foundation::POINT, Graphics::Gdi::ScreenToClient, UI::WindowsAndMessaging::GetCursorPos,
    };
    let hwnd = hwnd(window)?;
    let mut at = POINT::default();
    // SAFETY: a live window of ours, and a point to write to.
    unsafe {
        GetCursorPos(&mut at).ok()?;
        ScreenToClient(hwnd, &mut at).ok().ok()?;
    }
    let scale = window.scale_factor();
    let at = gpui::point(px(at.x as f32 / scale), px(at.y as f32 / scale));
    let size = window.viewport_size();
    (at.x >= px(0.) && at.y >= px(0.) && at.x < size.width && at.y < size.height).then_some(at)
}

/// Moves a window's top left corner to `origin`, on the screen, keeping its
/// size. Async, as everything done from inside gpui's update here.
pub fn move_to(window: &Window, origin: gpui::Point<gpui::Pixels>) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    };
    let Some(hwnd) = hwnd(window) else { return };
    let scale = window.scale_factor();
    // SAFETY: a live window of ours.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            (f32::from(origin.x) * scale).round() as i32,
            (f32::from(origin.y) * scale).round() as i32,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

fn hwnd(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// Starts moving the window with the pointer, as a press on a title bar
/// does. gpui has no window move of its own on Windows.
///
/// A move command, not a made-up press on the caption: gpui would take that
/// press as a second click and maximize the window. Posted, not sent: the
/// move is a modal loop that runs until the button comes up, and run from
/// here it would be inside gpui's update.
pub fn start_move(window: &Window) {
    /// `SC_MOVE | HTCAPTION`: a move that follows the pointer.
    const SC_DRAGMOVE: usize = 0xF012;
    let Some(hwnd) = hwnd(window) else { return };
    // SAFETY: the window is ours and live; the system runs the move loop.
    unsafe {
        let _ = ReleaseCapture();
        let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_DRAGMOVE), LPARAM(0));
    }
}

/// Maximizes the window, or puts it back, as a double click on a title bar
/// does. Async for the same reason as `start_move`: resizing sends gpui
/// messages, and this runs inside its update.
pub fn toggle_maximized(window: &Window) {
    let Some(hwnd) = hwnd(window) else { return };
    // SAFETY: a live window of ours.
    unsafe {
        let shown = if IsZoomed(hwnd).as_bool() {
            SW_RESTORE
        } else {
            SW_MAXIMIZE
        };
        let _ = ShowWindowAsync(hwnd, shown);
    }
}

/// How tall a window's title bar is, as Windows draws its own; none in
/// fullscreen.
pub fn titlebar_height(window: &Window) -> f32 {
    if window.is_fullscreen() {
        0.
    } else {
        TITLEBAR_HEIGHT
    }
}

pub const TITLEBAR_HEIGHT: f32 = 20.;
/// Windows' caption buttons are this wide, the full height of the bar.
const CONTROL_WIDTH: f32 = 40.;
/// The red Windows gives a close button under the pointer.
const CLOSE_HOVER: u32 = 0xC42B1CFF;

/// What a caption button does when it gets a click of gpui's own, which is
/// when Windows had not yet been told it is a caption button: the pointer
/// came straight off a page.
#[derive(Clone, Copy)]
enum Caption {
    Minimize,
    Maximize,
    Close,
}

impl Caption {
    fn press(self, window: &Window) {
        let Some(hwnd) = hwnd(window) else { return };
        // SAFETY: a live window of ours. Async and posted, as everything
        // done from inside gpui's update here: see `start_move`. A close
        // goes through WM_CLOSE, so the window can still ask first.
        unsafe {
            match self {
                Caption::Minimize => {
                    let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
                }
                Caption::Maximize => toggle_maximized(window),
                Caption::Close => {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
}

/// Minimize, maximize (or restore) and close, at the right of a title bar,
/// as Windows draws its own. Windows itself answers each: they are its
/// caption buttons, so maximize offers snap layouts and close asks the
/// window as its own close button does. They fill their parent's height.
pub fn controls(maximized: bool) -> impl IntoElement {
    let button =
        |id: &'static str, glyph: &'static str, label: &'static str, area, caption: Caption| {
            div()
                .id(id)
                .group(id)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w(px(CONTROL_WIDTH))
                .h_full()
                // Centred between the window's top and the page below, which
                // starts a margin under the bar.
                .pt(px(5.))
                .role(gpui::Role::Button)
                .window_control_area(area)
                .aria_label(label)
                // Never a press on whatever drags the window around it.
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, _| caption.press(window))
                .child(
                    gpui::svg()
                        .path(gpui::SharedString::from(format!("icons/{glyph}.svg")))
                        .size(px(12.))
                        .text_color(rgba(colors().text_dim))
                        .group_hover(id, |style| style.text_color(gpui::white())),
                )
        };
    let (glyph, label) = if maximized {
        ("copy", "Restore")
    } else {
        ("square", "Maximize")
    };
    div()
        .flex()
        .flex_shrink_0()
        .h_full()
        .child(
            button(
                "window-minimize",
                "minus",
                "Minimize",
                WindowControlArea::Min,
                Caption::Minimize,
            )
            .hover(|style| style.bg(rgba(colors().glass_hover))),
        )
        .child(
            button(
                "window-maximize",
                glyph,
                label,
                WindowControlArea::Max,
                Caption::Maximize,
            )
            .hover(|style| style.bg(rgba(colors().glass_hover))),
        )
        .child(
            button(
                "window-close",
                "x",
                "Close",
                WindowControlArea::Close,
                Caption::Close,
            )
            .hover(|style| style.bg(rgba(CLOSE_HOVER))),
        )
}
