// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! The OpenGL side. Plain GL 3.3 / ES 3.0 so it also runs on old laptops:
//! shadow map → mirrored city → water → city → bloom → screen.

use eframe::glow::{self, HasContext as _, PixelPackData, PixelUnpackData};
use egui_glow::ShaderVersion;
use glam::{Mat4, Vec3};

use crate::layout::SIDE;
use crate::scene::{Camera, Instance, Look, WATER_LEVEL};

const SHADOW_SIZE: i32 = 2048;
const OFF: f32 = 1e6;

/// Everything that can change between two frames.
#[derive(Clone, Copy)]
pub struct View {
    pub camera: Camera,
    pub look: Look,
    pub time: f32,
    /// 0..1 while the city rises out of the ground.
    pub grow: f32,
    pub hovered: Option<usize>,
    pub selected: Option<usize>,
    pub category: Option<usize>,
    /// How far along the current demolition is.
    pub sinking: Option<f32>,
}

struct Mesh {
    vao: glow::VertexArray,
    instances: glow::Buffer,
    count: i32,
}

struct Target {
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    size: [i32; 2],
}

struct Targets {
    size: [i32; 2],
    msaa: glow::Framebuffer,
    color: glow::Renderbuffer,
    depth: glow::Renderbuffer,
    resolved: Target,
    glow: [Target; 4],
}

pub struct Renderer {
    boxes: glow::Program,
    sky: glow::Program,
    blur: glow::Program,
    last: glow::Program,
    cube: glow::Buffer,
    empty: glow::VertexArray,
    city: Mesh,
    cars: Mesh,
    shadow: Target,
    shadow_for: Option<(Vec3, f32)>,
    targets: Option<Targets>,
    samples: i32,
}

type Res<T> = Result<T, String>;

impl Renderer {
    pub fn new(gl: &glow::Context) -> Res<Self> {
        unsafe {
            let program = |name: &str, vert: &str, frag: &str| compile(gl, name, vert, frag);
            let screen = include_str!("shaders/screen.vert");
            let boxes =
                program("box", include_str!("shaders/box.vert"), include_str!("shaders/box.frag"))?;
            let sky = program("sky", screen, include_str!("shaders/sky.frag"))?;
            let blur = program("blur", screen, include_str!("shaders/blur.frag"))?;
            let last = program("final", screen, include_str!("shaders/final.frag"))?;

            let cube = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(cube));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&cube_vertices()),
                glow::STATIC_DRAW,
            );
            let city = Mesh::new(gl, cube)?;
            let cars = Mesh::new(gl, cube)?;
            let shadow = shadow_target(gl)?;
            // egui draws to whatever is bound, so leave the window bound.
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            Ok(Renderer {
                boxes,
                sky,
                blur,
                last,
                cube,
                empty: gl.create_vertex_array()?,
                city,
                cars,
                shadow,
                shadow_for: None,
                targets: None,
                samples: gl.get_parameter_i32(glow::MAX_SAMPLES).clamp(0, 4),
            })
        }
    }

    pub fn set_city(&mut self, gl: &glow::Context, boxes: &[Instance]) {
        self.city.upload(gl, boxes, glow::STATIC_DRAW);
        self.shadow_for = None;
    }

    pub fn set_cars(&mut self, gl: &glow::Context, boxes: &[Instance]) {
        self.cars.upload(gl, boxes, glow::STREAM_DRAW);
    }

    /// Draw into `out` (`None` is the window), inside `area` = x, y, width,
    /// height in pixels from the bottom left.
    pub fn paint(
        &mut self,
        gl: &glow::Context,
        out: Option<glow::Framebuffer>,
        area: [i32; 4],
        view: &View,
    ) -> Res<()> {
        let size = [area[2].max(1), area[3].max(1)];
        unsafe {
            if self.targets.as_ref().is_none_or(|t| t.size != size) {
                if let Some(old) = self.targets.take() {
                    old.delete(gl);
                }
                self.targets = Some(Targets::new(gl, size, self.samples)?);
            }
            let scissor = gl.is_enabled(glow::SCISSOR_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.depth_mask(true);
            gl.color_mask(true, true, true, true);

            let light = light_matrix(view.look.sun_dir);
            let shadow_key = (view.look.sun_dir, view.grow);
            if view.sinking.is_some() || self.shadow_for != Some(shadow_key) {
                self.draw_shadows(gl, &light, view);
                self.shadow_for = view.sinking.is_none().then_some(shadow_key);
            }
            self.draw_scene(gl, size, &light, view);
            self.draw_glow(gl);

            // Hand over to egui's framebuffer.
            let Some(t) = &self.targets else { return Ok(()) };
            gl.bind_framebuffer(glow::FRAMEBUFFER, out);
            gl.viewport(area[0], area[1], area[2], area[3]);
            if scissor {
                gl.enable(glow::SCISSOR_TEST);
            }
            gl.use_program(Some(self.last));
            for (unit, name, tex) in [
                (0, "u_image", t.resolved.tex),
                (1, "u_glow_near", t.glow[0].tex),
                (2, "u_glow_far", t.glow[2].tex),
            ] {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.uniform_1_i32(loc(gl, self.last, name).as_ref(), unit as i32);
            }
            gl.uniform_1_f32(loc(gl, self.last, "u_bloom").as_ref(), view.look.bloom);
            gl.bind_vertex_array(Some(self.empty));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.active_texture(glow::TEXTURE0);
        }
        Ok(())
    }

    unsafe fn draw_shadows(&self, gl: &glow::Context, light: &Mat4, view: &View) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.shadow.fbo));
            gl.viewport(0, 0, SHADOW_SIZE, SHADOW_SIZE);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.color_mask(false, false, false, false);
            self.use_boxes(gl, light, light, view, OFF);
            // Not allowed to sample the map while drawing into it.
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, None);
            self.city.draw(gl);
            gl.color_mask(true, true, true, true);
        }
    }

    unsafe fn draw_scene(&self, gl: &glow::Context, size: [i32; 2], light: &Mat4, view: &View) {
        let Some(t) = &self.targets else { return };
        let vp = view.camera.view_proj(size[0] as f32 / size[1] as f32);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.msaa));
            gl.viewport(0, 0, size[0], size[1]);
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::ALWAYS);
            self.draw_sky(gl, &vp, view, 0.0);
            gl.depth_func(glow::LEQUAL);

            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.shadow.tex));
            self.use_boxes(gl, &vp, light, view, WATER_LEVEL);
            self.city.draw(gl);

            // Colour is premultiplied; the glow mask in alpha fades under water.
            gl.enable(glow::BLEND);
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func_separate(
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ZERO,
                glow::ONE_MINUS_SRC_ALPHA,
            );
            self.draw_sky(gl, &vp, view, 1.0);
            gl.disable(glow::BLEND);

            self.use_boxes(gl, &vp, light, view, OFF);
            self.city.draw(gl);
            if view.grow >= 1.0 {
                self.cars.draw(gl);
            }
            gl.disable(glow::DEPTH_TEST);

            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(t.msaa));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(t.resolved.fbo));
            let [w, h] = size;
            gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
        }
    }

    unsafe fn draw_glow(&self, gl: &glow::Context) {
        let Some(t) = &self.targets else { return };
        unsafe {
            gl.use_program(Some(self.blur));
            gl.uniform_1_i32(loc(gl, self.blur, "u_image").as_ref(), 0);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_vertex_array(Some(self.empty));
            let pass = |from: &Target, to: &Target, dir: [f32; 2], extract: f32| {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.fbo));
                gl.viewport(0, 0, to.size[0], to.size[1]);
                gl.bind_texture(glow::TEXTURE_2D, Some(from.tex));
                let step = [dir[0] / to.size[0] as f32, dir[1] / to.size[1] as f32];
                gl.uniform_2_f32(loc(gl, self.blur, "u_step").as_ref(), step[0], step[1]);
                gl.uniform_1_f32(loc(gl, self.blur, "u_extract").as_ref(), extract);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            };
            let g = &t.glow;
            pass(&t.resolved, &g[1], [1.0, 0.0], 1.0);
            pass(&g[1], &g[0], [0.0, 1.0], 0.0);
            pass(&g[0], &g[3], [1.2, 0.0], 0.0);
            pass(&g[3], &g[2], [0.0, 1.2], 0.0);
            pass(&g[2], &g[3], [2.2, 0.0], 0.0);
            pass(&g[3], &g[2], [0.0, 2.2], 0.0);
        }
    }

    unsafe fn use_boxes(&self, gl: &glow::Context, vp: &Mat4, light: &Mat4, v: &View, mirror: f32) {
        let p = self.boxes;
        let id = |i: Option<usize>| i.map_or(-2.0, |i| i as f32);
        unsafe {
            gl.use_program(Some(p));
            mat(gl, p, "u_view_proj", vp);
            mat(gl, p, "u_light", light);
            gl.uniform_1_i32(loc(gl, p, "u_shadow").as_ref(), 0);
            for (name, value) in [("u_mirror", mirror), ("u_grow", v.grow)] {
                gl.uniform_1_f32(loc(gl, p, name).as_ref(), value);
            }
            gl.uniform_1_f32(loc(gl, p, "u_sink").as_ref(), v.sinking.unwrap_or(0.0));
            vec3(gl, p, "u_sky_light", v.look.sky_light);
            vec3(gl, p, "u_ground_light", v.look.ground_light);
            let picks =
                Vec3::new(id(v.hovered), id(v.selected), v.category.map_or(-1.0, |c| c as f32));
            vec3(gl, p, "u_pick", picks);
        }
        self.air(gl, p, v);
    }

    unsafe fn draw_sky(&self, gl: &glow::Context, vp: &Mat4, v: &View, pass: f32) {
        let p = self.sky;
        unsafe {
            gl.use_program(Some(p));
            mat(gl, p, "u_inverse", &vp.inverse());
            mat(gl, p, "u_view_proj", vp);
            vec3(gl, p, "u_sky_top", v.look.sky_top);
            vec3(gl, p, "u_water", v.look.water);
            gl.uniform_1_f32(loc(gl, p, "u_level").as_ref(), WATER_LEVEL);
            gl.uniform_1_f32(loc(gl, p, "u_pass").as_ref(), pass);
            self.air(gl, p, v);
            gl.bind_vertex_array(Some(self.empty));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    /// Uniforms shared by the city, the sky and the water.
    fn air(&self, gl: &glow::Context, p: glow::Program, v: &View) {
        unsafe {
            vec3(gl, p, "u_eye", v.camera.eye());
            vec3(gl, p, "u_sun_dir", v.look.sun_dir);
            vec3(gl, p, "u_sun", v.look.sun);
            vec3(gl, p, "u_horizon", v.look.horizon);
            for (name, value) in
                [("u_night", v.look.night), ("u_fog", v.look.fog), ("u_time", v.time)]
            {
                gl.uniform_1_f32(loc(gl, p, name).as_ref(), value);
            }
        }
    }

    pub fn destroy(&mut self, gl: &glow::Context) {
        unsafe {
            for p in [self.boxes, self.sky, self.blur, self.last] {
                gl.delete_program(p);
            }
            for m in [&self.city, &self.cars] {
                gl.delete_vertex_array(m.vao);
                gl.delete_buffer(m.instances);
            }
            gl.delete_buffer(self.cube);
            gl.delete_vertex_array(self.empty);
            self.shadow.delete(gl);
            if let Some(t) = self.targets.take() {
                t.delete(gl);
            }
        }
    }
}

/// An offscreen picture that can be read back, for the report card and `--shot`.
pub struct Canvas {
    target: Target,
}

impl Canvas {
    pub fn new(gl: &glow::Context, size: [u32; 2]) -> Res<Self> {
        let target = unsafe { color_target(gl, size.map(|v| v as i32), glow::RGBA8)? };
        Ok(Canvas { target })
    }

    pub fn fbo(&self) -> glow::Framebuffer {
        self.target.fbo
    }

    /// Top row first, opaque.
    pub fn read(&self, gl: &glow::Context) -> image::RgbaImage {
        let [w, h] = self.target.size;
        let mut img = image::RgbaImage::new(w as u32, h as u32);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.target.fbo));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            let into = PixelPackData::Slice(Some(&mut *img));
            gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, into);
        }
        image::imageops::flip_vertical_in_place(&mut img);
        for p in img.pixels_mut() {
            p.0[3] = 255;
        }
        img
    }

    pub fn delete(self, gl: &glow::Context) {
        unsafe { self.target.delete(gl) }
    }
}

impl Mesh {
    unsafe fn new(gl: &glow::Context, cube: glow::Buffer) -> Res<Self> {
        unsafe {
            let vao = gl.create_vertex_array()?;
            let instances = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(cube));
            for (i, offset) in [(0, 0), (1, 12)] {
                gl.enable_vertex_attrib_array(i);
                gl.vertex_attrib_pointer_f32(i, 3, glow::FLOAT, false, 24, offset);
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(instances));
            let stride = size_of::<Instance>() as i32;
            for (i, len, offset) in [(2, 3, 0), (3, 3, 12), (4, 4, 24), (5, 4, 40)] {
                gl.enable_vertex_attrib_array(i);
                gl.vertex_attrib_pointer_f32(i, len, glow::FLOAT, false, stride, offset);
                gl.vertex_attrib_divisor(i, 1);
            }
            gl.bind_vertex_array(None);
            Ok(Mesh { vao, instances, count: 0 })
        }
    }

    fn upload(&mut self, gl: &glow::Context, boxes: &[Instance], usage: u32) {
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.instances));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytemuck::cast_slice(boxes), usage);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
        }
        self.count = boxes.len() as i32;
    }

    unsafe fn draw(&self, gl: &glow::Context) {
        if self.count > 0 {
            unsafe {
                gl.bind_vertex_array(Some(self.vao));
                gl.draw_arrays_instanced(glow::TRIANGLES, 0, 36, self.count);
            }
        }
    }
}

impl Target {
    unsafe fn delete(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_framebuffer(self.fbo);
            gl.delete_texture(self.tex);
        }
    }
}

impl Targets {
    unsafe fn new(gl: &glow::Context, size: [i32; 2], samples: i32) -> Res<Self> {
        unsafe {
            let msaa = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(msaa));
            let buffer = |format: u32, slot: u32| -> Res<glow::Renderbuffer> {
                let rb = gl.create_renderbuffer()?;
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rb));
                gl.renderbuffer_storage_multisample(
                    glow::RENDERBUFFER,
                    samples,
                    format,
                    size[0],
                    size[1],
                );
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, slot, glow::RENDERBUFFER, Some(rb));
                Ok(rb)
            };
            let color = buffer(glow::RGBA8, glow::COLOR_ATTACHMENT0)?;
            let depth = buffer(glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT)?;
            complete(gl)?;
            let resolved = color_target(gl, size, glow::RGBA8)?;
            let part = |by: i32| color_target(gl, size.map(|v| (v / by).max(1)), glow::RGBA8);
            Ok(Targets {
                size,
                msaa,
                color,
                depth,
                resolved,
                glow: [part(3)?, part(3)?, part(8)?, part(8)?],
            })
        }
    }

    unsafe fn delete(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_framebuffer(self.msaa);
            gl.delete_renderbuffer(self.color);
            gl.delete_renderbuffer(self.depth);
            self.resolved.delete(gl);
            for g in &self.glow {
                g.delete(gl);
            }
        }
    }
}

unsafe fn complete(gl: &glow::Context) -> Res<()> {
    match unsafe { gl.check_framebuffer_status(glow::FRAMEBUFFER) } {
        glow::FRAMEBUFFER_COMPLETE => Ok(()),
        s => Err(format!("incomplete framebuffer (0x{s:x})")),
    }
}

unsafe fn color_target(gl: &glow::Context, size: [i32; 2], format: u32) -> Res<Target> {
    unsafe {
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            format as i32,
            size[0],
            size[1],
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            PixelUnpackData::Slice(None),
        );
        for (k, v) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
        }
        let fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(tex),
            0,
        );
        complete(gl)?;
        Ok(Target { fbo, tex, size })
    }
}

unsafe fn shadow_target(gl: &glow::Context) -> Res<Target> {
    unsafe {
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::DEPTH_COMPONENT24 as i32,
            SHADOW_SIZE,
            SHADOW_SIZE,
            0,
            glow::DEPTH_COMPONENT,
            glow::UNSIGNED_INT,
            PixelUnpackData::Slice(None),
        );
        for (k, v) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE),
            (glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
        }
        let fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::DEPTH_ATTACHMENT,
            glow::TEXTURE_2D,
            Some(tex),
            0,
        );
        gl.draw_buffers(&[glow::NONE]);
        gl.read_buffer(glow::NONE);
        complete(gl)?;
        Ok(Target { fbo, tex, size: [SHADOW_SIZE; 2] })
    }
}

unsafe fn compile(gl: &glow::Context, name: &str, vert: &str, frag: &str) -> Res<glow::Program> {
    let version = ShaderVersion::get(gl);
    let precision = if version.is_embedded() {
        "precision highp float;\nprecision highp int;\nprecision highp sampler2DShadow;\n"
    } else {
        ""
    };
    unsafe {
        let program = gl.create_program()?;
        let mut shaders = Vec::new();
        for (kind, body) in [(glow::VERTEX_SHADER, vert), (glow::FRAGMENT_SHADER, frag)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(
                shader,
                &format!("{}\n{precision}{body}", version.version_declaration()),
            );
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(format!("{name} shader: {}", gl.get_shader_info_log(shader)));
            }
            gl.attach_shader(program, shader);
            shaders.push(shader);
        }
        for (i, attribute) in
            ["a_pos", "a_normal", "i_min", "i_size", "i_color", "i_meta"].iter().enumerate()
        {
            gl.bind_attrib_location(program, i as u32, attribute);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(format!("{name} program: {}", gl.get_program_info_log(program)));
        }
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        Ok(program)
    }
}

fn loc(gl: &glow::Context, p: glow::Program, name: &str) -> Option<glow::UniformLocation> {
    unsafe { gl.get_uniform_location(p, name) }
}

unsafe fn vec3(gl: &glow::Context, p: glow::Program, name: &str, v: Vec3) {
    unsafe { gl.uniform_3_f32(loc(gl, p, name).as_ref(), v.x, v.y, v.z) }
}

unsafe fn mat(gl: &glow::Context, p: glow::Program, name: &str, m: &Mat4) {
    unsafe { gl.uniform_matrix_4_f32_slice(loc(gl, p, name).as_ref(), false, &m.to_cols_array()) }
}

/// Orthographic view from the sun that just covers the city.
fn light_matrix(sun: Vec3) -> Mat4 {
    let r = SIDE * 0.74;
    let up = if sun.y.abs() > 0.95 { Vec3::X } else { Vec3::Y };
    Mat4::orthographic_rh_gl(-r, r, -r, r, 1.0, 300.0)
        * Mat4::look_at_rh(sun * 150.0 + Vec3::Y * 8.0, Vec3::Y * 8.0, up)
}

/// 36 × (position, normal) for the unit cube.
fn cube_vertices() -> Vec<f32> {
    let mut out = Vec::with_capacity(36 * 6);
    for axis in 0..3 {
        for face in [0.0f32, 1.0] {
            for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let mut p = [0.0; 3];
                p[axis] = face;
                p[(axis + 1) % 3] = u;
                p[(axis + 2) % 3] = v;
                let mut n = [0.0; 3];
                n[axis] = face * 2.0 - 1.0;
                out.extend(p);
                out.extend(n);
            }
        }
    }
    out
}
