// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! City planning: turns a folder into districts, streets and building plots.
//!
//! The ground plan is a squarified treemap (Bruls, Huizing & van Wijk) with
//! gaps for streets. Building volume is proportional to file size, see
//! [`crate::tree`].

use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::tree::{Kind, Tree, plot_weight};

/// Edge length of the whole city, in world units. The city is centred on the origin.
pub const SIDE: f32 = 100.0;
const TALLEST: f32 = 40.0;
const LOWEST: f32 = 0.18;
/// Plots narrower than this are not worth drawing.
const MIN_PLOT: f32 = 0.09;
/// Folders on smaller plots stay closed and are drawn as one building.
const MIN_DISTRICT: f32 = 1.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plot {
    pub x0: f32,
    pub z0: f32,
    pub x1: f32,
    pub z1: f32,
}

impl Plot {
    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn depth(&self) -> f32 {
        self.z1 - self.z0
    }
    pub fn min_side(&self) -> f32 {
        self.width().min(self.depth())
    }
    pub fn center(&self) -> (f32, f32) {
        ((self.x0 + self.x1) / 2.0, (self.z0 + self.z1) / 2.0)
    }
    pub fn contains(&self, x: f32, z: f32) -> bool {
        x >= self.x0 && x <= self.x1 && z >= self.z0 && z <= self.z1
    }
    fn inset(&self, by: f32) -> Plot {
        let by = by.min(self.min_side() * 0.45);
        Plot { x0: self.x0 + by, z0: self.z0 + by, x1: self.x1 - by, z1: self.z1 - by }
    }
    fn mirrored(&self, within: &Plot, x: bool, z: bool) -> Plot {
        let mut p = *self;
        if x {
            (p.x0, p.x1) = (within.x0 + within.x1 - self.x1, within.x0 + within.x1 - self.x0);
        }
        if z {
            (p.z0, p.z1) = (within.z0 + within.z1 - self.z1, within.z0 + within.z1 - self.z0);
        }
        p
    }
}

pub struct District {
    pub node: u32,
    pub plot: Plot,
    pub depth: u32,
    /// Height of the pavement.
    pub top: f32,
}

pub struct Building {
    pub node: u32,
    pub plot: Plot,
    pub base: f32,
    pub height: f32,
}

/// An empty plot where something stood at an earlier scan.
pub struct Lot {
    /// Index into the list of things that are gone.
    pub gone: usize,
    pub plot: Plot,
    pub base: f32,
}

/// Sizes of vanished things by folder: `(index, bytes)`.
pub type Vacancies = HashMap<u32, Vec<(usize, u64)>>;

pub struct City {
    pub root: u32,
    pub lots: Vec<Lot>,
    /// Outer districts come before the ones inside them.
    pub districts: Vec<District>,
    pub buildings: Vec<Building>,
}

/// Plan a city for folder `root` with at most about `budget` buildings, and
/// keep the plots of `vacant` things free.
pub fn plan(tree: &Tree, root: u32, budget: usize, vacant: &Vacancies) -> City {
    let open = choose_open(tree, root, budget);
    let half = SIDE / 2.0;
    let ground = Plot { x0: -half, z0: -half, x1: half, z1: half };
    let mut city = City { root, lots: Vec::new(), districts: Vec::new(), buildings: Vec::new() };
    Planner { tree, open: &open, vacant }.lay_out(&mut city, root, ground, 0);

    let ratio = |id: u32| {
        let n = tree.node(id);
        if n.weight > 0.0 { (n.size as f64 / n.weight) as f32 } else { 0.0 }
    };
    let highest = city.buildings.iter().map(|b| ratio(b.node)).fold(0.0, f32::max);
    if highest > 0.0 {
        for b in &mut city.buildings {
            let h = LOWEST + TALLEST * ratio(b.node) / highest;
            // Keep slivers from turning into needles.
            b.height = h.min(LOWEST + b.plot.min_side() * 12.0);
        }
    }
    city
}

/// Open the heaviest folders first until the building budget is spent.
fn choose_open(tree: &Tree, root: u32, budget: usize) -> HashSet<u32> {
    #[derive(PartialEq)]
    struct Item(f64, u32);
    impl Eq for Item {}
    impl PartialOrd for Item {
        fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(o))
        }
    }
    impl Ord for Item {
        fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            self.0.total_cmp(&o.0).then(self.1.cmp(&o.1))
        }
    }

    let mut open = HashSet::new();
    let mut plots = 0;
    let mut heap = BinaryHeap::from([Item(tree.node(root).weight, root)]);
    while let Some(Item(_, id)) = heap.pop() {
        let count = tree.children(id).count();
        if count == 0 || (id != root && plots + count > budget) {
            continue;
        }
        plots += count;
        open.insert(id);
        heap.extend(
            tree.children(id)
                .filter(|&c| tree.node(c).kind == Kind::Dir && tree.node(c).weight > 0.0)
                .map(|c| Item(tree.node(c).weight, c)),
        );
    }
    open
}

/// Marks a treemap tile as a vacant plot; the rest of the number is its index.
const VACANT: u32 = 1 << 31;

struct Planner<'a> {
    tree: &'a Tree,
    open: &'a HashSet<u32>,
    vacant: &'a Vacancies,
}

impl Planner<'_> {
    fn lay_out(&self, city: &mut City, id: u32, plot: Plot, depth: u32) {
        let top = 0.16 * depth as f32;
        city.districts.push(District { node: id, plot, depth, top });

        let mut kids: Vec<(u32, f64)> =
            self.tree.children(id).map(|c| (c, self.tree.node(c).weight)).collect();
        for &(i, size) in self.vacant.get(&id).into_iter().flatten() {
            kids.push((VACANT | i as u32, plot_weight(size)));
        }
        kids.retain(|&(_, w)| w > 0.0);
        kids.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));

        let pavement = plot.inset([1.6, 0.5, 0.25, 0.12][depth.min(3) as usize]);
        // A treemap always starts with its biggest tile in the same corner. Flip
        // each district its own way so the skyline looks less like a staircase.
        let r = hash(id);
        let (flip_x, flip_z) = (r & 1 == 1, r & 2 == 2);
        let mut later = Vec::new();
        squarify(&kids, pavement, |child, tile| {
            let tile = tile.mirrored(&pavement, flip_x, flip_z);
            if tile.min_side() < MIN_PLOT {
                return;
            }
            let street = [1.1, 0.5, 0.26, 0.14][depth.min(3) as usize];
            let alley = (tile.min_side() * 0.11).min(street);
            if child & VACANT != 0 {
                let gone = (child ^ VACANT) as usize;
                city.lots.push(Lot { gone, plot: tile.inset(alley), base: top });
            } else if self.open.contains(&child) && tile.min_side() >= MIN_DISTRICT {
                later.push((child, tile.inset(street)));
            } else {
                city.buildings.push(Building {
                    node: child,
                    plot: tile.inset(alley),
                    base: top,
                    height: LOWEST,
                });
            }
        });
        for (child, tile) in later {
            self.lay_out(city, child, tile, depth + 1);
        }
    }
}

/// `items` must be sorted by weight, heaviest first.
fn squarify(items: &[(u32, f64)], area: Plot, mut place: impl FnMut(u32, Plot)) {
    let total: f64 = items.iter().map(|i| i.1).sum();
    if total <= 0.0 || area.min_side() <= 0.0 {
        return;
    }
    let scale = f64::from(area.width()) * f64::from(area.depth()) / total;
    let (mut x0, mut z0) = (f64::from(area.x0), f64::from(area.z0));
    let (x1, z1) = (f64::from(area.x1), f64::from(area.z1));

    let mut i = 0;
    while i < items.len() {
        let (w, d) = ((x1 - x0).max(1e-9), (z1 - z0).max(1e-9));
        let side = w.min(d);
        // Grow the row while its worst aspect ratio keeps improving.
        let first = items[i].1 * scale;
        let (mut row, mut sum, mut worst) = (0, 0.0, f64::INFINITY);
        while i + row < items.len() {
            let a = items[i + row].1 * scale;
            let s = sum + a;
            let ratio = (side * side * first / (s * s)).max(s * s / (side * side * a));
            if ratio > worst {
                break;
            }
            (worst, sum, row) = (ratio, s, row + 1);
        }
        let thick = sum / side;
        let mut along = 0.0;
        for &(id, weight) in &items[i..i + row] {
            let len = weight * scale / thick;
            let (px, pz, pw, pd) =
                if w >= d { (x0, z0 + along, thick, len) } else { (x0 + along, z0, len, thick) };
            place(
                id,
                Plot { x0: px as f32, z0: pz as f32, x1: (px + pw) as f32, z1: (pz + pd) as f32 },
            );
            along += len;
        }
        if w >= d {
            x0 += thick
        } else {
            z0 += thick
        }
        i += row;
    }
}

/// SplitMix64: a cheap, stable per-node random number.
pub fn hash(seed: u32) -> u64 {
    let mut z = u64::from(seed).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn overlap(a: &Plot, b: &Plot) -> bool {
        const E: f32 = 1e-3;
        a.x0 + E < b.x1 && b.x0 + E < a.x1 && a.z0 + E < b.z1 && b.z0 + E < a.z1
    }

    #[test]
    fn tiles_fill_the_area_in_proportion() {
        let items = [(0, 6.0), (1, 6.0), (2, 4.0), (3, 3.0), (4, 2.0), (5, 2.0), (6, 1.0)];
        let area = Plot { x0: 0.0, z0: 0.0, x1: 6.0, z1: 4.0 };
        let mut tiles = Vec::new();
        squarify(&items, area, |id, p| tiles.push((id, p)));
        assert_eq!(tiles.len(), items.len());
        for (id, p) in &tiles {
            let a = p.width() * p.depth();
            assert!((a - items[*id as usize].1 as f32).abs() < 1e-3);
            assert!(p.x0 >= -1e-4 && p.x1 <= 6.0001 && p.z0 >= -1e-4 && p.z1 <= 4.0001);
        }
        for (i, a) in tiles.iter().enumerate() {
            assert!(tiles[i + 1..].iter().all(|b| !overlap(&a.1, &b.1)));
        }
    }

    #[test]
    fn buildings_never_overlap_and_stay_in_town() {
        let tree = demo::tree();
        let city = plan(&tree, Tree::ROOT, 4000, &Vacancies::new());
        assert!(city.buildings.len() > 200);
        for (i, a) in city.buildings.iter().enumerate() {
            assert!(a.plot.x0 >= -SIDE / 2.0 && a.plot.x1 <= SIDE / 2.0);
            assert!(a.height.is_finite() && a.height > 0.0 && a.height <= TALLEST + 1.0);
            for b in &city.buildings[i + 1..] {
                assert!(!overlap(&a.plot, &b.plot));
            }
        }
    }

    #[test]
    fn vacant_plots_stay_free() {
        let tree = demo::tree();
        let vacant = Vacancies::from([(Tree::ROOT, vec![(0, 60 << 30), (1, 20 << 30)])]);
        let city = plan(&tree, Tree::ROOT, 3000, &vacant);
        assert_eq!(city.lots.len(), 2);
        for lot in &city.lots {
            assert!(city.buildings.iter().all(|b| !overlap(&b.plot, &lot.plot)));
        }
    }

    #[test]
    fn respects_the_budget() {
        let tree = demo::tree();
        let city = plan(&tree, Tree::ROOT, 60, &Vacancies::new());
        assert!(city.buildings.len() <= 60);
    }

    #[test]
    fn empty_folder_is_an_empty_lot() {
        let tree = Tree::new(
            "/x".into(),
            vec![crate::tree::Node::new(Box::default(), Tree::NO_PARENT, Kind::Dir)],
            Default::default(),
        );
        let city = plan(&tree, Tree::ROOT, 100, &Vacancies::new());
        assert_eq!((city.districts.len(), city.buildings.len()), (1, 0));
    }
}
