//! Split view: two to four web pages share the card. Two stand side by side; a third goes under the right one; four make
//! two rows of two. ui/split.luau draws the handles and the ring over the same places.
use egui::{pos2, Rect};

/// The gap between the pages, where the handles are.
const GAP: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Split {
    /// The tabs, 0 for none: left then right, the third under the right one, the fourth under the left one.
    ids: [u32; 4],
    /// The left column's share of the width, and the top row's of the height.
    pub x: f32,
    pub y: f32,
}

impl Split {
    pub fn new(a: u32, b: u32) -> Split { Split { ids: [a, b, 0, 0], x: 0.5, y: 0.5 } }

    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ { self.ids.iter().copied().filter(|id| *id != 0) }

    pub fn has(&self, id: u32) -> bool { self.ids().any(|i| i == id) }

    /// With tab `id` in it too; the same when it's full or has it.
    pub fn with(mut self, id: u32) -> Split {
        if !self.has(id) { if let Some(free) = self.ids.iter_mut().find(|i| **i == 0) { *free = id } }
        self
    }

    /// Only the tabs `keep` says, closed up; none when fewer than two are left.
    pub fn only(self, keep: impl Fn(u32) -> bool) -> Option<Split> {
        let mut ids = [0; 4];
        let left: Vec<u32> = self.ids().filter(|id| keep(*id)).collect();
        ids[..left.len()].copy_from_slice(&left);
        (left.len() > 1).then_some(Split { ids, ..self })
    }

    /// Where each tab's page goes in the `card`.
    pub fn places(&self, card: Rect) -> Vec<(u32, Rect)> {
        let n = self.ids().count();
        let (x, y) = (card.left() + card.width() * self.x, card.top() + card.height() * self.y);
        self.ids().enumerate().map(|(i, id)| {
            let (left, top) = (i == 0 || i == 3, i < 2);
            // The right column is halved from three pages on, the left from four.
            let halved = if left { n > 3 } else { n > 2 };
            let (x0, x1) = if left { (card.left(), x - GAP / 2.0) } else { (x + GAP / 2.0, card.right()) };
            let (y0, y1) = match (halved, top) {
                (false, _) => (card.top(), card.bottom()),
                (true, true) => (card.top(), y - GAP / 2.0),
                (true, false) => (y + GAP / 2.0, card.bottom()),
            };
            (id, Rect::from_min_max(pos2(x0, y0), pos2(x1, y1)))
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_come_and_go_and_never_overlap() {
        let card = Rect::from_min_max(pos2(0.0, 0.0), pos2(1008.0, 608.0));
        let mut s = Split::new(1, 2);
        for (n, id) in [(2, 2), (3, 3), (4, 4), (4, 5)] {
            s = s.with(id);
            let places = s.places(card);
            assert_eq!(places.len(), n);
            for (i, (_, a)) in places.iter().enumerate() {
                assert!(a.width() > 0.0 && a.height() > 0.0);
                for (_, b) in &places[i + 1..] {
                    assert!(a.right() <= b.left() || b.right() <= a.left() || a.bottom() <= b.top() || b.bottom() <= a.top(), "{a:?} {b:?}");
                }
            }
            // All of the card but the gaps.
            let area: f32 = places.iter().map(|(_, r)| r.width() * r.height()).sum();
            assert_eq!(area, match n { 2 => 1000.0 * 608.0, 3 => 500.0 * 608.0 + 500.0 * 600.0, _ => 1000.0 * 600.0 });
        }
        assert_eq!(s.only(|id| id != 2).unwrap().ids().collect::<Vec<_>>(), [1, 3, 4]);
        assert_eq!(s.only(|id| id == 2), None);
    }
}
