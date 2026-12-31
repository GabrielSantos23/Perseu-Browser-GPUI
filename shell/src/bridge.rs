//! The zgx shell's model (phase 2 of docs/zgx-migration-plan.md): tabs, spaces and which is in front, kept in the
//! same files as the egui shell's (store.rs: session.txt, spaces.txt), so either shell opens what the other left.
//! No egui and no CEF here: the host (zgx_host.rs) opens pages and publishes `json()` to the scripts.
use crate::store;

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: u32,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub muted: bool,
    pub space: usize,
    pub loading: bool,
    /// No page open for it (last run's, or put to sleep): the host says, each turn.
    pub asleep: bool,
    /// The site's icon, as `host:fav<id>` shows it: its generation (0 for none yet).
    pub icon: u64,
    /// The page's picture for its preview, as `host:snap<id>` shows it: its generation (0 for none yet).
    pub snap: u64,
    /// Its page plays sound (web.rs's media report): its row and tile offer to mute it.
    pub audio: bool,
    /// It showed a notification since it was last in front.
    pub news: bool,
}

#[derive(Debug, PartialEq)]
pub struct Model {
    pub tabs: Vec<Tab>,
    pub spaces: Vec<store::Space>,
    pub space: usize,
    /// The tab in front; 0 for none (the space is empty).
    pub active: u32,
    next: u32,
    /// The tabs closed last and where each was, newest last (Reopen closed tab, Recently closed); last run's too.
    closed: Vec<(Tab, usize)>,
    /// Settings › Tabs › After closing a tab: "right", "left" or "recent" (the one used last).
    pub close_to: String,
    /// The tabs brought in front, the latest last (for `close_to` "recent").
    pub recent: Vec<u32>,
    /// The tab a page last opened a tab from, and that tab (`open_beside`).
    beside: Option<(u32, u32)>,
}

impl Model {
    /// The egui shell's first spaces (main.rs `App::new`).
    fn default_spaces() -> Vec<store::Space> {
        [("Work", "briefcase", 4), ("Personal", "house", 5), ("Research", "flask-conical", 6)].map(|(n, i, c)| (n.into(), i.into(), c, String::new(), String::new())).into()
    }

    pub fn new(spaces: Vec<store::Space>, saved: Vec<store::SavedTab>) -> Model {
        let spaces = if spaces.is_empty() { Model::default_spaces() } else { spaces };
        let mut m = Model { tabs: vec![], space: 0, active: 0, next: 1, spaces, closed: vec![], close_to: "right".into(), recent: vec![], beside: None };
        m.restore(saved);
        m
    }

    fn restore(&mut self, saved: Vec<store::SavedTab>) {
        for s in saved {
            let id = self.add(&s.url, &s.title, s.space);
            let t = self.tabs.last_mut().unwrap();
            (t.pinned, t.muted) = (s.pinned, s.muted);
            if s.active {
                (self.active, self.space) = (id, t.space);
            }
        }
    }

    /// Window `window`'s (wins.rs): the spaces and, for the one that opens the `session`, last run's tabs.
    /// Settings › Tabs › On startup "pinned": only the pinned tabs come back.
    pub fn load(window: u32, session: bool) -> Model {
        let mut saved = if session { store::load_session() } else { vec![] };
        let setting = |k: &str| store::load_settings().into_iter().find(|(key, _)| key == k).map(|(_, v)| v).unwrap_or_default();
        if setting("on_startup") == "pinned" {
            saved.retain(|t| t.pinned);
        }
        let mut m = Model::new(store::load_spaces(), vec![]);
        // A tab keeps its id as it goes to another window, so each window counts from its own million.
        m.next = window * 1_000_000 + 1;
        m.restore(saved);
        for s in if session { store::load_closed() } else { vec![] } {
            m.add(&s.url, &s.title, s.space);
            let mut t = m.tabs.pop().unwrap();
            (t.pinned, t.muted) = (s.pinned, s.muted);
            m.closed.push((t, usize::MAX));
        }
        if let Some(to) = Some(setting("after_close")).filter(|s| !s.is_empty()) { m.close_to = to }
        m
    }

    /// A tab a page opened (Settings › Tabs › Open links beside their tab): after the tab in front and the tabs it
    /// opened before, not at the end.
    pub fn open_beside(&mut self, url: &str, front: bool) -> u32 {
        let opener = self.active;
        let anchor = match self.beside {
            Some((o, last)) if o == opener && self.tab(last).is_some() => last,
            _ => opener,
        };
        let id = self.open(url, front);
        if let (Some(from), Some(at)) = (self.tabs.iter().position(|t| t.id == anchor), self.tabs.iter().position(|t| t.id == id)) {
            if from + 1 < at {
                let t = self.tabs.remove(at);
                self.tabs.insert(from + 1, t);
            }
        }
        if opener != 0 { self.beside = Some((opener, id)) }
        id
    }

    /// The windows' tabs as one session, the first's in front (the window last in front).
    pub fn save(windows: &[&Model]) {
        let Some(front) = windows.first() else { return };
        let saved = |t: &Tab| store::SavedTab { url: t.url.clone(), title: t.title.clone(), pinned: t.pinned, active: t.id == front.active, space: t.space, muted: t.muted };
        // Oldest window first, so the order holds whichever is in front.
        let mut windows = windows.to_vec();
        windows.sort_by_key(|m| m.next);
        store::save_session(&windows.iter().flat_map(|m| &m.tabs).map(saved).collect::<Vec<_>>());
        let closed: Vec<_> = windows.iter().flat_map(|m| &m.closed).collect();
        store::save_closed(&closed.iter().skip(closed.len().saturating_sub(25)).map(|(t, _)| saved(t)).collect::<Vec<_>>());
        store::save_spaces(&front.spaces);
    }

    /// `id` out of this window for another one, not as a closed tab.
    pub fn give(&mut self, id: u32) -> Option<Tab> {
        let t = self.tab(id)?.clone();
        self.close(id);
        self.closed.retain(|(c, _)| c.id != id);
        Some(t)
    }

    /// Another window's tab, in front in this one's space. Its pictures are that window's: they're looked for again.
    pub fn take_in(&mut self, t: Tab) {
        self.active = t.id;
        self.tabs.push(Tab { space: self.space, icon: 0, snap: 0, ..t });
    }

    /// A window that closed while this one stays: its pinned tabs come here, the rest can be reopened.
    pub fn inherit(&mut self, from: &mut Model) {
        let last = self.spaces.len() - 1;
        let here = |t: Tab| Tab { space: t.space.min(last), asleep: true, loading: false, audio: false, icon: 0, snap: 0, ..t };
        self.closed.extend(from.closed.drain(..).map(|(t, at)| (here(t), at)));
        for t in from.tabs.drain(..).filter(|t| !t.url.is_empty()) {
            if t.pinned { self.tabs.push(here(t)) } else { self.closed.push((here(t), usize::MAX)) }
        }
    }

    fn add(&mut self, url: &str, title: &str, space: usize) -> u32 {
        let id = self.next;
        self.next += 1;
        let space = space.min(self.spaces.len() - 1);
        self.tabs.push(Tab { id, url: url.into(), title: title.into(), pinned: false, muted: false, space, loading: false, asleep: true, icon: 0, snap: 0, audio: false, news: false });
        id
    }

    /// A new tab in the space in front; `front` brings it in front (a middle click doesn't).
    pub fn open(&mut self, url: &str, front: bool) -> u32 {
        let id = self.add(url, "", self.space);
        if front || self.active == 0 {
            self.active = id;
        }
        id
    }

    pub fn tab(&self, id: u32) -> Option<&Tab> { self.tabs.iter().find(|t| t.id == id) }
    pub fn tab_mut(&mut self, id: u32) -> Option<&mut Tab> { self.tabs.iter_mut().find(|t| t.id == id) }

    /// The space's tabs in order: pinned first, as the egui shell lists them.
    pub fn listed(&self) -> Vec<&Tab> {
        let mut list: Vec<&Tab> = self.tabs.iter().filter(|t| t.space == self.space).collect();
        list.sort_by_key(|t| !t.pinned);
        list
    }

    /// A pinned tab is every space's (the sidebar shows the pins in each), so it comes to the front where you are;
    /// any other takes you to its space.
    pub fn select(&mut self, id: u32) {
        if let Some(t) = self.tab(id) {
            if !t.pinned {
                self.space = t.space;
            }
            self.active = id;
        }
    }

    /// Closing the tab in front brings the next one (else the one before), as egui's `close_tabs`.
    pub fn close(&mut self, id: u32) {
        if id == self.active {
            let list: Vec<u32> = self.listed().iter().map(|t| t.id).collect();
            let at = list.iter().position(|&t| t == id).unwrap_or(0);
            let right = || list.iter().skip(at + 1).chain(list.iter().take(at).rev()).copied().find(|&t| t != id);
            self.active = match self.close_to.as_str() {
                "left" => list.iter().take(at).rev().chain(list.iter().skip(at + 1)).copied().find(|&t| t != id),
                "recent" => self.recent.iter().rev().copied().find(|&t| t != id && list.contains(&t)).or_else(right),
                _ => right(),
            }
            .unwrap_or(0);
        }
        if let Some(at) = self.tabs.iter().position(|t| t.id == id) {
            let t = self.tabs.remove(at);
            // A new tab holds nothing to bring back.
            if !t.url.is_empty() { self.closed.push((t, at)) }
        }
    }

    /// Clear browsing data: no closed tab to bring back.
    pub fn forget_closed(&mut self) { self.closed.clear() }

    /// The other tabs of `id`'s space, but pinned ones; the ids closed, for their pages.
    pub fn close_others(&mut self, id: u32) -> Vec<u32> {
        let Some(space) = self.tab(id).map(|t| t.space) else { return vec![] };
        let gone: Vec<u32> = self.tabs.iter().filter(|t| t.space == space && t.id != id && !t.pinned).map(|t| t.id).collect();
        self.select(id);
        for &g in &gone {
            self.close(g);
        }
        gone
    }

    /// A closed tab (`id`, else the last one) comes back in front, in its space and where it was, as the same tab: its
    /// folder still knows it.
    pub fn reopen(&mut self, id: Option<u32>) -> Option<u32> {
        let i = match id { Some(id) => self.closed.iter().position(|(t, _)| t.id == id)?, None => self.closed.len().checked_sub(1)? };
        let (t, at) = self.closed.remove(i);
        let id = t.id;
        // Its page went with it, and its space may have since.
        self.tabs.insert(at.min(self.tabs.len()), Tab { asleep: true, loading: false, audio: false, space: t.space.min(self.spaces.len() - 1), ..t });
        self.select(id);
        Some(id)
    }

    /// A copy of `id` beside it, in front.
    pub fn duplicate(&mut self, id: u32) -> Option<u32> {
        let t = self.tab(id)?.clone();
        let new = self.add(&t.url, &t.title, t.space);
        let n = self.tabs.pop().unwrap();
        let at = self.tabs.iter().position(|x| x.id == id).map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(at, n);
        self.select(new);
        Some(new)
    }

    /// The tabs listed above `id` (or below), but pinned ones (Close tabs above / below).
    pub fn around(&self, id: u32, above: bool) -> Vec<u32> {
        let list: Vec<&Tab> = self.listed();
        let Some(at) = list.iter().position(|t| t.id == id) else { return vec![] };
        let side = if above { &list[..at] } else { &list[at + 1..] };
        side.iter().filter(|t| !t.pinned).map(|t| t.id).collect()
    }

    /// A drag in the list: `id` takes `target`'s place, the tabs between shifting one along.
    pub fn place(&mut self, id: u32, target: u32) {
        let (Some(from), Some(to)) = (self.tabs.iter().position(|t| t.id == id), self.tabs.iter().position(|t| t.id == target)) else { return };
        let t = self.tabs.remove(from);
        self.tabs.insert(to, t);
    }

    /// A drop beside `target` (a pin's tile): `id` goes just before it, or after.
    pub fn place_beside(&mut self, id: u32, target: u32, after: bool) {
        if id == target || self.tab(target).is_none() { return }
        let Some(from) = self.tabs.iter().position(|t| t.id == id) else { return };
        let t = self.tabs.remove(from);
        let to = self.tabs.iter().position(|t| t.id == target).unwrap();
        self.tabs.insert(to + after as usize, t);
    }

    /// `id` goes to space `space`, at its end; the tab in front stays where it is, or the next one comes.
    pub fn move_to(&mut self, id: u32, space: usize) {
        if space >= self.spaces.len() || self.tab(id).is_none_or(|t| t.space == space) {
            return;
        }
        if id == self.active {
            let list: Vec<u32> = self.listed().iter().map(|t| t.id).collect();
            let at = list.iter().position(|&t| t == id).unwrap_or(0);
            self.active = list.iter().skip(at + 1).chain(list.iter().take(at).rev()).copied().find(|&t| t != id).unwrap_or(0);
        }
        let at = self.tabs.iter().position(|t| t.id == id).unwrap();
        let mut t = self.tabs.remove(at);
        t.space = space;
        self.tabs.push(t);
    }

    pub fn set_pinned(&mut self, id: u32, on: bool) {
        if let Some(t) = self.tab_mut(id) {
            t.pinned = on;
        }
    }

    /// The next tab of the list (the one before with `back`), round (Ctrl+Tab).
    pub fn cycle(&mut self, back: bool) {
        let list: Vec<u32> = self.listed().iter().map(|t| t.id).collect();
        let Some(at) = list.iter().position(|&t| t == self.active) else { return };
        let n = list.len();
        self.active = list[if back { (at + n - 1) % n } else { (at + 1) % n }];
    }

    /// The `n`th tab of the list, the last for 9 (Ctrl+1..9).
    pub fn nth(&mut self, n: usize) {
        let list: Vec<u32> = self.listed().iter().map(|t| t.id).collect();
        let pick = if n >= 9 { list.last() } else { list.get(n.saturating_sub(1)) };
        if let Some(&id) = pick {
            self.active = id;
        }
    }

    /// Into space `i`: its last tab comes in front (none if it is empty).
    pub fn select_space(&mut self, i: usize) {
        if i < self.spaces.len() {
            self.space = i;
            self.active = self.listed().last().map(|t| t.id).unwrap_or(0);
        }
    }

    /// A new space, in front with a new tab, as egui's New space dialog left empty (overlay.rs `DKind::NewSpace`).
    pub fn new_space(&mut self, name: &str) {
        self.add_space(name);
        self.space = self.spaces.len() - 1;
        self.open("", true);
    }

    pub fn add_space(&mut self, name: &str) {
        let color = self.spaces.len() % crate::theme::SPACE_COLORS.len();
        let name = if name.trim().is_empty() { "New space" } else { name.trim() };
        self.spaces.push((name.into(), "sparkle".into(), color, String::new(), String::new()));
    }

    /// Settings › Spaces: a space's name or icon.
    pub fn edit_space(&mut self, i: usize, name: Option<&str>, icon: Option<&str>, color: Option<usize>) {
        let Some(sp) = self.spaces.get_mut(i) else { return };
        if let Some(n) = name.map(str::trim).filter(|n| !n.is_empty()) { sp.0 = n.into() }
        if let Some(ic) = icon { sp.1 = ic.into() }
        if let Some(c) = color.filter(|&c| c < crate::theme::SPACE_COLORS.len()) { sp.2 = c }
    }

    /// Settings › Spaces › Delete: its tabs go to the space before it (the next, for the first); the last space stays.
    pub fn delete_space(&mut self, i: usize) {
        if self.spaces.len() < 2 || i >= self.spaces.len() {
            return;
        }
        let to = if i == 0 { 0 } else { i - 1 };
        self.spaces.remove(i);
        for t in &mut self.tabs {
            if t.space == i { t.space = to } else if t.space > i { t.space -= 1 }
        }
        if self.space == i { self.space = to } else if self.space > i { self.space -= 1 }
    }

    /// What the scripts read (`ui.shared("model")`).
    /// Every space's tabs, in order (ui/model.luau lists a space's and the pins itself). Written straight to text, with
    /// no `serde_json::Value` between: the host builds it every turn to see whether anything changed.
    pub fn json(&self) -> String {
        use std::fmt::Write;
        let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
        let mut out = String::with_capacity(160 * self.tabs.len() + 64);
        out.push_str(r#"{"tabs":["#);
        for (i, t) in self.tabs.iter().enumerate() {
            let title = if t.title.is_empty() { &t.url } else { &t.title };
            let _ = write!(out, r#"{}{{"id":{},"url":{},"title":{},"pinned":{},"muted":{},"loading":{},"space":{},"asleep":{},"icon":{},"snap":{},"audio":{},"news":{},"chat":{}}}"#,
                if i > 0 { "," } else { "" }, t.id, q(&t.url), q(title), t.pinned, t.muted, t.loading, t.space, t.asleep, t.icon, t.snap, t.audio, t.news, store::is_chat(&t.url));
        }
        out.push_str(r#"],"spaces":["#);
        for (i, (n, ic, c, jar, look)) in self.spaces.iter().enumerate() {
            let _ = write!(out, r#"{}{{"name":{},"icon":{},"color":{},"own":{},"look":{}}}"#, if i > 0 { "," } else { "" }, q(n), q(ic), serde_json::to_string(c).unwrap_or_default(), !jar.is_empty(), q(look));
        }
        let _ = write!(out, r#"],"space":{},"active":{},"closed":["#, self.space, self.active);
        for (i, (t, _)) in self.closed.iter().rev().take(15).enumerate() {
            let _ = write!(out, r#"{}{{"id":{},"title":{}}}"#, if i > 0 { "," } else { "" }, t.id, q(if t.title.is_empty() { &t.url } else { &t.title }));
        }
        out.push_str("]}");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(url: &str, space: usize, active: bool) -> store::SavedTab {
        store::SavedTab { url: url.into(), title: String::new(), pinned: false, active, space, muted: false }
    }

    #[test]
    fn the_model_as_text_is_what_serde_would_write() {
        let mut m = Model::new(vec![], vec![saved("https://a.com/\"x\"", 0, false), saved("b", 1, true)]);
        m.tabs[0].title = "Tab \u{e9} \\ \n".into();
        for url in ["c\"", "d"] {
            let id = m.open(url, false);
            m.close(id);
        }
        let t = |t: &Tab| serde_json::json!({"id": t.id, "url": t.url, "title": if t.title.is_empty() { &t.url } else { &t.title }, "pinned": t.pinned, "muted": t.muted, "loading": t.loading, "space": t.space, "asleep": t.asleep, "icon": t.icon, "snap": t.snap, "audio": t.audio, "news": t.news, "chat": store::is_chat(&t.url)});
        let spaces: Vec<_> = m.spaces.iter().map(|(n, i, c, jar, look)| serde_json::json!({"name": n, "icon": i, "color": c, "own": !jar.is_empty(), "look": look})).collect();
        let want = serde_json::json!({"tabs": m.tabs.iter().map(t).collect::<Vec<_>>(), "spaces": spaces, "space": m.space, "active": m.active, "closed": m.closed.iter().rev().map(|(t, _)| serde_json::json!({"id": t.id, "title": if t.title.is_empty() { &t.url } else { &t.title }})).collect::<Vec<_>>()});
        assert_eq!(serde_json::from_str::<serde_json::Value>(&m.json()).unwrap(), want);
    }

    #[test]
    fn loads_the_session_with_its_tab_in_front() {
        let m = Model::new(vec![], vec![saved("a", 0, false), saved("b", 1, true), saved("c", 9, false)]);
        assert_eq!(m.spaces.len(), 3);
        assert_eq!((m.active, m.space), (2, 1));
        assert_eq!(m.tab(3).unwrap().space, 2, "a space gone falls to the last one");
    }

    #[test]
    fn closing_goes_where_settings_say_and_pages_open_beside() {
        let mut m = Model::new(vec![], vec![saved("a", 0, false), saved("b", 0, false), saved("c", 0, true), saved("d", 0, false)]);
        m.close_to = "left".into();
        m.close(3);
        assert_eq!(m.active, 2);
        m.close_to = "recent".into();
        m.select(4);
        m.recent = vec![1, 4];
        m.close(4);
        assert_eq!(m.active, 1);
        let (x, y) = (m.open_beside("x", false), m.open_beside("y", false));
        let order: Vec<u32> = m.tabs.iter().map(|t| t.id).collect();
        assert_eq!(order, vec![1, x, y, 2], "opened beside a, in the order opened");
    }

    #[test]
    fn a_deleted_space_hands_its_tabs_to_the_one_before() {
        let mut m = Model::new(vec![], vec![saved("a", 0, false), saved("b", 1, false), saved("c", 2, true)]);
        m.delete_space(1);
        assert_eq!(m.spaces.len(), 2);
        assert_eq!((m.tab(2).unwrap().space, m.tab(3).unwrap().space, m.space), (0, 1, 1));
        m.delete_space(0);
        m.delete_space(0);
        assert_eq!(m.spaces.len(), 1, "the last space stays");
    }

    #[test]
    fn a_pin_comes_forward_in_the_space_you_are_in() {
        let mut m = Model::new(vec![], vec![saved("a", 0, false), saved("b", 1, true)]);
        m.tab_mut(1).unwrap().pinned = true;
        m.select(1);
        assert_eq!((m.active, m.space), (1, 1), "the pin made in space 0 opens in space 1");
        m.tab_mut(1).unwrap().pinned = false;
        m.select(1);
        assert_eq!(m.space, 0, "an unpinned tab takes you to its space");
    }

    #[test]
    fn a_dragged_tab_takes_the_place_it_lands_on() {
        let mut m = Model::new(vec![], vec![saved("a", 0, true), saved("b", 0, false), saved("c", 0, false)]);
        m.place(1, 3);
        assert_eq!(m.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), [2, 3, 1]);
        m.place(1, 2);
        assert_eq!(m.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), [1, 2, 3]);
    }

    #[test]
    fn a_tab_dropped_beside_another_lands_on_the_side_it_was_let_go() {
        let drop = |id, target, after| {
            let mut m = Model::new(vec![], vec![saved("a", 0, true), saved("b", 0, true), saved("c", 0, true), saved("d", 0, false)]);
            m.place_beside(id, target, after);
            m.tabs.iter().map(|t| t.id).collect::<Vec<_>>()
        };
        assert_eq!(drop(1, 3, true), [2, 3, 1, 4]);
        assert_eq!(drop(1, 3, false), [2, 1, 3, 4]);
        assert_eq!(drop(4, 1, false), [4, 1, 2, 3]);
        assert_eq!(drop(4, 1, true), [1, 4, 2, 3]);
        assert_eq!(drop(2, 2, true), [1, 2, 3, 4]);
        assert_eq!(drop(2, 9, true), [1, 2, 3, 4]);
    }

    #[test]
    fn closing_the_front_tab_brings_the_next_then_the_one_before() {
        let mut m = Model::new(vec![], vec![saved("a", 0, false), saved("b", 0, true), saved("c", 0, false)]);
        m.close(2);
        assert_eq!(m.active, 3);
        m.close(3);
        assert_eq!(m.active, 1);
        m.close(1);
        assert_eq!(m.active, 0);
    }

    #[test]
    fn spaces_keep_their_own_tabs() {
        let mut m = Model::new(vec![], vec![saved("a", 0, true)]);
        m.select_space(1);
        assert_eq!(m.active, 0);
        let b = m.open("b", true);
        assert_eq!((m.active, m.tab(b).unwrap().space), (b, 1));
        m.select(1);
        assert_eq!((m.space, m.active), (0, 1));
        assert!(m.json().contains(r#""active":1"#));
        m.new_space("");
        assert_eq!(m.listed().len(), 1);
        m.select(1);
        assert_eq!(m.spaces.len(), 4);
    }

    #[test]
    fn reopen_duplicate_cycle_and_close_others() {
        let mut m = Model::new(vec![], vec![saved("a", 0, true), saved("b", 0, false), saved("c", 0, false)]);
        let d = m.duplicate(1).unwrap();
        assert_eq!(m.listed().iter().map(|t| t.url.as_str()).collect::<Vec<_>>(), ["a", "a", "b", "c"]);
        assert_eq!(m.active, d);
        m.cycle(false);
        assert_eq!(m.active, 2);
        m.cycle(true);
        m.cycle(true);
        assert_eq!(m.active, 1);
        m.nth(9);
        assert_eq!(m.active, 3);
        m.set_pinned(2, true);
        assert_eq!(m.close_others(3), vec![1, d]);
        assert_eq!(m.listed().len(), 2, "the pinned tab stays");
        // Undone, they are back where they were, as the same tabs; a blank tab leaves nothing to undo.
        let blank = m.open("", true);
        m.close(blank);
        assert_eq!((m.reopen(None), m.reopen(None), m.reopen(None)), (Some(d), Some(1), None));
        assert_eq!(m.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), [1, d, 2, 3]);
        m.close(1);
        m.close(2);
        assert_eq!((m.reopen(Some(1)), m.reopen(Some(1)), m.active), (Some(1), None, 1), "one picked from the list");
    }

    #[test]
    fn a_tab_goes_to_another_window_and_a_closed_window_leaves_its_tabs() {
        let mut a = Model::new(vec![], vec![saved("a", 0, true), saved("b", 0, false), saved("p", 0, false)]);
        let mut b = Model::new(vec![], vec![]);
        b.space = 1;
        b.take_in(a.give(1).unwrap());
        assert_eq!((a.active, a.reopen(None)), (2, None), "given, not closed");
        assert_eq!((b.active, b.tab(1).unwrap().space), (1, 1));
        a.set_pinned(3, true);
        b.inherit(&mut a);
        assert_eq!(b.tabs.iter().map(|t| t.url.as_str()).collect::<Vec<_>>(), ["a", "p"], "the pinned one comes along");
        assert_eq!((b.reopen(None), b.reopen(None)), (Some(2), None), "the rest can be reopened");
    }

    #[test]
    fn around_and_move_to() {
        let mut m = Model::new(vec![], vec![saved("a", 0, false), saved("b", 0, true), saved("c", 0, false)]);
        assert_eq!((m.around(2, true), m.around(2, false)), (vec![1], vec![3]));
        m.move_to(2, 1);
        assert_eq!((m.active, m.tab(2).unwrap().space), (3, 1));
    }
}
