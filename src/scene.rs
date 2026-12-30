// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! What the renderer needs to know: camera, time of day, and the boxes that
//! make up the city.

use std::collections::HashSet;

use glam::{Mat4, Vec2, Vec3};

use crate::category::{self, Category};
use crate::history::{Changes, State, What};
use crate::layout::{Building, City, Plot, SIDE, hash};
use crate::tree::{Kind, Tree};

pub const WATER_LEVEL: f32 = -1.6;

// ---------------------------------------------------------------- camera

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub target: Vec3,
    /// Radians. 0 looks north (−z).
    pub yaw: f32,
    /// Radians above the horizon.
    pub pitch: f32,
    pub distance: f32,
}

impl Camera {
    pub const OVERVIEW: Camera =
        Camera { target: Vec3::new(0.0, 13.0, 0.0), yaw: 0.72, pitch: 0.285, distance: 150.0 };
    const FOV: f32 = 0.70;

    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(sy * cp, sp, cy * cp) * self.distance
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        // Keep the whole city in frame on tall, narrow views too.
        let fov = if aspect < 1.0 {
            2.0 * ((Self::FOV / 2.0).tan() / aspect.max(0.2)).atan()
        } else {
            Self::FOV
        };
        let near = (self.distance * 0.02).clamp(0.05, 2.0);
        Mat4::perspective_rh_gl(fov, aspect, near, 2500.0)
            * Mat4::look_at_rh(self.eye(), self.target, Vec3::Y)
    }

    /// Keep the camera above the water and near town.
    pub fn clamp(&mut self) {
        self.pitch = self.pitch.clamp(0.03, 1.54);
        self.distance = self.distance.clamp(2.5, 420.0);
        let r = SIDE * 0.75;
        self.target.x = self.target.x.clamp(-r, r);
        self.target.z = self.target.z.clamp(-r, r);
        self.target.y = self.target.y.clamp(0.3, 60.0);
    }

    pub fn approach(&mut self, goal: &Camera, dt: f32) {
        let k = 1.0 - (-dt * 9.0).exp();
        self.target += (goal.target - self.target) * k;
        self.yaw += (goal.yaw - self.yaw) * k;
        self.pitch += (goal.pitch - self.pitch) * k;
        self.distance += (goal.distance - self.distance) * k;
    }

    pub fn is_near(&self, o: &Camera) -> bool {
        self.target.distance(o.target) < 0.005 * o.distance.max(1.0)
            && (self.yaw - o.yaw).abs() < 1e-3
            && (self.pitch - o.pitch).abs() < 1e-3
            && (self.distance - o.distance).abs() < 2e-3 * o.distance
    }

    /// Slide along the ground, `right` and `forward` as seen on screen.
    pub fn pan(&mut self, right: f32, forward: f32) {
        let (s, c) = self.yaw.sin_cos();
        self.target += Vec3::new(c, 0.0, -s) * right + Vec3::new(-s, 0.0, -c) * forward;
    }
}

/// A ray through normalised device coordinates `ndc` (−1..1, y up).
pub fn ray(view_proj: &Mat4, ndc: Vec2) -> (Vec3, Vec3) {
    let inv = view_proj.inverse();
    let a = inv.project_point3(ndc.extend(-1.0));
    let b = inv.project_point3(ndc.extend(1.0));
    (a, (b - a).normalize())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Building(usize),
    /// An empty plot.
    Lot(usize),
    District(usize),
}

/// Where a ray enters a building, as a multiple of `1 / inv`.
fn enter(b: &Building, origin: Vec3, inv: Vec3) -> Option<f32> {
    let lo = Vec3::new(b.plot.x0, b.base, b.plot.z0);
    let hi = Vec3::new(b.plot.x1, b.base + b.height, b.plot.z1);
    let (t1, t2) = ((lo - origin) * inv, (hi - origin) * inv);
    let first = t1.min(t2).max_element();
    let last = t1.max(t2).min_element();
    (first <= last && last > 0.0).then_some(first.max(0.0))
}

/// What is under the ray? Buildings first, then the innermost pavement.
pub fn pick(city: &City, origin: Vec3, dir: Vec3) -> Option<Hit> {
    let inv = dir.recip();
    let nearest = city
        .buildings
        .iter()
        .enumerate()
        .filter_map(|(i, b)| Some((enter(b, origin, inv)?, i)))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, i)) = nearest {
        return Some(Hit::Building(i));
    }
    if dir.y >= 0.0 {
        return None;
    }
    let on = |plot: &Plot, height: f32| {
        let p = origin + dir * ((height - origin.y) / dir.y);
        plot.contains(p.x, p.z)
    };
    if let Some(i) = city.lots.iter().position(|l| on(&l.plot, l.base)) {
        return Some(Hit::Lot(i));
    }
    // Inner districts come later in the list.
    let i = city.districts.iter().rposition(|d| on(&d.plot, d.top))?;
    Some(Hit::District(i))
}

/// Is there a building between `from` and `to`?
pub fn blocked(city: &City, from: Vec3, to: Vec3) -> bool {
    let inv = (to - from).recip();
    city.buildings.iter().any(|b| enter(b, from, inv).is_some_and(|t| t < 0.995))
}

// ------------------------------------------------------------ time of day

/// Light and air. All colours linear.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub sun_dir: Vec3,
    pub sun: Vec3,
    pub sky_top: Vec3,
    pub horizon: Vec3,
    pub sky_light: Vec3,
    pub ground_light: Vec3,
    pub water: Vec3,
    pub night: f32,
    pub fog: f32,
    pub bloom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hour {
    Night,
    Dusk,
    Day,
}

impl Hour {
    pub const ALL: [Hour; 3] = [Hour::Night, Hour::Dusk, Hour::Day];

    pub fn next(self) -> Hour {
        match self {
            Hour::Night => Hour::Day,
            Hour::Day => Hour::Dusk,
            Hour::Dusk => Hour::Night,
        }
    }

    pub fn look(self) -> Look {
        let v = Vec3::new;
        match self {
            Hour::Night => Look {
                sun_dir: v(-0.45, 0.62, -0.64).normalize(),
                sun: v(0.10, 0.15, 0.26),
                sky_top: v(0.004, 0.008, 0.022),
                horizon: v(0.030, 0.062, 0.105),
                sky_light: v(0.060, 0.090, 0.150),
                ground_light: v(0.030, 0.030, 0.045),
                water: v(0.003, 0.011, 0.020),
                night: 1.0,
                fog: 0.0013,
                bloom: 1.0,
            },
            Hour::Dusk => Look {
                sun_dir: v(-0.80, 0.24, -0.55).normalize(),
                sun: v(1.90, 0.78, 0.30),
                sky_top: v(0.035, 0.075, 0.190),
                horizon: v(0.620, 0.240, 0.130),
                sky_light: v(0.200, 0.230, 0.380),
                ground_light: v(0.160, 0.095, 0.080),
                water: v(0.012, 0.030, 0.055),
                night: 0.55,
                fog: 0.0010,
                bloom: 0.75,
            },
            Hour::Day => Look {
                sun_dir: v(-0.52, 0.70, 0.49).normalize(),
                sun: v(2.10, 1.95, 1.70),
                sky_top: v(0.090, 0.260, 0.620),
                horizon: v(0.560, 0.740, 0.880),
                sky_light: v(0.420, 0.540, 0.700),
                ground_light: v(0.260, 0.240, 0.210),
                water: v(0.012, 0.090, 0.130),
                night: 0.0,
                fog: 0.0008,
                bloom: 0.0,
            },
        }
    }
}

impl Look {
    pub fn approach(&mut self, goal: &Look, dt: f32) {
        let k = 1.0 - (-dt * 3.5).exp();
        self.sun_dir = self.sun_dir.lerp(goal.sun_dir, k).normalize();
        self.sun = self.sun.lerp(goal.sun, k);
        self.sky_top = self.sky_top.lerp(goal.sky_top, k);
        self.horizon = self.horizon.lerp(goal.horizon, k);
        self.sky_light = self.sky_light.lerp(goal.sky_light, k);
        self.ground_light = self.ground_light.lerp(goal.ground_light, k);
        self.water = self.water.lerp(goal.water, k);
        self.night += (goal.night - self.night) * k;
        self.fog += (goal.fog - self.fog) * k;
        self.bloom += (goal.bloom - self.bloom) * k;
    }

    pub fn is_near(&self, o: &Look) -> bool {
        (self.night - o.night).abs() < 2e-3
            && self.sun.distance(o.sun) < 5e-3
            && self.sun_dir.distance(o.sun_dir) < 2e-3
    }
}

// ----------------------------------------------------------------- boxes

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    pub min: [f32; 3],
    pub size: [f32; 3],
    /// Linear rgb, then the y of the building's foot.
    pub color: [f32; 4],
    /// Seed 0..1, one of the `KIND_*` values, building index, category (+50 if
    /// kept dark, +100 if being demolished).
    pub meta: [f32; 4],
}

const KIND_BUILDING: f32 = 0.0;
const KIND_PAVEMENT: f32 = 1.0;
const KIND_CAR: f32 = 2.0;
const KIND_MAST: f32 = 3.0;
const KIND_BEACON: f32 = 4.0;
const KIND_CRANE: f32 = 5.0;

pub fn linear(c: [u8; 3]) -> Vec3 {
    let f = |v: u8| (f32::from(v) / 255.0).powf(2.2);
    Vec3::new(f(c[0]), f(c[1]), f(c[2]))
}

pub const NEW: [u8; 3] = [64, 226, 128];
pub const GROWN: [u8; 3] = [255, 176, 32];
pub const SHRUNK: [u8; 3] = [92, 156, 255];
pub const GONE: [u8; 3] = [226, 72, 60];

/// What the colours of the buildings mean at the moment.
#[derive(Clone, Copy)]
pub enum Paint<'a> {
    /// File types.
    Types,
    /// What happened since an earlier scan.
    Changes(&'a Changes),
    /// Only these buildings are lit.
    Found(&'a HashSet<usize>),
}

/// Buildings that need to stand out whatever the colours mean.
#[derive(Default)]
pub struct Marks {
    /// On the demolition list.
    pub doomed: HashSet<usize>,
    /// Sinking into the ground right now.
    pub sinking: HashSet<usize>,
}

/// This many of the largest newcomers get a crane.
const CRANES: usize = 24;

pub fn build(tree: &Tree, city: &City, paint: Paint, marks: &Marks) -> Vec<Instance> {
    let palette: [Vec3; category::COUNT] = category::ALL.map(|c| linear(c.color()));
    let mut out = Vec::with_capacity(city.buildings.len() * 2 + city.districts.len());

    for d in &city.districts {
        let tone = palette[tree.node(d.node).cat as usize];
        let asphalt = Vec3::new(0.030, 0.034, 0.044) * (1.0 + 0.35 * d.depth.min(4) as f32);
        let c = asphalt.lerp(tone, if d.depth == 0 { 0.0 } else { 0.06 });
        let foot = if d.depth == 0 { WATER_LEVEL - 2.0 } else { d.top - 0.16 };
        out.push(slab(&d.plot, foot, d.top - foot, c));
    }
    for lot in &city.lots {
        // Bare ground behind a low fence.
        let earth = linear(GONE) * 0.20;
        out.push(slab(&lot.plot, lot.base, 0.06, earth));
        let p = lot.plot;
        let post = (p.min_side() * 0.03).clamp(0.02, 0.12);
        for (x, z) in [(p.x0, p.z0), (p.x1, p.z0), (p.x0, p.z1), (p.x1, p.z1)] {
            out.push(Instance {
                min: [x - post, lot.base, z - post],
                size: [post * 2.0, post * 9.0, post * 2.0],
                color: tinted(linear(GONE), lot.base),
                meta: [0.0, KIND_CRANE, -1.0, 0.0],
            });
        }
    }

    let cranes: HashSet<u32> = match paint {
        Paint::Changes(c) => c
            .items
            .iter()
            .filter_map(|&(what, _)| match what {
                What::Node(n) if c.state(n) == State::New => Some(n),
                _ => None,
            })
            .take(CRANES)
            .collect(),
        _ => HashSet::new(),
    };

    for (i, b) in city.buildings.iter().enumerate() {
        let node = tree.node(b.node);
        let r = hash(b.node);
        let bits = |shift: u32| ((r >> shift) & 0xffff) as f32 / 65_535.0;
        let seed = bits(0);
        let shade = 0.78 + 0.34 * bits(16);
        let own = palette[node.cat as usize];

        // Colour of the lower and upper part, and where the upper one starts.
        // `None` stands for "in the dark".
        let (low, high, cut) = match paint {
            _ if marks.doomed.contains(&i) => (Some(linear(GONE)), None, 1.0),
            Paint::Types => (Some(own), None, 1.0),
            Paint::Found(set) => (set.contains(&i).then_some(own), None, 1.0),
            Paint::Changes(c) => match c.state(b.node) {
                State::Same => (None, None, 1.0),
                State::New => (Some(linear(NEW)), None, 1.0),
                State::Shrunk => (Some(linear(SHRUNK)), None, 1.0),
                State::Grown => {
                    // The storeys that were added since.
                    let fresh = c.delta(b.node) as f32 / node.size.max(1) as f32;
                    (None, Some(linear(GROWN)), (1.0 - fresh).clamp(0.0, 0.94))
                }
            },
        };
        let sinking = if marks.sinking.contains(&i) { 100.0 } else { 0.0 };
        let mut add = |p: &Plot, from: f32, to: f32, color: Option<Vec3>| {
            let dim = if color.is_none() { 50.0 } else { 0.0 };
            out.push(Instance {
                min: [p.x0, b.base + from * b.height, p.z0],
                size: [p.width(), (to - from) * b.height, p.depth()],
                color: tinted(color.unwrap_or(own) * shade, b.base),
                meta: [seed, KIND_BUILDING, i as f32, f32::from(node.cat as u8) + dim + sinking],
            });
        };
        let side = b.plot.min_side();
        let slender = b.height / side;
        // Tall buildings step back towards the top.
        let tiers: &[(f32, f32)] = match (r >> 32) % 5 {
            _ if b.height < 2.2 || slender < 0.8 || node.kind != Kind::File => &[(0.0, 1.0)],
            0 | 1 => &[(0.0, 0.66), (0.13, 1.0)],
            2 => &[(0.0, 0.42), (0.10, 0.76), (0.22, 1.0)],
            _ => &[(0.0, 1.0)],
        };
        let mut from = 0.0;
        let mut roof = b.plot;
        for &(shrink, to) in tiers {
            let by = shrink * side;
            roof = Plot {
                x0: b.plot.x0 + by,
                z0: b.plot.z0 + by,
                x1: b.plot.x1 - by,
                z1: b.plot.z1 - by,
            };
            let split = cut.clamp(from, to);
            if split > from {
                add(&roof, from, split, low);
            }
            if split < to {
                add(&roof, split, to, high);
            }
            from = to;
        }

        let top = b.base + b.height;
        let mut part = |kind: f32, min: [f32; 3], size: [f32; 3], c: Vec3| {
            let meta = [seed, kind, i as f32, sinking];
            out.push(Instance { min, size, color: tinted(c, b.base), meta });
        };
        let (x, z) = roof.center();
        if cranes.contains(&b.node) {
            // Mast, jib with counterweight, cable and a lamp on top.
            let s = (side * 0.5).clamp(0.5, 5.0);
            let w = s * 0.07;
            let steel = linear([255, 206, 40]);
            let (mx, mz) = (b.plot.x1 + w * 1.5, b.plot.z1 + w * 1.5);
            let tall = b.height + s * 1.1;
            part(KIND_CRANE, [mx - w, b.base, mz - w], [w * 2.0, tall, w * 2.0], steel);
            let jib = b.base + tall - s * 0.25;
            part(KIND_CRANE, [mx - s * 2.0, jib, mz - w], [s * 2.8, w * 1.6, w * 2.0], steel);
            let weight = [s * 0.35, s * 0.3, w * 4.0];
            part(KIND_MAST, [mx + s * 0.4, jib - s * 0.3, mz - w * 2.0], weight, Vec3::splat(0.2));
            let cable = [w * 0.4, s * 0.55, w * 0.4];
            part(KIND_MAST, [mx - s * 1.6, jib - s * 0.55, mz], cable, Vec3::splat(0.5));
            let lamp = [w * 2.4, w * 2.4, w * 2.4];
            let red = Vec3::new(1.0, 0.08, 0.05);
            part(KIND_BEACON, [mx - w * 1.2, b.base + tall, mz - w * 1.2], lamp, red);
        } else if b.height > 12.0 && slender > 1.2 && (r >> 48) & 3 != 0 {
            let mast = b.height * (0.10 + 0.10 * bits(40));
            let w = (side * 0.02).clamp(0.05, 0.12);
            let thin = [w * 2.0, mast, w * 2.0];
            part(KIND_MAST, [x - w, top, z - w], thin, Vec3::splat(0.12));
            let w = w * 1.7;
            let lamp = [w * 2.0; 3];
            part(KIND_BEACON, [x - w, top + mast, z - w], lamp, Vec3::new(1.0, 0.08, 0.05));
        }
    }
    out
}

fn tinted(c: Vec3, foot: f32) -> [f32; 4] {
    [c.x, c.y, c.z, foot]
}

fn slab(p: &Plot, foot: f32, height: f32, c: Vec3) -> Instance {
    Instance {
        min: [p.x0, foot, p.z0],
        size: [p.width(), height, p.depth()],
        color: tinted(c, foot),
        meta: [0.0, KIND_PAVEMENT, -1.0, 0.0],
    }
}

/// Cars circle the blocks of the larger districts.
pub struct Traffic {
    cars: Vec<Car>,
}

struct Car {
    loop_: Plot,
    y: f32,
    offset: f32,
    speed: f32,
    size: f32,
}

impl Traffic {
    pub fn new(city: &City) -> Self {
        let mut cars = Vec::new();
        for (i, d) in city.districts.iter().enumerate() {
            let (gap, size, spacing) = match d.depth {
                1 => (0.55, 0.30, 7.0),
                2 => (0.24, 0.15, 9.0),
                _ => continue,
            };
            let p = d.plot;
            let loop_ = Plot { x0: p.x0 - gap, z0: p.z0 - gap, x1: p.x1 + gap, z1: p.z1 + gap };
            let length = 2.0 * (loop_.width() + loop_.depth());
            for n in 0..(length / spacing) as u32 {
                let r = hash(i as u32 * 977 + n);
                cars.push(Car {
                    loop_,
                    y: d.top - 0.16,
                    offset: (r & 0xffff) as f32 / 65_535.0 * length,
                    speed: (1.6 + ((r >> 16) & 0xff) as f32 / 128.0)
                        * if r >> 63 == 0 { 1.0 } else { -1.0 },
                    size,
                });
            }
        }
        cars.truncate(700);
        Traffic { cars }
    }

    pub fn at(&self, time: f32, out: &mut Vec<Instance>) {
        out.clear();
        for c in &self.cars {
            let (w, d) = (c.loop_.width(), c.loop_.depth());
            let along = (c.offset + time * c.speed).rem_euclid(2.0 * (w + d));
            let (x, z, dir) = if along < w {
                (c.loop_.x0 + along, c.loop_.z0, Vec2::X)
            } else if along < w + d {
                (c.loop_.x1, c.loop_.z0 + along - w, Vec2::Y)
            } else if along < 2.0 * w + d {
                (c.loop_.x1 - (along - w - d), c.loop_.z1, -Vec2::X)
            } else {
                (c.loop_.x0, c.loop_.z1 - (along - 2.0 * w - d), -Vec2::Y)
            };
            let dir = dir * c.speed.signum();
            for (end, color) in
                [(1.0, Vec3::new(1.0, 0.86, 0.6)), (-1.0, Vec3::new(1.0, 0.06, 0.03))]
            {
                let p = Vec2::new(x, z) + dir * (end * c.size * 0.8);
                let s = c.size;
                out.push(Instance {
                    min: [p.x - s * 0.5, c.y + 0.03, p.y - s * 0.5],
                    size: [s, s * 0.55, s],
                    color: [color.x, color.y, color.z, c.y],
                    meta: [0.0, KIND_CAR, -1.0, f32::from(Category::Other as u8)],
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{demo, layout};

    #[test]
    fn picks_the_building_in_front_of_the_camera() {
        let tree = demo::tree();
        let city = layout::plan(&tree, Tree::ROOT, 3000, &Default::default());
        let (i, b) = city
            .buildings
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.height.total_cmp(&b.1.height))
            .unwrap();
        let (x, z) = b.plot.center();
        let top = Vec3::new(x, b.base + b.height, z);
        let vp = Camera::OVERVIEW.view_proj(1.6);
        let ndc = vp.project_point3(top);
        assert!(ndc.x.abs() < 1.0 && ndc.y.abs() < 1.0);
        let (o, d) = ray(&vp, Vec2::new(ndc.x, ndc.y - 0.01));
        assert_eq!(pick(&city, o, d), Some(Hit::Building(i)));
        assert_eq!(pick(&city, o, Vec3::Y), None);
    }

    #[test]
    fn a_grown_building_shows_its_new_storeys() {
        let tree = demo::tree();
        let past = demo::last_month(&tree);
        let changes = Changes::between(&past, &tree);
        let city = layout::plan(&tree, Tree::ROOT, 3000, &Default::default());
        let boxes = build(&tree, &city, Paint::Changes(&changes), &Marks::default());
        let (i, b) = (0..)
            .zip(&city.buildings)
            .find(|(_, b)| changes.state(b.node) == State::Grown)
            .expect("something grew");
        let part = |dark: bool| -> f32 {
            boxes
                .iter()
                .filter(|x| x.meta[1] == KIND_BUILDING && x.meta[2] == i as f32)
                .filter(|x| (x.meta[3] >= 50.0) == dark)
                .map(|x| x.size[1])
                .sum()
        };
        let share = changes.delta(b.node) as f32 / tree.node(b.node).size as f32;
        assert!((part(false) / b.height - share).abs() < 0.07);
        assert!((part(false) + part(true) - b.height).abs() < 1e-3);
    }

    #[test]
    fn camera_stays_above_water() {
        let mut c = Camera { pitch: -3.0, distance: 1e9, ..Camera::OVERVIEW };
        c.clamp();
        assert!(c.eye().y > WATER_LEVEL);
    }
}
