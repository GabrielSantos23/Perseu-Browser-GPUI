//! The window's frame on Windows, as the original host sets it (ask_browser.dll, src\shell\glass_windows.rs):
//! sub_1803a00e0 extends the frame 1 px on every side (Windows keeps its shadow on the borderless window) and sets
//! DWMWA_BORDER_COLOR to DWMWA_COLOR_NONE; sub_18039f7e0 (re-run on WM_WINDOWPOSCHANGED) asks for round corners,
//! or square ones while the window covers its monitor (maximized or fullscreen).

#[cfg(windows)]
mod sys {
    #[repr(C)]
    pub struct Margins(pub i32, pub i32, pub i32, pub i32);
    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const core::ffi::c_void, size: u32) -> i32;
        pub fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
    }
}

const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 0x21;
const DWMWA_BORDER_COLOR: u32 = 0x22;
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

/// The HWND, when the platform has one.
pub fn hwnd(h: &impl raw_window_handle::HasWindowHandle) -> Option<isize> {
    match h.window_handle().ok()?.as_raw() {
        raw_window_handle::RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

/// Once, as the window is made: the frame extension, no border, and the edges that resize it.
pub fn setup(hwnd: Option<isize>) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        unsafe {
            sys::DwmExtendFrameIntoClientArea(h, &sys::Margins(1, 1, 1, 1));
            sys::DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &DWMWA_COLOR_NONE as *const u32 as _, 4);
            let _ = windows::Win32::UI::Shell::SetWindowSubclass(windows::Win32::Foundation::HWND(h as _), Some(edges), 1, 0);
        }
    }
    let _ = (hwnd, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
}

/// A move or size `os_drag` began, until its loop ends.
static MOVING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The resize edge in physical pixels, 0 while the window covers its monitor (set each frame by the shell).
static BORDER_PX: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(6);

/// The pointer in the window's client pixels, when it is over the window (a page in it included) and nothing covers it
/// there: the shell hears nothing of a pointer over a page.
pub fn cursor(hwnd: Option<isize>) -> Option<(f32, f32)> {
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::{HWND, POINT, RECT},
            Graphics::Gdi::ScreenToClient,
            UI::WindowsAndMessaging::{GetAncestor, GetClientRect, GetCursorPos, WindowFromPoint, GA_ROOT},
        };
        let h = HWND(hwnd? as _);
        unsafe {
            let mut p = POINT::default();
            GetCursorPos(&mut p).ok()?;
            if GetAncestor(WindowFromPoint(p), GA_ROOT) != h {
                return None;
            }
            let _ = ScreenToClient(h, &mut p);
            let mut rc = RECT::default();
            GetClientRect(h, &mut rc).ok()?;
            return (p.x >= 0 && p.y >= 0 && p.x < rc.right && p.y < rc.bottom).then_some((p.x as f32, p.y as f32));
        }
    }
    #[allow(unreachable_code)]
    None
}

/// The resize edge now, in points: 0 while the window covers its monitor.
pub fn border(pixels_per_point: f32) -> f32 { BORDER_PX.load(std::sync::atomic::Ordering::Relaxed) as f32 / pixels_per_point }

/// Each frame: the edge for this scale, or none while maximized or fullscreen.
pub fn set_resizable(pixels_per_point: f32, covers_monitor: bool) {
    let px = if covers_monitor { 0 } else { (resize_border(pixels_per_point) * pixels_per_point).round() as i32 };
    BORDER_PX.store(px, std::sync::atomic::Ordering::Relaxed);
}

/// WM_NCHITTEST, as the original host answers it (sub_18039fb80): the window's outer band resizes it. Windows starts
/// the resize on the press itself, so it works however busy the shell's frames are (an edge the shell checked each
/// frame missed presses just after start).
#[cfg(windows)]
unsafe extern "system" fn edges(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
    _id: usize,
    _data: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::{Foundation::{LPARAM, LRESULT, RECT, WPARAM}, UI::{Shell::DefSubclassProc, WindowsAndMessaging::{GetWindowRect, PostMessageW, WM_EXITSIZEMOVE, WM_LBUTTONUP, WM_NCHITTEST}}};
    if msg == WM_EXITSIZEMOVE && MOVING.swap(false, std::sync::atomic::Ordering::Relaxed) {
        // The loop ate the button's release: without it the shell would think the button still held.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(0)) };
    }
    let b = BORDER_PX.load(std::sync::atomic::Ordering::Relaxed);
    if msg == WM_NCHITTEST && b > 0 {
        let (x, y) = ((lparam.0 & 0xFFFF) as i16 as i32, ((lparam.0 >> 16) & 0xFFFF) as i16 as i32);
        let mut r = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut r) }.is_ok() {
            if let Some(ht) = edge_hit(x - r.left, y - r.top, r.right - r.left, r.bottom - r.top, b) {
                return LRESULT(ht as isize);
            }
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// The hit-test code for a point `(x, y)` in a `w`×`h` window: HTLEFT 10 … HTBOTTOMRIGHT 17 within `b` of an edge.
fn edge_hit(x: i32, y: i32, w: i32, h: i32, b: i32) -> Option<u32> {
    let (l, r, t, bo) = (x < b, x >= w - b, y < b, y >= h - b);
    Some(match (l, r, t, bo) {
        (true, _, true, _) => 13,
        (_, true, true, _) => 14,
        (true, _, _, true) => 16,
        (_, true, _, true) => 17,
        (true, ..) => 10,
        (_, true, ..) => 11,
        (_, _, true, _) => 12,
        (.., true) => 15,
        _ => return None,
    })
}

/// A private window is left out of screenshots, recordings and screen sharing (Ask's capture_exclusion.rs): Windows
/// shows nothing where it is (WDA_EXCLUDEFROMCAPTURE, 0x11; Windows 10 2004 and later). The pages are its child
/// windows, so they go with it. `false` puts it back (WDA_NONE).
pub fn exclude_from_capture(hwnd: Option<isize>, on: bool) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WINDOW_DISPLAY_AFFINITY};
        unsafe {
            let _ = SetWindowDisplayAffinity(windows::Win32::Foundation::HWND(h as _), WINDOW_DISPLAY_AFFINITY(if on { 0x11 } else { 0 }));
        }
    }
    let _ = (hwnd, on);
}

/// Corner preference: 2 − covers_monitor, i.e. DWMWCP_ROUND (2), or DWMWCP_DONOTROUND (1) when it fills the monitor.
pub fn corners(hwnd: Option<isize>, covers_monitor: bool) {
    let pref: u32 = 2 - covers_monitor as u32;
    #[cfg(windows)]
    if let Some(h) = hwnd {
        unsafe {
            sys::DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const u32 as _, 4);
        }
    }
    let _ = (hwnd, pref, DWMWA_WINDOW_CORNER_PREFERENCE);
}

/// Moves (HTCAPTION, 2) or sizes (HTLEFT 10 … HTBOTTOMRIGHT 17) the window from the press under way, as winit's
/// StartDrag and BeginResize do, without their `dragging` latch: winit clears it only when a move loop ends, so a
/// press let go before its turn came (the main thread busy just after start) left it set, and every later drag and
/// resize was ignored until a minimize.
pub fn os_drag(hwnd: Option<isize>, ht: u32) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        use windows::Win32::{
            Foundation::{HWND, LPARAM, POINT, WPARAM},
            UI::{
                Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, VK_LBUTTON},
                WindowsAndMessaging::{GetCursorPos, PostMessageW, WM_NCLBUTTONDOWN},
            },
        };
        unsafe {
            if (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16) & 0x8000 == 0 {
                return; // already let go: nothing to move
            }
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = ReleaseCapture();
            let hwnd = Some(HWND(h as _));
            let at = (((p.y as u16 as u32) << 16) | p.x as u16 as u32) as isize;
            // The move loop swallows the button's release: `edges` hands it back as the loop ends. Posted any sooner, the
            // loop took it as the release and stopped at once (dragging a maximized window out did nothing).
            MOVING.store(true, std::sync::atomic::Ordering::Relaxed);
            let _ = PostMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(ht as usize), LPARAM(at));
        }
    }
    let _ = (hwnd, ht);
}

/// The edge that resizes the window (sub_18039fb80, WM_NCHITTEST): max(4, dpi·6/96) physical pixels, in points.
pub fn resize_border(pixels_per_point: f32) -> f32 { (6.0 * pixels_per_point).floor().max(4.0) / pixels_per_point }

/// A program's own icon, `size` pixels square, as straight RGBA: the mark of a browser Ask has no picture of.
pub fn exe_icon(path: &std::path::Path, size: u32) -> Option<eframe::egui::ColorImage> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS};
    use windows::Win32::UI::Shell::SHDefExtractIconW;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut icon = HICON::default();
    unsafe {
        SHDefExtractIconW(PCWSTR(wide.as_ptr()), 0, 0, Some(&mut icon), None, size).ok().ok()?;
        let mut info = ICONINFO::default();
        let got = GetIconInfo(icon, &mut info);
        let _ = DestroyIcon(icon);
        got.ok()?;
        let dc = CreateCompatibleDC(None);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: size as i32, biHeight: -(size as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
        let mut bgra = vec![0u8; (size * size * 4) as usize];
        let lines = GetDIBits(dc, info.hbmColor, 0, size, Some(bgra.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        if lines == 0 || bgra.chunks(4).all(|p| p[3] == 0) {
            return None;
        }
        let rgba: Vec<u8> = bgra.chunks(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
        Some(eframe::egui::ColorImage::from_rgba_premultiplied([size as usize, size as usize], &rgba))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_edges_resize_and_the_middle_is_left_alone() {
        use super::edge_hit;
        assert_eq!(edge_hit(0, 0, 100, 80, 6), Some(13));
        assert_eq!(edge_hit(99, 40, 100, 80, 6), Some(11));
        assert_eq!(edge_hit(50, 79, 100, 80, 6), Some(15));
        assert_eq!(edge_hit(2, 79, 100, 80, 6), Some(16));
        assert_eq!(edge_hit(50, 40, 100, 80, 6), None);
        assert_eq!(edge_hit(6, 6, 100, 80, 6), None);
    }

    #[test]
    fn border_follows_the_hosts_rule() {
        assert_eq!(super::resize_border(1.0), 6.0);
        assert_eq!(super::resize_border(2.0), 6.0);
        assert!((super::resize_border(0.5) - 8.0).abs() < 1e-6); // 3 px is under the 4 px floor
    }

    #[test]
    fn a_program_has_an_icon() {
        let img = super::exe_icon(std::path::Path::new(r"C:\Windows\explorer.exe"), 64).expect("explorer's icon");
        assert_eq!(img.size, [64, 64]);
        assert!(img.pixels.iter().any(|c| c.a() > 200));
    }
}

/// Moves a file to the Recycle Bin, quietly; false where it didn't go.
/// Windows' "app mode" (Settings › Personalization › Colours) is Light.
pub fn apps_light() -> bool {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let (mut v, mut len) = (0u32, 4u32);
        let ok = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                &HSTRING::from("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut len))
        };
        return ok.is_ok() && v == 1;
    }
    #[allow(unreachable_code)]
    false
}

/// Puts an RGBA picture on the clipboard (a 32-bit DIB, which every app pastes).
pub fn copy_rgba(w: u32, h: u32, rgba: &[u8]) -> bool {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::{HANDLE, HGLOBAL};
        use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
        use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        const CF_DIB: u32 = 8;
        let (head, row) = (40usize, w as usize * 4);
        let Ok(mem): Result<HGLOBAL, _> = GlobalAlloc(GMEM_MOVEABLE, head + row * h as usize) else { return false };
        let p = GlobalLock(mem) as *mut u8;
        if p.is_null() { return false }
        let out = std::slice::from_raw_parts_mut(p, head + row * h as usize);
        out[..head].fill(0);
        out[0..4].copy_from_slice(&40u32.to_le_bytes());
        out[4..8].copy_from_slice(&(w as i32).to_le_bytes());
        out[8..12].copy_from_slice(&(h as i32).to_le_bytes()); // positive: rows bottom up
        out[12..14].copy_from_slice(&1u16.to_le_bytes());
        out[14..16].copy_from_slice(&32u16.to_le_bytes());
        for y in 0..h as usize {
            let src = &rgba[y * row..(y + 1) * row];
            let dst = &mut out[head + (h as usize - 1 - y) * row..][..row];
            for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                d.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
            }
        }
        let _ = GlobalUnlock(mem);
        if OpenClipboard(None).is_err() { return false }
        let _ = EmptyClipboard();
        let ok = SetClipboardData(CF_DIB, Some(HANDLE(mem.0))).is_ok();
        let _ = CloseClipboard();
        return ok;
    }
    #[cfg(not(windows))]
    false
}

pub fn recycle(path: &str) -> bool {
    use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    // Double-nul ended, as the call wants a list.
    let from: Vec<u16> = path.encode_utf16().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: windows_core::PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    unsafe { SHFileOperationW(&mut op) == 0 && !op.fAnyOperationsAborted.as_bool() }
}

/// The app's id when it runs from an MSIX package (the Microsoft Store build), else None: the Store then updates it,
/// and Windows knows it as a browser by its package, not by the registry.
pub fn package_aumid() -> Option<String> {
    use windows::Win32::Storage::Packaging::Appx::GetCurrentApplicationUserModelId;
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    let ok = unsafe { GetCurrentApplicationUserModelId(&mut len, Some(windows::core::PWSTR(buf.as_mut_ptr()))) };
    (ok.is_ok() && len > 1).then(|| String::from_utf16_lossy(&buf[..len as usize - 1]))
}

/// Windows' share sheet for a page's link, over the window `hwnd`. Each call replaces the last one's handler, so the
/// sheet always offers the page it was opened for.
pub fn share(hwnd: isize, title: &str, url: &str) -> windows::core::Result<()> {
    use std::sync::atomic::{AtomicI64, Ordering};
    use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
    use windows::Foundation::{TypedEventHandler, Uri};
    use windows::Win32::UI::Shell::IDataTransferManagerInterop;
    static TOKEN: AtomicI64 = AtomicI64::new(0);
    let hwnd = windows::Win32::Foundation::HWND(hwnd as _);
    let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    let manager: DataTransferManager = unsafe { interop.GetForWindow(hwnd)? };
    let old = TOKEN.swap(0, Ordering::Relaxed);
    if old != 0 {
        let _ = manager.RemoveDataRequested(old);
    }
    let (title, url) = (windows::core::HSTRING::from(if title.is_empty() { url } else { title }), windows::core::HSTRING::from(url));
    let token = manager.DataRequested(&TypedEventHandler::new(move |_, args: windows::core::Ref<DataRequestedEventArgs>| {
        let data = args.ok()?.Request()?.Data()?;
        data.Properties()?.SetTitle(&title)?;
        data.SetWebLink(&Uri::CreateUri(&url)?)?;
        Ok(())
    }))?;
    TOKEN.store(token, Ordering::Relaxed);
    unsafe { interop.ShowShareUIForWindow(hwnd) }
}

/// The window restored if minimized and brought to the front (a link handed over from another app).
pub fn bring_forward(hwnd: isize) {
    #[cfg(windows)]
    if hwnd != 0 {
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
        let h = windows::Win32::Foundation::HWND(hwnd as _);
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
    }
    let _ = hwnd;
}
