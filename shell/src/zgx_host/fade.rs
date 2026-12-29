//! The screen through black as a page takes it, or gives it back (a video's fullscreen button), as Firefox has it: the
//! window and the page change size while nothing shows.
use super::*;
use std::time::Instant;

const DARKEN: Duration = Duration::from_millis(150);
/// Black this long after the change, for the page to lay itself out at its new size.
const HOLD: Duration = Duration::from_millis(120);
const LIGHTEN: Duration = Duration::from_millis(200);

pub(super) struct Fade {
    curtain: HWND,
    since: Instant,
    /// When the window changed, in the dark.
    changed: Option<Instant>,
}

#[derive(PartialEq, Debug)]
pub(super) enum Step { Going, Change, Done }

impl Fade {
    /// A black curtain over the screen `parent` is on, clear yet. `None` with motion reduced (here or in Windows): no fade.
    pub fn new(parent: HWND) -> Option<Fade> {
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, GetStockObject, MonitorFromWindow, BLACK_BRUSH, HBRUSH, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        let mut moves = windows::core::BOOL(1);
        unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut moves).cast()), Default::default()); }
        if setting("reduce_motion") == "1" || !moves.as_bool() { return None }
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let curtain = unsafe {
            if !GetMonitorInfoW(MonitorFromWindow(parent, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() { return None }
            let r = mi.rcMonitor;
            // A class of our own: Windows' "black" box (SS_BLACKRECT) takes a colour of the theme's, a grey. Fails harmlessly once made.
            let class = windows::core::w!("PerseusFade");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: class, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() });
            // The pointer and the keyboard go through it.
            CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, class, None,
                WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, None, None).ok()?
        };
        unsafe {
            let _ = SetLayeredWindowAttributes(curtain, COLORREF(0), 0, LWA_ALPHA);
            let _ = ShowWindow(curtain, SW_SHOWNOACTIVATE);
        }
        Some(Fade { curtain, since: Instant::now(), changed: None })
    }

    /// Each turn: how dark it is now. `Change`, once: the window may change, unseen.
    pub fn step(&mut self) -> Step {
        let (dark, step) = shade(self.since.elapsed(), self.changed.map(|c| c.elapsed()));
        if step == Step::Change { self.changed = Some(Instant::now()) }
        unsafe { let _ = SetLayeredWindowAttributes(self.curtain, COLORREF(0), (dark * 255.0) as u8, LWA_ALPHA); }
        step
    }
}

unsafe extern "system" fn plain(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe { DefWindowProcW(hwnd, msg, w, l) } }

impl Drop for Fade {
    fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.curtain); } }
}

fn shade(since: Duration, changed: Option<Duration>) -> (f32, Step) {
    let part = |t: Duration, of: Duration| (t.as_secs_f32() / of.as_secs_f32()).min(1.0);
    match changed {
        None if since < DARKEN => (part(since, DARKEN), Step::Going),
        None => (1.0, Step::Change),
        Some(t) if t < HOLD => (1.0, Step::Going),
        Some(t) if t < HOLD + LIGHTEN => (1.0 - part(t - HOLD, LIGHTEN), Step::Going),
        Some(_) => (0.0, Step::Done),
    }
}

#[test]
fn the_window_changes_once_and_in_the_dark() {
    let ms = Duration::from_millis;
    assert_eq!(shade(ms(0), None), (0.0, Step::Going));
    assert_eq!(shade(ms(400), None), (1.0, Step::Change));
    assert_eq!(shade(ms(410), Some(ms(10))), (1.0, Step::Going));
    assert!(shade(ms(600), Some(ms(220))).0 < 0.6);
    assert_eq!(shade(ms(900), Some(ms(500))), (0.0, Step::Done));
}
