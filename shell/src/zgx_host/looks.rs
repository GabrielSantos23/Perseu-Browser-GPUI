//! What is there to be looked at: the new tab's widgets (weather, the pages left lately), pages' pictures for them and
//! the History page, a screenshot being marked up, and picking an element of a page for its site's Boost.
use super::*;
use std::sync::{mpsc, Mutex};

/// What a script said, however long: over 64 KiB it comes as `Text`.
fn said(v: &Value) -> Option<String> {
    match v { Value::Str(s) => Some(s.to_string()), Value::Text(t) => Some(t.to_string()), _ => None }
}

fn value(json: serde_json::Value) -> Value { Value::from_json(&json.to_string()).unwrap_or_default() }

/// What a page's picture is called to the scripts (`host:<name>`), if one is kept.
pub(super) fn picture_of(url: &str) -> Option<String> {
    let path = crate::snapshot_path(url);
    path.is_file().then(|| format!("pic{}", path.file_stem().unwrap_or_default().to_string_lossy()))
}

/// A page forgotten, or all of them: their pictures go too.
pub(super) fn forget_picture(url: &str) { let _ = std::fs::remove_file(crate::snapshot_path(url)); }
pub(super) fn forget_pictures() {
    let Ok(dir) = std::fs::read_dir(store::profile().join("Snapshots")) else { return };
    for e in dir.flatten() { let _ = std::fs::remove_file(e.path()); }
}

/// The pages looked at last, one a site, that aren't open and have a picture.
fn left_lately(visits: &[store::Visit], open: &[String], has_picture: impl Fn(&str) -> bool) -> Vec<store::Visit> {
    let mut by_time: Vec<&store::Visit> = visits.iter().filter(|v| v.url.starts_with("http") && !open.contains(&v.url)).collect();
    by_time.sort_by_key(|v| std::cmp::Reverse(v.last));
    let mut sites = std::collections::HashSet::new();
    by_time.into_iter().take(200).filter(|v| !sites.contains(&web::host(&v.url)) && has_picture(&v.url) && sites.insert(web::host(&v.url))).take(3).cloned().collect()
}

/// The sky over `city` now, from Open-Meteo (no key, no account): only the city's name goes there, as it was typed.
fn weather(city: &str) -> Option<serde_json::Value> {
    let get = |url: &str| -> Option<serde_json::Value> {
        let body = ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).build().get(url).call().ok()?.into_string().ok()?;
        serde_json::from_str(&body).ok()
    };
    let lang = if crate::l10n::is_pt() { "pt" } else { "en" };
    let found = get(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&language={lang}&name={}", crate::search::urlencode(city)))?;
    let Some(place) = found.get("results").and_then(|r| r.get(0)) else { return Some(serde_json::json!({"city": city, "state": "unknown"})) };
    let (lat, lon) = (place.get("latitude")?.as_f64()?, place.get("longitude")?.as_f64()?);
    let now = get(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,weather_code,is_day"))?;
    let now = now.get("current")?;
    Some(serde_json::json!({"city": place.get("name").and_then(|n| n.as_str()).unwrap_or(city), "state": "ok", "temp": now.get("temperature_2m")?.as_f64()?.round(),
        "code": now.get("weather_code")?.as_i64()?, "day": now.get("is_day").and_then(|d| d.as_i64()) != Some(0)}))
}
/// The last answer, for the city asked, for a quarter of an hour.
static WEATHER: Mutex<Option<(String, std::time::Instant, serde_json::Value)>> = Mutex::new(None);

/// The screenshot in squares, for the parts of it that are hidden: coarse enough that text can't be read back.
fn squares(img: &image::RgbaImage) -> image::RgbaImage {
    let side = (img.width().max(img.height()) / 90).clamp(14, 40);
    let (w, h) = ((img.width() / side).max(1), (img.height() / side).max(1));
    let small = image::imageops::resize(img, w, h, image::imageops::FilterType::Triangle);
    image::imageops::resize(&small, img.width(), img.height(), image::imageops::FilterType::Nearest)
}

/// The 11 by 11 pixels around (`x`, `y`), fractions of the picture, "RRGGBB" one after the other; its edge goes on past it.
pub(super) fn around(img: &image::RgbaImage, x: f32, y: f32) -> String {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let (cx, cy) = ((x * w as f32) as i32, (y * h as f32) as i32);
    let mut out = String::with_capacity(11 * 11 * 6);
    for dy in -5..=5 {
        for dx in -5..=5 {
            let p = img.get_pixel((cx + dx).clamp(0, w - 1) as u32, (cy + dy).clamp(0, h - 1) as u32);
            out.push_str(&format!("{:02X}{:02X}{:02X}", p[0], p[1], p[2]));
        }
    }
    out
}

pub(super) fn actions(host: &ScriptHost, win: &Rc<Win>, cx: &mut WindowContext, notes: &Rc<RefCell<Vec<String>>>) {
    // Runs `work` on a thread and `then` with each thing it sends, here.
    let tasks = cx.tasks.clone();
    fn later<T: Send + 'static>(tasks: &zgx_desktop::TaskSpawner, work: impl FnOnce(mpsc::Sender<T>) + Send + 'static, mut then: impl FnMut(T) + 'static) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || work(tx));
        tasks.spawn(async move {
            loop {
                match rx.try_recv() {
                    Ok(got) => then(got),
                    Err(mpsc::TryRecvError::Empty) => zgx::timer::sleep(Duration::from_millis(40)).await,
                    Err(_) => break,
                }
            }
        });
    }

    let sky = host.shared("weather", value(serde_json::json!({"city": "", "state": ""})));
    let t = tasks.clone();
    host.counted("weather", move |v| {
        let Value::Str(city) = &v else { return };
        let city = city.trim().to_string();
        if city.is_empty() { sky.set(value(serde_json::json!({"city": "", "state": ""}))); return }
        if let Some((_, _, had)) = WEATHER.lock().unwrap().as_ref().filter(|(c, at, _)| *c == city && at.elapsed() < Duration::from_secs(900)) {
            sky.set(value(had.clone()));
            return;
        }
        let (sky, asked) = (sky.clone(), city.clone());
        later(&t, move |tx| { let _ = tx.send(weather(&asked)); }, move |got| {
            if let Some(got) = &got { *WEATHER.lock().unwrap() = Some((city.clone(), std::time::Instant::now(), got.clone())) }
            sky.set(value(got.unwrap_or(serde_json::json!({"city": city, "state": "failed"}))));
        });
    });

    // The pictures of these pages ("url\nurl…"), and only these, as `host:pic…`: `pics` names those that are in.
    let pics = host.shared("pics", value(serde_json::json!({})));
    let shown: Rc<RefCell<std::collections::BTreeSet<String>>> = Rc::default();
    let (t, h) = (tasks.clone(), host.clone());
    host.counted("page_pics", move |v| {
        let Some(urls) = said(&v) else { return };
        let want: Vec<(String, PathBuf)> = urls.lines().filter_map(|u| Some((picture_of(u)?, crate::snapshot_path(u)))).collect();
        let names = |s: &std::collections::BTreeSet<String>| value(serde_json::Value::Object(s.iter().map(|n| (n.clone(), true.into())).collect()));
        {
            let mut had = shown.borrow_mut();
            had.retain(|n| { let stays = want.iter().any(|(w, _)| w == n); if !stays { h.image(n, None); } stays });
            pics.set(names(&had));
        }
        let missing: Vec<_> = want.into_iter().filter(|(n, _)| !shown.borrow().contains(n)).collect();
        let (h, pics, shown) = (h.clone(), pics.clone(), shown.clone());
        later(&t, move |tx| {
            for (name, path) in missing {
                let Ok(img) = image::open(path) else { continue };
                if tx.send((name, img.thumbnail(400, 250).into_rgba8())).is_err() { break }
            }
        }, move |(name, img)| {
            h.image(&name, zgx::image::ImageData::new(img.width(), img.height(), img.into_raw()).ok().map(std::sync::Arc::new));
            shown.borrow_mut().insert(name);
            pics.set(names(&shown.borrow()));
        });
    });

    let lately = host.shared("nt_recent", value(serde_json::json!([])));
    let (history, model, t) = (wins::history(), win.model.clone(), tasks.clone());
    host.counted("nt_recent", move |_| {
        // Not here: a new tab asks as it shows, while the tabs are still being changed (`borrow_mut`).
        let (history, model, lately) = (history.clone(), model.clone(), lately.clone());
        t.spawn(async move {
            zgx::timer::sleep(Duration::ZERO).await;
            let open: Vec<String> = model.borrow().tabs.iter().map(|t| t.url.clone()).collect();
            let list = left_lately(&history.borrow().visits, &open, |u| picture_of(u).is_some());
            lately.set(value(list.iter().map(|v| serde_json::json!({"url": v.url, "title": if v.title.is_empty() { &v.url } else { &v.title }, "host": web::host(&v.url), "pic": picture_of(&v.url)})).collect()));
        });
    });

    // The screenshot just taken (`grab_take`), to be marked up (ui/markup.luau): itself and its squares; let go on "".
    let h = host.clone();
    host.counted("shot_edit", move |v| {
        let win = me();
        if v == Value::Str("".into()) {
            win.shot.take();
            for name in ["shot", "shot_squares"] { h.image(name, None); }
            return;
        }
        let shot = win.shot.borrow();
        let Some((_, img)) = shot.as_ref() else { return };
        let picture = |i: &image::RgbaImage| zgx::image::ImageData::new(i.width(), i.height(), i.as_raw().clone()).ok().map(std::sync::Arc::new);
        h.image("shot", picture(img));
        h.image("shot_squares", picture(&squares(img)));
    });
    // Marked up: "copy" or "save", then the picture as a PNG in base64.
    let n = notes.clone();
    host.counted("shot_done", move |v| {
        use base64::Engine as _;
        let Some(s) = said(&v) else { return };
        let Some((what, data)) = s.split_once('\n') else { return };
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).unwrap_or_default();
        let done = if what == "copy" {
            image::load_from_memory(&bytes).is_ok_and(|i| { let i = i.into_rgba8(); crate::win::copy_rgba(i.width(), i.height(), i.as_raw()) })
        } else {
            let site = me().shot.borrow().as_ref().map(|s| s.0.clone()).unwrap_or_default();
            !bytes.is_empty() && std::fs::write(web::screenshot_path(&site), &bytes).is_ok()
        };
        n.borrow_mut().push(match (done, what) { (true, "copy") => "Screenshot copied", (true, _) => "Screenshot saved to Downloads", _ => "Couldn't keep the screenshot" }.into());
    });

    // An element of the page in front picked for its site's Boost (page_scripts/pick.js): its words, translated, as JSON.
    let (w, m) = (win.web.clone(), win.model.clone());
    host.counted("boost_pick", move |v| if let (Value::Str(words), Some(w)) = (&v, w.borrow().as_ref()) {
        let id = m.borrow().active;
        me().boosting.set(Some(id));
        w.act(id, &include_str!("../page_scripts/pick.js").replace("__WORDS__", words));
        w.focus(id);
    });
}

/// The rule an element picked in a page of `url` came to: added to its site's Boost, in every window.
pub(super) fn boosted(url: &str, css: &str) {
    crate::boost::add(&web::host(url), css);
    let all = Value::from_json(&crate::boost::all()).unwrap_or_default();
    for w in wins::all() { w.tell("boosts", all.clone()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_left_lately_are_one_a_site_and_not_open() {
        let v = |url: &str, last: u64| store::Visit { url: url.into(), title: String::new(), visits: 1, last };
        let visits = [v("https://a.com/1", 5), v("https://a.com/2", 9), v("https://b.com/", 8), v("https://c.com/", 7), v("https://d.com/", 6), v("file:///x", 10)];
        let got = left_lately(&visits, &["https://b.com/".into()], |u| u != "https://a.com/2");
        assert_eq!(got.iter().map(|v| v.url.as_str()).collect::<Vec<_>>(), ["https://c.com/", "https://d.com/", "https://a.com/1"]);
    }

    #[test]
    fn the_eyedropper_reads_the_pixel_under_it() {
        let img = image::RgbaImage::from_fn(40, 20, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        let middle = |x, y| around(&img, x, y)[60 * 6..61 * 6].to_string();
        assert_eq!((middle(0.5, 0.5).as_str(), middle(0.0, 0.0).as_str(), middle(1.0, 1.0).as_str()), ("140A00", "000000", "271300"));
        assert_eq!(around(&img, 1.0, 0.0).len(), 11 * 11 * 6);
    }

    #[test]
    fn hidden_parts_are_flat_squares() {
        let img = image::RgbaImage::from_fn(200, 100, |x, _| image::Rgba([if x % 2 == 0 { 0 } else { 255 }, 0, 0, 255]));
        let s = squares(&img);
        assert_eq!(s.dimensions(), (200, 100));
        assert!((0..13).all(|x| s.get_pixel(x, 3) == s.get_pixel(0, 3)));
        assert_eq!(squares(&image::RgbaImage::new(1, 1)).dimensions(), (1, 1));
    }
}
