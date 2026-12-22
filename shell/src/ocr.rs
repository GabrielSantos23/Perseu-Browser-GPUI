//! The text in a picture, read by Windows' own reader, on this computer.
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

/// The reader for the first of `langs` Windows has one for (accents are only read in a language that has them), or
/// for the person's own.
fn engine(langs: &[String]) -> windows::core::Result<OcrEngine> {
    let has: Vec<_> = OcrEngine::AvailableRecognizerLanguages()?.into_iter().collect();
    let tags: Vec<String> = has.iter().map(|l| l.LanguageTag().map(|t| t.to_string()).unwrap_or_default()).collect();
    match langs.iter().filter(|l| !l.is_empty()).find_map(|l| crate::speech::pick(&tags, l)) {
        Some(at) => OcrEngine::TryCreateFromLanguage(&has[at]),
        None => OcrEngine::TryCreateFromUserProfileLanguages(),
    }
}

/// The lines in an RGBA picture, most likely written in one of `langs`.
pub fn read(w: u32, h: u32, rgba: Vec<u8>, langs: &[String]) -> windows::core::Result<String> {
    let engine = engine(langs)?;
    let most = OcrEngine::MaxImageDimension()?;
    let mut img = image::RgbaImage::from_raw(w, h, rgba).unwrap_or_default();
    // What's clear shows as the white of most pages, not as the black under it.
    for p in img.pixels_mut() {
        let a = p.0[3] as u32;
        for c in &mut p.0[..3] { *c = ((*c as u32 * a + 255 * (255 - a)) / 255) as u8 }
        p.0.swap(0, 2);
        p.0[3] = 255;
    }
    // Small letters are read better twice as big; a picture past Windows' limit is made to fit.
    let long = w.max(h).max(1);
    let by = if long <= 1000 { 2.0 } else { (most as f32 / long as f32).min(1.0) };
    if by != 1.0 {
        let side = |n: u32| ((n as f32 * by) as u32).clamp(1, most);
        img = image::imageops::resize(&img, side(w), side(h), image::imageops::FilterType::CatmullRom);
    }
    let out = DataWriter::new()?;
    out.WriteBytes(img.as_raw())?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&out.DetachBuffer()?, BitmapPixelFormat::Bgra8, img.width() as i32, img.height() as i32)?;
    let lines = engine.RecognizeAsync(&bitmap)?.join()?.Lines()?;
    let mut text = Vec::new();
    for line in lines { text.push(line.Text()?.to_string()) }
    Ok(text.join("\n"))
}
