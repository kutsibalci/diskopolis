// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! Parallel directory scanner.
//!
//! The scan never opens a file: it only reads directory entries and metadata.
//! Links and junctions are not followed, so nothing is counted twice and
//! loops are impossible.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{SystemTime, UNIX_EPOCH};

use rayon::prelude::*;

use crate::category::{self, Category};
use crate::tree::{Kind, NO_TIME, Node, Stats, Tree, dominant};

/// Per folder, the largest files become buildings of their own; the rest are
/// merged into one "small files" block. Keeps memory flat on huge folders.
const KEEP_PER_DIR: usize = 300;

/// Live counters the UI polls while the scan runs.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    pub denied: AtomicU64,
    pub cancel: AtomicBool,
}

struct RawFile {
    name: Box<OsStr>,
    size: u64,
    cat: Category,
    modified: i64,
    accessed: i64,
}

struct RawDir {
    name: Box<OsStr>,
    modified: i64,
    denied: bool,
    files: Vec<RawFile>,
    rest: Option<(u64, u32, Category)>,
    dirs: Vec<RawDir>,
    stats: Stats,
    /// Bytes in folders a build tool can recreate, and how many of those are
    /// `node_modules`. Nested ones belong to the outermost.
    leftover: u64,
    node_modules: u64,
}

/// What must not be entered or counted twice.
struct Limits {
    now: i64,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    seen_links: std::sync::Mutex<std::collections::HashSet<(u64, u64)>>,
}

/// Scan `root`. Returns `None` if cancelled, `Err` if the root itself is unreadable.
pub fn scan(root: &Path, progress: &Arc<Progress>) -> std::io::Result<Option<Tree>> {
    // Fail loudly here; inside the tree unreadable folders are only counted.
    let meta = std::fs::metadata(root)?;
    std::fs::read_dir(root)?;

    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt as _;
    let limits = Limits {
        now: unix_time(Ok(SystemTime::now())),
        #[cfg(unix)]
        device: meta.dev(),
        #[cfg(unix)]
        seen_links: Default::default(),
    };

    // Directory reads mostly wait on the disk, so more threads than cores pays
    // off. The stack is generous because nested folders recurse.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()) * 2;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.clamp(4, 32))
        .stack_size(16 << 20)
        .build()
        .map_err(std::io::Error::other)?;

    let raw = pool.install(|| {
        scan_dir(root, root.as_os_str().into(), unix_time(meta.modified()), &limits, progress)
    });
    if progress.cancel.load(Relaxed) {
        return Ok(None);
    }
    Ok(Some(flatten(root.to_owned(), raw)))
}

fn unix_time(t: std::io::Result<SystemTime>) -> i64 {
    match t.map(|t| t.duration_since(UNIX_EPOCH)) {
        Ok(Ok(d)) if d.as_secs() > 0 => d.as_secs() as i64,
        _ => NO_TIME,
    }
}

fn scan_dir(path: &Path, name: Box<OsStr>, modified: i64, lim: &Limits, prog: &Progress) -> RawDir {
    let mut out = RawDir {
        name,
        modified,
        denied: false,
        files: Vec::new(),
        rest: None,
        dirs: Vec::new(),
        stats: Stats::default(),
        leftover: 0,
        node_modules: 0,
    };
    if prog.cancel.load(Relaxed) {
        return out;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        out.denied = true;
        out.stats.denied = 1;
        prog.denied.fetch_add(1, Relaxed);
        return out;
    };

    let mut subdirs: Vec<(PathBuf, OsString, i64)> = Vec::new();
    let mut bytes = 0;
    for entry in entries.flatten() {
        // `file_type` and `metadata` do not follow links. On Windows,
        // `is_symlink` also covers junctions such as "Documents and Settings".
        let Ok(ty) = entry.file_type() else { continue };
        if ty.is_symlink() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if ty.is_dir() {
            if may_enter(&entry.path(), &meta, lim) {
                subdirs.push((entry.path(), entry.file_name(), unix_time(meta.modified())));
            }
        } else if ty.is_file() {
            let name = entry.file_name();
            let text = name.to_string_lossy();
            let file = RawFile {
                size: size_on_disk(&meta, lim),
                cat: Category::of(&text),
                modified: unix_time(meta.modified()),
                accessed: unix_time(meta.accessed()),
                name: name.as_os_str().into(),
            };
            bytes += file.size;
            out.stats.add_file(
                &text,
                path,
                file.size,
                file.cat,
                file.modified,
                file.accessed,
                lim.now,
            );
            out.files.push(file);
        }
    }
    prog.files.fetch_add(out.files.len() as u64, Relaxed);
    prog.bytes.fetch_add(bytes, Relaxed);
    prog.dirs.fetch_add(1, Relaxed);

    if out.files.len() > KEEP_PER_DIR {
        out.files.select_nth_unstable_by(KEEP_PER_DIR, |a, b| b.size.cmp(&a.size));
        let small = out.files.split_off(KEEP_PER_DIR);
        out.files.shrink_to_fit();
        let mut by_cat = [0u64; category::COUNT];
        for f in &small {
            by_cat[f.cat as usize] += f.size;
        }
        out.rest = Some((by_cat.iter().sum(), small.len() as u32, dominant(&by_cat)));
    }

    out.dirs = subdirs
        .into_par_iter()
        .map(|(p, n, m)| scan_dir(&p, n.into_boxed_os_str(), m, lim, prog))
        .collect();

    out.stats.dirs += out.dirs.len() as u64;
    for d in &mut out.dirs {
        let sub = std::mem::take(&mut d.stats);
        let name = d.name.to_string_lossy();
        if is_dev_leftover(&name) {
            out.leftover += sub.bytes;
            out.node_modules += u64::from(name == "node_modules");
        } else {
            out.leftover += d.leftover;
            out.node_modules += d.node_modules;
        }
        out.stats.absorb(sub);
    }
    out
}

/// Folders that a build tool or package manager can recreate.
fn is_dev_leftover(name: &str) -> bool {
    matches!(
        name,
        "node_modules"
            | "target"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".gradle"
            | ".next"
            | ".dart_tool"
            | "DerivedData"
    )
}

#[cfg(unix)]
fn may_enter(path: &Path, meta: &std::fs::Metadata, lim: &Limits) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    if cfg!(target_os = "macos") {
        // macOS stitches several volumes into one tree, so comparing devices
        // would drop /Users. Skip the places where the same data shows up again.
        return path != Path::new("/System/Volumes") && path != Path::new("/Volumes");
    }
    // Stay on one filesystem: skips /proc, /sys, network mounts, other disks.
    meta.dev() == lim.device
}

#[cfg(not(unix))]
fn may_enter(_: &Path, _: &std::fs::Metadata, _: &Limits) -> bool {
    true
}

#[cfg(unix)]
fn size_on_disk(meta: &std::fs::Metadata, lim: &Limits) -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    if meta.nlink() > 1 {
        let mut seen = lim.seen_links.lock().unwrap_or_else(|e| e.into_inner());
        if !seen.insert((meta.dev(), meta.ino())) {
            return 0;
        }
    }
    meta.blocks() * 512
}

#[cfg(windows)]
fn size_on_disk(meta: &std::fs::Metadata, _: &Limits) -> u64 {
    use std::os::windows::fs::MetadataExt as _;
    // OneDrive & co: the file is listed with its full size, but its contents
    // live in the cloud until it is opened.
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    if meta.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0 {
        return 0;
    }
    meta.len()
}

#[cfg(not(any(unix, windows)))]
fn size_on_disk(meta: &std::fs::Metadata, _: &Limits) -> u64 {
    meta.len()
}

/// Lay the nested result out as one flat array, siblings next to each other.
fn flatten(root: PathBuf, mut raw: RawDir) -> Tree {
    let mut stats = std::mem::take(&mut raw.stats);
    stats.leftover_bytes = raw.leftover;
    stats.node_modules = raw.node_modules;

    let dir_node = |d: &mut RawDir, parent: u32| Node {
        modified: d.modified,
        denied: d.denied,
        ..Node::new(std::mem::take(&mut d.name), parent, Kind::Dir)
    };
    let mut nodes = vec![dir_node(&mut raw, Tree::NO_PARENT)];
    let mut queue = std::collections::VecDeque::from([(0u32, raw)]);
    while let Some((id, dir)) = queue.pop_front() {
        let first = nodes.len() as u32;
        nodes.extend(dir.files.into_iter().map(|f| Node {
            size: f.size,
            files: 1,
            cat: f.cat,
            modified: f.modified,
            accessed: f.accessed,
            ..Node::new(f.name, id, Kind::File)
        }));
        if let Some((size, files, cat)) = dir.rest {
            nodes.push(Node { size, files, cat, ..Node::new(Box::default(), id, Kind::Rest) });
        }
        for mut d in dir.dirs {
            nodes.push(dir_node(&mut d, id));
            queue.push_back((nodes.len() as u32 - 1, d));
        }
        nodes[id as usize].first_child = first;
        nodes[id as usize].child_count = nodes.len() as u32 - first;
    }
    Tree::new(root, nodes, stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Temp(PathBuf);
    impl Temp {
        fn new(tag: &str) -> Self {
            let p = std::env::temp_dir().join(format!("diskopolis-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Temp(p)
        }
        fn file(&self, rel: &str, len: usize) {
            let p = self.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            // Not zeros: some filesystems store those for free.
            fs::write(p, (0..len).map(|i| (i * 31 % 251) as u8).collect::<Vec<_>>()).unwrap();
        }
        fn scan(&self) -> Tree {
            scan(&self.0, &Arc::default()).unwrap().unwrap()
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn find(t: &Tree, name: &str) -> u32 {
        (0..t.len()).find(|&i| t.name(i) == name).unwrap_or_else(|| panic!("no {name}"))
    }

    #[test]
    fn sums_sizes_up_the_tree() {
        let t = Temp::new("sums");
        t.file("a/film.mp4", 300_000);
        t.file("a/b/foto.jpg", 100_000);
        t.file("not.txt", 10);
        let tree = t.scan();
        assert_eq!(tree.stats.files, 3);
        assert_eq!(tree.stats.dirs, 2);
        let (a, b) = (find(&tree, "a"), find(&tree, "b"));
        assert_eq!(tree.node(a).files, 2);
        assert_eq!(tree.node(a).cat, Category::Video);
        assert_eq!(tree.node(b).cat, Category::Photo);
        assert!(tree.node(a).size >= 400_000);
        assert_eq!(tree.node(Tree::ROOT).size, tree.stats.bytes);
        assert_eq!(tree.path(find(&tree, "foto.jpg")), t.0.join("a").join("b").join("foto.jpg"));
    }

    #[test]
    fn merges_the_long_tail_of_small_files() {
        let t = Temp::new("tail");
        for i in 0..KEEP_PER_DIR + 25 {
            t.file(&format!("f{i}.log"), 1);
        }
        t.file("big.zip", 50_000);
        let tree = t.scan();
        let rest = tree.children(Tree::ROOT).find(|&c| tree.node(c).kind == Kind::Rest).unwrap();
        assert_eq!(tree.node(rest).files, 26);
        assert_eq!(u64::from(tree.node(Tree::ROOT).files), tree.stats.files);
        assert_eq!(tree.node(Tree::ROOT).size, tree.stats.bytes);
        find(&tree, "big.zip");
    }

    #[test]
    fn counts_nested_node_modules_once() {
        let t = Temp::new("nm");
        t.file("app/node_modules/x/node_modules/y/i.js", 40_000);
        t.file("app/node_modules/x/i.js", 40_000);
        t.file("app/src/i.js", 40_000);
        let tree = t.scan();
        assert_eq!(tree.stats.node_modules, 1);
        let nm = find(&tree, "node_modules");
        assert_eq!(tree.stats.leftover_bytes, tree.node(nm).size);
    }

    #[cfg(unix)]
    #[test]
    fn ignores_links_and_counts_hard_links_once() {
        let t = Temp::new("links");
        t.file("real.bin", 80_000);
        std::os::unix::fs::symlink(&t.0, t.0.join("loop")).unwrap();
        fs::hard_link(t.0.join("real.bin"), t.0.join("same.bin")).unwrap();
        let tree = t.scan();
        assert_eq!(tree.stats.files, 2);
        assert!(tree.stats.bytes < 160_000);
    }

    #[test]
    fn cancel_and_missing_folder() {
        let t = Temp::new("cancel");
        t.file("x", 1);
        let p = Arc::new(Progress::default());
        p.cancel.store(true, Relaxed);
        assert!(scan(&t.0, &p).unwrap().is_none());
        assert!(scan(&t.0.join("nope"), &Arc::default()).is_err());
    }
}
