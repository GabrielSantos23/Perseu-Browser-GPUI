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
}

#[derive(Debug, PartialEq)]
pub struct Model {
    pub tabs: Vec<Tab>,
    /// Name, icon, colour (an index into `theme::SPACE_COLORS`), as store.rs keeps them.
    pub spaces: Vec<(String, String, usize)>,
    pub space: usize,
    /// The tab in front; 0 for none (the space is empty).
    pub active: u32,
    next: u32,
}

impl Model {
    /// The egui shell's first spaces (main.rs `App::new`).
    fn default_spaces() -> Vec<(String, String, usize)> {
        vec![("Work".into(), "briefcase".into(), 4), ("Personal".into(), "house".into(), 5), ("Research".into(), "flask-conical".into(), 6)]
    }

    pub fn new(spaces: Vec<(String, String, usize)>, saved: Vec<store::SavedTab>) -> Model {
        let spaces = if spaces.is_empty() { Model::default_spaces() } else { spaces };
        let mut m = Model { tabs: vec![], space: 0, active: 0, next: 1, spaces };
        for s in saved {
            let id = m.add(&s.url, &s.title, s.space);
            let t = m.tabs.last_mut().unwrap();
            (t.pinned, t.muted) = (s.pinned, s.muted);
            if s.active {
                (m.active, m.space) = (id, t.space);
            }
        }
        m
    }

    /// Last run's tabs and spaces (none in a private window, as egui's).
    pub fn load() -> Model {
        Model::new(store::load_spaces(), if store::private() { vec![] } else { store::load_session() })
    }

    pub fn save(&self) {
        if store::private() {
            return;
        }
        let tabs: Vec<store::SavedTab> = self.tabs.iter().map(|t| store::SavedTab { url: t.url.clone(), title: t.title.clone(), pinned: t.pinned, active: t.id == self.active, space: t.space, muted: t.muted }).collect();
        store::save_session(&tabs);
        store::save_spaces(&self.spaces);
    }

    fn add(&mut self, url: &str, title: &str, space: usize) -> u32 {
        let id = self.next;
        self.next += 1;
        let space = space.min(self.spaces.len() - 1);
        self.tabs.push(Tab { id, url: url.into(), title: title.into(), pinned: false, muted: false, space, loading: false });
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

    pub fn select(&mut self, id: u32) {
        if let Some(t) = self.tab(id) {
            (self.space, self.active) = (t.space, id);
        }
    }

    /// Closing the tab in front brings the next one (else the one before), as egui's `close_tabs`.
    pub fn close(&mut self, id: u32) {
        if id == self.active {
            let list: Vec<u32> = self.listed().iter().map(|t| t.id).collect();
            let at = list.iter().position(|&t| t == id).unwrap_or(0);
            self.active = list.iter().skip(at + 1).chain(list.iter().take(at).rev()).copied().find(|&t| t != id).unwrap_or(0);
        }
        self.tabs.retain(|t| t.id != id);
    }

    /// Into space `i`: its last tab comes in front (none if it is empty).
    pub fn select_space(&mut self, i: usize) {
        if i < self.spaces.len() {
            self.space = i;
            self.active = self.listed().last().map(|t| t.id).unwrap_or(0);
        }
    }

    /// A new space, in front with a new tab, as egui's New space dialog left empty (overlay.rs `DKind::NewSpace`).
    pub fn new_space(&mut self) {
        let color = self.spaces.len() % crate::theme::SPACE_COLORS.len();
        self.spaces.push(("New space".into(), "sparkle".into(), color));
        self.space = self.spaces.len() - 1;
        self.open("", true);
    }

    /// What the scripts read (`ui.shared("model")`).
    pub fn json(&self) -> String {
        let tab = |t: &&Tab| serde_json::json!({"id": t.id, "url": t.url, "title": if t.title.is_empty() { &t.url } else { &t.title }, "pinned": t.pinned, "loading": t.loading});
        let spaces: Vec<_> = self.spaces.iter().map(|(n, i, c)| serde_json::json!({"name": n, "icon": i, "color": c})).collect();
        serde_json::json!({"tabs": self.listed().iter().map(tab).collect::<Vec<_>>(), "spaces": spaces, "space": self.space, "active": self.active}).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(url: &str, space: usize, active: bool) -> store::SavedTab {
        store::SavedTab { url: url.into(), title: String::new(), pinned: false, active, space, muted: false }
    }

    #[test]
    fn loads_the_session_with_its_tab_in_front() {
        let m = Model::new(vec![], vec![saved("a", 0, false), saved("b", 1, true), saved("c", 9, false)]);
        assert_eq!(m.spaces.len(), 3);
        assert_eq!((m.active, m.space), (2, 1));
        assert_eq!(m.tab(3).unwrap().space, 2, "a space gone falls to the last one");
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
        m.new_space();
        assert_eq!((m.spaces.len(), m.space, m.listed().len()), (4, 3, 1));
    }
}
