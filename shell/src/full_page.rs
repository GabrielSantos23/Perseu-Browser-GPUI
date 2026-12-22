//! A picture of a whole page, past what shows: taken in slices over DevTools (one picture has a height Chromium can't
//! pass), put together and saved to Downloads.
use std::sync::Mutex;

/// The height of a slice, in the page's points, and the most pixels a picture may have (it's four bytes each).
const SLICE: f64 = 3000.0;
const MOST: f64 = 100e6;
/// Past this the clipboard is left alone.
const MOST_COPIED: u64 = 30_000_000;

/// Goes down the page once, so what loads as it's reached is there, then back; at most about eleven seconds.
const LOOK: &str = r"(async () => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  if (document.readyState !== 'complete') await Promise.race([wait(5000), new Promise((r) => addEventListener('load', r, { once: true }))]);
  const at = [scrollX, scrollY], end = Date.now() + 4000;
  for (let y = 0; y < document.documentElement.scrollHeight && Date.now() < end; y += innerHeight) { scrollTo({ top: y, behavior: 'instant' }); await wait(60); }
  await Promise.race([wait(2000), Promise.all([...document.images].filter((i) => !i.complete).map((i) => new Promise((r) => { i.onload = i.onerror = r; })))]);
  scrollTo({ left: at[0], top: at[1], behavior: 'instant' });
  await wait(100);
  return devicePixelRatio;
})()";

struct Job { id: i32, parent: isize, site: String, dense: f64, size: Option<(f64, f64)>, cut: bool, parts: Vec<Vec<u8>> }
/// shortcut: one at a time; asked for again, the one under way is dropped.
static JOB: Mutex<Option<Job>> = Mutex::new(None);

fn call(id: i32, method: &str, params: serde_json::Value) -> String { serde_json::json!({"id": id, "method": method, "params": params}).to_string() }

/// Starts one: the DevTools message to send.
pub fn start(id: i32, parent: isize, site: String) -> String {
    *JOB.lock().unwrap() = Some(Job { id, parent, site, dense: 1.0, size: None, cut: false, parts: Vec::new() });
    call(id, "Runtime.evaluate", serde_json::json!({"expression": LOOK, "awaitPromise": true, "returnByValue": true}))
}

/// How much of a page is taken, from `Page.getLayoutMetrics` and its `devicePixelRatio`: its width and height as a
/// clip has them (the page's points, zoomed), and whether that's cut short.
fn fit(v: &serde_json::Value, dense: f64) -> Option<(f64, f64, bool)> {
    let zoom = v["cssVisualViewport"]["zoom"].as_f64().filter(|z| *z > 0.0).unwrap_or(1.0);
    let of = |side: &str| v["cssContentSize"][side].as_f64().filter(|n| *n >= 1.0).map(|n| n * zoom);
    let (w, h) = (of("width")?.floor(), of("height")?.floor());
    let most = (MOST / (w * (dense / zoom).powi(2))).floor();
    Some((w, h.min(most), h > most))
}

/// An answer: whether it was this one's, and the next message to send for it, given `next` as its id.
pub fn answer(id: i32, next: i32, result: Option<&[u8]>) -> (bool, Option<String>) {
    let mut at = JOB.lock().unwrap();
    let Some(job) = at.as_mut().filter(|j| j.id == id) else { return (false, None) };
    let v: Option<serde_json::Value> = result.and_then(|r| serde_json::from_slice(r).ok());
    let looked = job.size.is_none() && v.as_ref().is_some_and(|v| v.get("cssContentSize").is_none());
    let good = match (&v, job.size) {
        (Some(v), None) if looked => {
            job.dense = v["result"]["value"].as_f64().unwrap_or(1.0).clamp(0.25, 16.0);
            job.id = next;
            return (true, Some(call(next, "Page.getLayoutMetrics", serde_json::json!({}))));
        }
        (Some(v), None) => fit(v, job.dense).map(|(w, h, cut)| { job.size = Some((w, h)); job.cut = cut }),
        (Some(_), Some(_)) => result.and_then(crate::web::snapshot_bytes).map(|png| job.parts.push(png)),
        (None, _) => None,
    };
    let (Some(()), Some((w, h))) = (good, job.size) else {
        crate::web::say(job.parent, crate::web::Event::Said("Couldn't take the screenshot".into()));
        *at = None;
        return (true, None);
    };
    let y = job.parts.len() as f64 * SLICE;
    if y < h {
        job.id = next;
        let clip = serde_json::json!({"x": 0, "y": y, "width": w, "height": SLICE.min(h - y), "scale": 1});
        return (true, Some(call(next, "Page.captureScreenshot", serde_json::json!({"format": "png", "captureBeyondViewport": true, "clip": clip}))));
    }
    if let Some(job) = at.take() { std::thread::spawn(move || finish(job)); }
    (true, None)
}

/// The slices, one under the other.
fn join(parts: &[Vec<u8>]) -> Option<image::RgbaImage> {
    let parts: Vec<_> = parts.iter().map(|p| image::load_from_memory(p).ok().map(|i| i.into_rgba8())).collect::<Option<_>>()?;
    let w = parts.first()?.width();
    if parts.iter().any(|p| p.width() != w) { return None }
    let h = parts.iter().map(|p| p.height()).sum();
    image::RgbaImage::from_raw(w, h, parts.into_iter().flat_map(|p| p.into_raw()).collect())
}

fn finish(job: Job) {
    let saved = join(&job.parts).filter(|img| img.save(crate::web::screenshot_path(&job.site)).is_ok());
    let said = match saved {
        None => "Couldn't take the screenshot",
        Some(_) if job.cut => "The page is very long: its first part was saved to Downloads",
        Some(img) if img.width() as u64 * img.height() as u64 <= MOST_COPIED && crate::win::copy_rgba(img.width(), img.height(), img.as_raw()) => "Screenshot copied · saved to Downloads",
        Some(_) => "Screenshot saved to Downloads",
    };
    crate::web::say(job.parent, crate::web::Event::Said(said.into()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_page_is_cut_and_slices_go_in_order() {
        let page = |h: f64| serde_json::json!({"cssContentSize": {"width": 1000.0, "height": h}, "cssVisualViewport": {"zoom": 1.5}});
        assert_eq!(fit(&page(5000.0), 1.5), Some((1500.0, 7500.0, false)));
        assert_eq!(fit(&page(90000.0), 3.0), Some((1500.0, 16666.0, true)));
        let png = |h, c: u8| {
            let mut out = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(2, h, image::Rgba([c, 0, 0, 255])).write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let img = join(&[png(3, 1), png(2, 9)]).unwrap();
        assert_eq!((img.dimensions(), img.get_pixel(0, 2).0[0], img.get_pixel(1, 3).0[0]), ((2, 5), 1, 9));
        assert!(join(&[png(3, 1), b"no".to_vec()]).is_none());
    }
}
