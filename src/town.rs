// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! The folder on screen: its city plus everything the user has done to it.
//! No drawing and no files here, so it can be tested.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use crate::category;
use crate::demo;
use crate::find::Query;
use crate::history::{Changes, Past};
use crate::i18n::Lang;
use crate::layout::{self, City, Vacancies};
use crate::scene::{self, Hit, Instance, Marks, Paint, Traffic};
use crate::tree::{Kind, Tree};

/// Upper bound on buildings; a mid-range laptop GPU stays smooth well above it.
pub const BUDGET: usize = 26_000;
const GROW_SECONDS: f32 = 2.2;
const SINK_SECONDS: f32 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Types,
    Changes,
}

/// What came of moving each item to the recycle bin.
pub type Outcome = Vec<(u32, Result<(), String>)>;

pub struct Town {
    pub tree: Tree,
    pub city: City,
    pub traffic: Traffic,
    /// Highest roof per district, for placing its sign.
    pub skyline: Vec<f32>,
    pub largest: Vec<u32>,
    pub cats: [u64; category::COUNT],
    pub built: Instant,
    pub hovered: Option<Hit>,
    pub selected: Option<u32>,
    pub category: Option<usize>,
    pub tab: Tab,

    /// Earlier scans of this folder, newest first.
    pub past: Vec<Past>,
    pub changes: Option<Changes>,

    pub search: String,
    /// Largest first.
    pub hits: Vec<u32>,
    lit: HashSet<usize>,

    /// The demolition list, in the order things were added.
    pub doomed: Vec<u32>,
    /// Waiting for the user's yes.
    pub confirm: Option<Vec<u32>>,
    pub trashing: Option<Receiver<Outcome>>,
    sinking: Option<(Vec<u32>, Instant)>,

    pub demo: bool,
    /// Building of each node that has one.
    index: HashMap<u32, usize>,
}

impl Town {
    pub fn new(tree: Tree, past: Vec<Past>, changes: Option<Changes>) -> Self {
        let city = layout::plan(&tree, Tree::ROOT, BUDGET, &Vacancies::new());
        let mut t = Town {
            traffic: Traffic::new(&city),
            tree,
            city,
            skyline: Vec::new(),
            largest: Vec::new(),
            cats: [0; category::COUNT],
            built: Instant::now(),
            hovered: None,
            selected: None,
            category: None,
            tab: Tab::Types,
            past,
            changes,
            search: String::new(),
            hits: Vec::new(),
            lit: HashSet::new(),
            doomed: Vec::new(),
            confirm: None,
            trashing: None,
            sinking: None,
            demo: false,
            index: HashMap::new(),
        };
        t.survey();
        t
    }

    pub fn demo(lang: Lang) -> Self {
        let mut tree = demo::tree();
        let past = demo::last_month(&tree);
        let mut changes = Changes::between(&past, &tree);
        if lang == Lang::Tr {
            demo::speak_turkish(&mut tree, &mut changes);
        }
        let past = vec![Past { taken: past.taken, file: Default::default() }];
        Town { demo: true, ..Town::new(tree, past, Some(changes)) }
    }

    /// Draw a new plan with `folder` as the whole city.
    pub fn enter(&mut self, folder: u32) {
        let mut vacant = Vacancies::new();
        if let (Tab::Changes, Some(c)) = (self.tab, &self.changes) {
            for (i, g) in c.gone.iter().enumerate() {
                vacant.entry(g.parent).or_default().push((i, g.size));
            }
        }
        self.city = layout::plan(&self.tree, folder, BUDGET, &vacant);
        self.traffic = Traffic::new(&self.city);
        self.hovered = None;
        self.selected = None;
        self.built = Instant::now();
        self.survey();
    }

    pub fn open_tab(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.category = None;
            let keep = self.selected;
            self.enter(self.city.root);
            self.selected = keep;
        }
    }

    fn survey(&mut self) {
        let root = self.city.root;
        self.largest = self.tree.largest_files(root, 10);
        self.cats = self.tree.category_bytes(root);
        self.index = self.city.buildings.iter().enumerate().map(|(i, b)| (b.node, i)).collect();
        let district: HashMap<u32, usize> =
            self.city.districts.iter().enumerate().map(|(i, d)| (d.node, i)).collect();
        self.skyline = self.city.districts.iter().map(|d| d.top).collect();
        for b in &self.city.buildings {
            let mut up = self.tree.node(b.node).parent;
            while let Some(&i) = district.get(&up) {
                self.skyline[i] = self.skyline[i].max(b.base + b.height);
                up = self.tree.node(up).parent;
            }
        }
        self.light_hits();
    }

    // -------------------------------------------------------- appearance

    pub fn grow(&self) -> f32 {
        (self.built.elapsed().as_secs_f32() / GROW_SECONDS).min(1.0)
    }

    /// 0..1 while buildings are being demolished.
    pub fn sinking(&self) -> Option<f32> {
        let (_, since) = self.sinking.as_ref()?;
        Some((since.elapsed().as_secs_f32() / SINK_SECONDS).min(1.0))
    }

    pub fn instances(&self) -> Vec<Instance> {
        let paint = match (&self.changes, self.tab) {
            _ if !self.search.trim().is_empty() => Paint::Found(&self.lit),
            (Some(c), Tab::Changes) => Paint::Changes(c),
            _ => Paint::Types,
        };
        let inside = |ids: &[u32]| -> HashSet<usize> {
            if ids.is_empty() {
                return HashSet::new();
            }
            let within = |b: &layout::Building| self.is_within(b.node, ids);
            (0..).zip(&self.city.buildings).filter(|(_, b)| within(b)).map(|(i, _)| i).collect()
        };
        let marks = Marks {
            doomed: inside(&self.doomed),
            sinking: self.sinking.as_ref().map(|(ids, _)| inside(ids)).unwrap_or_default(),
        };
        scene::build(&self.tree, &self.city, paint, &marks)
    }

    // -------------------------------------------------------- navigation

    pub fn node_of(&self, hit: Hit) -> Option<u32> {
        match hit {
            Hit::Building(i) => Some(self.city.buildings[i].node),
            Hit::District(i) => Some(self.city.districts[i].node),
            Hit::Lot(_) => None,
        }
    }

    /// The building that shows `node`: its own, or the closed folder around it.
    pub fn shown_as(&self, node: u32) -> Option<usize> {
        self.tree.ancestry(node).into_iter().rev().find_map(|n| self.index.get(&n).copied())
    }

    /// Is `node` one of `ids`, or somewhere inside one?
    fn is_within(&self, node: u32, ids: &[u32]) -> bool {
        self.tree.ancestry(node).iter().any(|a| ids.contains(a))
    }

    /// Is `node` part of the city on screen?
    pub fn in_town(&self, node: u32) -> bool {
        self.is_within(node, &[self.city.root])
    }

    pub fn label(&self, id: u32, lang: Lang) -> String {
        let n = self.tree.node(id);
        if n.kind == Kind::Rest {
            return match lang {
                Lang::Tr => format!("{} küçük dosya", lang.count(n.files.into())),
                Lang::En => format!("{} small files", lang.count(n.files.into())),
            };
        }
        self.tree.name(id)
    }

    // ------------------------------------------------------------ search

    pub fn run_search(&mut self) {
        self.hits = Query::parse(&self.search).run(&self.tree);
        self.light_hits();
    }

    fn light_hits(&mut self) {
        // More than this is a carpet, not a search result.
        let lit = self.hits.iter().take(5_000).filter_map(|&n| self.shown_as(n)).collect();
        self.lit = lit;
    }

    // -------------------------------------------------------- demolition

    /// Put `id` on the demolition list, or take it off again.
    pub fn toggle_doomed(&mut self, id: u32) {
        if let Some(i) = self.doomed.iter().position(|&d| d == id) {
            self.doomed.remove(i);
        } else if !self.is_within(id, &self.doomed) {
            // A folder replaces whatever was already listed inside it.
            let tree = &self.tree;
            self.doomed.retain(|&d| !tree.ancestry(d).contains(&id));
            self.doomed.push(id);
        }
    }

    /// On the list, by itself or with the folder around it?
    pub fn is_doomed(&self, id: u32) -> bool {
        self.is_within(id, &self.doomed)
    }

    pub fn size_of(&self, ids: &[u32]) -> u64 {
        ids.iter().map(|&i| self.tree.node(i).size).sum()
    }

    /// These are in the recycle bin now: let the buildings sink.
    pub fn demolish(&mut self, ids: Vec<u32>) {
        if self.selected.is_some_and(|s| self.is_within(s, &ids)) {
            self.selected = None;
        }
        self.doomed.retain(|d| !ids.contains(d));
        self.sinking = Some((ids, Instant::now()));
    }

    /// Clear the ground once the buildings are gone. True if the plan changed.
    pub fn finish_demolition(&mut self) -> bool {
        if self.sinking() != Some(1.0) {
            return false;
        }
        let Some((ids, _)) = self.sinking.take() else { return false };
        let mut root = self.city.root;
        for &id in &ids {
            if self.tree.ancestry(root).contains(&id) {
                root = self.tree.node(id).parent;
            }
            self.tree.remove(id);
        }
        let (built, selected) = (self.built, self.selected);
        self.enter(root);
        (self.built, self.selected) = (built, selected);
        if !self.search.is_empty() {
            self.run_search();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(t: &Town, name: &str) -> u32 {
        (0..t.tree.len()).find(|&i| t.tree.name(i) == name).unwrap()
    }

    #[test]
    fn a_folder_swallows_listed_files_inside_it() {
        let mut t = Town::demo(Lang::En);
        let (games, rally) = (named(&t, "Games"), named(&t, "Rally 98"));
        let car = t.tree.children(rally).next().unwrap();
        t.toggle_doomed(car);
        t.toggle_doomed(rally);
        assert_eq!(t.doomed, [rally]);
        assert!(t.is_doomed(car));
        t.toggle_doomed(car); // already covered
        assert_eq!(t.doomed, [rally]);
        t.toggle_doomed(games);
        assert_eq!(t.doomed, [games]);
        assert_eq!(t.size_of(&t.doomed), t.tree.node(games).size);
        t.toggle_doomed(games);
        assert!(t.doomed.is_empty());
    }

    #[test]
    fn demolition_clears_the_ground() {
        let mut t = Town::demo(Lang::En);
        let (vm, rally) = (named(&t, "ubuntu-001.vdi"), named(&t, "Rally 98"));
        let before = t.tree.stats.bytes;
        let size = t.size_of(&[vm, rally]);
        t.enter(rally);
        t.toggle_doomed(vm);
        t.selected = Some(rally);
        t.demolish(vec![vm, rally]);
        assert!(t.doomed.is_empty() && t.selected.is_none());
        assert!(!t.finish_demolition(), "still sinking");
        std::thread::sleep(std::time::Duration::from_secs_f32(SINK_SECONDS + 0.05));
        assert!(t.finish_demolition());
        assert_eq!(t.tree.stats.bytes, before - size);
        // We stood inside a folder that is gone, so we step out of it.
        assert_eq!(t.tree.name(t.city.root), "Games");
        assert!(!t.finish_demolition());
    }

    #[test]
    fn vacant_plots_only_show_with_the_changes() {
        let mut t = Town::demo(Lang::En);
        assert!(t.city.lots.is_empty());
        t.open_tab(Tab::Changes);
        assert_eq!(t.city.lots.len(), 3);
        t.open_tab(Tab::Types);
        assert!(t.city.lots.is_empty());
    }

    #[test]
    fn search_lights_the_right_buildings() {
        let mut t = Town::demo(Lang::En);
        t.search = "rally".into();
        t.run_search();
        let rally = named(&t, "Rally 98");
        assert_eq!(t.hits[0], rally);
        t.search = "track-001".into();
        t.run_search();
        assert!(!t.lit.is_empty());
        for &i in &t.lit {
            assert!(t.tree.name(t.city.buildings[i].node).starts_with("track-001"));
        }
    }
}
