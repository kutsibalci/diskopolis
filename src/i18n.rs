// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! Two languages, no framework: every string is written next to its translation.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Tr,
    En,
}

impl Lang {
    pub fn detect() -> Self {
        match sys_locale::get_locale() {
            Some(l) if l.to_ascii_lowercase().starts_with("tr") => Lang::Tr,
            _ => Lang::En,
        }
    }

    pub fn pick(self, tr: &'static str, en: &'static str) -> &'static str {
        match self {
            Lang::Tr => tr,
            Lang::En => en,
        }
    }

    /// `1234567` → `1.234.567` / `1,234,567`
    pub fn count(self, n: u64) -> String {
        let sep = self.pick(".", ",");
        let digits = n.to_string();
        let mut out = String::with_capacity(digits.len() + digits.len() / 3);
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push_str(sep);
            }
            out.push(c);
        }
        out
    }

    /// Sizes the way the platform's own file manager prints them: Finder counts
    /// in thousands, everyone else in 1024s.
    pub fn bytes(self, n: u64) -> String {
        const BASE: f64 = if cfg!(target_os = "macos") { 1000.0 } else { 1024.0 };
        const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
        let mut v = n as f64;
        let mut u = 0;
        while v >= BASE && u + 1 < UNITS.len() {
            v /= BASE;
            u += 1;
        }
        let s = if u == 0 || v >= 100.0 {
            format!("{v:.0} {}", UNITS[u])
        } else {
            format!("{v:.1} {}", UNITS[u])
        };
        match self {
            Lang::Tr => s.replace('.', ","),
            Lang::En => s,
        }
    }

    /// `+3.2 GB`, `−180 MB`
    pub fn signed(self, n: i64) -> String {
        let sign = if n < 0 { "−" } else { "+" };
        format!("{sign}{}", self.bytes(n.unsigned_abs()))
    }

    pub fn percent(self, part: u64, whole: u64) -> String {
        let p = if whole == 0 { 0.0 } else { part as f64 * 100.0 / whole as f64 };
        let (small, n) = if p > 0.0 && p < 1.0 { ("<", 1.0) } else { ("", p) };
        match self {
            Lang::Tr => format!("{small}%{n:.0}"),
            Lang::En => format!("{small}{n:.0}%"),
        }
    }

    /// Date and time of day.
    pub fn moment(self, unix: i64) -> String {
        let Ok(ts) = jiff::Timestamp::from_second(unix) else {
            return "?".into();
        };
        let t = jiff::tz::TimeZone::system().to_datetime(ts).time();
        format!("{}, {:02}:{:02}", self.date(unix), t.hour(), t.minute())
    }

    pub fn date(self, unix: i64) -> String {
        const TR: [&str; 12] =
            ["Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"];
        const EN: [&str; 12] =
            ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        let Ok(ts) = jiff::Timestamp::from_second(unix) else {
            return "?".into();
        };
        let d = jiff::tz::TimeZone::system().to_datetime(ts).date();
        let names = if self == Lang::Tr { TR } else { EN };
        format!("{} {} {}", d.day(), names[(d.month() as usize - 1) % 12], d.year())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_thousands() {
        assert_eq!(Lang::Tr.count(1_234_567), "1.234.567");
        assert_eq!(Lang::En.count(999), "999");
        assert_eq!(Lang::En.count(1000), "1,000");
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn formats_sizes() {
        assert_eq!(Lang::En.bytes(0), "0 B");
        assert_eq!(Lang::En.bytes(1536), "1.5 KB");
        assert_eq!(Lang::Tr.bytes(1536), "1,5 KB");
        assert_eq!(Lang::En.bytes(250 * 1024 * 1024 * 1024), "250 GB");
    }

    #[test]
    fn percent_never_hides_small_shares() {
        assert_eq!(Lang::En.percent(1, 1000), "<1%");
        assert_eq!(Lang::Tr.percent(1, 1000), "<%1");
        assert_eq!(Lang::Tr.percent(1, 2), "%50");
        assert_eq!(Lang::En.percent(0, 0), "0%");
    }
}
