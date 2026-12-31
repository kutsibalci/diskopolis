// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! Remembering earlier scans, and finding out what changed since.
//!
//! After every scan a small summary is stored on this computer: names and
//! sizes of everything of at least 1 MB. Nothing else, and never the contents.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::tree::{Kind, Tree};

/// Smaller things are not remembered one by one, only as part of their folder.
const MIN: u64 = 1 << 20;
/// Many small changes in one folder are reported together from this size on.
const SCATTERED: i64 = 10 << 20;
const MAGIC: &[u8; 5] = b"DCH1\n";
/// A damaged file must not be able to ask for absurd amounts of memory.
const MAX_UNPACKED: u64 = 512 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub parent: u32,
    pub kind: Kind,
    /// For [`Kind::Rest`]: no file merged into it was larger than this.
    pub size: u64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub taken: i64,
    pub root: String,
    /// Parents come before their children; the first entry is the root.
    pub entries: Vec<Entry>,
}

/// A stored scan.
#[derive(Clone, Debug, PartialEq)]
pub struct Past {
    pub taken: i64,
    pub file: PathBuf,
}

impl Snapshot {
    pub fn of(tree: &Tree, taken: i64) -> Self {
        let mut entries = vec![Entry {
            parent: 0,
            kind: Kind::Dir,
            size: tree.node(Tree::ROOT).size,
            name: String::new(),
        }];
        let mut queue = std::collections::VecDeque::from([(Tree::ROOT, 0u32)]);
        while let Some((id, at)) = queue.pop_front() {
            for c in tree.children(id) {
                let n = tree.node(c);
                let size = if n.kind == Kind::Rest { floor(tree, id) } else { n.size };
                if n.kind != Kind::Rest && size < MIN {
                    continue;
                }
                let name = n.name.to_string_lossy().into_owned();
                if n.kind == Kind::Dir {
                    queue.push_back((c, entries.len() as u32));
                }
                entries.push(Entry { parent: at, kind: n.kind, size, name });
            }
        }
        Snapshot { taken, root: tree.root.to_string_lossy().into_owned(), entries }
    }

    fn write(&self, out: impl Write) -> std::io::Result<()> {
        let mut z = flate2::write::ZlibEncoder::new(out, flate2::Compression::default());
        z.write_all(MAGIC)?;
        z.write_all(&self.taken.to_le_bytes())?;
        text(&mut z, &self.root)?;
        number(&mut z, self.entries.len() as u64)?;
        for e in &self.entries {
            z.write_all(&[e.kind as u8])?;
            number(&mut z, e.parent.into())?;
            number(&mut z, e.size)?;
            text(&mut z, &e.name)?;
        }
        z.finish()?.flush()
    }

    fn read(from: impl Read) -> std::io::Result<Self> {
        let bad = || std::io::Error::other("not a scan summary");
        let mut data = Vec::new();
        flate2::read::ZlibDecoder::new(from).take(MAX_UNPACKED).read_to_end(&mut data)?;
        let mut r = Reader(&data);
        if r.bytes(MAGIC.len()).ok_or_else(bad)? != MAGIC {
            return Err(bad());
        }
        let mut parse = || {
            let taken = i64::from_le_bytes(r.bytes(8)?.try_into().ok()?);
            let root = r.text()?;
            let count = r.number()?;
            let mut entries: Vec<Entry> = Vec::new();
            for i in 0..count {
                let kind = match r.bytes(1)?[0] {
                    0 => Kind::Dir,
                    1 => Kind::File,
                    2 => Kind::Rest,
                    _ => return None,
                };
                let parent = u32::try_from(r.number()?).ok()?;
                if u64::from(parent) >= i.max(1) {
                    return None;
                }
                entries.push(Entry { parent, kind, size: r.number()?, name: r.text()? });
            }
            (!entries.is_empty()).then_some(Snapshot { taken, root, entries })
        };
        parse().ok_or_else(bad)
    }
}

/// Files in the merged block of folder `id` are at most this large.
fn floor(tree: &Tree, id: u32) -> u64 {
    tree.children(id)
        .map(|c| tree.node(c))
        .filter(|n| n.kind == Kind::File)
        .map(|n| n.size)
        .min()
        .unwrap_or(u64::MAX)
}

fn number(out: &mut impl Write, mut v: u64) -> std::io::Result<()> {
    while v >= 0x80 {
        out.write_all(&[v as u8 | 0x80])?;
        v >>= 7;
    }
    out.write_all(&[v as u8])
}

fn text(out: &mut impl Write, s: &str) -> std::io::Result<()> {
    number(out, s.len() as u64)?;
    out.write_all(s.as_bytes())
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }
    fn number(&mut self) -> Option<u64> {
        let mut v = 0;
        for shift in (0..64).step_by(7) {
            let b = self.bytes(1)?[0];
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    fn text(&mut self) -> Option<String> {
        let n = usize::try_from(self.number()?).ok()?;
        String::from_utf8(self.bytes(n)?.to_vec()).ok()
    }
}

// ---------------------------------------------------------------- storage

/// Where summaries live, e.g. `%LOCALAPPDATA%\Diskopolis\history`.
pub fn default_dir() -> Option<PathBuf> {
    Some(home()?.join("history"))
}

/// The program's own folder in the user's profile.
pub fn home() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let (base, name, before) = if cfg!(windows) {
        (env("LOCALAPPDATA")?, "Diskopolis", "Disk City")
    } else if cfg!(target_os = "macos") {
        let library = std::env::home_dir()?.join("Library/Application Support");
        (library, "Diskopolis", "Disk City")
    } else {
        let share =
            env("XDG_DATA_HOME").or_else(|| Some(std::env::home_dir()?.join(".local/share")))?;
        (share, "diskopolis", "disk-city")
    };
    let home = base.join(name);
    // The program had another name before its first release.
    let old = base.join(before);
    if !home.exists() && old.join("history").is_dir() {
        let _ = std::fs::rename(old, &home);
    }
    Some(home)
}

/// Every scanned folder keeps its summaries in a folder of its own.
fn shelf(dir: &Path, root: &Path) -> PathBuf {
    let mut name = root.to_string_lossy().into_owned();
    if cfg!(windows) {
        name = name.to_lowercase();
    }
    // FNV-1a: stable across versions, unlike the standard library's hasher.
    let hash = name
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    dir.join(format!("{hash:016x}"))
}

/// Stored scans of `root`, newest first.
pub fn list(dir: &Path, root: &Path) -> Vec<Past> {
    let mut out: Vec<Past> = std::fs::read_dir(shelf(dir, root))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.path();
            let taken = file.file_name()?.to_str()?.strip_suffix(".scan")?.parse().ok()?;
            Some(Past { taken, file })
        })
        .collect();
    out.sort_by_key(|p| std::cmp::Reverse(p.taken));
    out
}

pub fn load(past: &Past) -> std::io::Result<Snapshot> {
    Snapshot::read(std::fs::File::open(&past.file)?)
}

pub fn save(dir: &Path, root: &Path, snapshot: &Snapshot) -> std::io::Result<()> {
    let shelf = shelf(dir, root);
    std::fs::create_dir_all(&shelf)?;
    let file = shelf.join(format!("{}.scan", snapshot.taken));
    // Write beside it first, so a crash never leaves half a summary.
    let part = shelf.join("new.part");
    snapshot.write(std::io::BufWriter::new(std::fs::File::create(&part)?))?;
    std::fs::rename(&part, &file)?;
    for old in superfluous(&list(dir, root)) {
        let _ = std::fs::remove_file(&old.file);
    }
    Ok(())
}

/// Forget all stored scans of `root`.
pub fn forget(dir: &Path, root: &Path) {
    for p in list(dir, root) {
        let _ = std::fs::remove_file(p.file);
    }
    let _ = std::fs::remove_dir(shelf(dir, root));
}

/// Keep the latest three, then one a day, forty in all. `all` is newest first.
fn superfluous(all: &[Past]) -> Vec<Past> {
    let mut last_day = None;
    let mut kept = 0;
    let mut out = Vec::new();
    for (i, p) in all.iter().enumerate() {
        let day = p.taken.div_euclid(86_400);
        if kept < 40 && (i < 3 || last_day != Some(day)) {
            kept += 1;
        } else {
            out.push(p.clone());
        }
        last_day = Some(day);
    }
    out
}

// ------------------------------------------------------------- comparison

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Same,
    New,
    Grown,
    Shrunk,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gone {
    /// The folder it used to be in.
    pub parent: u32,
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Node(u32),
    /// Index into [`Changes::gone`].
    Gone(usize),
    /// Many small changes inside this folder.
    Scattered(u32),
}

pub struct Changes {
    pub since: i64,
    /// Per node of the new tree.
    delta: Vec<i64>,
    state: Vec<State>,
    pub gone: Vec<Gone>,
    /// Largest first.
    pub items: Vec<(What, i64)>,
    pub added: u64,
    pub removed: u64,
}

impl Changes {
    pub fn delta(&self, id: u32) -> i64 {
        self.delta[id as usize]
    }
    pub fn state(&self, id: u32) -> State {
        self.state[id as usize]
    }
    pub fn net(&self) -> i64 {
        self.delta[Tree::ROOT as usize]
    }

    pub fn between(old: &Snapshot, tree: &Tree) -> Self {
        let mut out = Changes {
            since: old.taken,
            delta: vec![0; tree.len() as usize],
            state: vec![State::Same; tree.len() as usize],
            gone: Vec::new(),
            items: Vec::new(),
            added: 0,
            removed: 0,
        };
        let mut inside: Vec<Vec<u32>> = vec![Vec::new(); old.entries.len()];
        for (i, e) in old.entries.iter().enumerate().skip(1) {
            inside[e.parent as usize].push(i as u32);
        }

        let mut stack = vec![(Tree::ROOT, 0u32)];
        out.note(Tree::ROOT, diff(tree.node(Tree::ROOT).size, old.entries[0].size));
        while let Some((dir, was)) = stack.pop() {
            if tree.node(dir).denied {
                continue; // Unreadable now is not the same as empty.
            }
            let mut before: HashMap<(&str, bool), u32> = HashMap::new();
            let mut old_floor = 0;
            for &i in &inside[was as usize] {
                let e = &old.entries[i as usize];
                if e.kind == Kind::Rest {
                    old_floor = e.size;
                } else {
                    before.insert((&e.name, e.kind == Kind::Dir), i);
                }
            }
            let mut still_here = std::collections::HashSet::new();
            let mut explained = 0;
            let mut new_floor = 0;
            for c in tree.children(dir) {
                let n = tree.node(c);
                if n.kind == Kind::Rest {
                    new_floor = floor(tree, dir);
                    continue;
                }
                let name = n.name.to_string_lossy();
                let is_dir = n.kind == Kind::Dir;
                if let Some(&i) = before.get(&(&*name, is_dir)) {
                    still_here.insert(i);
                    let d = diff(n.size, old.entries[i as usize].size);
                    out.note(c, d);
                    if is_dir {
                        explained += d;
                        stack.push((c, i));
                    } else if d.unsigned_abs() >= MIN {
                        explained += d;
                        out.items.push((What::Node(c), d));
                    }
                } else if n.size >= MIN && (is_dir || n.size > old_floor) {
                    // Files up to `old_floor` may have been in the merged block.
                    explained += n.size as i64;
                    out.items.push((What::Node(c), n.size as i64));
                    let mut all = vec![c];
                    while let Some(x) = all.pop() {
                        out.delta[x as usize] = tree.node(x).size as i64;
                        out.state[x as usize] = State::New;
                        all.extend(tree.children(x));
                    }
                }
            }
            let mut lost: Vec<&Entry> = before
                .into_values()
                .filter(|i| !still_here.contains(i))
                .map(|i| &old.entries[i as usize])
                .filter(|e| e.kind == Kind::Dir || e.size > new_floor)
                .collect();
            lost.sort_by(|a, b| b.size.cmp(&a.size).then(a.name.cmp(&b.name)));
            for e in lost {
                explained -= e.size as i64;
                out.items.push((What::Gone(out.gone.len()), -(e.size as i64)));
                out.gone.push(Gone { parent: dir, name: e.name.clone(), size: e.size });
            }
            let scattered = diff(tree.node(dir).size, old.entries[was as usize].size) - explained;
            if scattered.abs() >= SCATTERED {
                out.items.push((What::Scattered(dir), scattered));
            }
        }
        for &(_, d) in &out.items {
            *if d > 0 { &mut out.added } else { &mut out.removed } += d.unsigned_abs();
        }
        out.items.sort_by_key(|i| std::cmp::Reverse(i.1.unsigned_abs()));
        out
    }

    fn note(&mut self, id: u32, d: i64) {
        self.delta[id as usize] = d;
        if d.unsigned_abs() >= MIN {
            self.state[id as usize] = if d > 0 { State::Grown } else { State::Shrunk };
        }
    }
}

fn diff(new: u64, old: u64) -> i64 {
    new as i64 - old as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::category::Category;
    use crate::tree::{Node, Stats};

    const MB: u64 = 1 << 20;

    /// `("a/b.mp4", MB)`; a name ending in `*` is the merged block.
    fn tree(files: &[(&str, u64)]) -> Tree {
        #[derive(Default)]
        struct Dir {
            dirs: std::collections::BTreeMap<String, Dir>,
            files: Vec<(String, u64)>,
        }
        let mut root = Dir::default();
        for (path, size) in files {
            let (dirs, name) = path.rsplit_once('/').unwrap_or(("", path));
            let mut d = &mut root;
            for part in dirs.split('/').filter(|p| !p.is_empty()) {
                d = d.dirs.entry(part.into()).or_default();
            }
            d.files.push((name.into(), *size));
        }
        let mut nodes = vec![Node::new(Box::default(), Tree::NO_PARENT, Kind::Dir)];
        let mut queue = std::collections::VecDeque::from([(0u32, root)]);
        while let Some((id, d)) = queue.pop_front() {
            let first = nodes.len() as u32;
            for (name, size) in d.files {
                let kind = if name == "*" { Kind::Rest } else { Kind::File };
                let cat = Category::of(&name);
                let name = std::ffi::OsStr::new(&name).into();
                nodes.push(Node { size, files: 1, cat, ..Node::new(name, id, kind) });
            }
            for (name, sub) in d.dirs {
                queue.push_back((nodes.len() as u32, sub));
                nodes.push(Node::new(std::ffi::OsStr::new(&name).into(), id, Kind::Dir));
            }
            nodes[id as usize].first_child = first;
            nodes[id as usize].child_count = nodes.len() as u32 - first;
        }
        Tree::new("/x".into(), nodes, Stats::default())
    }

    fn compare(old: &[(&str, u64)], new: &[(&str, u64)]) -> Vec<(String, i64)> {
        let old = Snapshot::of(&tree(old), 5);
        let new = tree(new);
        let c = Changes::between(&old, &new);
        assert_eq!(c.net(), c.added as i64 - c.removed as i64);
        c.items
            .iter()
            .map(|&(w, d)| {
                let name = match w {
                    What::Node(i) => new.name(i),
                    What::Gone(i) => format!("-{}", c.gone[i].name),
                    What::Scattered(i) => format!("~{}", new.name(i)),
                };
                (name, d / MB as i64)
            })
            .collect()
    }

    #[test]
    fn finds_new_grown_shrunk_and_gone() {
        let got = compare(
            &[("a/vm.vdi", 100 * MB), ("a/old.iso", 50 * MB), ("b/log.db", 40 * MB)],
            &[("a/vm.vdi", 160 * MB), ("b/log.db", 10 * MB), ("c/d/new.mkv", 70 * MB)],
        );
        // The new folder is one item, not one per file inside.
        let want = [("c", 70), ("vm.vdi", 60), ("-old.iso", -50), ("log.db", -30)];
        assert_eq!(got, want.map(|(n, d)| (n.to_owned(), d)));
    }

    #[test]
    fn nothing_changed() {
        let files = [("a/x.mp4", 9 * MB), ("y.txt", 10)];
        assert!(compare(&files, &files).is_empty());
    }

    #[test]
    fn small_changes_are_summed_per_folder() {
        let old: Vec<_> = (0..30).map(|i| (format!("p/{i}.jpg"), 3 * MB)).collect();
        let new: Vec<_> = (0..30).map(|i| (format!("p/{i}.jpg"), 3 * MB + MB / 2)).collect();
        let v = |x: &[(String, u64)]| Snapshot::of(&tree(&refs(x)), 1);
        fn refs(x: &[(String, u64)]) -> Vec<(&str, u64)> {
            x.iter().map(|(n, s)| (n.as_str(), *s)).collect()
        }
        let new = tree(&refs(&new));
        let c = Changes::between(&v(&old), &new);
        assert_eq!(c.items.len(), 1);
        assert!(
            matches!(c.items[0], (What::Scattered(i), d) if new.name(i) == "p" && d == 15 * MB as i64)
        );
    }

    #[test]
    fn files_in_the_merged_block_are_neither_new_nor_gone() {
        // `b` slipped under the cut, `c` rose above it.
        let got = compare(
            &[("a", 9 * MB), ("b", 5 * MB), ("*", 40 * MB)],
            &[("a", 9 * MB), ("c", 5 * MB), ("*", 40 * MB)],
        );
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn survives_storage_and_rejects_rubbish() {
        let s = Snapshot::of(&tree(&[("ödev/ş.pdf", 3 * MB), ("ödev/*", MB)]), 1_700_000_000);
        let mut data = Vec::new();
        s.write(&mut data).unwrap();
        assert_eq!(Snapshot::read(&data[..]).unwrap(), s);
        assert!(Snapshot::read(&data[..data.len() / 2]).is_err());
        assert!(Snapshot::read(&b"hello"[..]).is_err());
    }

    #[test]
    fn shelves_and_thins_out() {
        let dir = std::env::temp_dir().join(format!("diskopolis-history-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (a, b) = (Path::new("/a"), Path::new("/b"));
        let t = tree(&[("x", 2 * MB)]);
        for hour in 0..30 {
            save(&dir, a, &Snapshot::of(&t, 1_000 * 86_400 + hour * 3_600)).unwrap();
        }
        save(&dir, b, &Snapshot::of(&t, 7)).unwrap();
        // Day two: the latest three. Day one: only its last scan.
        let kept: Vec<i64> = list(&dir, a).iter().map(|p| p.taken % 86_400 / 3_600).collect();
        assert_eq!(kept, [5, 4, 3, 23]);
        assert_eq!(load(&list(&dir, b)[0]).unwrap().taken, 7);
        forget(&dir, a);
        assert!(list(&dir, a).is_empty());
        assert_eq!(list(&dir, b).len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
