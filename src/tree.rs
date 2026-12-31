// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! The scanned disk as one flat arena, plus the numbers behind the report card.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::category::{self, Category};

/// Marks a missing timestamp.
pub const NO_TIME: i64 = i64::MIN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
    /// The small files of a folder, merged into one block.
    Rest,
}

#[derive(Debug)]
pub struct Node {
    pub name: Box<OsStr>,
    pub parent: u32,
    pub kind: Kind,
    /// For folders: the category that takes the most space inside.
    pub cat: Category,
    pub denied: bool,
    pub removed: bool,
    pub files: u32,
    pub first_child: u32,
    pub child_count: u32,
    pub size: u64,
    /// Ground area this node asks for in the city. See [`plot_weight`].
    pub weight: f64,
    pub modified: i64,
    pub accessed: i64,
}

impl Node {
    pub fn new(name: Box<OsStr>, parent: u32, kind: Kind) -> Self {
        Node {
            name,
            parent,
            kind,
            cat: Category::Other,
            denied: false,
            removed: false,
            files: 0,
            first_child: 0,
            child_count: 0,
            size: 0,
            weight: 0.0,
            modified: NO_TIME,
            accessed: NO_TIME,
        }
    }
}

/// A file of `size` bytes gets a footprint of `size^0.55` and a height of
/// `size^0.45`, so the *volume* of a building is proportional to its size.
pub fn plot_weight(size: u64) -> f64 {
    (size as f64).powf(0.55)
}

pub fn dominant(by_cat: &[u64; category::COUNT]) -> Category {
    let i = (0..category::COUNT).max_by_key(|&i| by_cat[i]).unwrap_or(0);
    if by_cat[i] == 0 { Category::Other } else { Category::from_index(i) }
}

pub struct Tree {
    pub root: PathBuf,
    nodes: Vec<Node>,
    pub stats: Stats,
}

impl Tree {
    pub const ROOT: u32 = 0;
    pub const NO_PARENT: u32 = u32::MAX;

    /// `nodes` must list every parent before its children.
    pub fn new(root: PathBuf, nodes: Vec<Node>, stats: Stats) -> Self {
        let mut tree = Tree { root, nodes, stats };
        tree.total_up();
        tree
    }

    fn total_up(&mut self) {
        let mut cats = vec![[0u64; category::COUNT]; self.nodes.len()];
        for i in (0..self.nodes.len()).rev() {
            if self.nodes[i].removed {
                continue;
            }
            if self.nodes[i].kind == Kind::Dir {
                self.nodes[i].cat = dominant(&cats[i]);
            } else {
                let n = &mut self.nodes[i];
                n.weight = plot_weight(n.size);
                cats[i][n.cat as usize] = n.size;
            }
            let (size, files, weight, parent) = {
                let n = &self.nodes[i];
                (n.size, n.files, n.weight, n.parent)
            };
            if parent != Self::NO_PARENT {
                let own = cats[i];
                for (p, c) in cats[parent as usize].iter_mut().zip(own) {
                    *p += c;
                }
                let p = &mut self.nodes[parent as usize];
                p.size += size;
                p.files += files;
                p.weight += weight;
            }
        }
    }

    pub fn len(&self) -> u32 {
        self.nodes.len() as u32
    }

    pub fn node(&self, id: u32) -> &Node {
        &self.nodes[id as usize]
    }

    pub fn children(&self, id: u32) -> impl Iterator<Item = u32> + '_ {
        let n = self.node(id);
        (n.first_child..n.first_child + n.child_count).filter(|&c| !self.node(c).removed)
    }

    /// Display name. The root shows its last path component, or `C:\`.
    pub fn name(&self, id: u32) -> String {
        if id == Self::ROOT {
            return match self.root.file_name() {
                Some(n) => n.to_string_lossy().into_owned(),
                None => self.root.display().to_string(),
            };
        }
        self.node(id).name.to_string_lossy().into_owned()
    }

    /// Only the demo disk renames things.
    pub fn rename(&mut self, id: u32, name: &str) {
        self.nodes[id as usize].name = OsStr::new(name).into();
    }

    pub fn path(&self, id: u32) -> PathBuf {
        let mut path = self.root.clone();
        for a in self.ancestry(id).into_iter().skip(1) {
            path.push(&*self.node(a).name);
        }
        path
    }

    /// From the root down to `id`, both included.
    pub fn ancestry(&self, id: u32) -> Vec<u32> {
        let mut v = vec![id];
        let mut at = id;
        while self.node(at).parent != Self::NO_PARENT {
            at = self.node(at).parent;
            v.push(at);
        }
        v.reverse();
        v
    }

    /// Largest files below `under`, biggest first.
    pub fn largest_files(&self, under: u32, count: usize) -> Vec<u32> {
        let mut best: Vec<u32> = Vec::new();
        let mut stack = vec![under];
        while let Some(d) = stack.pop() {
            for c in self.children(d) {
                let n = self.node(c);
                // A folder smaller than the current last place cannot contribute.
                let floor = best.last().filter(|_| best.len() >= count);
                if floor.is_some_and(|&l| n.size <= self.node(l).size) {
                    continue;
                }
                match n.kind {
                    Kind::Dir => stack.push(c),
                    Kind::File => {
                        let at = best.partition_point(|&b| self.node(b).size >= n.size);
                        best.insert(at, c);
                        best.truncate(count);
                    }
                    Kind::Rest => {}
                }
            }
        }
        best
    }

    /// Bytes per category below `under`.
    pub fn category_bytes(&self, under: u32) -> [u64; category::COUNT] {
        let mut out = [0; category::COUNT];
        let mut stack = vec![under];
        while let Some(d) = stack.pop() {
            for c in self.children(d) {
                let n = self.node(c);
                if n.kind == Kind::Dir {
                    stack.push(c);
                } else {
                    out[n.cat as usize] += n.size;
                }
            }
        }
        out
    }

    /// Forget a node after it went to the recycle bin.
    pub fn remove(&mut self, id: u32) {
        if id == Self::ROOT || self.node(id).removed {
            return;
        }
        let by_cat = match self.node(id).kind {
            Kind::Dir => self.category_bytes(id),
            _ => {
                let mut c = [0; category::COUNT];
                c[self.node(id).cat as usize] = self.node(id).size;
                c
            }
        };
        let (size, files, weight) = {
            let n = &mut self.nodes[id as usize];
            n.removed = true;
            (n.size, n.files, n.weight)
        };
        let mut up = self.node(id).parent;
        while up != Self::NO_PARENT {
            let p = &mut self.nodes[up as usize];
            p.size = p.size.saturating_sub(size);
            p.files = p.files.saturating_sub(files);
            p.weight = (p.weight - weight).max(0.0);
            up = p.parent;
        }
        self.stats.bytes = self.stats.bytes.saturating_sub(size);
        self.stats.files = self.stats.files.saturating_sub(files.into());
        for (total, gone) in self.stats.cat_bytes.iter_mut().zip(by_cat) {
            *total = total.saturating_sub(gone);
        }
    }
}

/// Whole-disk facts gathered while scanning (small files included).
#[derive(Default, Debug)]
pub struct Stats {
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    pub denied: u64,
    pub cat_bytes: [u64; category::COUNT],
    /// Oldest photo, video, song or document: (modified, path).
    pub oldest: Option<(i64, PathBuf)>,
    /// Bytes by the year files were last changed.
    pub years: std::collections::BTreeMap<i16, u64>,
    /// Neither opened nor changed for two years.
    pub dusty_bytes: u64,
    pub screenshots: u64,
    /// Documents that call themselves "final".
    pub finals: u64,
    pub leftover_bytes: u64,
    pub node_modules: u64,
}

/// Timestamps before this are placeholders (1970, 1980 from zip files…).
const PLAUSIBLE: i64 = 788_918_400; // 1995-01-01
const TWO_YEARS: i64 = 2 * 365 * 86_400;

impl Stats {
    #[allow(clippy::too_many_arguments)]
    pub fn add_file(
        &mut self,
        name: &str,
        dir: &Path,
        size: u64,
        cat: Category,
        modified: i64,
        accessed: i64,
        now: i64,
    ) {
        self.files += 1;
        self.bytes += size;
        self.cat_bytes[cat as usize] += size;

        let plausible = (PLAUSIBLE..=now).contains(&modified);
        if plausible {
            *self.years.entry(year_of(modified)).or_default() += size;
            if modified.max(accessed) < now - TWO_YEARS {
                self.dusty_bytes += size;
            }
        }
        let personal =
            matches!(cat, Category::Photo | Category::Video | Category::Audio | Category::Document);
        if !personal {
            return;
        }
        if plausible && size > 0 && self.oldest.as_ref().is_none_or(|(t, _)| modified < *t) {
            self.oldest = Some((modified, dir.join(name)));
        }
        let lower = name.to_lowercase();
        match cat {
            Category::Photo => self.screenshots += u64::from(is_screenshot(&lower)),
            Category::Document => self.finals += u64::from(is_final(&lower)),
            _ => {}
        }
    }

    pub fn absorb(&mut self, o: Stats) {
        self.files += o.files;
        self.dirs += o.dirs;
        self.bytes += o.bytes;
        self.denied += o.denied;
        for (a, b) in self.cat_bytes.iter_mut().zip(o.cat_bytes) {
            *a += b;
        }
        for (y, b) in o.years {
            *self.years.entry(y).or_default() += b;
        }
        self.dusty_bytes += o.dusty_bytes;
        self.screenshots += o.screenshots;
        self.finals += o.finals;
        self.oldest = match (self.oldest.take(), o.oldest) {
            (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
            (a, b) => a.or(b),
        };
    }
}

fn is_screenshot(lower: &str) -> bool {
    ["screenshot", "screen shot", "ekran görüntüsü", "ekran resmi", "ekran alıntısı"]
        .iter()
        .any(|p| lower.contains(p))
}

fn is_final(lower: &str) -> bool {
    lower
        .split(|c: char| !c.is_alphabetic())
        .any(|w| matches!(w, "final" | "finalv" | "sonhali" | "sonhal"))
        || lower.contains("son hali")
        || lower.contains("son_hali")
}

/// Year of a Unix time in UTC (Howard Hinnant's `civil_from_days`).
fn year_of(unix: i64) -> i16 {
    let z = unix.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    (yoe + era * 400 + i64::from(doy >= 306)) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, parent: u32, size: u64, cat: Category) -> Node {
        Node { size, files: 1, cat, ..Node::new(OsStr::new(name).into(), parent, Kind::File) }
    }

    fn sample() -> Tree {
        let mut root = Node::new(OsStr::new("r").into(), Tree::NO_PARENT, Kind::Dir);
        (root.first_child, root.child_count) = (1, 2);
        let mut dir = Node::new(OsStr::new("d").into(), 0, Kind::Dir);
        (dir.first_child, dir.child_count) = (3, 2);
        let nodes = vec![
            root,
            file("a.mp4", 0, 1000, Category::Video),
            dir,
            file("b.jpg", 2, 500, Category::Photo),
            file("c.zip", 2, 3000, Category::Archive),
        ];
        let stats = Stats { files: 3, bytes: 4500, ..Default::default() };
        Tree::new(PathBuf::from("/r"), nodes, stats)
    }

    #[test]
    fn largest_files_in_order() {
        let t = sample();
        assert_eq!(t.largest_files(Tree::ROOT, 2), vec![4, 1]);
        assert_eq!(t.largest_files(Tree::ROOT, 9), vec![4, 1, 3]);
        assert_eq!(t.largest_files(2, 1), vec![4]);
    }

    #[test]
    fn removing_updates_every_ancestor() {
        let mut t = sample();
        assert_eq!(t.node(2).cat, Category::Archive);
        t.remove(4);
        assert_eq!(t.node(2).size, 500);
        assert_eq!(t.node(Tree::ROOT).size, 1500);
        assert_eq!((t.stats.files, t.stats.bytes), (2, 1500));
        assert_eq!(t.children(2).collect::<Vec<_>>(), vec![3]);
        t.remove(4); // twice is harmless
        t.remove(Tree::ROOT); // the root stays
        assert_eq!(t.node(Tree::ROOT).size, 1500);
    }

    #[test]
    fn year_boundaries() {
        assert_eq!(year_of(0), 1970);
        assert_eq!(year_of(1_735_689_599), 2024);
        assert_eq!(year_of(1_735_689_600), 2025);
        assert_eq!(year_of(951_782_400), 2000); // 29 Feb 2000
    }

    #[test]
    fn spots_final_documents_and_screenshots() {
        assert!(is_final("rapor_final2.docx"));
        assert!(is_final("tez son hali.pdf"));
        assert!(!is_final("finally.txt"));
        assert!(is_screenshot("ekran görüntüsü 2024-01-01.png"));
        assert!(!is_screenshot("ekran.png"));
    }
}
