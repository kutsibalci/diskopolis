// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! Colours, type and a few hand-drawn widgets. The look borrows from street
//! signs: Barlow was drawn after highway lettering, place names sit on blue
//! enamel plates, and the one accent is warning-sign yellow.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, Vec2, pos2, vec2,
};

use crate::category::Category;

pub const INK: Color32 = Color32::from_rgb(11, 16, 26);
pub const PANEL: Color32 = Color32::from_rgb(16, 23, 36);
pub const RAISED: Color32 = Color32::from_rgb(28, 38, 56);
pub const LINE: Color32 = Color32::from_rgb(44, 57, 80);
pub const TEXT: Color32 = Color32::from_rgb(232, 237, 245);
pub const MUTED: Color32 = Color32::from_rgb(150, 163, 184);
pub const YELLOW: Color32 = Color32::from_rgb(255, 200, 46);
pub const SIGN: Color32 = Color32::from_rgb(10, 74, 156);
pub const DANGER: Color32 = Color32::from_rgb(232, 86, 74);

pub fn sign_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sign".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    let files: [(&str, &'static [u8]); 3] = [
        ("Barlow", include_bytes!("../assets/fonts/Barlow-Medium.ttf")),
        ("Barlow SemiBold", include_bytes!("../assets/fonts/Barlow-SemiBold.ttf")),
        ("Barlow Condensed", include_bytes!("../assets/fonts/BarlowCondensed-Bold.ttf")),
    ];
    for (name, bytes) in files {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let mut family = |f: FontFamily, order: &[&str]| {
        fonts.families.insert(f, order.iter().map(|s| (*s).to_owned()).collect());
    };
    family(FontFamily::Proportional, &["Barlow"]);
    family(FontFamily::Monospace, &["Barlow"]);
    family(FontFamily::Name("bold".into()), &["Barlow SemiBold", "Barlow"]);
    family(FontFamily::Name("sign".into()), &["Barlow Condensed", "Barlow"]);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, body(13.0)),
            (TextStyle::Body, body(15.0)),
            (TextStyle::Button, bold(15.0)),
            (TextStyle::Heading, sign_font(26.0)),
            (TextStyle::Monospace, body(14.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.override_text_color = Some(TEXT);
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(6);
        v.extreme_bg_color = INK;
        v.selection.bg_fill = SIGN;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        for (w, fill, edge) in [
            (&mut v.widgets.inactive, RAISED, LINE),
            (&mut v.widgets.hovered, Color32::from_rgb(40, 54, 78), MUTED),
            (&mut v.widgets.active, Color32::from_rgb(52, 68, 96), YELLOW),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, edge);
            w.fg_stroke = Stroke::new(1.0, TEXT);
            w.corner_radius = CornerRadius::same(4);
            w.expansion = 0.0;
        }
    });
}

pub fn dialog() -> egui::Frame {
    egui::Frame::NONE.fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(6).inner_margin(18)
}

pub fn category_color(c: Category) -> Color32 {
    let [r, g, b] = c.color();
    Color32::from_rgb(r, g, b)
}

/// The yellow button: at most one per screen.
pub fn primary(ui: &mut Ui, text: &str, width: f32) -> Response {
    let label = egui::RichText::new(text).font(bold(16.0)).color(INK);
    ui.add_sized(vec2(width, 38.0), egui::Button::new(label).fill(YELLOW).stroke(Stroke::NONE))
}

/// `text` cut with an ellipsis so it fits `width`.
pub fn fit(ui: &Ui, text: &str, font: &FontId, width: f32) -> String {
    let measure = |s: &str| ui.painter().layout_no_wrap(s.to_owned(), font.clone(), TEXT).size().x;
    if measure(text) <= width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s: String = chars[..mid].iter().chain(['…'].iter()).collect();
        if measure(&s) <= width { lo = mid } else { hi = mid - 1 }
    }
    chars[..lo].iter().chain(['…'].iter()).collect()
}

/// A street-name plate, centred on `at`. Returns its rectangle.
pub fn plate_rect(painter: &egui::Painter, at: Pos2, text: &str, size: f32) -> Rect {
    let g = painter.layout_no_wrap(text.to_owned(), sign_font(size), Color32::WHITE);
    Rect::from_center_size(at, g.size() + vec2(size * 0.95, size * 0.42))
}

pub fn plate(painter: &egui::Painter, rect: Rect, text: &str, size: f32, fill: Color32) {
    painter.rect_filled(rect, 3.0, fill);
    painter.rect_stroke(
        rect.shrink(2.0),
        2.0,
        Stroke::new(1.0, Color32::from_white_alpha(190)),
        StrokeKind::Inside,
    );
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, sign_font(size), Color32::WHITE);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Moon,
    Sunset,
    Sun,
    Home,
    Up,
    Help,
}

/// A square button with a drawn icon (the bundled fonts carry no symbols).
pub fn icon_button(ui: &mut Ui, icon: Icon, on: bool, tip: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    let w = ui.visuals().widgets.style(&r);
    let (fill, line) = if on { (YELLOW, YELLOW) } else { (w.bg_fill, w.bg_stroke.color) };
    let ink = if on { INK } else { TEXT };
    let p = ui.painter();
    p.rect(rect, 4.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    let c = rect.center();
    let s = Stroke::new(1.8, ink);
    match icon {
        Icon::Moon => {
            p.circle_filled(c, 8.0, ink);
            p.circle_filled(c + vec2(3.8, -2.8), 7.0, fill);
        }
        Icon::Sun | Icon::Sunset => {
            let set = matches!(icon, Icon::Sunset);
            p.circle_filled(c, 4.6, ink);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                if !(set && d.y > 0.1) {
                    p.line_segment([c + d * 7.2, c + d * 9.8], s);
                }
            }
            if set {
                let below = Rect::from_min_max(
                    pos2(rect.left() + 3.0, c.y + 1.0),
                    rect.max - Vec2::splat(3.0),
                );
                p.rect_filled(below, 0.0, fill);
                p.hline(c.x - 9.0..=c.x + 9.0, c.y + 2.0, s);
                p.hline(c.x - 5.0..=c.x + 5.0, c.y + 6.0, s);
            }
        }
        Icon::Home => {
            let pts = vec![c + vec2(-8.5, 0.5), c + vec2(0.0, -7.5), c + vec2(8.5, 0.5)];
            p.add(Shape::line(pts, s));
            let walls = vec![
                c + vec2(-5.8, 0.0),
                c + vec2(-5.8, 7.5),
                c + vec2(5.8, 7.5),
                c + vec2(5.8, 0.0),
            ];
            p.add(Shape::line(walls, s));
        }
        Icon::Help => {
            p.text(c, egui::Align2::CENTER_CENTER, "?", bold(19.0), ink);
        }
        Icon::Up => {
            p.line_segment([c + vec2(0.0, 7.0), c + vec2(0.0, -7.0)], s);
            p.add(Shape::line(
                vec![c + vec2(-5.0, -2.0), c + vec2(0.0, -7.0), c + vec2(5.0, -2.0)],
                s,
            ));
        }
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip)
}

/// Vertical gradient, `top` to `bottom`.
pub fn gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut m = egui::Mesh::default();
    for (p, c) in [
        (rect.left_top(), top),
        (rect.right_top(), top),
        (rect.right_bottom(), bottom),
        (rect.left_bottom(), bottom),
    ] {
        m.colored_vertex(p, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(m));
}
