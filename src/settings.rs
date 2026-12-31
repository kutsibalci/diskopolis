// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! What the program remembers between two starts: a few `name=value` lines
//! next to the scan history.

use crate::history;
use crate::i18n::Lang;
use crate::scene::Hour;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// `None` follows the system.
    pub lang: Option<Lang>,
    pub hour: Hour,
    pub traffic: bool,
    /// Inner size of the window when it is not maximised.
    pub window: Option<[f32; 2]>,
    pub maximized: bool,
    /// The line with the basic controls has been shown once.
    pub hint_seen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: None,
            hour: Hour::Night,
            traffic: true,
            window: None,
            maximized: false,
            hint_seen: false,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        history::home()
            .and_then(|h| std::fs::read_to_string(h.join("settings.txt")).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Forgetting a preference is no reason to bother anyone, so errors are dropped.
    pub fn save(&self) {
        if let Some(home) = history::home() {
            let _ = std::fs::create_dir_all(&home);
            let _ = std::fs::write(home.join("settings.txt"), self.text());
        }
    }

    fn text(&self) -> String {
        let lang = match self.lang {
            Some(Lang::Tr) => "tr",
            Some(Lang::En) => "en",
            None => "auto",
        };
        let hour = match self.hour {
            Hour::Night => "night",
            Hour::Dusk => "dusk",
            Hour::Day => "day",
        };
        let window =
            self.window.map(|[w, h]| format!("window={w:.0}x{h:.0}\n")).unwrap_or_default();
        format!(
            "lang={lang}\nhour={hour}\ntraffic={}\n{window}maximized={}\nhint_seen={}\n",
            self.traffic, self.maximized, self.hint_seen,
        )
    }

    /// Unknown names and odd values are skipped.
    fn parse(text: &str) -> Self {
        let mut s = Settings::default();
        for (name, value) in text.lines().filter_map(|l| l.trim().split_once('=')) {
            match (name, value) {
                ("lang", "tr") => s.lang = Some(Lang::Tr),
                ("lang", "en") => s.lang = Some(Lang::En),
                ("hour", "night") => s.hour = Hour::Night,
                ("hour", "dusk") => s.hour = Hour::Dusk,
                ("hour", "day") => s.hour = Hour::Day,
                ("traffic", v) => s.traffic = v != "false",
                ("maximized", v) => s.maximized = v == "true",
                ("hint_seen", v) => s.hint_seen = v == "true",
                ("window", v) => {
                    let size = v
                        .split_once('x')
                        .and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?]));
                    s.window = size.filter(|s| s.iter().all(|v| (400.0..=10_000.0).contains(v)));
                }
                _ => {}
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let s = Settings {
            lang: Some(Lang::Tr),
            hour: Hour::Dusk,
            traffic: false,
            window: Some([1200.0, 700.0]),
            maximized: true,
            hint_seen: true,
        };
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse(&Settings::default().text()), Settings::default());
    }

    #[test]
    fn shrugs_off_nonsense() {
        let s = Settings::parse("hour=teatime\nwindow=1x1\nwindow=NaNxinf\n\u{0}\nlang\nnew=thing");
        assert_eq!(s, Settings::default());
    }
}
