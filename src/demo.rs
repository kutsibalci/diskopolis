// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! A made-up disk, so the app can be tried (and screenshotted) without
//! showing anyone's real files. Always the same city.

use std::ffi::OsStr;

use crate::category::Category;
use crate::history::{Entry, Snapshot};
use crate::layout::hash;
use crate::tree::{Kind, NO_TIME, Node, Stats, Tree};

const MB: u64 = 1 << 20;
const DAY: i64 = 86_400;

/// folder, number of files, typical size in MB, spread (powers of e), names
type Spec = (&'static str, u32, f64, f64, &'static [&'static str]);

const FOLDERS: &[Spec] = &[
    ("Videos/Holidays", 60, 420.0, 1.1, &["beach.mp4", "ferry.mov", "sunset.mp4", "drone.mp4"]),
    ("Videos/Recordings", 34, 900.0, 1.3, &["stream.mkv", "meeting.mp4", "screen.mkv"]),
    ("Videos/Projects/Short film", 45, 650.0, 1.2, &["take.mov", "scene.mxf", "cut.mov"]),
    ("Pictures/2019", 260, 5.0, 0.6, &["IMG.jpg", "IMG.heic"]),
    ("Pictures/2021", 290, 6.0, 0.6, &["IMG.jpg", "IMG.heic"]),
    ("Pictures/2023", 280, 9.0, 0.7, &["DSC.jpg", "IMG.heic"]),
    ("Pictures/2024/RAW", 280, 31.0, 0.35, &["DSC.arw", "DSC.dng"]),
    ("Pictures/2025/RAW", 240, 34.0, 0.35, &["DSC.arw"]),
    ("Pictures/Screenshots", 280, 1.2, 0.8, &["Screenshot.png"]),
    ("Music/Albums", 290, 34.0, 0.5, &["track.flac"]),
    ("Music/Samples", 260, 4.0, 1.0, &["kick.wav", "loop.wav", "pad.aif"]),
    ("Documents/University", 180, 4.0, 1.3, &["notes.pdf", "thesis_final.docx", "slides.pptx"]),
    ("Documents/Invoices", 120, 0.4, 0.7, &["invoice.pdf"]),
    ("Documents/Books", 90, 18.0, 1.1, &["book.epub", "book.pdf"]),
    (
        "Downloads",
        210,
        90.0,
        1.9,
        &["setup.exe", "archive.zip", "manual.pdf", "installer.msi", "photos.rar"],
    ),
    ("Downloads/Torrents", 14, 2600.0, 0.6, &["linux.iso", "distro.iso"]),
    ("Games/Space Hauler", 90, 780.0, 1.2, &["level.pak", "textures.pak", "engine.dll"]),
    ("Games/Dungeon Baker", 120, 210.0, 1.4, &["assets.bundle", "music.bnk", "game.exe"]),
    ("Games/Rally 98", 70, 60.0, 1.2, &["track.wad", "cars.pak"]),
    ("Code/diskopolis/target", 280, 9.0, 1.4, &["dep.rlib", "dep.rmeta", "dep.o"]),
    ("Code/diskopolis/src", 22, 0.02, 0.8, &["module.rs"]),
    ("Code/webshop/node_modules", 295, 1.4, 1.7, &["index.js", "bundle.js", "types.ts"]),
    ("Code/webshop/src", 90, 0.03, 1.0, &["view.tsx", "style.css"]),
    ("Code/old-blog", 80, 0.6, 1.4, &["post.md", "page.html", "photo.png"]),
    ("Models", 9, 5200.0, 0.6, &["llm.gguf", "vision.safetensors"]),
    ("Virtual machines", 5, 21_000.0, 0.45, &["ubuntu.vdi", "windows.vhdx"]),
    ("Backups/Phone", 26, 1400.0, 0.9, &["backup.bak", "whatsapp.zip"]),
    ("Backups/Old laptop", 150, 120.0, 1.7, &["home.tar", "photos.zip", "disk.img", "mail.pst"]),
    ("AppData/Browser", 280, 7.0, 1.5, &["cache.dat", "index.db"]),
    ("AppData/Chat", 240, 11.0, 1.4, &["media.db", "voice.opus", "sticker.webp"]),
    ("AppData/Editor", 200, 6.0, 1.5, &["extension.js", "server.exe", "state.db"]),
];

/// Files that changed in the last month, and how large they were before.
const CHANGED: [(&str, f64); 5] = [
    ("windows-004.vhdx", 0.52),
    ("ubuntu-001.vdi", 0.78),
    ("stream-010.mkv", 0.4),
    ("cache-001.dat", 0.3),
    ("installer-104.msi", 1.4),
];

fn unit(seed: u32) -> f64 {
    (hash(seed) >> 11) as f64 / (1u64 << 53) as f64
}

/// Roughly normal, from two uniforms.
fn bell(seed: u32) -> f64 {
    let (a, b) = (unit(seed).max(1e-9), unit(seed ^ 0x5bd1_e995));
    (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
}

struct Folder {
    name: &'static str,
    parent: usize,
    spec: Option<&'static Spec>,
}

pub fn tree() -> Tree {
    let now = jiff::Timestamp::now().as_second();

    let mut folders = vec![Folder { name: "Demo disk", parent: 0, spec: None }];
    for spec in FOLDERS {
        let mut at = 0;
        for part in spec.0.split('/') {
            let known =
                (1..folders.len()).find(|&i| folders[i].parent == at && folders[i].name == part);
            at = known.unwrap_or_else(|| {
                folders.push(Folder { name: part, parent: at, spec: None });
                folders.len() - 1
            });
        }
        folders[at].spec = Some(spec);
    }

    let mut stats = Stats { dirs: folders.len() as u64 - 1, ..Default::default() };
    let mut nodes = vec![Node::new(OsStr::new("Demo disk").into(), Tree::NO_PARENT, Kind::Dir)];
    let mut queue = std::collections::VecDeque::from([(0u32, 0usize)]);
    let mut seed = 7;
    while let Some((id, f)) = queue.pop_front() {
        let first = nodes.len() as u32;
        if let Some(&(folder, count, typical, spread, names)) = folders[f].spec {
            for i in 0..count {
                seed += 3;
                let size = (typical * MB as f64 * (bell(seed) * spread).exp()) as u64;
                let (stem, ext) =
                    names[i as usize % names.len()].split_once('.').unwrap_or(("x", ""));
                let name = format!("{stem}-{:03}.{ext}", i + 1);
                let age = (unit(seed + 1).powi(2) * 8.0 * 365.0) as i64 * DAY;
                let mut modified = now - age - DAY;
                let mut accessed = modified + (unit(seed + 2) * age as f64) as i64;
                if CHANGED.iter().any(|(n, _)| *n == name) {
                    (modified, accessed) = (now - 3 * DAY, now - DAY);
                }
                let cat = Category::of(&name);
                stats.add_file(&name, folder.as_ref(), size, cat, modified, accessed, now);
                nodes.push(Node {
                    size,
                    files: 1,
                    cat,
                    modified,
                    accessed,
                    ..Node::new(OsStr::new(&name).into(), id, Kind::File)
                });
            }
        }
        for (i, sub) in folders.iter().enumerate().skip(1) {
            if sub.parent == f {
                queue.push_back((nodes.len() as u32, i));
                nodes.push(Node {
                    modified: NO_TIME,
                    ..Node::new(OsStr::new(sub.name).into(), id, Kind::Dir)
                });
            }
        }
        nodes[id as usize].first_child = first;
        nodes[id as usize].child_count = nodes.len() as u32 - first;
    }
    stats.node_modules = 1;
    let mut tree = Tree::new("Demo disk".into(), nodes, stats);
    tree.stats.leftover_bytes = (0..tree.len())
        .filter(|&i| matches!(tree.name(i).as_str(), "node_modules" | "target"))
        .map(|i| tree.node(i).size)
        .sum();
    tree
}

/// How the demo disk looked a month ago.
pub fn last_month(tree: &Tree) -> Snapshot {
    let mut s = Snapshot::of(tree, jiff::Timestamp::now().as_second() - 31 * DAY);
    let find = |s: &Snapshot, name: &str| s.entries.iter().position(|e| e.name == name);
    // Difference between then and now.
    let mut change: Vec<i64> = vec![0; s.entries.len()];

    // Arrived since: a game, a language model, a phone backup, some footage.
    let arrived: Vec<usize> = ["Space Hauler", "llm-007.gguf", "backup-003.bak", "scene-020.mxf"]
        .iter()
        .filter_map(|n| find(&s, n))
        .collect();
    for &i in &arrived {
        change[i] = -(s.entries[i].size as i64);
    }
    // Grown, as virtual machines do; one installer shrank.
    for (name, before) in CHANGED {
        if let Some(i) = find(&s, name) {
            change[i] = (s.entries[i].size as f64 * (before - 1.0)) as i64;
        }
    }
    // Gone.
    for (folder, name, size) in [
        ("Games", "Dragon Tax Office", 38u64 << 30),
        ("Recordings", "birthday-raw.mkv", 17 << 30),
        ("Torrents", "distro-old.iso", 6 << 30),
    ] {
        if let Some(parent) = find(&s, folder) {
            let kind = if name.contains('.') { Kind::File } else { Kind::Dir };
            s.entries.push(Entry { parent: parent as u32, kind, size: 0, name: name.into() });
            change.push(size as i64);
        }
    }
    for i in (1..s.entries.len()).rev() {
        change[s.entries[i].parent as usize] += change[i];
    }
    for (e, c) in s.entries.iter_mut().zip(&change) {
        e.size = e.size.saturating_add_signed(*c);
    }

    // Leave out the arrivals with everything inside.
    let mut place: Vec<Option<u32>> = Vec::new();
    let mut kept: Vec<Entry> = Vec::new();
    for (i, e) in s.entries.iter().enumerate() {
        let parent = if i == 0 { Some(0) } else { place[e.parent as usize] };
        place.push(match parent {
            Some(parent) if !arrived.contains(&i) => {
                kept.push(Entry { parent, ..e.clone() });
                Some(kept.len() as u32 - 1)
            }
            _ => None,
        });
    }
    s.entries = kept;
    s
}

const TURKISH: &[(&str, &str)] = &[
    ("Videos", "Videolar"),
    ("Holidays", "Tatiller"),
    ("Recordings", "Kayıtlar"),
    ("Projects", "Projeler"),
    ("Short film", "Kısa film"),
    ("Pictures", "Resimler"),
    ("Screenshots", "Ekran görüntüleri"),
    ("Music", "Müzik"),
    ("Albums", "Albümler"),
    ("Samples", "Ses örnekleri"),
    ("Documents", "Belgeler"),
    ("University", "Üniversite"),
    ("Invoices", "Faturalar"),
    ("Books", "Kitaplar"),
    ("Downloads", "İndirilenler"),
    ("Games", "Oyunlar"),
    ("Space Hauler", "Uzay Kamyoncusu"),
    ("Dungeon Baker", "Zindan Fırıncısı"),
    ("Dragon Tax Office", "Ejderha Vergi Dairesi"),
    ("Rally 98", "Ralli 98"),
    ("Code", "Kodlar"),
    ("old-blog", "eski-blog"),
    ("Models", "Modeller"),
    ("Virtual machines", "Sanal makineler"),
    ("Backups", "Yedekler"),
    ("Phone", "Telefon"),
    ("Old laptop", "Eski laptop"),
    ("Browser", "Tarayıcı"),
    ("Chat", "Sohbet"),
    ("Editor", "Editör"),
    ("beach", "plaj"),
    ("ferry", "vapur"),
    ("sunset", "gün batımı"),
    ("stream", "yayın"),
    ("meeting", "toplantı"),
    ("screen", "ekran"),
    ("take", "çekim"),
    ("scene", "sahne"),
    ("cut", "kurgu"),
    ("birthday", "doğum günü"),
    ("Screenshot", "Ekran görüntüsü"),
    ("track", "parça"),
    ("notes", "ders notu"),
    ("thesis_final", "tez_final"),
    ("slides", "sunum"),
    ("invoice", "fatura"),
    ("book", "kitap"),
    ("archive", "arşiv"),
    ("manual", "kılavuz"),
    ("installer", "yükleyici"),
    ("photos", "fotoğraflar"),
    ("photo", "fotoğraf"),
    ("backup", "yedek"),
    ("voice", "ses"),
];

/// `Videos` → `Videolar`, `ferry-002.mov` → `vapur-002.mov`
fn turkish(name: &str) -> String {
    let look_up = |s: &str| TURKISH.iter().find(|(en, _)| *en == s).map(|(_, tr)| *tr);
    if let Some(tr) = look_up(name) {
        return tr.into();
    }
    match name.split_once('-') {
        Some((stem, rest)) => format!("{}-{rest}", look_up(stem).unwrap_or(stem)),
        None => name.into(),
    }
}

/// Give the demo disk Turkish names. Sizes and layout stay the same.
pub fn speak_turkish(tree: &mut Tree, changes: &mut crate::history::Changes) {
    tree.root = "Örnek disk".into();
    for id in 1..tree.len() {
        let name = turkish(&tree.name(id));
        tree.rename(id, &name);
    }
    for g in &mut changes.gone {
        g.name = turkish(&g.name);
    }
    if let Some((_, path)) = &mut tree.stats.oldest {
        let name = path.file_name().map(|n| turkish(&n.to_string_lossy()));
        path.set_file_name(name.unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_disk_adds_up() {
        let t = tree();
        assert_eq!(t.node(Tree::ROOT).size, t.stats.bytes);
        assert_eq!(u64::from(t.node(Tree::ROOT).files), t.stats.files);
        assert!(t.stats.leftover_bytes > 0 && t.stats.leftover_bytes < t.stats.bytes);
    }

    #[test]
    fn turkish_names() {
        assert_eq!(turkish("Videos"), "Videolar");
        assert_eq!(turkish("ferry-002.mov"), "vapur-002.mov");
        assert_eq!(turkish("old-blog"), "eski-blog");
        assert_eq!(turkish("node_modules"), "node_modules");
        for (en, tr) in TURKISH {
            let c = |s: &str| Category::of(&format!("{s}-1.mp4"));
            assert_eq!(c(en), c(tr));
        }
    }

    #[test]
    fn a_lot_happened_last_month() {
        use crate::history::{Changes, What};
        let t = tree();
        let c = Changes::between(&last_month(&t), &t);
        assert_eq!(c.gone.len(), 3);
        assert!(c.items.len() >= 10);
        assert!(!c.items.iter().any(|(w, _)| matches!(w, What::Scattered(_))));
        assert!(matches!(c.items[0].0, What::Node(i) if t.name(i) == "Space Hauler"));
    }
}
