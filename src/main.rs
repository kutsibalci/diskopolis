// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! Diskopolis: fly through your disk as a 3D city.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod category;
mod demo;
mod find;
mod history;
mod i18n;
mod layout;
mod os;
mod render;
mod report;
mod scan;
mod scene;
mod settings;
mod shot;
mod theme;
mod town;
mod tree;

use eframe::egui;

const HELP: &str = "\
Diskopolis: fly through your disk as a 3D city.

USAGE:  diskopolis [FOLDER] [OPTIONS]

  FOLDER             scan this folder right away
  --demo             show a made-up disk instead of yours
  --lang tr|en       language (default: the system's)

Pictures, without opening the city:
  --shot FILE.png    save a picture and quit
  --size WxH         its size (default 1600x900)
  --hour night|dusk|day
  --card             the report card instead of the skyline
  --names            print file names on the card
  --changes          colour what changed since the previous scan
  --frames N         N numbered frames of a slow flight around town
";

fn main() -> eframe::Result {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(Some(a)) => a,
        Ok(None) => {
            println!("{HELP}");
            return Ok(());
        }
        Err(e) => {
            eprintln!("{e}\n\n{HELP}");
            std::process::exit(2);
        }
    };
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .map(|i| i.into_rgba8())
        .map(|i| egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() })
        .unwrap_or_default();
    let settings = settings::Settings::load();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Diskopolis")
            .with_app_id("diskopolis")
            .with_icon(icon)
            .with_inner_size(settings.window.unwrap_or([1360.0, 840.0]))
            .with_maximized(settings.maximized)
            .with_min_inner_size([860.0, 560.0]),
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };
    let lang = args.lang.or(settings.lang).unwrap_or_else(i18n::Lang::detect);
    let unattended = args.shot.is_some();
    let result = eframe::run_native(
        "Diskopolis",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, args, settings)?))),
    );
    if let Err(e) = &result
        && !unattended
    {
        // Started by a double-click there is no console: say what is wrong.
        let text = lang.pick(
            "Diskopolis açılamadı. Program OpenGL 3.3 destekleyen bir ekran kartı ister; ekran kartı sürücüsünü güncellemek çoğu zaman çözer.",
            "Diskopolis could not start. It needs a graphics card with OpenGL 3.3; updating the graphics driver usually helps.",
        );
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Diskopolis")
            .set_description(format!("{text}\n\n{e}"))
            .show();
    }
    result
}

#[derive(Default)]
pub struct Args {
    pub folder: Option<std::path::PathBuf>,
    pub demo: bool,
    pub lang: Option<i18n::Lang>,
    pub hour: Option<scene::Hour>,
    pub shot: Option<shot::Shot>,
}

impl Args {
    fn parse(args: impl Iterator<Item = std::ffi::OsString>) -> Result<Option<Args>, String> {
        let mut out = Args::default();
        let mut shot = shot::Shot::default();
        let mut wants_shot = false;
        let mut args = args;
        while let Some(arg) = args.next() {
            let flag = arg.to_string_lossy().into_owned();
            let mut value = || args.next().ok_or(format!("{flag} needs a value"));
            match flag.as_str() {
                "-h" | "--help" => return Ok(None),
                "--demo" => out.demo = true,
                "--card" => shot.card = true,
                "--names" => shot.names = true,
                "--changes" => shot.changes = true,
                "--shot" => {
                    shot.file = value()?.into();
                    wants_shot = true;
                }
                "--lang" => {
                    out.lang = Some(match value()?.to_str() {
                        Some("tr") => i18n::Lang::Tr,
                        Some("en") => i18n::Lang::En,
                        _ => return Err("--lang is tr or en".into()),
                    });
                }
                "--hour" => {
                    out.hour = Some(match value()?.to_str() {
                        Some("night") => scene::Hour::Night,
                        Some("dusk") => scene::Hour::Dusk,
                        Some("day") => scene::Hour::Day,
                        _ => return Err("--hour is night, dusk or day".into()),
                    });
                }
                "--frames" => {
                    shot.frames = value()?
                        .to_str()
                        .and_then(|s| s.parse().ok())
                        .filter(|n| (1..=2000).contains(n))
                        .ok_or("--frames is a number up to 2000")?;
                }
                "--size" => {
                    let v = value()?;
                    let size = v
                        .to_str()
                        .and_then(|s| s.split_once('x'))
                        .and_then(|(w, h)| Some([w.parse::<u32>().ok()?, h.parse::<u32>().ok()?]));
                    shot.size = size
                        .filter(|s| s.iter().all(|v| (16..=8192).contains(v)))
                        .ok_or("--size looks like 1600x900")?;
                }
                f if f.starts_with('-') => return Err(format!("unknown option {f}")),
                _ => out.folder = Some(arg.into()),
            }
        }
        if wants_shot {
            if out.folder.is_none() {
                out.demo = true;
            }
            out.shot = Some(shot);
        }
        Ok(Some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Option<Args>, String> {
        Args::parse(line.split_whitespace().map(Into::into))
    }

    #[test]
    fn command_line() {
        let a = parse("/data --lang tr").unwrap().unwrap();
        assert_eq!(a.folder.as_deref(), Some("/data".as_ref()));
        assert_eq!(a.lang, Some(i18n::Lang::Tr));
        let a = parse("--shot a.png --size 640x360 --frames 3").unwrap().unwrap();
        assert!(a.demo);
        let s = a.shot.unwrap();
        assert_eq!((s.size, s.frames), ([640, 360], 3));
        assert!(parse("--help").unwrap().is_none());
        for bad in ["--size 3", "--size 0x9", "--frames 0", "--lang de", "--nope", "--shot"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
