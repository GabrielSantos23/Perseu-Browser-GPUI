//! The notifications sites show. CEF gives no say in them: Chromium draws each in a box of its own at the screen's
//! corner. So its box is hidden (cloaked), what it says is read through its accessibility tree, and the shell shows it
//! its own way (zgx_host/notes.rs). Chromium keeps the rest: who may notify, how long it stays, what a click does. A box
//! that can't be read (a CEF that builds it otherwise) is left as it is.
use super::*;
use std::time::{Duration, Instant};
use windows::core::Interface as _;
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::{Com::IDispatch, Variant::VARIANT},
    UI::{Accessibility::{AccessibleChildren, AccessibleObjectFromWindow, IAccessible, SetWinEventHook, HWINEVENTHOOK}, HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

/// One as its box says it. `id` is the box's window.
#[derive(Clone, PartialEq, Debug)]
pub struct Notice {
    pub id: isize,
    /// The site's host (and port), or an extension's name.
    pub site: String,
    pub title: String,
    pub body: String,
    pub actions: Vec<String>,
    /// Its picture, if it has one: straight RGBA.
    pub icon: Option<(u32, u32, Vec<u8>)>,
}

#[derive(Clone)]
pub enum Do { Open, Press(usize), Close }

static SHOWN: Mutex<Vec<Notice>> = Mutex::new(Vec::new());
/// Counts the changes to `SHOWN`.
static CHANGES: AtomicU64 = AtomicU64::new(0);
/// The pointer is on the shell's cards: their boxes are kept from timing out.
pub static HELD: AtomicBool = AtomicBool::new(false);

/// Those showing, the newest last, when they changed since `seen`.
pub fn changed(seen: &mut u64) -> Option<Vec<Notice>> {
    let now = CHANGES.load(Ordering::Acquire);
    (now != std::mem::replace(seen, now)).then(|| SHOWN.lock().unwrap().clone())
}

pub fn act(id: isize, what: Do) { post_task(ThreadId::UI, Some(&mut Act::new(id, what))); }

wrap_task! {
    struct Act { id: isize, what: Do }
    impl Task {
        fn execute(&self) {
            if !SHOWN.lock().unwrap().iter().any(|n| n.id == self.id) { return }
            let hwnd = HWND(self.id as _);
            let press = |a: Option<&IAccessible>| if let Some(a) = a { let _ = unsafe { a.accDoDefaultAction(&VARIANT::from(0i32)) }; };
            match (&self.what, Parts::of(hwnd)) {
                (Do::Press(i), Some(p)) => press(p.actions.get(*i)),
                (Do::Close, Some(p)) => press(Some(&p.close)),
                // Its body has no action of its own: a press there, under the header.
                (Do::Open, _) => {
                    let at = (60.0 * scale(hwnd)) as isize;
                    for (m, w) in [(WM_MOUSEMOVE, 0), (WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
                        unsafe { let _ = PostMessageW(Some(hwnd), m, WPARAM(w), LPARAM(at << 16 | at)); }
                    }
                }
                _ => {}
            }
        }
    }
}

wrap_task! {
    struct Look;
    impl Task { fn execute(&self) { look() } }
}

/// From now on, each window this thread (CEF's UI one) shows is looked at as it does.
pub(super) fn watch() {
    use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
    unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_show), GetCurrentProcessId(), GetCurrentThreadId(), WINEVENT_OUTOFCONTEXT); }
}

unsafe extern "system" fn on_show(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 { return }
    let mut class = [0u16; 32];
    let n = GetClassNameW(hwnd, &mut class) as usize;
    let mut r = RECT::default();
    let _ = GetWindowRect(hwnd, &mut r);
    if !String::from_utf16_lossy(&class[..n]).starts_with("Chrome_WidgetWin") || ((r.right - r.left) as f32 / scale(hwnd) - WIDTH).abs() > 1.0 { return }
    // Hidden at once, before it's drawn: what it says is there a moment later.
    cloak_window(hwnd, true);
    let mut new = NEW.lock().unwrap();
    new.retain(|(h, _)| *h != hwnd.0 as isize);
    new.push((hwnd.0 as isize, Instant::now()));
    drop(new);
    if !LOOKING.swap(true, Ordering::Relaxed) { again(20) }
}

/// Shown, and not read yet.
static NEW: Mutex<Vec<(isize, Instant)>> = Mutex::new(Vec::new());
static LOOKING: AtomicBool = AtomicBool::new(false);

fn tell() { CHANGES.fetch_add(1, Ordering::Release); wake_ui(); }
fn again(ms: i64) { post_delayed_task(ThreadId::UI, Some(&mut Look::new()), ms); }

/// While any shows: those just come, what changed in the others (a site shows another in one's place), and those gone.
fn look() {
    let was = SHOWN.lock().unwrap().clone();
    let mut now: Vec<Notice> = was.iter().filter_map(|old| {
        let hwnd = HWND(old.id as _);
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() { return None }
        // Its answer is typed in Chromium's own box.
        if Parts::of(hwnd).is_some_and(|p| p.replying) { cloak_window(hwnd, false); return None }
        if HELD.load(Ordering::Relaxed) { unsafe { let _ = PostMessageW(Some(hwnd), WM_MOUSEMOVE, WPARAM(0), LPARAM(0x000A_000A)); } }
        let mut new = read(hwnd)?;
        // The picture comes a moment after the box, and none is read off one that is on its way out.
        if new.icon.is_none() { new.icon = old.icon.clone() }
        Some(new)
    }).collect();
    let mut new = std::mem::take(&mut *NEW.lock().unwrap());
    new.retain(|(id, since)| {
        let hwnd = HWND(*id as _);
        if let Some(notice) = read(hwnd) {
            now.retain(|n| n.id != *id);
            now.push(notice);
            return false;
        }
        let wait = since.elapsed() < READABLE;
        if !wait { cloak_window(hwnd, false) }
        wait
    });
    let next = if new.is_empty() { 200 } else { 20 };
    let idle = now.is_empty() && new.is_empty();
    NEW.lock().unwrap().extend(new);
    if now != was { *SHOWN.lock().unwrap() = now; tell() }
    LOOKING.store(!idle, Ordering::Relaxed);
    if !idle { again(next) }
}
/// A box that says nothing for this long is another's, or one a new Chromium builds otherwise: shown as it is.
const READABLE: Duration = Duration::from_millis(600);

fn scale(hwnd: HWND) -> f32 { unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0 }

fn cloak_window(hwnd: HWND, on: bool) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    let on = i32::from(on);
    unsafe { let _ = DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, (&raw const on).cast(), 4); }
}

const TEXT_FIELD: i32 = 42;
const BUTTON: i32 = 43;
const CHECK: i32 = 45;
const GROUPING: i32 = 20;

/// A box's tree, by its shape: its names are in Windows' language. The notification, named with its title and text,
/// holds the header (a group: the site's name; settings and close are its last buttons), two checkboxes and Done (the
/// site's settings), the site's own buttons, then the answer's field and its Send.
struct Parts { name: String, site: String, close: IAccessible, actions: Vec<IAccessible>, replying: bool }

impl Parts {
    fn of(hwnd: HWND) -> Option<Parts> {
        let mut root: Option<IAccessible> = None;
        unsafe { AccessibleObjectFromWindow(hwnd, OBJID_CLIENT.0 as u32, &IAccessible::IID, (&raw mut root).cast()) }.ok()?;
        let mut at = root?;
        for _ in 0..2 { at = children(&at).into_iter().next()? }
        let parts = children(&at);
        let header = parts.first().filter(|h| role(h) == GROUPING)?;
        let close = children(header).into_iter().rfind(|b| role(b) == BUTTON)?;
        let roles: Vec<i32> = parts.iter().map(role).collect();
        let shown = |i: usize| parts.get(i).is_some_and(|p| unsafe { p.get_accState(&VARIANT::from(0i32)) }.ok().and_then(|v| i32::try_from(&v).ok()).is_some_and(|s| s as u32 & STATE_INVISIBLE == 0));
        let field = roles.iter().rposition(|r| *r == TEXT_FIELD);
        Some(Parts {
            name: name(&at), site: name(header), close,
            actions: buttons(&roles)?.map(|i| parts[i].clone()).collect(),
            replying: field.is_some_and(|f| shown(f + 1)),
        })
    }
}
const STATE_INVISIBLE: u32 = 0x8000;

/// Where the site's own buttons are among a notification's parts, by their roles.
fn buttons(roles: &[i32]) -> Option<std::ops::Range<usize>> {
    let from = roles.iter().rposition(|r| *r == CHECK)? + 2; // past Done
    let to = roles.iter().rposition(|r| *r == TEXT_FIELD)?;
    (from <= to && roles[from..to].iter().all(|r| *r == BUTTON)).then_some(from..to)
}

fn children(a: &IAccessible) -> Vec<IAccessible> {
    let Ok(n) = (unsafe { a.accChildCount() }) else { return vec![] };
    let mut all = vec![VARIANT::default(); n.max(0) as usize];
    let mut got = 0;
    if all.is_empty() || unsafe { AccessibleChildren(a, 0, &mut all, &mut got) }.is_err() { return vec![] }
    all.iter().take(got as usize).filter_map(|v| IDispatch::try_from(v).ok()?.cast().ok()).collect()
}
fn name(a: &IAccessible) -> String { unsafe { a.get_accName(&VARIANT::from(0i32)) }.map(|s| s.to_string()).unwrap_or_default() }
fn role(a: &IAccessible) -> i32 { unsafe { a.get_accRole(&VARIANT::from(0i32)) }.ok().and_then(|v| i32::try_from(&v).ok()).unwrap_or(0) }

fn read(hwnd: HWND) -> Option<Notice> {
    let p = Parts::of(hwnd)?;
    let (title, body) = p.name.split_once('\n').unwrap_or((&p.name, ""));
    let labels: Vec<String> = p.actions.iter().map(name).collect();
    Some(Notice { id: hwnd.0 as isize, site: p.site.clone(), title: title.into(), body: body.trim().into(), actions: sentence(&labels), icon: picture(hwnd) })
}

/// Chromium has the buttons in capitals ("GERİ ÇEVİR"): back to a sentence's.
/// shortcut: a name in one ("OPEN GITHUB") loses its capitals, as Chromium keeps no other; upgrade with a CEF that says them.
fn sentence(labels: &[String]) -> Vec<String> {
    // Turkish's i has its dot in capitals too, and its I none.
    let turkish = labels.iter().any(|l| l.contains(['İ', 'Ğ', 'Ş']));
    labels.iter().map(|l| {
        if l.chars().any(char::is_lowercase) { return l.clone() }
        let mut chars = l.chars();
        let Some(first) = chars.next() else { return String::new() };
        std::iter::once(first).chain(chars.flat_map(|c| match c {
            'İ' => vec!['i'],
            'I' if turkish => vec!['ı'],
            c => c.to_lowercase().collect(),
        })).collect()
    }).collect()
}

/// The picture at a box's right, under its header, as Windows last had it; none where only the box's own colour is.
fn picture(hwnd: HWND) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::{Foundation::RECT, Graphics::Gdi::*, Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS}};
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
    let (w, h, k) = (r.right - r.left, r.bottom - r.top, scale(hwnd));
    if w <= 0 || h <= 0 { return None }
    let mut px = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bitmap.into());
        let drawn = PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(2)).as_bool(); // PW_RENDERFULLCONTENT
        SelectObject(dc, old);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let lines = GetDIBits(dc, bitmap, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        if !drawn || lines == 0 { return None }
    }
    cut(&px, w as usize, h as usize, k)
}

/// The picture's square out of a box's BGRA pixels, `k` to a point: with the box's colour where the picture is clear,
/// as its edges are mixed with it.
fn cut(px: &[u8], w: usize, h: usize, k: f32) -> Option<(u32, u32, Vec<u8>)> {
    let at = |n: f32| (n * k).round() as usize;
    let (x, y, side) = (w.checked_sub(at(ICON_RIGHT + ICON))?, at(ICON_TOP), at(ICON));
    if y + side > h { return None }
    let pixel = |x: usize, y: usize| &px[(y * w + x) * 4..][..3];
    let ground = pixel(at(8.0), y);
    let out: Vec<u8> = (0..side * side).flat_map(|i| {
        let p = pixel(x + i % side, y + i / side);
        [p[2], p[1], p[0], 255]
    }).collect();
    let ground = [ground[2], ground[1], ground[0], 255];
    out.chunks_exact(4).any(|p| p != ground).then_some((side as u32, side as u32, out))
}
/// A box's width, and where it has the picture, in points.
const WIDTH: f32 = 360.0;
const ICON: f32 = 36.0;
const ICON_RIGHT: f32 = 16.0;
const ICON_TOP: f32 = 34.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_boxs_buttons_are_found_by_its_shape() {
        assert_eq!(buttons(&[20, 45, 45, 43, 43, 43, 42, 43]), Some(4..6));
        assert_eq!(buttons(&[20, 45, 45, 43, 42, 43]), Some(4..4));
        assert_eq!(buttons(&[20, 43]), None);
        assert_eq!(buttons(&[45, 42]), None);
    }

    #[test]
    fn capitals_go_back_to_a_sentence() {
        let s = |l: &[&str]| sentence(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(s(&["KABUL ET", "GERİ ÇEVİR"]), ["Kabul et", "Geri çevir"]);
        assert_eq!(s(&["YANITLA", "IŞIK"]), ["Yanıtla", "Işık"]);
        assert_eq!(s(&["ACCEPT", "", "接听"]), ["Accept", "", "接听"]);
    }

    #[test]
    fn a_box_without_a_picture_has_none() {
        let mut px = [45u8, 45, 45, 255].repeat(360 * 98);
        assert_eq!(cut(&px, 360, 98, 1.0), None);
        let at = (50 * 360 + 330) * 4;
        px[at..at + 3].copy_from_slice(&[1, 2, 3]);
        let (w, h, out) = cut(&px, 360, 98, 1.0).unwrap();
        assert_eq!((w, h), (36, 36));
        assert_eq!(out.chunks(4).filter(|p| *p != [45, 45, 45, 255]).collect::<Vec<_>>(), [[3, 2, 1, 255]]);
    }
}
