//! Windows' side of the shell: where the pointer is, sharing, the Recycle Bin, app icons, the clipboard's pictures.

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

/// A program's own icon, `size` pixels square, as straight RGBA: the mark of a browser Ask has no picture of.
pub fn exe_icon(path: &std::path::Path, size: u32) -> Option<egui::ColorImage> {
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
        Some(egui::ColorImage::from_rgba_premultiplied([size as usize, size as usize], &rgba))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_program_has_an_icon() {
        let img = super::exe_icon(std::path::Path::new(r"C:\Windows\explorer.exe"), 64).expect("explorer's icon");
        assert_eq!(img.size, [64, 64]);
        assert!(img.pixels.iter().any(|c| c.a() > 200));
    }
}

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

/// Puts text on the clipboard, from any thread.
pub fn copy_text(text: &str) -> bool {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
        use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        const CF_UNICODETEXT: u32 = 13;
        let wide: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) else { return false };
        let p = GlobalLock(mem) as *mut u16;
        if p.is_null() { return false }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
        let _ = GlobalUnlock(mem);
        if OpenClipboard(None).is_err() { return false }
        let _ = EmptyClipboard();
        let ok = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0))).is_ok();
        let _ = CloseClipboard();
        return ok;
    }
    #[cfg(not(windows))]
    false
}

/// Opens a file or folder, or shows it selected in its folder (`select`).
pub fn explorer(path: impl AsRef<std::path::Path>, select: bool) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer").raw_arg(explorer_arg(path.as_ref(), select)).spawn();
}
/// The quotes go round the path alone: with a space or a comma in it, Explorer opens Documents for Rust's own quoting
/// ("/select,C:\a b.txt", or C:\a,b.txt with none).
fn explorer_arg(path: &std::path::Path, select: bool) -> std::ffi::OsString {
    let mut arg = std::ffi::OsString::from(if select { "/select,\"" } else { "\"" });
    arg.push(path);
    arg.push("\"");
    arg
}

#[test]
fn explorer_gets_the_path_alone_in_quotes() {
    assert_eq!(explorer_arg(r"C:\a b\c,d.txt".as_ref(), true), r#"/select,"C:\a b\c,d.txt""#);
    assert_eq!(explorer_arg(r"C:\a,b".as_ref(), false), r#""C:\a,b""#);
}

/// Moves a file to the Recycle Bin, quietly; false where it didn't go.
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
