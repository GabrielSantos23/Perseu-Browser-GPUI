//! The windowed backend: CEF renders into its own child `HWND` of gpui's
//! window, exactly as Chrome renders a tab. Chromium presents to the screen
//! itself and handles scrolling, input and IME natively.
//!
//! What gpui gives up: it cannot draw over the page, because the page is a
//! child window above gpui's composition surface (see
//! `patches/gpui-windows.patch`).
//!
//! CEF's window sits inside a clip window of ours. The clip is what follows
//! gpui's layout, and its window region rounds the page's corners and cuts
//! the holes gpui draws through; a click in a hole falls through to gpui's
//! window, as it is outside the clip.
//!
//! Every Win32 call here runs from the pump (see `Shared::apply_native`),
//! never from inside gpui's layout or paint: Chromium can pump messages
//! inside window changes, and gpui re-entered from there panics.

use std::{cell::Cell, cell::RefCell, ffi::c_void};

use gpui::{Bounds, Pixels, Size, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, MapWindowPoints,
            SetWindowRgn, HRGN, RGN_DIFF,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{GetFocus, SetFocus},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GetAncestor, GetForegroundWindow,
                GetParent, GetWindowRect, IsChild, IsIconic, IsWindowVisible, RegisterClassW,
                SetParent, SetWindowPos, ShowWindow, GA_ROOT, SWP_NOACTIVATE, SWP_NOMOVE,
                SWP_NOZORDER, SW_HIDE, SW_SHOWNA, WINDOW_EX_STYLE, WNDCLASSW, WS_CHILD,
                WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_VISIBLE,
            },
        },
    },
};

fn hwnd(pointer: *mut c_void) -> HWND {
    HWND(pointer)
}

/// Whether this CEF tells Chromium a windowed page is hidden itself, as
/// `cef-windowed-was-hidden.patch` makes it do.
fn cef_hides_pages() -> bool {
    static PATCHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PATCHED.get_or_init(|| super::passwords::symbol(c"perseus_windowed_was_hidden").is_some())
}

/// gpui's window, which CEF's window is made a child of.
pub(crate) fn parent_view(window: &Window) -> Option<*mut c_void> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as *mut c_void),
        _ => None,
    }
}

/// CEF's window of a browser that has no [`NativeView`] around it: one that
/// could not be wrapped, or whose wrapper was already taken away.
pub(crate) struct LooseView(HWND);

impl LooseView {
    /// From `BrowserHost::window_handle`.
    pub(crate) fn hold(page: *mut c_void) -> Option<Self> {
        (!page.is_null()).then(|| Self(hwnd(page)))
    }

    /// Destroys CEF's window, which is what CEF waits for to finish closing
    /// the browser once `do_close` has said 1.
    pub(crate) fn dispose(self) {
        // SAFETY: a window of this thread; destroying one already gone fails
        // harmlessly.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// What the clip's region is made from, kept so any one of them can change.
struct ClipState {
    radius: Cell<f32>,
    veiled: Cell<bool>,
    /// Holes in the clip's own coordinates, physical pixels, with radii.
    holes: RefCell<Vec<(RECT, i32)>>,
    /// The clip's place and size and the page's size, last set.
    frame: Cell<Option<[i32; 6]>>,
    /// What the region last given was made from. Each new region is a
    /// repaint of the page, so one that would change nothing is not given.
    region: RefCell<Option<Region>>,
    /// CEF's window is down to nothing while the page is hidden: see
    /// [`NativeView::shrink`].
    shrunk: Cell<bool>,
}

#[derive(PartialEq)]
struct Region {
    width: i32,
    height: i32,
    diameter: i32,
    veiled: bool,
    holes: Vec<(RECT, i32)>,
}

/// CEF's window, inside a clip window of ours in gpui's window.
#[derive(Clone, Copy)]
pub(crate) struct NativeView {
    page: HWND,
    clip: HWND,
    host: HWND,
    /// Owned by the clip: made in `wrap`, freed in `dispose`.
    state: *const ClipState,
}

/// The clip's window class: a bare window that draws nothing of its own.
fn clip_class() -> windows::core::PCWSTR {
    static REGISTERED: std::sync::Once = std::sync::Once::new();
    let name = w!("OrbitPageClip");
    REGISTERED.call_once(|| {
        unsafe extern "system" fn proc(
            window: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            // SAFETY: the default handling, for every message.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        // SAFETY: a class with a valid window procedure and a static name.
        unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
                lpszClassName: name,
                ..Default::default()
            };
            RegisterClassW(&class);
        }
    });
    name
}

impl NativeView {
    /// Moves CEF's window into a new clip window, rounded to `corner_radius`,
    /// in its place in gpui's window.
    pub(crate) fn wrap(page: *mut c_void, corner_radius: f32) -> Option<Self> {
        if page.is_null() {
            return None;
        }
        let page = hwnd(page);
        // SAFETY: CEF's window is a live child of gpui's, on this thread.
        unsafe {
            let host = GetParent(page).ok()?;
            let mut rect = RECT::default();
            GetWindowRect(page, &mut rect).ok()?;
            let mut corners = [
                windows::Win32::Foundation::POINT {
                    x: rect.left,
                    y: rect.top,
                },
                windows::Win32::Foundation::POINT {
                    x: rect.right,
                    y: rect.bottom,
                },
            ];
            MapWindowPoints(None, Some(host), &mut corners);
            let clip = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                clip_class(),
                None,
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_VISIBLE,
                corners[0].x,
                corners[0].y,
                corners[1].x - corners[0].x,
                corners[1].y - corners[0].y,
                Some(host),
                None,
                None,
                None,
            )
            .ok()?;
            SetParent(page, Some(clip)).ok()?;
            let _ = SetWindowPos(
                page,
                None,
                0,
                0,
                corners[1].x - corners[0].x,
                corners[1].y - corners[0].y,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let state = Box::into_raw(Box::new(ClipState {
                radius: Cell::new(corner_radius),
                veiled: Cell::new(false),
                holes: RefCell::new(Vec::new()),
                frame: Cell::new(None),
                region: RefCell::new(None),
                shrunk: Cell::new(false),
            }));
            let view = Self {
                page,
                clip,
                host,
                state,
            };
            view.apply_region();
            Some(view)
        }
    }

    fn state(&self) -> &ClipState {
        // SAFETY: freed only in `dispose`, which consumes the last copy.
        unsafe { &*self.state }
    }

    /// Physical pixels per gpui pixel, for gpui's window.
    fn scale(&self) -> f32 {
        // SAFETY: a live window.
        let dpi = unsafe { GetDpiForWindow(self.host) };
        if dpi == 0 {
            1.
        } else {
            dpi as f32 / 96.
        }
    }

    /// gpui's window the page is in, to compare with `parent_view`.
    pub(crate) fn host_ptr(&self) -> *mut c_void {
        self.host.0
    }

    /// Moves the page, clip and all, into another gpui window. Its frame is
    /// the caller's to set again.
    pub(crate) fn move_to(&mut self, host: *mut c_void) {
        let host = hwnd(host);
        if host == self.host {
            return;
        }
        // SAFETY: both are live windows of this thread.
        if unsafe { SetParent(self.clip, Some(host)) }.is_ok() {
            self.host = host;
            // Its coordinates are the new window's now: place it afresh.
            self.state().frame.set(None);
        }
    }

    pub(crate) fn set_corner_radius(&self, radius: f32) {
        self.state().radius.set(radius);
        self.apply_region();
    }

    /// Places the page at `bounds`, in gpui's window coordinates. With
    /// `held`, CEF's window keeps at least that size, its top left corner
    /// pinned, and the clip cuts off the rest. Each of `holes`, a rounded
    /// rect in window coordinates, is cut out of the page so gpui can draw
    /// there.
    pub(crate) fn set_frame(
        &self,
        bounds: Bounds<Pixels>,
        held: Option<Size<Pixels>>,
        holes: &[(Bounds<Pixels>, f32, f32)],
    ) {
        let scale = self.scale();
        let physical = |value: Pixels| (f32::from(value) * scale).round() as i32;
        let (x, y) = (physical(bounds.origin.x), physical(bounds.origin.y));
        let (width, height) = (physical(bounds.size.width), physical(bounds.size.height));
        let (page_width, page_height) = match held {
            Some(held) => (
                width.max(physical(held.width)),
                height.max(physical(held.height)),
            ),
            None => (width, height),
        };
        // shortcut: a hole shows gpui only, where macOS let the page show
        // through it faintly; a layered child window would be needed for that.
        let local: Vec<(RECT, i32)> = holes
            .iter()
            .map(|(hole, radius, _)| {
                let left = physical(hole.origin.x) - x;
                let top = physical(hole.origin.y) - y;
                let rect = RECT {
                    left,
                    top,
                    right: left + physical(hole.size.width),
                    bottom: top + physical(hole.size.height),
                };
                (rect, (radius * scale).round() as i32)
            })
            .filter(|(rect, _)| {
                rect.right > 0 && rect.left < width && rect.bottom > 0 && rect.top < height
            })
            .collect();
        let frame = [x, y, width, height, page_width, page_height];
        // SAFETY: live windows of this thread.
        unsafe {
            if self.state().frame.replace(Some(frame)) == Some(frame) {
                *self.state().holes.borrow_mut() = local;
                self.apply_region();
                return;
            }
            let _ = SetWindowPos(
                self.clip,
                None,
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            if !self.state().shrunk.get() {
                let _ = SetWindowPos(
                    self.page,
                    None,
                    0,
                    0,
                    page_width,
                    page_height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        *self.state().holes.borrow_mut() = local;
        self.apply_region();
    }

    /// Gives the clip its region: rounded, with the holes out, or nothing at
    /// all while veiled.
    fn apply_region(&self) {
        let state = self.state();
        let scale = self.scale();
        // SAFETY: GDI regions made here; the window owns the one it is given.
        unsafe {
            let mut rect = RECT::default();
            if GetWindowRect(self.clip, &mut rect).is_err() {
                return;
            }
            let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
            let wanted = Region {
                width,
                height,
                diameter: (state.radius.get() * scale * 2.).round() as i32,
                veiled: state.veiled.get(),
                holes: state.holes.borrow().clone(),
            };
            if state.region.borrow().as_ref() == Some(&wanted) {
                return;
            }
            *state.region.borrow_mut() = Some(wanted);
            let region: HRGN = if state.veiled.get() {
                CreateRectRgn(0, 0, 0, 0)
            } else {
                let diameter = (state.radius.get() * scale * 2.).round() as i32;
                let region = if diameter > 0 {
                    CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter)
                } else {
                    CreateRectRgn(0, 0, width, height)
                };
                for (hole, radius) in state.holes.borrow().iter() {
                    let cut = CreateRoundRectRgn(
                        hole.left,
                        hole.top,
                        hole.right + 1,
                        hole.bottom + 1,
                        radius * 2,
                        radius * 2,
                    );
                    CombineRgn(Some(region), Some(region), Some(cut), RGN_DIFF);
                    let _ = DeleteObject(cut.into());
                }
                region
            };
            SetWindowRgn(self.clip, Some(region), true);
        }
    }

    /// Takes the page out of the window. Destroying the clip destroys CEF's
    /// window in it, which is what CEF waits for to finish closing.
    pub(crate) fn dispose(self) {
        self.reclaim_keyboard();
        // SAFETY: this consumes the only copy left (`Shared` gave it up), so
        // nothing touches the state again.
        unsafe {
            let _ = DestroyWindow(self.clip);
            drop(Box::from_raw(self.state.cast_mut()));
        }
    }

    /// Keeps the page out of sight (`true`) without hiding its window, or
    /// shows it again. The page lays out, loads and paints as usual
    /// underneath: this is for the moment before a new page has anything of
    /// its own to show.
    pub(crate) fn set_veiled(&self, veiled: bool) {
        if self.state().veiled.replace(veiled) != veiled {
            self.apply_region();
        }
    }

    pub(crate) fn set_hidden(&self, hidden: bool) {
        // SAFETY: a live window of this thread.
        unsafe {
            if hidden {
                self.reclaim_keyboard();
                let _ = ShowWindow(self.clip, SW_HIDE);
                self.shrink(true);
            } else {
                self.shrink(false);
                if !IsWindowVisible(self.clip).as_bool() {
                    let _ = ShowWindow(self.clip, SW_SHOWNA);
                }
            }
        }
    }

    /// On a CEF without `cef-windowed-was-hidden.patch`, Chromium goes on
    /// drawing a hidden page, since only `was_hidden` would tell it and stock
    /// CEF ignores that for a windowed browser. Down to 0x0 it has nothing to
    /// draw. The page lays out again at its size when it comes back.
    ///
    /// shortcut: scripts in a hidden page still run at full speed, and it lays
    /// out twice per tab switch; drop this once every build ships the patched
    /// CEF (docs/codecs.md).
    fn shrink(&self, shrunk: bool) {
        if cef_hides_pages() || self.state().shrunk.replace(shrunk) == shrunk {
            return;
        }
        // Back to the size `set_frame` last gave it, if it has had one yet.
        let size = match shrunk {
            true => Some((0, 0)),
            false => self.state().frame.get().map(|frame| (frame[4], frame[5])),
        };
        if let Some((width, height)) = size {
            // SAFETY: a live window of this thread.
            unsafe {
                let _ = SetWindowPos(
                    self.page,
                    None,
                    0,
                    0,
                    width,
                    height,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE,
                );
            }
        }
    }

    /// A page that goes while it has the keyboard would leave it nowhere;
    /// gpui's window takes it back.
    fn reclaim_keyboard(&self) {
        if self.has_keyboard() && self.in_front() {
            // SAFETY: a live window of this thread.
            unsafe {
                let _ = SetFocus(Some(self.host));
            }
        }
    }

    /// Whether the page has the keyboard: the focused window is CEF's or
    /// one inside it.
    pub(crate) fn has_keyboard(&self) -> bool {
        // SAFETY: plain queries.
        unsafe {
            let focus = GetFocus();
            !focus.is_invalid() && (focus == self.page || IsChild(self.page, focus).as_bool())
        }
    }

    /// Gives the keyboard to the page (`true`) or back to gpui's window.
    pub(crate) fn take_keyboard(&self, page: bool) {
        if !self.in_front() {
            return;
        }
        // SAFETY: live windows of this thread.
        unsafe {
            let _ = SetFocus(Some(if page { self.page } else { self.host }));
        }
    }

    /// Whether the page's window is the one in front. `SetFocus` on a window
    /// that is not brings it to the front too: a pop-up that had just taken
    /// the keyboard (the command bar, a dialog) lost it to the window under
    /// it, closed or took it back, and the two fought over it. Windows gives
    /// a window its focus back when it comes to the front again.
    fn in_front(&self) -> bool {
        // SAFETY: plain queries.
        unsafe { GetAncestor(self.host, GA_ROOT) == GetForegroundWindow() }
    }

    /// Whether the window the page is in is minimized.
    pub(crate) fn window_minimized(&self) -> bool {
        // SAFETY: plain queries.
        unsafe { IsIconic(GetAncestor(self.host, GA_ROOT)).as_bool() }
    }
}
