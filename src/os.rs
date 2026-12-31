// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! The few places where the operating system matters: drives, "show in
//! folder", and the recycle bin.
//!
//! Nothing in this program deletes a file directly. Removal always goes
//! through the system's own recycle bin / trash.

use std::path::{Component, Path, PathBuf};
use std::process::Command;

use crate::i18n::Lang;

pub struct Place {
    pub label: String,
    pub path: PathBuf,
    /// (free, total) bytes, for drives.
    pub space: Option<(u64, u64)>,
}

/// Starting points offered on the welcome screen.
pub fn places(lang: Lang) -> Vec<Place> {
    let mut out = drives(lang);
    if let Some(home) = std::env::home_dir() {
        let mut add = |label: &str, path: PathBuf| {
            if path.is_dir() {
                out.push(Place { label: label.into(), path, space: None });
            }
        };
        add(lang.pick("Kullanıcı klasörüm", "My home folder"), home.clone());
        add(lang.pick("İndirilenler", "Downloads"), home.join("Downloads"));
        add(lang.pick("Masaüstü", "Desktop"), home.join("Desktop"));
    }
    out
}

#[cfg(windows)]
fn drives(lang: Lang) -> Vec<Place> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    };
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    let present = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u8 {
        if present & (1 << i) == 0 {
            continue;
        }
        let letter = char::from(b'A' + i);
        let root = format!("{letter}:\\");
        let wide: Vec<u16> = root.encode_utf16().chain([0]).collect();
        if !matches!(unsafe { GetDriveTypeW(wide.as_ptr()) }, FIXED | REMOVABLE) {
            continue;
        }
        let (mut free, mut total) = (0u64, 0u64);
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut())
        };
        if ok != 0 && total > 0 {
            out.push(Place {
                label: format!("{} {letter}:", lang.pick("Disk", "Drive")),
                path: root.into(),
                space: Some((free, total)),
            });
        }
    }
    out
}

#[cfg(not(windows))]
fn drives(lang: Lang) -> Vec<Place> {
    vec![Place {
        label: lang.pick("Tüm disk", "Whole disk").into(), path: "/".into(), space: None
    }]
}

/// Open the system's file manager with `path` selected.
pub fn reveal(path: &Path) -> std::io::Result<()> {
    let mut cmd;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd = Command::new("explorer.exe");
        // Explorer has its own idea of quoting. File names cannot contain quotes.
        cmd.raw_arg(format!("/select,\"{}\"", path.display()));
    }
    #[cfg(target_os = "macos")]
    {
        cmd = Command::new("open");
        cmd.arg("-R").arg(path);
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        cmd = Command::new("xdg-open");
        cmd.arg(if path.is_dir() { path } else { path.parent().unwrap_or(path) });
    }
    cmd.spawn().map(drop)
}

/// Open a web page in the user's browser.
pub fn open_link(url: &str) -> std::io::Result<()> {
    let opener = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    Command::new(opener).arg(url).spawn().map(drop)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    Fine,
    /// Allowed, but programs may be relying on it.
    Careful,
    /// Part of the operating system, an installed program, or a whole
    /// personal folder: refused.
    Blocked,
}

/// How bad an idea would it be to bin `path`?
pub fn guard(path: &Path) -> Guard {
    let home = std::env::home_dir();
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut system: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for k in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData"]
        {
            system.extend(env(k));
        }
    } else {
        system.extend(
            [
                "/bin",
                "/boot",
                "/dev",
                "/etc",
                "/lib",
                "/lib64",
                "/opt",
                "/proc",
                "/run",
                "/sbin",
                "/sys",
                "/usr",
                "/var",
                "/System",
                "/Library",
                "/Applications",
                "/private",
                "/cores",
            ]
            .map(PathBuf::from),
        );
    }
    guard_with(path, home.as_deref(), &system)
}

fn guard_with(path: &Path, home: Option<&Path>, system: &[PathBuf]) -> Guard {
    let normal = |p: &Path| p.components().filter(|c| matches!(c, Component::Normal(_))).count();
    // Drive roots, relative paths, anything with "..".
    if !path.is_absolute()
        || normal(path) == 0
        || path.components().any(|c| matches!(c, Component::ParentDir))
    {
        return Guard::Blocked;
    }
    if system.iter().any(|s| within(path, s) || within(s, path)) {
        return Guard::Blocked;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    // Files Windows keeps in the root of a drive.
    const ROOT_FILES: [&str; 8] = [
        "pagefile.sys",
        "hiberfil.sys",
        "swapfile.sys",
        "bootmgr",
        "$recycle.bin",
        "system volume information",
        "recovery",
        "boot",
    ];
    if normal(path) == 1 && ROOT_FILES.contains(&name.as_str()) {
        return Guard::Blocked;
    }
    if let Some(home) = home {
        // Home itself, or anything that contains it.
        if within(home, path) {
            return Guard::Blocked;
        }
        const PERSONAL: [&str; 10] = [
            "desktop",
            "documents",
            "downloads",
            "pictures",
            "music",
            "videos",
            "movies",
            "appdata",
            "library",
            "onedrive",
        ];
        if path.parent().is_some_and(|p| within(p, home) && within(home, p))
            && (PERSONAL.contains(&name.as_str()) || name.starts_with(".ssh"))
        {
            return Guard::Blocked;
        }
        let settings = ["AppData", "Library", ".config", ".local"];
        if settings.iter().any(|s| within(path, &home.join(s))) {
            return Guard::Careful;
        }
    }
    Guard::Fine
}

/// Is `path` equal to or inside `dir`? Case-insensitive where the system is.
fn within(path: &Path, dir: &Path) -> bool {
    let same = |a: &std::ffi::OsStr, b: &std::ffi::OsStr| {
        if cfg!(any(windows, target_os = "macos")) {
            a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
        } else {
            a == b
        }
    };
    let mut p = path.components();
    dir.components().all(|d| p.next().is_some_and(|c| same(c.as_os_str(), d.as_os_str())))
}

/// Move `path` to the recycle bin. Blocks until the system is done.
pub fn trash(path: &Path) -> Result<(), String> {
    if guard(path) == Guard::Blocked {
        return Err("protected location".into());
    }
    // Do not follow a link that replaced the file since the scan.
    std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    move_to_trash(path)?;
    if std::fs::symlink_metadata(path).is_ok() {
        return Err("still there".into());
    }
    Ok(())
}

#[cfg(windows)]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW,
        SHFileOperationW,
    };
    // A list of paths, each ending in NUL, the list itself ending in another.
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    // WANTNUKEWARNING: if something does not fit in the bin, Windows asks
    // before it would delete for good.
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING) as u16;
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 {
        return Err(format!("Windows error 0x{code:x}"));
    }
    if op.fAnyOperationsAborted != 0 {
        return Err("cancelled".into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn move_to_trash(path: &Path) -> Result<(), String> {
    run(Command::new("osascript")
        .args(["-e", "on run argv"])
        .args([
            "-e",
            "tell application \"Finder\" to delete (POSIX file (item 1 of argv) as alias)",
        ])
        .args(["-e", "end run"])
        .arg(path))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn move_to_trash(path: &Path) -> Result<(), String> {
    run(Command::new("gio").args(["trash", "--"]).arg(path))
}

#[cfg(not(windows))]
fn run(cmd: &mut Command) -> Result<(), String> {
    let out = cmd.output().map_err(|e| format!("{}: {e}", cmd.get_program().display()))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn check(p: &str) -> Guard {
        let system = [PathBuf::from("/usr"), PathBuf::from("/var")];
        guard_with(Path::new(p), Some(Path::new("/home/ada")), &system)
    }

    #[test]
    fn refuses_dangerous_places() {
        for p in [
            "/",
            "/usr",
            "/usr/lib/x.so",
            "/home",
            "/home/ada",
            "/home/ada/Documents",
            "/home/ada/x/../..",
            "relative/file",
            "",
            "/pagefile.sys",
            "/home/ada/.ssh",
        ] {
            assert_eq!(check(p), Guard::Blocked, "{p}");
        }
    }

    #[test]
    fn allows_ordinary_files() {
        assert_eq!(check("/home/ada/Documents/old.zip"), Guard::Fine);
        assert_eq!(check("/home/ada/Downloads/pagefile.sys"), Guard::Fine);
        assert_eq!(check("/data/film.mkv"), Guard::Fine);
        assert_eq!(check("/usrlocal/film.mkv"), Guard::Fine);
        assert_eq!(check("/home/ada/.config/app"), Guard::Careful);
    }
}
