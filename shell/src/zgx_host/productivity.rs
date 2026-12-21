//! Focus mode, snoozed tabs and highlights: what the scripts ask of them, and what comes due.
use super::*;
use crate::{focus, highlights, l10n, snooze};

fn value(json: &str) -> Value { Value::from_json(json).unwrap_or_default() }
fn tell(name: &'static str, json: &str) { wins::all().iter().for_each(|w| w.tell(name, value(json))) }
fn tell_focus() { tell("focus", &focus::json()) }
fn tell_snoozed() { tell("snoozed", &snooze::json()) }
pub(super) fn tell_highlights() { tell("highlights", &highlights::json()) }

/// The marks painted again wherever `url` is open.
fn repaint(url: &str) {
    for win in wins::all().iter().filter(|w| !w.private) {
        let (m, w) = (win.model.borrow(), win.web.borrow());
        let (Some(w), Some(script)) = (w.as_ref(), highlights::script(url, true)) else { continue };
        for t in m.tabs.iter().filter(|t| highlights::page(&t.url) == url) { w.run_js(t.id, &script) }
    }
}

pub(super) fn actions(host: &ScriptHost, win: &Rc<Win>, notes: &Rc<RefCell<Vec<String>>>) {
    host.shared("focus", value(&focus::json()));
    host.shared("snoozed", value(&snooze::json()));
    host.shared("highlights", value(&highlights::json()));

    // Focus mode on for so many minutes, or off with 0. Pages of its sites already open close, and are stopped as
    // their tabs open them again.
    host.counted("focus", move |v| {
        focus::set(v.as_f64().unwrap_or(0.0).clamp(0.0, 24.0 * 60.0) as u64);
        for win in wins::all() {
            let (m, mut w) = (win.model.borrow(), win.web.borrow_mut());
            let Some(w) = w.as_mut() else { continue };
            for t in m.tabs.iter().filter(|t| focus::blocks(&t.url)) { w.close(t.id) }
        }
        tell_focus();
    });

    // "id,when" (snooze.rs `due`): the tab away until then.
    let (m, w, said) = (win.model.clone(), win.web.clone(), notes.clone());
    host.counted("tab_snooze", move |v| {
        let Value::Str(s) = &v else { return };
        let Some((id, when)) = s.split_once(',').and_then(|(id, c)| Some((id.parse::<u32>().ok()?, snooze::due(c)?))) else { return };
        if store::private() { return }
        let Some(t) = m.borrow().tab(id).filter(|t| t.url.starts_with("http")).cloned() else { return };
        snooze::add(snooze::Snoozed { due: when, space: t.space, url: t.url, title: t.title });
        m.borrow_mut().close(id);
        if let Some(w) = w.borrow_mut().as_mut() { w.close(id) }
        said.borrow_mut().push(l10n::f("Tab snoozed until {}", &[&snooze::label(when)]));
        tell_snoozed();
    });
    // One wanted sooner, by its address.
    let m = win.model.clone();
    host.counted("snooze_open", move |v| if let Value::Str(url) = &v {
        let found = std::cell::Cell::new(false);
        for s in snooze::take(|s| s.url == **url && !found.replace(true)) { m.borrow_mut().open(&s.url, true); }
        tell_snoozed();
    });

    // What's selected in the page in front, highlighted with the note given ("" for none): the page says what it is.
    let (m, w) = (win.model.clone(), win.web.clone());
    host.counted("mark_add", move |v| if let (Value::Str(note), Some(w)) = (&v, w.borrow().as_ref()) {
        if store::private() { return }
        let id = m.borrow().active;
        *me().marking.borrow_mut() = Some((id, note.to_string()));
        w.run_js(id, &highlights::ask());
    });
    host.counted("mark_remove", |v| if let Some(url) = v.as_f64().and_then(|id| highlights::remove(id as u64)) { repaint(&url); tell_highlights() });
    // "id\nnote".
    host.counted("mark_note", |v| if let Value::Str(s) = &v {
        let Some((id, note)) = s.split_once('\n').and_then(|(id, n)| Some((id.parse().ok()?, n))) else { return };
        if let Some(url) = highlights::note(id, note) { repaint(&url); tell_highlights() }
    });
    // Its page in a new tab, scrolled to it.
    let m = win.model.clone();
    host.counted("mark_open", move |v| if let Some(url) = v.as_f64().and_then(|id| highlights::show(id as u64)) { m.borrow_mut().open(&url, true); });
}

/// Every 30 s: focus mode that ran out, and snoozed tabs whose time came, in the first normal window to look.
pub(super) fn tick(m: &mut Model, notes: &Rc<RefCell<Vec<String>>>, later: &mut Vec<Box<dyn FnOnce()>>) {
    if focus::ended() {
        notes.borrow_mut().push(l10n::t("Focus mode is over").into());
        later.push(Box::new(tell_focus));
    }
    if store::private() { return }
    let now = focus::now();
    let back = snooze::take(|s| s.due <= now);
    if back.is_empty() { return }
    for s in &back {
        let id = m.open(&s.url, false);
        if let Some(t) = m.tab_mut(id) { t.title = s.title.clone() }
        if id != m.active { m.move_to(id, s.space) }
    }
    notes.borrow_mut().push(if back.len() == 1 { l10n::f("Snoozed tab is back: {}", &[&back[0].title]) } else { l10n::f("{} snoozed tabs are back", &[&back.len()]) });
    later.push(Box::new(tell_snoozed));
}
