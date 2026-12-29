//! The tabs: what their menu, their keys and dragging ask.
use super::*;

pub(super) fn actions(host: &ScriptHost, win: &Rc<Win>, cx: &mut WindowContext) {
    let (model, web) = (&win.model, &win.web);
    // The tab menu's and the keys' (phase 4).
    let id_of = |v: &Value| v.as_f64().map(|id| id as u32);
    let m = model.clone();
    host.counted("tab_reopen", move |v| { m.borrow_mut().reopen(id_of(&v)); });
    let m = model.clone();
    host.counted("tab_duplicate", move |v| if let Some(id) = id_of(&v) { m.borrow_mut().duplicate(id); });
    let m = model.clone();
    // "id,1" pins, "id,0" unpins: said, not toggled, so a second ask before the model comes back changes nothing.
    host.counted("tab_pin", move |v| {
        let Value::Str(s) = &v else { return };
        if let Some((id, on)) = s.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b == "1"))) { m.borrow_mut().set_pinned(id, on) }
    });
    let m = model.clone();
    host.counted("tab_cycle", move |v| m.borrow_mut().cycle(matches!(v, Value::Bool(true))));
    // The tab switcher (ui/switcher.luau): while it is up, Ctrl let go is watched for here, the page may have
    // the keyboard; it comes as `ctrl_up`.
    {
        let ctrl_up = host.shared("ctrl_up", Value::from_json(r#"{"n":0}"#).unwrap_or_default());
        host.counted("switcher_watch", |v| me().switcher_watch.set(matches!(v, Value::Bool(true))));
        let win = win.clone();
        cx.tasks.spawn(async move {
            let mut n = 0.0;
            loop {
                zgx::timer::sleep(Duration::from_millis(30)).await;
                if !win.switcher_watch.get() { continue }
                #[cfg(windows)]
                let held = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x11) } as u16 & 0x8000 != 0;
                #[cfg(not(windows))]
                let held = false;
                if !held {
                    win.switcher_watch.set(false);
                    n += 1.0;
                    ctrl_up.set(Value::from_json(&format!(r#"{{"n":{n}}}"#)).unwrap_or_default());
                }
            }
        });
    }
    let m = model.clone();
    host.counted("tab_nth", move |v| if let Some(n) = v.as_f64() { m.borrow_mut().nth(n as usize) });
    let (w, m) = (web.clone(), model.clone());
    host.counted("tab_mute", move |v| {
        let Some(id) = id_of(&v) else { return };
        let mut m = m.borrow_mut();
        let Some(t) = m.tab_mut(id) else { return };
        t.muted = !t.muted;
        if let Some(w) = w.borrow_mut().as_mut() {
            w.set_muted(id, t.muted);
        }
    });
    let (w, m) = (web.clone(), model.clone());
    host.counted("tab_close_others", move |v| {
        let Some(id) = id_of(&v) else { return };
        let gone = m.borrow_mut().close_others(id);
        if let Some(w) = w.borrow_mut().as_mut() {
            gone.iter().for_each(|g| w.close(*g));
        }
    });
    // Close tabs above / below: the ids come from the model, the pages go with them.
    for (name, above) in [("tab_close_above", true), ("tab_close_below", false)] {
        let (w, m) = (web.clone(), model.clone());
        host.does(name, move |v| {
            let Some(id) = id_of(&v) else { return };
            let mut m = m.borrow_mut();
            for g in m.around(id, above) {
                m.close(g);
                if let Some(w) = w.borrow_mut().as_mut() {
                    w.close(g);
                }
            }
        });
    }
    // A tab asleep keeps its place and lets its page go; it loads again in front.
    let (w, m) = (web.clone(), model.clone());
    {
        // Settings › Performance's memory by tab, as it asks while it's open: the tabs that hold most first.
        let (m, w, sh) = (model.clone(), web.clone(), host.shared("tab_memory", Value::from_json("[]").unwrap_or_default()));
        host.counted("tab_memory", move |_| {
            let (m, w) = (m.borrow(), w.borrow());
            let mut all = w.as_ref().map(|w| w.memory()).unwrap_or_default();
            all.sort_by_key(|t| std::cmp::Reverse(t.1));
            let rows: Vec<_> = all.into_iter().filter_map(|(id, bytes)| m.tab(id).map(|t| serde_json::json!({
                "id": id, "title": if t.title.is_empty() { &t.url } else { &t.title }, "mb": bytes / (1024 * 1024)}))).take(10).collect();
            sh.set(Value::from_json(&serde_json::Value::Array(rows).to_string()).unwrap_or_default());
        });
    }
    host.counted("tab_sleep", move |v| {
        let Some(id) = id_of(&v) else { return };
        // The tab in front goes behind the next one first (a middle click on the pin in front unloads it).
        let mut m = m.borrow_mut();
        if id == m.active { m.cycle(false) }
        if id != m.active {
            if let Some(w) = w.borrow_mut().as_mut() { w.close(id) }
        }
    });
    let (w, m) = (web.clone(), model.clone());
    host.counted("tab_sleep_others", move |v| {
        let Some(id) = id_of(&v) else { return };
        let m = m.borrow();
        if let Some(w) = w.borrow_mut().as_mut() {
            let asleep: Vec<u32> = m.tabs.iter().filter(|t| t.id != id && t.id != m.active && w.has(t.id)).map(|t| t.id).collect();
            asleep.into_iter().for_each(|t| w.close(t));
        }
    });
    // "id,space": Move to space.
    let m = model.clone();
    let m2 = model.clone();
    host.counted("tab_place", move |v| {
        let Value::Str(s) = &v else { return };
        if let Some((id, target)) = s.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))) {
            m2.borrow_mut().place(id, target);
        }
    });
    // "id,target,1": to just after the target, or before it.
    let m2 = model.clone();
    host.counted("tab_beside", move |v| {
        let Value::Str(s) = &v else { return };
        if let [id, target, after] = s.split(',').filter_map(|n| n.parse().ok()).collect::<Vec<u32>>()[..] {
            m2.borrow_mut().place_beside(id, target, after == 1);
        }
    });
    host.counted("tab_move", move |v| {
        let Value::Str(s) = &v else { return };
        if let Some((id, space)) = s.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))) {
            m.borrow_mut().move_to(id, space);
        }
    });
}
