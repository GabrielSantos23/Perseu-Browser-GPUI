//! The page in front: its zoom, find, source, reader, translation and tools.
use super::*;

pub(super) fn actions(host: &ScriptHost, win: &Rc<Win>) {
    let (model, web) = (&win.model, &win.web);
    let (w, m) = (web.clone(), model.clone());
    // What it came to, for ui/model.luau's notice.
    let (zoomed, zoom_n) = (host.shared("zoomed", Value::from_json(r#"{"n":0}"#).unwrap_or_default()), std::cell::Cell::new(0));
    host.counted("page_zoom", move |v| if let (Some(step), Some(w)) = (v.as_f64(), w.borrow().as_ref()) {
        if let Some((percent, changed)) = w.zoom(m.borrow().active, step as i32) {
            zoom_n.set(zoom_n.get() + 1);
            zoomed.set(Value::from_json(&serde_json::json!({"n": zoom_n.get(), "percent": percent, "changed": changed}).to_string()).unwrap_or_default());
        }
    });
    // Find in page (ui/find.luau, overlay.rs `draw_find`): "f" or "b" and the text, the next match either way (a
    // new text starts over); empty, or `page_find_stop`, clears the marks. The count is the page's `found`.
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_find", move |v| {
        let Value::Str(s) = &v else { return };
        let (dir, text) = s.split_once('\n').unwrap_or(("f", s));
        if let Some(w) = w.borrow().as_ref() { w.find(m.borrow().active, text, dir != "b") }
    });
    let (w, m) = (web.clone(), model.clone());
    // Closed (Esc, ×), the page it looked in takes the keyboard back.
    host.counted("page_find_stop", move |_| if let Some(w) = w.borrow().as_ref() {
        let id = m.borrow().active;
        w.stop_finding(id);
        w.focus(id);
    });
    // The keyboard back to the page in front (Settings closed).
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_focus", move |_| if let Some(w) = w.borrow().as_ref() { w.focus(m.borrow().active) });
    // The page's source in a new tab (Ctrl+U), as egui's Act::ViewSource.
    let m = model.clone();
    host.counted("page_source", move |_| {
        let mut m = m.borrow_mut();
        let url = m.tab(m.active).map(|t| t.url.clone()).filter(|u| u.starts_with("http") || u.starts_with("file:"));
        if let Some(url) = url { m.open(&format!("view-source:{url}"), true); }
    });
    // Reader mode (page_scripts/reader.js), in the shell's colours it's given as JSON; run again, it closes.
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_reader", move |v| if let (Value::Str(look), Some(w)) = (&v, w.borrow().as_ref()) {
        me().reading.set(Some(m.borrow().active));
        w.act(m.borrow().active, &include_str!("../page_scripts/reader.js").replace("__LOOK__", look));
    });
    // The page from one language to another (page_scripts/translate.js), "fr>pt" (">pt": from its own, whichever
    // it is), or back in its own words, "".
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_translate", move |v| if let (Value::Str(pair), Some(w)) = (&v, w.borrow().as_ref()) {
        let (from, to) = pair.split_once('>').unwrap_or_default();
        w.act(m.borrow().active, &translate_script(from.into(), to.into()));
    });
    // Has the page in front say its language ("lang") and whether it's an article ("article"), for the buttons
    // beside the address: its `page` has them then.
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_look", move |v| if let (Value::Str(what), Some(w)) = (&v, w.borrow().as_ref()) {
        let id = m.borrow().active;
        if what.contains("lang") { w.run_js(id, &translate_script("".into(), serde_json::Value::Null)) }
        if what.contains("article") { w.run_js(id, &include_str!("../page_scripts/reader.js").replace("__LOOK__", "null")) }
    });
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_devtools", move |_| if let Some(w) = w.borrow().as_ref() { w.devtools(m.borrow().active) });
}
