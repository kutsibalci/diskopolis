// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! The disk report: a poster of your city with a year's worth of numbers.

use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use eframe::glow;

use crate::category::{self, Category};
use crate::history::Changes;
use crate::i18n::Lang;
use crate::render::{Canvas, Renderer, View};
use crate::theme::{self, INK, MUTED, RAISED, TEXT, YELLOW};
use crate::tree::Tree;

pub const SIZE: [u32; 2] = [1080, 1350];
/// Pixels from the top that show the city.
const SKYLINE: f32 = 800.0;

/// One tile on the card.
#[derive(Debug, PartialEq)]
pub struct Fact {
    pub title: String,
    pub value: String,
    pub note: String,
}

pub fn dominant(tree: &Tree) -> Category {
    crate::tree::dominant(&tree.stats.cat_bytes)
}

/// The most telling facts this disk has to offer, best first.
pub fn facts(tree: &Tree, changes: Option<&Changes>, lang: Lang, names: bool) -> Vec<Fact> {
    let s = &tree.stats;
    let fact = |title: &str, value: String, note: String| Fact { title: title.into(), value, note };
    let mut out = Vec::new();

    if let Some(&id) = tree.largest_files(Tree::ROOT, 1).first() {
        let n = tree.node(id);
        let note = if names { tree.name(id) } else { n.cat.label(lang).into() };
        out.push(fact(lang.pick("En yüksek kule", "Tallest tower"), lang.bytes(n.size), note));
    }
    if let Some(c) = changes.filter(|c| c.net().unsigned_abs() >= 1 << 20) {
        let value = lang.signed(c.net());
        let note = match lang {
            Lang::Tr => format!("{} gününden beri", lang.date(c.since)),
            Lang::En => format!("since {}", lang.date(c.since)),
        };
        out.push(fact(lang.pick("Şehir büyüdü mü?", "Growth"), value, note));
    }
    if let Some((year, bytes)) = s.years.iter().max_by_key(|(_, b)| **b) {
        out.push(fact(
            lang.pick("En hareketli yıl", "Busiest year"),
            year.to_string(),
            match lang {
                Lang::Tr => format!("{} o yıldan kalma", lang.bytes(*bytes)),
                Lang::En => format!("{} dates from then", lang.bytes(*bytes)),
            },
        ));
    }
    if s.dusty_bytes > 0 {
        out.push(fact(
            lang.pick("Tozlanan", "Gathering dust"),
            lang.percent(s.dusty_bytes, s.bytes),
            lang.pick("2 yıldır dokunulmamış", "untouched for 2 years").into(),
        ));
    }
    if s.leftover_bytes > 100 << 20 {
        let note = if s.node_modules > 0 {
            format!("{} × node_modules", lang.count(s.node_modules))
        } else {
            lang.pick("derleme artığı", "build leftovers").into()
        };
        out.push(fact(
            lang.pick("Şantiye artığı", "Building rubble"),
            lang.bytes(s.leftover_bytes),
            note,
        ));
    }
    if s.finals > 0 {
        out.push(fact(
            lang.pick("“Final” belgeler", "“Final” documents"),
            lang.count(s.finals),
            lang.pick("hepsi son hali", "every one the last").into(),
        ));
    }
    if s.screenshots >= 20 {
        out.push(fact(
            lang.pick("Ekran görüntüsü", "Screenshots"),
            lang.count(s.screenshots),
            lang.pick("bir gün lazım olur", "might need them someday").into(),
        ));
    }
    if let Some((when, path)) = &s.oldest {
        let note = if names {
            path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        } else {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            Category::of(&name.unwrap_or_default()).label(lang).into()
        };
        out.push(fact(lang.pick("En eski dosya", "Oldest file"), lang.date(*when), note));
    }
    out.push(fact(
        lang.pick("Mahalle", "Districts"),
        lang.count(s.dirs),
        lang.pick("klasör", "folders").into(),
    ));
    out.truncate(6);
    out
}

pub struct Card<'a> {
    pub tree: &'a Tree,
    pub changes: Option<&'a Changes>,
    pub lang: Lang,
    /// Print file names. Off by default: the card is made to be shared.
    pub names: bool,
    pub year: i16,
}

impl Card<'_> {
    pub fn render(
        &self,
        gl: &Arc<glow::Context>,
        renderer: &mut Renderer,
        view: &View,
    ) -> Result<image::RgbaImage, String> {
        let canvas = Canvas::new(gl, SIZE)?;
        let [w, h] = SIZE.map(|v| v as i32);
        let sky = SKYLINE as i32;
        let result = renderer
            .paint(gl, Some(canvas.fbo()), [0, h - sky, w, sky], view)
            .and_then(|()| self.print(gl, &canvas))
            .map(|()| canvas.read(gl));
        canvas.delete(gl);
        unsafe {
            use glow::HasContext as _;
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        result
    }

    /// Lay the text over the picture with a private egui context, so the card
    /// looks the same whatever the window size or display scaling.
    fn print(&self, gl: &Arc<glow::Context>, canvas: &Canvas) -> Result<(), String> {
        use glow::HasContext as _;
        let mut painter =
            egui_glow::Painter::new(gl.clone(), "", None, false).map_err(|e| e.to_string())?;
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let size = vec2(SIZE[0] as f32, SIZE[1] as f32);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| self.draw(ui.painter()));
        let shapes = ctx.tessellate(out.shapes, 1.0);
        unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, Some(canvas.fbo())) };
        painter.paint_and_update_textures(SIZE, 1.0, &shapes, &mut out.textures_delta);
        painter.destroy();
        Ok(())
    }

    fn draw(&self, p: &egui::Painter) {
        let lang = self.lang;
        let s = &self.tree.stats;
        let [w, h] = SIZE.map(|v| v as f32);
        const M: f32 = 64.0;
        let text = |x: f32, y: f32, align: Align2, s: &str, font: FontId, color: Color32| {
            p.text(pos2(x, y), align, s, font, color)
        };

        // Picture fades into the page.
        p.rect_filled(Rect::from_min_max(pos2(0.0, SKYLINE - 1.0), pos2(w, h)), 0.0, INK);
        let fade = Rect::from_min_max(pos2(0.0, SKYLINE - 330.0), pos2(w, SKYLINE));
        theme::gradient(p, fade, Color32::TRANSPARENT, INK);

        // Plate, top left.
        let heading = match lang {
            Lang::Tr => format!("DİSK KARNESİ {}", self.year),
            Lang::En => format!("DISK REPORT {}", self.year),
        };
        let plate = theme::plate_rect(p, Pos2::ZERO, &heading, 34.0);
        let plate = Rect::from_min_size(pos2(M, M), plate.size());
        theme::plate(p, plate, &heading, 34.0, theme::SIGN);

        // Title.
        let main = dominant(self.tree);
        let title = main.city_title(lang);
        let title = match lang {
            Lang::Tr => title.replace('i', "İ").to_uppercase(),
            Lang::En => title.to_uppercase(),
        };
        let mut size = 148.0;
        while size > 60.0
            && p.layout_no_wrap(title.clone(), theme::sign_font(size), TEXT).size().x > w - 2.0 * M
        {
            size -= 4.0;
        }
        text(M, 812.0, Align2::LEFT_BOTTOM, &title, theme::sign_font(size), TEXT);
        let sub = match lang {
            Lang::Tr => format!("{} · {} bina", lang.bytes(s.bytes), lang.count(s.files)),
            Lang::En => format!("{} · {} buildings", lang.bytes(s.bytes), lang.count(s.files)),
        };
        text(M, 818.0, Align2::LEFT_TOP, &sub, theme::bold(36.0), YELLOW);

        // What the city is made of.
        let bar = Rect::from_min_size(pos2(M, 884.0), vec2(w - 2.0 * M, 26.0));
        let mut order: Vec<usize> = (0..category::COUNT).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(s.cat_bytes[i]));
        let total: u64 = s.cat_bytes.iter().sum();
        let mut x = bar.left();
        for &i in &order {
            let part = bar.width() * s.cat_bytes[i] as f32 / total.max(1) as f32;
            if part >= 1.0 {
                let r = Rect::from_min_size(
                    pos2(x, bar.top()),
                    vec2((part - 3.0).max(1.0), bar.height()),
                );
                p.rect_filled(r, 2.0, theme::category_color(Category::from_index(i)));
            }
            x += part;
        }
        let mut x = M;
        for &i in order.iter().take(4).filter(|&&i| s.cat_bytes[i] > 0) {
            let c = Category::from_index(i);
            let label = format!("{} {}", c.label(lang), lang.percent(s.cat_bytes[i], total));
            let width = p.layout_no_wrap(label.clone(), theme::body(25.0), TEXT).size().x;
            if x + 26.0 + width > w - M {
                break;
            }
            p.rect_filled(
                Rect::from_min_size(pos2(x, 933.0), vec2(16.0, 16.0)),
                2.0,
                theme::category_color(c),
            );
            text(x + 26.0, 941.0, Align2::LEFT_CENTER, &label, theme::body(25.0), TEXT);
            x += 26.0 + width + 32.0;
        }

        // Facts, three across.
        const GAP: f32 = 18.0;
        let (tile_w, tile_h) = ((w - 2.0 * M - 2.0 * GAP) / 3.0, 146.0);
        for (i, f) in facts(self.tree, self.changes, lang, self.names).iter().enumerate() {
            let at =
                pos2(M + (i % 3) as f32 * (tile_w + GAP), 984.0 + (i / 3) as f32 * (tile_h + GAP));
            let r = Rect::from_min_size(at, vec2(tile_w, tile_h));
            p.rect(r, 6.0, theme::PANEL, Stroke::new(1.5, RAISED), StrokeKind::Inside);
            let p = p.with_clip_rect(r.shrink(10.0));
            let line = |y: f32, s: &str, font: FontId, color: Color32| {
                p.text(at + vec2(20.0, y), Align2::LEFT_TOP, s, font, color);
            };
            line(14.0, &f.title, theme::body(23.0), MUTED);
            line(40.0, &f.value, theme::sign_font(52.0), TEXT);
            let note = shorten(&p, &f.note, tile_w - 40.0);
            line(103.0, &note, theme::body(22.0), MUTED);
        }

        text(
            w / 2.0,
            h - 26.0,
            Align2::CENTER_CENTER,
            lang.pick("Diskopolis ile çizildi", "Drawn with Diskopolis"),
            theme::body(22.0),
            MUTED,
        );
    }
}

fn shorten(p: &egui::Painter, text: &str, width: f32) -> String {
    let wide = |s: &str| p.layout_no_wrap(s.to_owned(), theme::body(22.0), TEXT).size().x > width;
    if !wide(text) {
        return text.to_owned();
    }
    let mut s: Vec<char> = text.chars().collect();
    while !s.is_empty() && wide(&(s.iter().collect::<String>() + "…")) {
        s.pop();
    }
    s.into_iter().collect::<String>() + "…"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_hides_names_unless_asked() {
        let tree = crate::demo::tree();
        let biggest = tree.name(tree.largest_files(Tree::ROOT, 1)[0]);
        let shown =
            |names| facts(&tree, None, Lang::En, names).iter().any(|f| f.note.contains(&biggest));
        assert!(shown(true));
        assert!(!shown(false));
        assert_eq!(facts(&tree, None, Lang::Tr, false).len(), 6);
    }
}
