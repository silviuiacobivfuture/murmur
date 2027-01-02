//! The panes of a tab, as a tree. A node is a pane, or a split whose two kids
//! are beside each other or one above the other.

use eframe::egui::{Rect, Vec2, pos2, vec2};
use murmur_core::{Label, MachineId};

use super::views::Place;

pub const LEAST: f32 = 0.1;
const STEP: f32 = 0.05;
pub const MOST_PANES: usize = 12;
/// Two places closer than this are the same.
const NEAR: f32 = 1e-4;

pub type Id = u32;

/// The agent that a pane shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shown {
    pub machine: MachineId,
    pub agent: Label,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pane {
    pub id: Id,
    pub shows: Option<Shown>,
    /// The view of the window that it has instead.
    pub place: Option<Place>,
    /// The name that the Human gave it, or nothing.
    pub name: String,
}

impl Pane {
    pub fn is_empty(&self) -> bool {
        self.shows.is_none() && self.place.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cut {
    /// The second kid is right of the first.
    Right,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Down,
    Up,
    Right,
}

impl Way {
    fn cut(self) -> Cut {
        match self {
            Self::Left | Self::Right => Cut::Right,
            Self::Up | Self::Down => Cut::Down,
        }
    }

    fn is_forward(self) -> bool {
        matches!(self, Self::Right | Self::Down)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub id: Id,
    pub cut: Cut,
    /// How much the first kid gets.
    pub ratio: f32,
    pub kids: Box<[Node; 2]>,
}

// There are a few panes at most, so the size does not matter.
#[expect(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Pane(Pane),
    Split(Split),
}

/// A border that can be moved, with the area that it divides.
pub struct Border {
    pub split: Id,
    pub cut: Cut,
    pub ratio: f32,
    pub area: Rect,
}

pub fn in_bounds(ratio: f32) -> f32 {
    match ratio.is_finite() {
        true => ratio.clamp(LEAST, 1.0 - LEAST),
        false => 0.5,
    }
}

/// The two parts of an area.
pub fn divided(area: Rect, cut: Cut, ratio: f32) -> [Rect; 2] {
    match cut {
        Cut::Right => area.split_left_right_at_fraction(ratio).into(),
        Cut::Down => area.split_top_bottom_at_fraction(ratio).into(),
    }
}

impl Node {
    pub fn panes(&self) -> Vec<&Pane> {
        match self {
            Self::Pane(pane) => vec![pane],
            Self::Split(split) => split.kids.iter().flat_map(Self::panes).collect(),
        }
    }

    pub fn for_each(&mut self, change: &mut impl FnMut(&mut Pane)) {
        match self {
            Self::Pane(pane) => change(pane),
            Self::Split(split) => split.kids.iter_mut().for_each(|kid| kid.for_each(change)),
        }
    }

    pub fn pane(&self, id: Id) -> Option<&Pane> {
        self.panes().into_iter().find(|pane| pane.id == id)
    }

    pub fn change(&mut self, id: Id, change: impl FnOnce(&mut Pane)) {
        let mut change = Some(change);
        self.for_each(&mut |pane| {
            if pane.id == id
                && let Some(change) = change.take()
            {
                change(pane);
            }
        });
    }

    /// Puts a new pane beside one that is there.
    pub fn split_at(&mut self, id: Id, cut: Cut, split: Id, fresh: &Pane) {
        match self {
            Self::Pane(pane) if pane.id == id => {
                let kids = [self.clone(), Self::Pane(fresh.clone())];
                *self = Self::Split(Split {
                    id: split,
                    cut,
                    ratio: 0.5,
                    kids: Box::new(kids),
                });
            }
            Self::Pane(_) => {}
            Self::Split(node) => {
                for kid in node.kids.iter_mut() {
                    kid.split_at(id, cut, split, fresh);
                }
            }
        }
    }

    /// The same tree without a pane, or nothing if it was the only one.
    pub fn without(self, id: Id) -> Option<Self> {
        match self {
            Self::Pane(pane) => (pane.id != id).then_some(Self::Pane(pane)),
            Self::Split(split) => {
                let Split {
                    id: own,
                    cut,
                    ratio,
                    kids,
                } = split;
                let [first, second] = *kids;
                match (first.without(id), second.without(id)) {
                    (Some(first), Some(second)) => Some(Self::Split(Split {
                        id: own,
                        cut,
                        ratio,
                        kids: Box::new([first, second]),
                    })),
                    (first, second) => first.or(second),
                }
            }
        }
    }

    pub fn swap(&mut self, a: Id, b: Id) {
        let (Some(one), Some(other)) = (self.pane(a).cloned(), self.pane(b).cloned()) else {
            return;
        };
        self.for_each(&mut |pane| {
            if pane.id == a {
                *pane = other.clone();
            } else if pane.id == b {
                *pane = one.clone();
            }
        });
    }

    pub fn set_ratio(&mut self, id: Id, ratio: f32) {
        if let Self::Split(split) = self {
            if split.id == id {
                split.ratio = in_bounds(ratio);
            }
            for kid in split.kids.iter_mut() {
                kid.set_ratio(id, ratio);
            }
        }
    }

    /// Where the panes are, and the borders between them.
    pub fn places(&self, area: Rect) -> (Vec<(Id, Rect)>, Vec<Border>) {
        let (mut panes, mut borders) = (Vec::new(), Vec::new());
        self.place(area, &mut panes, &mut borders);
        (panes, borders)
    }

    fn place(&self, area: Rect, panes: &mut Vec<(Id, Rect)>, borders: &mut Vec<Border>) {
        match self {
            Self::Pane(pane) => panes.push((pane.id, area)),
            Self::Split(split) => {
                let parts = divided(area, split.cut, split.ratio);
                for (kid, part) in split.kids.iter().zip(parts) {
                    kid.place(part, panes, borders);
                }
                borders.push(Border {
                    split: split.id,
                    cut: split.cut,
                    ratio: split.ratio,
                    area,
                });
            }
        }
    }

    /// The pane beside another one: the nearest, then the one with most in
    /// common.
    pub fn neighbour(&self, id: Id, way: Way) -> Option<Id> {
        let whole = Rect::from_min_size(pos2(0.0, 0.0), Vec2::splat(1.0));
        let (panes, _) = self.places(whole);
        let (_, from) = *panes.iter().find(|(pane, _)| *pane == id)?;
        let mut best: Option<(Id, f32, f32)> = None;
        for (other, area) in panes.into_iter().filter(|(pane, _)| *pane != id) {
            let distance = match way {
                Way::Left => from.left() - area.right(),
                Way::Right => area.left() - from.right(),
                Way::Up => from.top() - area.bottom(),
                Way::Down => area.top() - from.bottom(),
            };
            let common = vec2(
                from.right().min(area.right()) - from.left().max(area.left()),
                from.bottom().min(area.bottom()) - from.top().max(area.top()),
            );
            let shared = match way.cut() {
                Cut::Right => common.y,
                Cut::Down => common.x,
            };
            if distance <= -NEAR || shared <= NEAR {
                continue;
            }
            let is_better = best.is_none_or(|(_, nearest, most)| {
                let by = distance - nearest;
                by < -NEAR || (by.abs() <= NEAR && shared > most + NEAR)
            });
            if is_better {
                best = Some((other, distance, shared));
            }
        }
        best.map(|(id, ..)| id)
    }

    /// Moves the nearest border on that side of a pane, or else the one
    /// opposite.
    pub fn resize(&mut self, id: Id, way: Way) {
        let mut above = Vec::new();
        self.splits_above(id, way.cut(), &mut above);
        let side = if way.is_forward() { 0 } else { 1 };
        let found = above.iter().find(|(_, _, place)| *place == side);
        if let Some(&(split, ratio, _)) = found.or(above.first()) {
            let by = if way.is_forward() { STEP } else { -STEP };
            self.set_ratio(split, ratio + by);
        }
    }

    /// The splits around a pane, the nearest first, each with its ratio and in
    /// which of its kids the pane is.
    fn splits_above(&self, id: Id, cut: Cut, above: &mut Vec<(Id, f32, usize)>) -> bool {
        let split = match self {
            Self::Pane(pane) => return pane.id == id,
            Self::Split(split) => split,
        };
        let mut kids = split.kids.iter();
        let place = kids.position(|kid| kid.splits_above(id, cut, above));
        if let Some(place) = place
            && split.cut == cut
        {
            above.push((split.id, split.ratio, place));
        }
        place.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(id: Id) -> Pane {
        Pane {
            place: None,
            id,
            shows: None,
            name: String::new(),
        }
    }

    /// 1 at the left, 2 above 3 at the right, where 3 is higher.
    fn three() -> Node {
        let mut root = Node::Pane(pane(1));
        root.split_at(1, Cut::Right, 10, &pane(2));
        root.split_at(2, Cut::Down, 11, &pane(3));
        root.set_ratio(11, 0.3);
        root
    }

    fn ids(root: &Node) -> Vec<Id> {
        root.panes().iter().map(|pane| pane.id).collect()
    }

    fn ratio(root: &Node, id: Id) -> f32 {
        let (_, borders) = root.places(Rect::from_min_size(pos2(0.0, 0.0), Vec2::splat(1.0)));
        borders.iter().find(|b| b.split == id).unwrap().ratio
    }

    #[test]
    fn panes_are_split_swapped_and_closed() {
        let mut root = three();
        assert_eq!(ids(&root), [1, 2, 3]);
        root.swap(1, 3);
        assert_eq!(ids(&root), [3, 2, 1]);
        root.swap(1, 99);
        assert_eq!(ids(&root), [3, 2, 1]);
        let root = root.without(2).unwrap();
        assert_eq!(ids(&root), [3, 1]);
        let root = root.without(3).unwrap();
        assert_eq!(root, Node::Pane(pane(1)));
        assert_eq!(root.without(1), None);
    }

    #[test]
    fn the_focus_goes_to_the_nearest_with_the_longest_common_border() {
        let root = three();
        assert_eq!(root.neighbour(1, Way::Right), Some(3), "it is higher");
        assert_eq!(root.neighbour(2, Way::Left), Some(1));
        assert_eq!(root.neighbour(2, Way::Down), Some(3));
        assert_eq!(root.neighbour(3, Way::Up), Some(2));
        assert_eq!(root.neighbour(1, Way::Up), None);
        assert_eq!(root.neighbour(1, Way::Left), None);
    }

    #[test]
    fn a_border_moves_within_bounds() {
        let mut root = three();
        root.resize(1, Way::Right);
        assert!((ratio(&root, 10) - 0.55).abs() < 1e-5);
        // At the edge of the window the opposite border moves.
        root.resize(3, Way::Right);
        assert!((ratio(&root, 10) - 0.6).abs() < 1e-5);
        root.resize(3, Way::Up);
        assert!((ratio(&root, 11) - 0.25).abs() < 1e-5);
        for _ in 0..40 {
            root.resize(1, Way::Left);
        }
        assert!((ratio(&root, 10) - LEAST).abs() < 1e-5);
        root.set_ratio(10, f32::NAN);
        assert!((ratio(&root, 10) - 0.5).abs() < 1e-5);
    }
}
