//! Pictures: the window's own, and the new tab's wallpaper with its dots.
use super::*;

/// The window's own pixels, CEF's child windows included (PrintWindow, full content), as a PNG at `path`.
pub(super) fn save_shot(hwnd: HWND, path: &str) -> Result<(), String> {
    let (w, h, rgba) = window_rgba(hwnd)?;
    image::RgbaImage::from_raw(w, h, rgba).ok_or("bad size")?.save(path).map_err(|e| e.to_string())
}

/// The window's client area as opaque RGBA (PrintWindow, full content): `save_shot`'s, and a theme change's picture.
pub(super) fn window_rgba(hwnd: HWND) -> Result<(u32, u32, Vec<u8>), String> {
    use windows::Win32::{Graphics::Gdi::*, Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS}};
    let mut rc = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rc) }.map_err(|e| e.to_string())?;
    let (w, h) = (rc.right, rc.bottom);
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let screen = GetDC(Some(hwnd));
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp.into());
        let printed = PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(3)).as_bool(); // PW_CLIENTONLY | PW_RENDERFULLCONTENT
        let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        GetDIBits(dc, bmp, 0, h as u32, Some(bgra.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(Some(hwnd), screen);
        if !printed {
            return Err("PrintWindow failed".into());
        }
    }
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }
    Ok((w as u32, h as u32, bgra))
}

/// The new tab's wallpaper from its file: the picture no larger than a big screen, and its dots (`dots`, brighter than a
/// waking page's: a picture to look at, not a stand-in). `None` when it isn't a picture.
pub(super) fn wallpaper(path: &std::path::Path) -> Option<(image::RgbaImage, image::RgbaImage)> {
    let img = image::open(path).ok()?;
    let img = if img.width() > 2560 || img.height() > 1600 { img.resize(2560, 1600, image::imageops::FilterType::Triangle) } else { img };
    // Dots from a picture about a screen wide, so they come out about the size a waking page's do.
    let dots = dots(&img.resize(1920, 1200, image::imageops::FilterType::Triangle), 0.9);
    Some((img.into_rgba8(), dots))
}

/// A page's last picture as dots (ui/wake.luau), the "Dots" look.
pub(super) fn dot_picture(path: &std::path::Path) -> Option<image::RgbaImage> {
    // Dimmed well down: a quiet stand-in while the page loads, not a picture to look at.
    Some(dots(&image::open(path).ok()?, 0.42))
}

/// `img` in cells of `CELL` pixels, each its colour a little darker, a round dot in the middle of each, brighter and
/// bigger where the picture is light; all of it times `level`.
pub(super) fn dots(img: &image::DynamicImage, level: f32) -> image::RgbaImage {
    const CELL: u32 = 5;
    let (w, h) = (img.width().min(2400), img.height().min(1600));
    let (cols, rows) = (w / CELL, h / CELL);
    let small = img.resize_exact(cols.max(1), rows.max(1), image::imageops::FilterType::Triangle).into_rgb8();
    let mut out = image::RgbaImage::new(cols * CELL, rows * CELL);
    let half = CELL as f32 / 2.0;
    for cy in 0..rows {
        for cx in 0..cols {
            let [r, g, b] = small.get_pixel(cx, cy).0;
            let lum = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
            let radius = 1.0 + 1.2 * lum;
            // The dot its colour, more saturated and a touch brighter; between dots near black, as in the "Dots" look.
            let lift = |c: u8| ((lum * 255.0 + (c as f32 - lum * 255.0) * 1.35) * 1.08).clamp(0.0, 255.0) as u8;
            let dim = |c: u8| (c as f32 * 0.16) as u8;
            for y in 0..CELL {
                for x in 0..CELL {
                    let d = ((x as f32 + 0.5 - half).powi(2) + (y as f32 + 0.5 - half).powi(2)).sqrt();
                    // The dot's edge softened over a pixel.
                    let k = (radius + 0.5 - d).clamp(0.0, 1.0);
                    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k) as u8;
                    let low = |v: u8| (v as f32 * level) as u8;
                    out.put_pixel(cx * CELL + x, cy * CELL + y, image::Rgba([low(mix(dim(r), lift(r))), low(mix(dim(g), lift(g))), low(mix(dim(b), lift(b))), 255]));
                }
            }
        }
    }
    out
}

#[test]
pub(super) fn a_wallpaper_comes_with_its_dots() {
    let path = std::env::temp_dir().join("perseus_wallpaper_test.png");
    image::RgbImage::from_pixel(40, 20, image::Rgb([200, 100, 50])).save(&path).unwrap();
    let (plain, dots) = wallpaper(&path).unwrap();
    assert_eq!((plain.width(), plain.height()), (40, 20));
    assert!(dots.width() > 0 && dots.get_pixel(2, 2).0[0] > dots.get_pixel(0, 0).0[0], "the dots lit in their cells");
    assert!(wallpaper(&std::env::temp_dir().join("perseus_no_such_wallpaper.png")).is_none());
}

#[test]
pub(super) fn a_picture_turns_into_dots() {
    let path = std::env::temp_dir().join("perseus_dots_test.png");
    image::RgbImage::from_pixel(20, 10, image::Rgb([200, 100, 50])).save(&path).unwrap();
    let d = dot_picture(&path).unwrap();
    assert_eq!((d.width(), d.height()), (20, 10));
    let (mid, corner) = (d.get_pixel(2, 2).0, d.get_pixel(0, 0).0);
    assert!(mid[0] > corner[0] * 3, "a bright dot in the cell, its colour darker round it: {mid:?} {corner:?}");
}

