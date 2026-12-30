// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! `--shot`: pictures of the city without anyone at the controls.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::glow;

use crate::history::Changes;
use crate::i18n::Lang;
use crate::render::{Canvas, Renderer, View};
use crate::report::Card;
use crate::scene::{Camera, Hour, Traffic};
use crate::tree::Tree;

pub struct Shot {
    pub file: PathBuf,
    pub size: [u32; 2],
    pub frames: u32,
    pub card: bool,
    pub names: bool,
    /// Show what changed since the previous scan.
    pub changes: bool,
}

impl Default for Shot {
    fn default() -> Self {
        Shot {
            file: PathBuf::new(),
            size: [1600, 900],
            frames: 1,
            card: false,
            names: false,
            changes: false,
        }
    }
}

/// A finished still: city risen, nobody pointing at anything.
pub fn still(camera: Camera, hour: Hour, time: f32) -> View {
    View {
        camera,
        look: hour.look(),
        time,
        grow: 1.0,
        hovered: None,
        selected: None,
        category: None,
        sinking: None,
    }
}

/// The skyline as it appears at the top of the report card.
pub const CARD_CAMERA: Camera =
    Camera { target: glam::Vec3::new(0.0, 9.0, 0.0), yaw: 0.62, pitch: 0.29, distance: 156.0 };

impl Shot {
    #[allow(clippy::too_many_arguments)]
    pub fn take(
        &self,
        gl: &Arc<glow::Context>,
        renderer: &mut Renderer,
        tree: &Tree,
        changes: Option<&Changes>,
        traffic: &Traffic,
        hour: Hour,
        lang: Lang,
    ) -> Result<(), String> {
        let mut cars = Vec::new();
        traffic.at(3.0, &mut cars);
        renderer.set_cars(gl, &cars);
        if self.card {
            let card =
                Card { tree, changes, lang, names: self.names, year: crate::app::this_year() };
            let img = card.render(gl, renderer, &still(CARD_CAMERA, hour, 3.0))?;
            return img.save(&self.file).map_err(|e| e.to_string());
        }
        let canvas = Canvas::new(gl, self.size)?;
        let area = [0, 0, self.size[0] as i32, self.size[1] as i32];
        for i in 0..self.frames {
            let t = i as f32 / self.frames as f32;
            let time = 3.0 + i as f32 / 20.0;
            let mut camera = Camera::OVERVIEW;
            let mut file = self.file.clone();
            let mut view = still(camera, hour, time);
            if self.frames > 1 {
                // Rise, then fly low between the towers and back out.
                use std::f32::consts::TAU;
                camera.yaw += t * TAU;
                camera.pitch = 0.25 + 0.05 * (t * TAU).cos();
                camera.distance = 122.0 + 36.0 * (t * TAU).cos();
                view.camera = camera;
                view.grow = (i as f32 / 26.0).min(1.0);
                let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                file.set_file_name(format!("{stem}-{i:04}.png"));
                traffic.at(time, &mut cars);
                renderer.set_cars(gl, &cars);
            }
            renderer.paint(gl, Some(canvas.fbo()), area, &view)?;
            canvas.read(gl).save(&file).map_err(|e| e.to_string())?;
        }
        canvas.delete(gl);
        Ok(())
    }
}
