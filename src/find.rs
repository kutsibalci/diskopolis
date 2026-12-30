// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! Search: words, and sizes such as `>500mb`.

use rayon::prelude::*;

use crate::tree::{Kind, Tree};

/// Lower case without accents, so that "odev" finds "Ödev" and "istanbul"
/// finds "İstanbul".
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'ı' | 'î' | 'í' | 'ì' | 'ï' => 'i',
            'ş' => 's',
            'ç' => 'c',
            'ğ' => 'g',
            'ü' | 'ú' | 'ù' | 'û' => 'u',
            'ö' | 'ó' | 'ò' | 'ô' => 'o',
            'â' | 'á' | 'à' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

#[derive(Debug, Default, PartialEq)]
pub struct Query {
    words: Vec<String>,
    larger: Option<u64>,
    smaller: Option<u64>,
}

impl Query {
    pub fn parse(text: &str) -> Self {
        let mut q = Query::default();
        for word in text.split_whitespace() {
            let word = fold(word);
            let limit = |sign| word.strip_prefix(sign).and_then(size);
            if let Some(n) = limit('>') {
                q.larger = Some(n);
            } else if let Some(n) = limit('<') {
                q.smaller = Some(n);
            } else if !word.starts_with(['<', '>']) {
                q.words.push(word);
            }
        }
        q
    }

    pub fn is_empty(&self) -> bool {
        *self == Query::default()
    }

    fn fits(&self, name: &str, size: u64) -> bool {
        self.larger.is_none_or(|n| size >= n)
            && self.smaller.is_none_or(|n| size <= n)
            && (self.words.is_empty() || {
                let name = fold(name);
                self.words.iter().all(|w| name.contains(w.as_str()))
            })
    }

    /// Everything that matches, largest first.
    pub fn run(&self, tree: &Tree) -> Vec<u32> {
        if self.is_empty() {
            return Vec::new();
        }
        let sizes_only = self.words.is_empty();
        let mut hits: Vec<u32> = (1..tree.len())
            .into_par_iter()
            .filter(|&i| {
                let n = tree.node(i);
                // "Larger than 1 GB" is a question about files.
                let kind = n.kind == Kind::File || (n.kind == Kind::Dir && !sizes_only);
                kind && self.fits(&n.name.to_string_lossy(), n.size)
            })
            .collect();
        hits.retain(|&i| tree.ancestry(i).iter().all(|&a| !tree.node(a).removed));
        hits.sort_by_key(|&i| std::cmp::Reverse(tree.node(i).size));
        hits
    }
}

/// `1.5gb`, `300 mb` without the space, `20k`. A bare number means MB.
fn size(s: &str) -> Option<u64> {
    let end = s.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(s.len());
    let n: f64 = s[..end].replace(',', ".").parse().ok()?;
    let unit = match &s[end..] {
        "b" => 0,
        "k" | "kb" => 1,
        "" | "m" | "mb" => 2,
        "g" | "gb" => 3,
        "t" | "tb" => 4,
        _ => return None,
    };
    Some((n * 1024f64.powi(unit)) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_case_and_accents() {
        for (a, b) in
            [("ÖDEV", "odev"), ("İstanbul", "istanbul"), ("ISPARTA", "isparta"), ("Şığ", "sig")]
        {
            assert_eq!(fold(a), b);
        }
    }

    #[test]
    fn understands_sizes() {
        assert_eq!(size("1.5gb"), Some(3 << 29));
        assert_eq!(size("1,5gb"), Some(3 << 29));
        assert_eq!(size("20"), Some(20 << 20));
        assert_eq!(size("gb"), None);
        let q = Query::parse("Tatil >1gb <3gb");
        assert_eq!((q.words.len(), q.larger, q.smaller), (1, Some(1 << 30), Some(3 << 30)));
        assert!(Query::parse("  > ").is_empty(), "half-typed limits are ignored");
    }

    #[test]
    fn searches_the_demo_disk() {
        let mut t = crate::demo::tree();
        let hits = Query::parse("ubuntu vdi").run(&t);
        assert_eq!(hits.len(), 3);
        assert!(hits.is_sorted_by_key(|&i| std::cmp::Reverse(t.node(i).size)));
        // Things inside a removed folder are gone as well.
        t.remove(t.node(hits[0]).parent);
        assert!(Query::parse("ubuntu").run(&t).is_empty());
        assert!(Query::parse(">10gb").run(&t).iter().all(|&i| t.node(i).kind == Kind::File));
    }
}
