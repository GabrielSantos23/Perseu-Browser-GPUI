//! Print (Ctrl+P, a page's `window.print()`). CEF opens nothing for these tabs, so: Windows' print dialog, the page as a
//! PDF of the paper picked there, then the PDF's pages drawn to the printer.
use crate::web::Event;
use cef::{rc::Rc as _, wrap_pdf_print_callback, BrowserHost, CefString, ImplBrowserHost as _, ImplPdfPrintCallback, PdfPrintCallback, PdfPrintSettings, WrapPdfPrintCallback};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HWND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{AbortDoc, EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};
use windows::Win32::UI::Controls::Dialogs::*;

/// One at a time: a page may call `window.print()` over and over.
static OPEN: AtomicBool = AtomicBool::new(false);

wrap_pdf_print_callback! {
    struct Made { done: mpsc::Sender<bool> }
    impl PdfPrintCallback {
        fn on_pdf_print_finished(&self, _path: Option<&CefString>, ok: ::std::os::raw::c_int) { let _ = self.done.send(ok != 0); }
    }
}

/// Asks where to print over the window `owner`, and prints the page of `host` there. What goes wrong is said in a toast.
/// shortcut: a page that closes itself right after `window.print()` closes before the PDF is made; needs Chromium's own
/// print to hold the page.
pub fn page(host: BrowserHost, owner: isize, title: String) {
    if OPEN.swap(true, Ordering::Relaxed) { return }
    std::thread::spawn(move || {
        // The dialog wants an apartment of its own.
        let picked = unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let p = ask(HWND(owner as _)); CoUninitialize(); p };
        if let Err(e) = picked.and_then(|p| p.map_or(Ok(()), |(dc, ranges)| print(&host, dc, &ranges, &title))) {
            eprintln!("print: {e}");
            crate::web::say(owner, Event::Said("Couldn't print this page".into()));
        }
        OPEN.store(false, Ordering::Relaxed);
    });
}

/// The printer picked and the pages asked for (none: all); Ok(None) when it's cancelled.
unsafe fn ask(owner: HWND) -> Result<Option<(HDC, Vec<(u32, u32)>)>, String> {
    let mut ranges = [PRINTPAGERANGE::default(); 10];
    let mut d = PRINTDLGEXW {
        lStructSize: std::mem::size_of::<PRINTDLGEXW>() as u32,
        hwndOwner: owner,
        Flags: PD_RETURNDC | PD_ALLPAGES | PD_NOSELECTION | PD_NOCURRENTPAGE | PD_USEDEVMODECOPIESANDCOLLATE,
        nMaxPageRanges: ranges.len() as u32,
        lpPageRanges: ranges.as_mut_ptr(),
        nMinPage: 1,
        nMaxPage: 9999,
        nCopies: 1,
        nStartPage: START_PAGE_GENERAL,
        ..Default::default()
    };
    let shown = PrintDlgExW(&mut d);
    for h in [d.hDevMode, d.hDevNames] { if !h.is_invalid() { let _ = GlobalFree(Some(h)); } }
    shown.map_err(|e| e.to_string())?;
    if d.dwResultAction != PD_RESULT_PRINT {
        if !d.hDC.is_invalid() { let _ = DeleteDC(d.hDC); }
        return Ok(None);
    }
    if d.hDC.is_invalid() { return Err("no printer".into()) }
    let asked = if d.Flags.contains(PD_PAGENUMS) { &ranges[..d.nPageRanges as usize] } else { &[] };
    Ok(Some((d.hDC, asked.iter().map(|r| (r.nFromPage, r.nToPage)).collect())))
}

fn print(host: &BrowserHost, dc: HDC, ranges: &[(u32, u32)], title: &str) -> Result<(), String> {
    let pdf = std::env::temp_dir().join(format!("perseus-print-{}.pdf", std::process::id()));
    let inches = |size, dpi| unsafe { GetDeviceCaps(Some(dc), size) as f64 / GetDeviceCaps(Some(dc), dpi).max(1) as f64 };
    let paper = PdfPrintSettings { paper_width: inches(PHYSICALWIDTH, LOGPIXELSX), paper_height: inches(PHYSICALHEIGHT, LOGPIXELSY), ..Default::default() };
    let (tx, rx) = mpsc::channel();
    host.print_to_pdf(Some(&pdf.to_string_lossy().as_ref().into()), Some(&paper), Some(&mut Made::new(tx)));
    let done = match rx.recv_timeout(std::time::Duration::from_secs(120)) {
        Ok(true) => unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let r = draw(dc, &pdf, ranges, title, None); CoUninitialize(); r.map_err(|e| e.to_string()) },
        _ => Err("Chromium made no PDF".into()),
    };
    let _ = std::fs::remove_file(&pdf);
    unsafe { let _ = DeleteDC(dc); }
    done
}

/// Whether page `n` (from 1) is in `ranges`; none asks for every page.
fn wanted(n: u32, ranges: &[(u32, u32)]) -> bool { ranges.is_empty() || ranges.iter().any(|(a, b)| (a.min(b)..=a.max(b)).contains(&&n)) }

/// Draws the PDF's pages to the printer `dc`, edge to edge: the page's margins are in the PDF. `to`: a file in place of
/// the printer's port.
/// shortcut: pages go as pictures, at up to 300 dots an inch: larger jobs, and no text to select in a printed PDF.
unsafe fn draw(dc: HDC, pdf: &std::path::Path, ranges: &[(u32, u32)], title: &str, to: Option<&std::path::Path>) -> windows::core::Result<()> {
    use windows::{Data::Pdf::*, Graphics::Imaging::BitmapEncoder, Storage::{StorageFile, Streams::*}};
    let doc = PdfDocument::LoadFromFileAsync(&StorageFile::GetFileFromPathAsync(&HSTRING::from(pdf))?.join()?)?.join()?;
    let cap = |i| GetDeviceCaps(Some(dc), i);
    let (w, h, dpi) = (cap(PHYSICALWIDTH), cap(PHYSICALHEIGHT), cap(LOGPIXELSX).max(1));
    let small = |px: i32| (px as i64 * dpi.min(300) as i64 / dpi as i64) as u32;
    let (name, to) = (HSTRING::from(title), to.map(HSTRING::from));
    let info = DOCINFOW { cbSize: std::mem::size_of::<DOCINFOW>() as i32, lpszDocName: PCWSTR(name.as_ptr()), lpszOutput: to.as_ref().map_or(PCWSTR::null(), |t| PCWSTR(t.as_ptr())), ..Default::default() };
    // 0 or less: refused, or cancelled where it asks for a file (Microsoft Print to PDF), which is no failure.
    if StartDocW(dc, &info) <= 0 {
        let e = windows::core::Error::from_thread();
        return if e.code() == windows::Win32::Foundation::ERROR_CANCELLED.to_hresult() { Ok(()) } else { Err(e) };
    }
    let drawn = (|| -> windows::core::Result<()> {
        for i in (0..doc.PageCount()?).filter(|i| wanted(i + 1, ranges)) {
            let options = PdfPageRenderOptions::new()?;
            options.SetDestinationWidth(small(w))?;
            options.SetDestinationHeight(small(h))?;
            options.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?;
            let stream = InMemoryRandomAccessStream::new()?;
            doc.GetPage(i)?.RenderWithOptionsToStreamAsync(&stream, &options)?.join()?;
            let mut bmp = vec![0u8; stream.Size()? as usize];
            let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
            reader.LoadAsync(bmp.len() as u32)?.join()?;
            reader.ReadBytes(&mut bmp)?;
            // A .bmp is a 14-byte header, with where the pixels start at its end, and then what GDI draws.
            let at = u32::from_le_bytes(bmp[10..14].try_into().unwrap()) as usize;
            let head = std::ptr::read_unaligned(bmp[14..].as_ptr().cast::<BITMAPINFOHEADER>());
            if StartPage(dc) <= 0 { return Err(windows::core::Error::from_thread()) }
            SetStretchBltMode(dc, HALFTONE);
            StretchDIBits(dc, -cap(PHYSICALOFFSETX), -cap(PHYSICALOFFSETY), w, h, 0, 0, head.biWidth, head.biHeight.abs(), Some(bmp[at..].as_ptr().cast()), bmp[14..].as_ptr().cast(), DIB_RGB_COLORS, SRCCOPY);
            if EndPage(dc) <= 0 { return Err(windows::core::Error::from_thread()) }
        }
        Ok(())
    })();
    if drawn.is_ok() { EndDoc(dc); } else { AbortDoc(dc); }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_pages_asked_for_are_printed() {
        let pages = |r: &[(u32, u32)]| (1..=6).filter(|n| wanted(*n, r)).collect::<Vec<_>>();
        assert_eq!(pages(&[]), [1, 2, 3, 4, 5, 6]);
        assert_eq!(pages(&[(2, 3), (6, 9)]), [2, 3, 6]);
        assert_eq!(pages(&[(3, 2)]), [2, 3]);
    }

    /// PERSEUS_PRINT_PDF=<in.pdf> cargo test prints -- --ignored: through Microsoft Print to PDF, to <in.pdf>.out.pdf.
    #[test]
    #[ignore]
    fn prints_a_pdf() {
        let pdf = std::path::PathBuf::from(std::env::var_os("PERSEUS_PRINT_PDF").unwrap());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let dc = CreateDCW(windows::core::w!("WINSPOOL"), windows::core::w!("Microsoft Print to PDF"), None, None);
            draw(dc, &pdf, &[], "Test", Some(&pdf.with_extension("out.pdf"))).unwrap();
            let _ = DeleteDC(dc);
        }
    }
}
