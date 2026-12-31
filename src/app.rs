// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Hüseyin Kutsi Balcı and the Diskopolis contributors

//! The window: welcome screen, scan progress, and the city with its panels.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, Key, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use eframe::glow::{self, HasContext as _};
use glam::{Vec2, Vec3};

use crate::category::{self, Category};
use crate::history::{self, Changes, Past, Snapshot, State, What};
use crate::i18n::Lang;
use crate::layout;
use crate::os::{self, Guard};
use crate::render::{Renderer, View};
use crate::report::{self, Card};
use crate::scan::{self, Progress};
use crate::scene::{self, Camera, Hit, Hour, Look, Marks, Paint};
use crate::settings::Settings;
use crate::theme::{self, INK, Icon, LINE, MUTED, PANEL, RAISED, TEXT, YELLOW};
use crate::town::{BUDGET, Tab, Town};
use crate::tree::{Kind, NO_TIME, Tree};
use crate::{Args, shot};

/// How long the list of controls stays before it fades.
const HINT_SECONDS: f32 = 11.0;

pub fn this_year() -> i16 {
    jiff::ZonedDateTime::now().year()
}

/// A finished scan and what is known about earlier ones.
struct Scanned {
    tree: Tree,
    past: Vec<Past>,
    changes: Option<Changes>,
}

type ScanResult = std::io::Result<Option<Scanned>>;

/// Scan, compare with the previous time, and remember this one.
fn scan_and_compare(folder: &Path, progress: &Arc<Progress>, remember: bool) -> ScanResult {
    let Some(tree) = scan::scan(folder, progress)? else { return Ok(None) };
    let Some(dir) = history::default_dir() else {
        return Ok(Some(Scanned { tree, past: Vec::new(), changes: None }));
    };
    let past = history::list(&dir, folder);
    let changes =
        past.iter().find_map(|p| history::load(p).ok()).map(|old| Changes::between(&old, &tree));
    if remember && tree.node(Tree::ROOT).size > 0 {
        let now = jiff::Timestamp::now().as_second();
        // Not being able to remember is no reason to withhold the city.
        if let Err(e) = history::save(&dir, folder, &Snapshot::of(&tree, now)) {
            eprintln!("history: {e}");
        }
    }
    Ok(Some(Scanned { tree, past, changes }))
}

enum Screen {
    Welcome {
        places: Vec<os::Place>,
        error: Option<String>,
    },
    Scanning {
        folder: PathBuf,
        progress: Arc<Progress>,
        result: Receiver<ScanResult>,
        since: Instant,
    },
    City(Box<Town>),
}

struct Poster {
    image: image::RgbaImage,
    texture: egui::TextureHandle,
    names: bool,
}

pub struct App {
    lang: Lang,
    hour: Hour,
    look: Look,
    camera: Camera,
    goal: Camera,
    renderer: Arc<Mutex<Renderer>>,
    screen: Screen,
    poster: Option<Poster>,
    toast: Option<(String, Instant)>,
    start: Instant,
    /// Written back when the window closes.
    settings: Settings,
    help: bool,
    unattended: bool,
    shot: Option<shot::Shot>,
    /// Set when the city on the graphics card is out of date.
    stale: bool,
}

fn lock(r: &Mutex<Renderer>) -> MutexGuard<'_, Renderer> {
    r.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        args: Args,
        settings: Settings,
    ) -> Result<Self, String> {
        theme::install(&cc.egui_ctx);
        let gl = cc.gl.as_ref().ok_or("this computer offers no OpenGL")?;
        let lang = args.lang.or(settings.lang).unwrap_or_else(Lang::detect);
        let hour = args.hour.unwrap_or(settings.hour);
        let mut app = App {
            lang,
            hour,
            look: hour.look(),
            camera: Camera::OVERVIEW,
            goal: Camera::OVERVIEW,
            renderer: Arc::new(Mutex::new(Renderer::new(gl)?)),
            screen: Screen::Welcome { places: os::places(lang), error: None },
            poster: None,
            toast: None,
            start: Instant::now(),
            settings,
            help: false,
            unattended: args.shot.is_some(),
            shot: args.shot,
            stale: false,
        };
        if args.demo {
            app.show_town(Town::demo(lang));
        } else if let Some(folder) = args.folder {
            app.scan(folder, &cc.egui_ctx);
        }
        Ok(app)
    }

    fn scan(&mut self, folder: PathBuf, ctx: &egui::Context) {
        // `C:` alone means "current folder on C", which nobody wants.
        let folder = std::path::absolute(&folder).unwrap_or(folder);
        let progress = Arc::new(Progress::default());
        let (tx, result) = channel();
        let (dir, p, ctx) = (folder.clone(), progress.clone(), ctx.clone());
        let remember = self.shot.is_none();
        std::thread::spawn(move || {
            let _ = tx.send(scan_and_compare(&dir, &p, remember));
            ctx.request_repaint();
        });
        self.poster = None;
        self.screen = Screen::Scanning { folder, progress, result, since: Instant::now() };
    }

    fn show_town(&mut self, town: Town) {
        self.goal = Camera::OVERVIEW;
        self.camera = Camera { yaw: 0.2, pitch: 0.95, distance: 210.0, ..Camera::OVERVIEW };
        self.screen = Screen::City(Box::new(town));
        self.stale = true;
    }

    fn welcome(&mut self, error: Option<String>) {
        self.poster = None;
        self.screen = Screen::Welcome { places: os::places(self.lang), error };
    }

    fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    fn view(&self, town: &Town) -> View {
        let building = |h: Option<Hit>| match h {
            Some(Hit::Building(i)) => Some(i),
            _ => None,
        };
        View {
            camera: self.camera,
            look: self.look,
            time: self.start.elapsed().as_secs_f32(),
            grow: town.grow(),
            hovered: building(town.hovered),
            selected: town.selected.and_then(|n| town.shown_as(n)),
            category: town.category,
            sinking: town.sinking(),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let Some(gl) = frame.gl().cloned() else { return };

        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            let p = f.path();
            let folder = if p.is_dir() { Some(p) } else { p.parent() };
            if let Some(folder) = folder {
                self.scan(folder.to_owned(), &ctx);
                break;
            }
        }

        ctx.input(|i| {
            let v = i.viewport();
            if v.minimized != Some(true) {
                self.settings.maximized = v.maximized == Some(true);
                if let (false, Some(r)) = (self.settings.maximized, v.inner_rect) {
                    self.settings.window = Some([r.width(), r.height()]);
                }
            }
        });
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F1)) {
            self.help = !self.help;
        }

        self.poll_scan();
        self.poll_trash();
        if self.stale
            && let Screen::City(town) = &self.screen
        {
            lock(&self.renderer).set_city(&gl, &town.instances());
            self.stale = false;
        }
        if let Some(shot) = self.shot.take() {
            self.take_shot(shot, &gl, &ctx);
        }

        match &self.screen {
            Screen::Welcome { .. } => self.ui_welcome(ui),
            Screen::Scanning { .. } => self.ui_scanning(ui),
            Screen::City(_) => self.ui_city(ui, &gl),
        }
        self.ui_help(&ctx);
        self.ui_toast(&ctx);
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        if !self.unattended {
            self.settings.save();
        }
        if let Some(gl) = gl {
            lock(&self.renderer).destroy(gl);
        }
    }
}

// -------------------------------------------------------- background work

impl App {
    fn poll_scan(&mut self) {
        let Screen::Scanning { result, .. } = &self.screen else { return };
        match result.try_recv() {
            Err(TryRecvError::Empty) => {}
            Ok(Ok(Some(Scanned { tree, past, changes }))) => {
                if tree.node(Tree::ROOT).size == 0 {
                    let text = self.lang.pick(
                        "Bu klasör boş görünüyor: içinde yer kaplayan dosya yok.",
                        "This folder looks empty: nothing in it takes up space.",
                    );
                    return self.welcome(Some(text.into()));
                }
                self.show_town(Town::new(tree, past, changes));
            }
            Ok(Ok(None)) => self.welcome(None),
            Ok(Err(e)) => {
                let head = self.lang.pick("Klasör açılamadı", "Could not open the folder");
                self.welcome(Some(format!("{head}: {e}")));
            }
            Err(TryRecvError::Disconnected) => {
                let text = self.lang.pick("Tarama yarıda kaldı.", "The scan stopped early.");
                self.welcome(Some(text.into()));
            }
        }
    }

    fn poll_trash(&mut self) {
        let lang = self.lang;
        let Screen::City(town) = &mut self.screen else { return };
        if town.finish_demolition() {
            self.stale = true;
        }
        let Some(rx) = &town.trashing else { return };
        let outcome = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Vec::new(),
            Ok(o) => o,
        };
        town.trashing = None;
        let mut done = Vec::new();
        let mut failed = Vec::new();
        for (id, result) in outcome {
            match result {
                Ok(()) => done.push(id),
                Err(e) => failed.push((town.label(id, lang), e)),
            }
        }
        let size = lang.bytes(town.size_of(&done));
        let moved = match (done.as_slice(), lang) {
            ([], _) => String::new(),
            (_, Lang::Tr) if town.demo => {
                format!("{size} yıkıldı. Burası örnek şehir, gerçek dosyalara dokunulmadı.")
            }
            (_, Lang::En) if town.demo => {
                format!("{size} demolished. This is the demo city, no real files were touched.")
            }
            (&[id], Lang::Tr) => format!("{} çöp kutusuna taşındı", town.label(id, lang)),
            (&[id], Lang::En) => format!("{} moved to the recycle bin", town.label(id, lang)),
            (ids, Lang::Tr) => format!("{} öğe, {size}, çöp kutusuna taşındı", ids.len()),
            (ids, Lang::En) => format!("{} items, {size}, moved to the recycle bin", ids.len()),
        };
        let trouble = match (failed.as_slice(), lang) {
            ([], _) => String::new(),
            ([(name, e)], Lang::Tr) => format!("{name} taşınamadı: {e}"),
            ([(name, e)], Lang::En) => format!("Could not move {name}: {e}"),
            ([(name, e), rest @ ..], Lang::Tr) => {
                format!("{name} ve {} öğe daha taşınamadı: {e}", rest.len())
            }
            ([(name, e), rest @ ..], Lang::En) => {
                format!("Could not move {name} and {} more: {e}", rest.len())
            }
        };
        if !done.is_empty() {
            town.demolish(done);
            self.stale = true;
        }
        let gap = if moved.is_empty() || trouble.is_empty() { "" } else { "\n" };
        self.say(format!("{moved}{gap}{trouble}"));
    }

    fn take_shot(&mut self, shot: shot::Shot, gl: &Arc<glow::Context>, ctx: &egui::Context) {
        if shot.changes
            && let Screen::City(town) = &mut self.screen
            && town.tab != Tab::Changes
        {
            town.open_tab(Tab::Changes);
            lock(&self.renderer).set_city(gl, &town.instances());
        }
        let Screen::City(town) = &self.screen else {
            // Still scanning: try again next frame.
            if matches!(self.screen, Screen::Scanning { .. }) {
                self.shot = Some(shot);
                ctx.request_repaint_after(Duration::from_millis(50));
            } else {
                eprintln!("nothing to photograph");
                std::process::exit(1);
            }
            return;
        };
        let mut r = lock(&self.renderer);
        let changes = town.changes.as_ref();
        let done = shot.take(gl, &mut r, &town.tree, changes, &town.traffic, self.hour, self.lang);
        unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, None) };
        if let Err(e) = done {
            eprintln!("{e}");
            std::process::exit(1);
        }
        std::process::exit(0);
    }

    fn make_poster(&mut self, gl: &Arc<glow::Context>, ctx: &egui::Context, names: bool) {
        let Screen::City(town) = &self.screen else { return };
        let mut r = lock(&self.renderer);
        // The card always shows the whole disk, even while visiting a district.
        let whole = layout::plan(&town.tree, Tree::ROOT, BUDGET, &Default::default());
        r.set_city(gl, &scene::build(&town.tree, &whole, Paint::Types, &Marks::default()));
        let changes = town.changes.as_ref();
        let card = Card { tree: &town.tree, changes, lang: self.lang, names, year: this_year() };
        let hour = if self.hour == Hour::Day { Hour::Dusk } else { self.hour };
        let result = card.render(gl, &mut r, &shot::still(shot::CARD_CAMERA, hour, 3.0));
        drop(r);
        self.stale = true;
        match result {
            Ok(image) => {
                let size = [image.width() as usize, image.height() as usize];
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image);
                let texture = ctx.load_texture("card", pixels, egui::TextureOptions::LINEAR);
                self.poster = Some(Poster { image, texture, names });
            }
            Err(e) => self.say(e),
        }
        ctx.request_repaint();
    }
}

// ---------------------------------------------------------------- welcome

impl App {
    fn ui_welcome(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        let mut go: Option<PathBuf> = None;
        let mut show_demo = false;
        let mut flip = false;
        let mut help = false;
        let ctx = ui.ctx().clone();

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(INK)).show(ui, |ui| {
            let full = ui.max_rect();
            paint_skyline(ui, full, self.start.elapsed().as_secs_f32(), None);

            let corner = Rect::from_min_size(full.right_top() + vec2(-116.0, 20.0), vec2(96.0, 34.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(corner), |ui| {
                ui.horizontal(|ui| {
                    let other = egui::Button::new(lang.pick("EN", "TR"));
                    flip = ui.add_sized(vec2(50.0, 34.0), other).clicked();
                    let tip = lang.pick("Yardım (F1)", "Help (F1)");
                    help = theme::icon_button(ui, Icon::Help, false, tip).clicked();
                });
            });

            let Screen::Welcome { places, error } = &self.screen else { return };
            let column = Rect::from_min_size(
                pos2(full.left() + (full.width() * 0.09).max(32.0), full.top() + (full.height() * 0.13).max(28.0)),
                vec2(470.0, full.height()),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
                ui.label(
                    RichText::new(lang.pick("DİSKOPOLİS", "DISKOPOLIS")).font(theme::sign_font(76.0)),
                );
                ui.label(
                    RichText::new(lang.pick(
                        "Klasörlerin mahalle, dosyaların bina olduğu bir şehir. En yüksek kule, diskini en çok dolduran dosya.",
                        "A city where folders are districts and files are buildings. The tallest tower is the file that fills your disk the most.",
                    ))
                    .size(17.0)
                    .color(MUTED),
                );
                ui.add_space(16.0);
                if let Some(e) = error {
                    ui.label(RichText::new(e).color(theme::DANGER));
                    ui.add_space(8.0);
                }
                if theme::primary(ui, lang.pick("Klasör seç", "Choose a folder"), 220.0).clicked() {
                    go = rfd::FileDialog::new().pick_folder();
                }
                ui.add_space(10.0);
                let room = (full.bottom() - ui.cursor().top() - 60.0).max(100.0);
                egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
                    for p in places {
                        if place_row(ui, p, lang).clicked() {
                            go = Some(p.path.clone());
                        }
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    show_demo = ui
                        .button(lang.pick("Örnek şehri gez", "Visit the demo city"))
                        .clicked();
                    ui.label(
                        RichText::new(lang.pick(
                            "Klasörü pencereye de bırakabilirsin.",
                            "You can also drop a folder here.",
                        ))
                        .size(13.0)
                        .color(MUTED),
                    );
                });
            });
        });
        ctx.request_repaint_after(Duration::from_millis(33));

        self.help |= help;
        if flip {
            self.lang = if lang == Lang::Tr { Lang::En } else { Lang::Tr };
            self.settings.lang = Some(self.lang);
            self.welcome(None);
        }
        if show_demo {
            self.show_town(Town::demo(self.lang));
        }
        if let Some(p) = go {
            self.scan(p, &ctx);
        }
    }

    fn ui_scanning(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        let Screen::Scanning { folder, progress, since, .. } = &self.screen else { return };
        let files = progress.files.load(Relaxed);
        let bytes = progress.bytes.load(Relaxed);
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(INK)).show(ui, |ui| {
            let full = ui.max_rect();
            paint_skyline(ui, full, since.elapsed().as_secs_f32(), Some(files));
            let c = pos2(full.center().x, full.top() + full.height() * 0.24);
            let p = ui.painter();
            let folder = theme::fit(
                ui,
                &folder.display().to_string(),
                &theme::body(16.0),
                full.width() - 80.0,
            );
            p.text(c, Align2::CENTER_CENTER, folder, theme::body(16.0), MUTED);
            p.text(
                c + vec2(0.0, 56.0),
                Align2::CENTER_CENTER,
                lang.bytes(bytes),
                theme::sign_font(72.0),
                TEXT,
            );
            let line = match lang {
                Lang::Tr => format!("{} dosya sayıldı", lang.count(files)),
                Lang::En => format!("{} files counted", lang.count(files)),
            };
            p.text(c + vec2(0.0, 108.0), Align2::CENTER_CENTER, line, theme::bold(18.0), YELLOW);
            let at = Rect::from_center_size(c + vec2(0.0, 156.0), vec2(120.0, 34.0));
            if ui.put(at, egui::Button::new(lang.pick("Vazgeç", "Cancel"))).clicked() {
                progress.cancel.store(true, Relaxed);
            }
        });
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
}

/// A row of silhouettes along the bottom. While scanning, more windows light
/// up as more files are found.
fn paint_skyline(ui: &Ui, full: Rect, time: f32, files: Option<u64>) {
    let p = ui.painter();
    theme::gradient(
        p,
        Rect::from_min_max(pos2(full.left(), full.center().y), full.max),
        INK,
        Color32::from_rgb(22, 44, 70),
    );
    let lit = match files {
        None => 0.42,
        Some(n) => ((n as f32 + 1.0).ln() / 14.0).clamp(0.03, 0.7),
    };
    for layer in 0..2u32 {
        let near = layer == 1;
        let mut x = full.left() - 10.0;
        let mut i = layer * 1000;
        while x < full.right() {
            let r = layout::hash(i);
            let f = |s: u32| ((r >> s) & 0xff) as f32 / 255.0;
            let w = 34.0 + f(0) * 52.0;
            let tall = if near { 0.10 + 0.24 * f(8) * f(16) } else { 0.18 + 0.34 * f(8) * f(16) };
            // Stay low behind the text on the left.
            let tall = if x < full.left() + full.width() * 0.45 { tall * 0.62 } else { tall };
            let rise = 1.0 - (1.0 - (time * 0.9 - f(24) * 0.5).clamp(0.0, 1.0)).powi(3);
            let h = full.height() * tall * rise;
            let b = Rect::from_min_max(pos2(x, full.bottom() - h), pos2(x + w, full.bottom()));
            let wall =
                if near { Color32::from_rgb(9, 14, 23) } else { Color32::from_rgb(17, 29, 46) };
            p.rect_filled(b, 0.0, wall);
            let cat = Category::from_index((r >> 40) as usize % (category::COUNT - 1));
            let neon = theme::category_color(cat);
            if near {
                p.rect_filled(
                    Rect::from_min_size(b.min, vec2(w, 2.0)),
                    0.0,
                    neon.gamma_multiply(0.85),
                );
            }
            let (cols, rows) = ((w / 9.0) as u32, (h / 13.0) as u32);
            for c in 0..cols {
                for row in 0..rows {
                    let q = layout::hash(i * 7919 + c * 131 + row * 17);
                    let on = ((q & 0xffff) as f32 / 65_535.0) < lit * if near { 1.0 } else { 0.6 };
                    if on && row > 0 {
                        let at = b.min + vec2(5.0 + c as f32 * 9.0, 2.0 + row as f32 * 13.0);
                        let glow =
                            if q >> 60 < 3 { neon } else { Color32::from_rgb(255, 205, 130) };
                        let a = if near { 0.8 } else { 0.35 };
                        p.rect_filled(
                            Rect::from_min_size(at, vec2(4.0, 6.0)),
                            0.0,
                            glow.gamma_multiply(a),
                        );
                    }
                }
            }
            x += w + 3.0;
            i += 1;
        }
    }
}

fn place_row(ui: &mut Ui, place: &os::Place, lang: Lang) -> egui::Response {
    let (rect, r) =
        ui.allocate_exact_size(vec2(ui.available_width().min(440.0), 44.0), Sense::click());
    let w = ui.visuals().widgets.style(&r);
    let p = ui.painter();
    p.rect(rect, 4.0, w.bg_fill, w.bg_stroke, StrokeKind::Inside);
    let left = rect.left() + 14.0;
    if let Some((free, total)) = place.space {
        let used = total.saturating_sub(free);
        let share = used as f32 / total as f32;
        p.text(
            pos2(left, rect.top() + 15.0),
            Align2::LEFT_CENTER,
            &place.label,
            theme::bold(15.0),
            TEXT,
        );
        let text = match lang {
            Lang::Tr => format!("{} dolu, {} boş", lang.bytes(used), lang.bytes(free)),
            Lang::En => format!("{} used, {} free", lang.bytes(used), lang.bytes(free)),
        };
        p.text(
            pos2(rect.right() - 14.0, rect.top() + 15.0),
            Align2::RIGHT_CENTER,
            text,
            theme::body(13.0),
            MUTED,
        );
        let bar =
            Rect::from_min_size(pos2(left, rect.bottom() - 13.0), vec2(rect.width() - 28.0, 4.0));
        p.rect_filled(bar, 2.0, LINE);
        let fill = if share > 0.9 { theme::DANGER } else { YELLOW };
        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * share, 4.0)), 2.0, fill);
    } else {
        p.text(
            pos2(left, rect.center().y),
            Align2::LEFT_CENTER,
            &place.label,
            theme::bold(15.0),
            TEXT,
        );
        let path = theme::fit(
            ui,
            &place.path.display().to_string(),
            &theme::body(13.0),
            rect.width() * 0.5,
        );
        p.text(
            pos2(rect.right() - 14.0, rect.center().y),
            Align2::RIGHT_CENTER,
            path,
            theme::body(13.0),
            MUTED,
        );
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ------------------------------------------------------------------- city

/// What the user asked for this frame; carried out after drawing.
#[derive(Default)]
struct Wishes {
    enter: Option<u32>,
    look_at: Option<u32>,
    reveal: Option<PathBuf>,
    ask_trash: Option<Vec<u32>>,
    trash: Option<Vec<u32>>,
    compare_with: Option<Past>,
    forget: bool,
    rescan: bool,
    /// Colours changed, but not the plan.
    repaint: bool,
    poster: Option<bool>,
    save_poster: bool,
    close_poster: bool,
    welcome: bool,
}

impl App {
    fn ui_city(&mut self, ui: &mut Ui, gl: &Arc<glow::Context>) {
        let ctx = ui.ctx().clone();
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let mut wish = Wishes::default();

        self.camera.approach(&self.goal, dt);
        self.look.approach(&self.hour.look(), dt);

        egui::Panel::left("sidebar")
            .resizable(false)
            .exact_size(292.0)
            .frame(egui::Frame::NONE.fill(PANEL).inner_margin(egui::Margin::same(16)))
            .show(ui, |ui| self.ui_sidebar(ui, &mut wish));

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(INK)).show(ui, |ui| {
            let (rect, r) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
            self.steer(ui, rect, &r, &mut wish);
            self.paint_city(ui, rect, gl);
            self.paint_signs(ui, rect);
            self.ui_top_bar(ui, rect, &mut wish);
            self.ui_details(ui, rect, &mut wish);
            self.ui_hint(ui, rect);
            self.ui_tooltip(ui, &r);
        });
        self.ui_confirm(&ctx, &mut wish);
        self.ui_poster(&ctx, &mut wish);
        // A clicked button keeps the keyboard focus, which would switch off the
        // shortcuts. Only the search box may hold on to it.
        if ctx.input(|i| i.pointer.any_released()) {
            let search = egui::Id::unique("search");
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused().filter(|&id| id != search) {
                    m.surrender_focus(id);
                }
            });
        }
        self.fulfil(wish, gl, &ctx);

        // Only keep redrawing while something moves.
        let Screen::City(town) = &self.screen else { return };
        let moving = !self.camera.is_near(&self.goal)
            || !self.look.is_near(&self.hour.look())
            || town.grow() < 1.0
            || town.sinking().is_some();
        if moving || self.stale {
            ctx.request_repaint();
        } else if self.settings.traffic && ctx.input(|i| i.focused) {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if town.trashing.is_some() || town.built.elapsed().as_secs_f32() < HINT_SECONDS + 2.0
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn fulfil(&mut self, wish: Wishes, gl: &Arc<glow::Context>, ctx: &egui::Context) {
        let lang = self.lang;
        if wish.welcome {
            return self.welcome(None);
        }
        if wish.close_poster {
            self.poster = None;
        }
        if let Some(names) = wish.poster {
            self.make_poster(gl, ctx, names);
        }
        if wish.save_poster
            && let Some(poster) = &self.poster
        {
            let name = format!("{}-{}.png", lang.pick("disk-karnesi", "disk-report"), this_year());
            let file =
                rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(name).save_file();
            if let Some(file) = file {
                match poster.image.save_with_format(&file, image::ImageFormat::Png) {
                    Ok(()) => self.say(lang.pick("Karne kaydedildi", "Report saved")),
                    Err(e) => {
                        self.say(format!("{}: {e}", lang.pick("Kaydedilemedi", "Could not save")))
                    }
                }
            }
        }
        if let Some(path) = wish.reveal
            && let Err(e) = os::reveal(&path)
        {
            self.say(format!(
                "{}: {e}",
                lang.pick("Klasör açılamadı", "Could not open the folder")
            ));
        }
        let Screen::City(town) = &mut self.screen else { return };
        self.stale |= wish.repaint;
        if wish.ask_trash.is_some() {
            town.confirm = wish.ask_trash;
        }
        if let Some(ids) = wish.trash {
            town.confirm = None;
            let demo = town.demo;
            let paths: Vec<(u32, PathBuf)> =
                ids.into_iter().map(|id| (id, town.tree.path(id))).collect();
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                // The demo city has no files behind it.
                let bin = |p: &Path| if demo { Ok(()) } else { os::trash(p) };
                let _ = tx.send(paths.into_iter().map(|(id, p)| (id, bin(&p))).collect());
                ctx.request_repaint();
            });
            town.trashing = Some(rx);
        }
        if wish.forget
            && let Some(dir) = history::default_dir()
        {
            if !town.demo {
                history::forget(&dir, &town.tree.root);
            }
            town.past.clear();
            town.changes = None;
            town.enter(town.city.root);
            self.stale = true;
        }
        if let Some(past) = wish.compare_with {
            match history::load(&past) {
                Ok(old) => {
                    town.changes = Some(Changes::between(&old, &town.tree));
                    town.enter(town.city.root);
                    self.stale = true;
                }
                Err(e) => {
                    let head = lang.pick("O tarama okunamadı", "Could not read that scan");
                    return self.say(format!("{head}: {e}"));
                }
            }
        }
        if wish.rescan {
            let root = town.tree.root.clone();
            return self.scan(root, ctx);
        }
        if let Some(id) = wish.enter
            && town.tree.children(id).next().is_some()
        {
            town.enter(id);
            self.stale = true;
            self.goal = Camera { yaw: self.goal.yaw, ..Camera::OVERVIEW };
            self.camera = Camera { distance: 60.0, pitch: 0.8, ..self.goal };
        }
        if let Some(id) = wish.look_at {
            if !town.in_town(id) {
                town.enter(Tree::ROOT);
                self.stale = true;
            }
            town.selected = Some(id);
            if let Some(d) = town.city.districts.iter().find(|d| d.node == id && d.depth > 0) {
                let (x, z) = d.plot.center();
                self.goal.target = Vec3::new(x, 2.0, z);
                self.goal.distance = (d.plot.width().max(d.plot.depth()) * 2.0).clamp(12.0, 140.0);
                self.goal.pitch = 0.62;
                self.goal.clamp();
            } else if let Some(b) = town.shown_as(id).map(|i| &town.city.buildings[i]) {
                let (x, z) = b.plot.center();
                let size = b.height.max(b.plot.width()).max(b.plot.depth());
                self.goal.target = Vec3::new(x, b.base + b.height * 0.5, z);
                self.goal.distance = (size * 3.4).clamp(9.0, 120.0);
                // Walk around until nothing stands in the way, then look
                // down more steeply.
                let roof = Vec3::new(x, b.base + b.height + 0.3, z);
                let yaw = self.goal.yaw;
                let view = [0.42, 0.7, 1.0, 1.35].iter().find_map(|&pitch| {
                    (0..16).find_map(|i: i32| {
                        let turn = (i + 1) / 2 * if i % 2 == 0 { 1 } else { -1 };
                        let mut c = self.goal;
                        (c.pitch, c.yaw) = (pitch, yaw + turn as f32 * 0.39);
                        c.clamp();
                        (!scene::blocked(&town.city, c.eye(), roof)).then_some(c)
                    })
                });
                self.goal = view.unwrap_or(self.goal);
                self.goal.clamp();
            }
        }
    }

    /// Mouse and keyboard.
    fn steer(&mut self, ui: &Ui, rect: Rect, r: &egui::Response, wish: &mut Wishes) {
        let ctx = ui.ctx();
        let modal = self.poster.is_some() || self.help;
        let Screen::City(town) = &mut self.screen else { return };
        if modal || town.confirm.is_some() {
            town.hovered = None;
            return;
        }
        let goal = &mut self.goal;
        let per_point = goal.distance / rect.height().max(1.0) * 0.8;
        if r.dragged_by(egui::PointerButton::Primary) {
            goal.yaw -= r.drag_delta().x * 0.0055;
            goal.pitch += r.drag_delta().y * 0.0045;
        } else if r.dragged_by(egui::PointerButton::Secondary)
            || r.dragged_by(egui::PointerButton::Middle)
        {
            let d = r.drag_delta() * per_point;
            goal.pan(-d.x, d.y / goal.pitch.sin().max(0.35));
        }

        // Under the pointer.
        town.hovered = None;
        let vp = self.camera.view_proj(rect.aspect_ratio());
        let mut ground = None;
        if let Some(p) = r.hover_pos().filter(|_| !r.dragged()) {
            let ndc = Vec2::new(
                (p.x - rect.center().x) / (rect.width() / 2.0),
                -(p.y - rect.center().y) / (rect.height() / 2.0),
            );
            let (from, dir) = scene::ray(&vp, ndc);
            town.hovered = scene::pick(&town.city, from, dir);
            if dir.y < -0.02 {
                ground = Some(from + dir * (-from.y / dir.y));
            }
        }
        if r.contains_pointer() {
            let (scroll, pinch) = ctx.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let factor = (-scroll * 0.0017).exp() / pinch;
            if (factor - 1.0).abs() > 1e-4 {
                let before = goal.distance;
                goal.distance *= factor;
                // Zoom towards the spot under the pointer.
                if let Some(g) = ground.filter(|g| g.length() < layout::SIDE && factor < 1.0) {
                    let pull = 1.0 - goal.distance / before;
                    goal.target += (g.with_y(goal.target.y) - goal.target) * pull;
                    goal.target.y *= 1.0 - pull * 0.5;
                }
            }
        }

        if r.clicked() {
            town.selected = match town.hovered {
                // The outermost pavement is the folder we are already in.
                Some(Hit::District(0)) | None => None,
                Some(h) => town.node_of(h),
            };
        }
        if r.double_clicked()
            && let Some(id) = town.hovered.and_then(|h| town.node_of(h))
        {
            match town.tree.node(id).kind {
                Kind::Dir if id != town.city.root => wish.enter = Some(id),
                Kind::File => wish.look_at = Some(id),
                _ => {}
            }
        }

        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique("search")));
        }
        if !ctx.egui_wants_keyboard_input() && !ctx.input(|i| i.modifiers.command) {
            let dt = ctx.input(|i| i.stable_dt).min(0.1);
            let held = |k: &[Key]| f32::from(ctx.input(|i| k.iter().any(|&k| i.key_down(k))) as u8);
            let step = goal.distance * dt * 0.9;
            let x = held(&[Key::D, Key::ArrowRight]) - held(&[Key::A, Key::ArrowLeft]);
            let y = held(&[Key::W, Key::ArrowUp]) - held(&[Key::S, Key::ArrowDown]);
            let turn = held(&[Key::E]) - held(&[Key::Q]);
            let zoom = held(&[Key::Minus]) - held(&[Key::Plus, Key::Equals]);
            if x != 0.0 || y != 0.0 {
                goal.pan(x * step, y * step);
            }
            goal.yaw += turn * dt * 1.4;
            goal.distance *= (zoom * dt * 1.6).exp();
            let pressed = |k| ctx.input(|i| i.key_pressed(k));
            if pressed(Key::Home) {
                *goal = Camera::OVERVIEW;
            }
            if pressed(Key::N) {
                self.hour = self.hour.next();
                self.settings.hour = self.hour;
            }
            if pressed(Key::T) {
                self.settings.traffic = !self.settings.traffic;
            }
            if pressed(Key::F5) && !town.demo {
                wish.rescan = true;
            }
            if pressed(Key::Escape) {
                town.selected = None;
                town.category = None;
                if !town.search.is_empty() {
                    town.search.clear();
                    town.run_search();
                    wish.repaint = true;
                }
            }
            if pressed(Key::Backspace) && town.city.root != Tree::ROOT {
                wish.enter = Some(town.tree.node(town.city.root).parent);
            }
            if let Some(id) = town.selected {
                if pressed(Key::Enter) && town.tree.node(id).kind == Kind::Dir {
                    wish.enter = Some(id);
                }
                if pressed(Key::Delete) && can_trash(town, id) {
                    wish.ask_trash = Some(vec![id]);
                }
                if pressed(Key::X) && can_trash(town, id) {
                    town.toggle_doomed(id);
                    wish.repaint = true;
                }
            }
        }
        goal.clamp();
    }

    fn paint_city(&self, ui: &Ui, rect: Rect, gl: &Arc<glow::Context>) {
        let Screen::City(town) = &self.screen else { return };
        let view = self.view(town);
        let mut cars = Vec::new();
        if self.settings.traffic && view.grow >= 1.0 {
            town.traffic.at(view.time, &mut cars);
        }
        lock(&self.renderer).set_cars(gl, &cars);
        let renderer = self.renderer.clone();
        let paint = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let window = unsafe { gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING) };
            let v = info.viewport_in_pixels();
            let area = [v.left_px, v.from_bottom_px, v.width_px, v.height_px];
            if let Err(e) = lock(&renderer).paint(gl, window, area, &view) {
                eprintln!("render: {e}");
                unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, window) };
            }
        });
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(paint) });
    }

    /// Name plates above the larger districts.
    fn paint_signs(&self, ui: &Ui, rect: Rect) {
        let Screen::City(town) = &self.screen else { return };
        if town.grow() < 0.75 {
            return;
        }
        let vp = self.camera.view_proj(rect.aspect_ratio());
        let eye = self.camera.eye();
        let p = ui.painter().with_clip_rect(rect);
        let mut signs: Vec<(f32, Pos2, usize)> = Vec::new();
        for (i, d) in town.city.districts.iter().enumerate().skip(1) {
            let (x, z) = d.plot.center();
            let top = Vec3::new(x, town.skyline[i] + 0.8, z);
            let clip = vp * top.extend(1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            if ndc.x.abs() > 1.0 || ndc.y.abs() > 1.05 {
                continue;
            }
            // How large the district looks from here.
            let apparent = d.plot.width().max(d.plot.depth()) / eye.distance(top);
            // From afar only the main districts get a sign.
            let importance = apparent * if d.depth == 1 { 1.0 } else { 0.30 };
            if importance > 0.065 {
                let at = pos2(
                    rect.center().x + ndc.x * rect.width() / 2.0,
                    rect.center().y - ndc.y * rect.height() / 2.0,
                );
                signs.push((importance, at, i));
            }
        }
        signs.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Keep clear of the bar at the top.
        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 58.0));
        let mut taken: Vec<Rect> = vec![bar];
        for (importance, at, i) in signs.into_iter().take(32) {
            let d = &town.city.districts[i];
            let (x, z) = d.plot.center();
            if scene::blocked(&town.city, eye, Vec3::new(x, town.skyline[i] + 0.8, z)) {
                continue;
            }
            let size = (12.0 + importance * 26.0).clamp(13.0, 20.0);
            let name = theme::fit(ui, &town.tree.name(d.node), &theme::sign_font(size), 180.0);
            let plate = theme::plate_rect(&p, at - vec2(0.0, 26.0), &name, size);
            if !rect.contains_rect(plate) {
                continue;
            }
            if taken.iter().any(|t| t.intersects(plate.expand(9.0))) || taken.len() > 14 {
                continue;
            }
            p.line_segment(
                [plate.center_bottom(), at],
                Stroke::new(1.5, Color32::from_white_alpha(150)),
            );
            let chosen = town.selected == Some(d.node);
            let fill = match d.depth {
                _ if chosen => Color32::from_rgb(178, 118, 0),
                1 => theme::SIGN,
                _ => Color32::from_rgb(40, 58, 84),
            };
            theme::plate(&p, plate, &name, size, fill);
            taken.push(plate);
        }
    }

    fn ui_sidebar(&mut self, ui: &mut Ui, wish: &mut Wishes) {
        let lang = self.lang;
        let Screen::City(town) = &mut self.screen else { return };
        let root = town.tree.node(town.city.root);
        let (total, files) = (root.size, root.files);

        ui.label(
            RichText::new(lang.pick("DİSKOPOLİS", "DISKOPOLIS"))
                .font(theme::sign_font(20.0))
                .color(MUTED),
        );
        ui.label(
            RichText::new(lang.bytes(total)).font(theme::sign_font(46.0)).line_height(Some(44.0)),
        );
        let line = match lang {
            Lang::Tr => format!("{} dosya", lang.count(files.into())),
            Lang::En => format!("{} files", lang.count(files.into())),
        };
        ui.label(RichText::new(line).color(MUTED));
        if town.tree.stats.denied > 0 {
            let text = match lang {
                Lang::Tr => format!("{} klasör okunamadı", lang.count(town.tree.stats.denied)),
                Lang::En => format!("{} folders not readable", lang.count(town.tree.stats.denied)),
            };
            ui.label(RichText::new(text).size(13.0).color(MUTED)).on_hover_text(lang.pick(
                "Bu klasörler için izin yok. Boyutları şehirde görünmez.",
                "No permission for these folders. Their size is missing from the city.",
            ));
        }
        ui.add_space(6.0);

        let hint = lang.pick("Ara: ödev, .mp4, >500mb", "Search: report, .mp4, >500mb");
        let search = egui::TextEdit::singleline(&mut town.search)
            .id(egui::Id::unique("search"))
            .hint_text(RichText::new(hint).color(MUTED))
            .margin(egui::Margin::symmetric(10, 7))
            .desired_width(260.0);
        let search = ui.add(search).on_hover_text("Ctrl+F");
        if search.changed() {
            town.run_search();
            wish.repaint = true;
        }
        if search.lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter))
            && let Some(&first) = town.hits.first()
        {
            wish.look_at = Some(first);
        }
        let searching = !town.search.trim().is_empty();
        ui.add_space(4.0);
        if !searching {
            let tabs = [
                (Tab::Types, lang.pick("Türler", "Types")),
                (Tab::Changes, lang.pick("Ne büyüdü?", "What grew?")),
            ];
            if let Some(tab) = segments(ui, &tabs, town.tab) {
                town.open_tab(tab);
                wish.repaint = true;
            }
            ui.add_space(4.0);
        }

        // Buttons live at the bottom; the lists take what is left.
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.allocate_ui_with_layout(
                vec2(260.0, 34.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let half = vec2(126.0, 34.0);
                    let other = egui::Button::new(lang.pick("Başka klasör", "Other folder"));
                    wish.welcome = ui.add_sized(half, other).clicked();
                    let again = egui::Button::new(lang.pick("Yeniden tara", "Scan again"));
                    let r = ui.add_enabled_ui(!town.demo, |ui| ui.add_sized(half, again)).inner;
                    wish.rescan |= r.on_hover_text("F5").clicked();
                },
            );
            if theme::primary(ui, lang.pick("Disk karnesi", "Disk report"), 260.0).clicked() {
                wish.poster = Some(false);
            }
            if !town.doomed.is_empty() {
                demolition_box(ui, town, lang, wish);
            }
            ui.add_space(6.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if searching {
                        list_hits(ui, town, lang, wish);
                    } else if town.tab == Tab::Changes {
                        list_changes(ui, town, lang, wish);
                    } else {
                        list_types(ui, town, lang, wish);
                    }
                });
            });
        });
    }

    fn ui_top_bar(&mut self, ui: &mut Ui, rect: Rect, wish: &mut Wishes) {
        let lang = self.lang;
        let Screen::City(town) = &self.screen else { return };
        let bar = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(rect.width() - 24.0, 36.0));
        let mut hour = self.hour;
        let mut home = false;
        let mut help = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                help = theme::icon_button(
                    ui,
                    Icon::Help,
                    false,
                    lang.pick("Yardım (F1)", "Help (F1)"),
                )
                .clicked();
                ui.add_space(6.0);
                for h in Hour::ALL.into_iter().rev() {
                    let (icon, tip) = match h {
                        Hour::Night => (Icon::Moon, lang.pick("Gece (N)", "Night (N)")),
                        Hour::Dusk => (Icon::Sunset, lang.pick("Akşamüstü (N)", "Dusk (N)")),
                        Hour::Day => (Icon::Sun, lang.pick("Gündüz (N)", "Day (N)")),
                    };
                    if theme::icon_button(ui, icon, hour == h, tip).clicked() {
                        hour = h;
                    }
                }
                ui.add_space(6.0);
                home = theme::icon_button(
                    ui,
                    Icon::Home,
                    false,
                    lang.pick("Kuşbakışı (Home)", "Overview (Home)"),
                )
                .clicked();
                let trail = town.tree.ancestry(town.city.root);
                if trail.len() > 1
                    && theme::icon_button(
                        ui,
                        Icon::Up,
                        false,
                        lang.pick("Üst klasör (Backspace)", "Parent folder (Backspace)"),
                    )
                    .clicked()
                {
                    wish.enter = Some(trail[trail.len() - 2]);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    // The last few folders are enough to know where you are.
                    let skip = trail.len().saturating_sub(4);
                    for (i, &id) in trail.iter().enumerate().skip(skip) {
                        let last = i + 1 == trail.len();
                        let name =
                            theme::fit(ui, &town.tree.name(id), &theme::sign_font(18.0), 190.0);
                        let size = theme::plate_rect(ui.painter(), Pos2::ZERO, &name, 18.0).size();
                        let (r, resp) = ui.allocate_exact_size(size, Sense::click());
                        let fill = if last { theme::SIGN } else { RAISED };
                        theme::plate(ui.painter(), r, &name, 18.0, fill);
                        if !last && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            wish.enter = Some(id);
                        }
                    }
                });
            });
        });
        if hour != self.hour {
            self.hour = hour;
            self.settings.hour = hour;
        }
        self.help |= help;
        if home {
            self.goal = Camera::OVERVIEW;
        }
    }

    fn ui_details(&mut self, ui: &mut Ui, rect: Rect, wish: &mut Wishes) {
        let lang = self.lang;
        let Screen::City(town) = &mut self.screen else { return };
        let Some(id) = town.selected else { return };
        let n = town.tree.node(id);
        const W: f32 = 320.0;
        let mut close = false;
        let mut toggle = false;
        egui::Area::new(egui::Id::unique("details"))
            .fixed_pos(rect.right_bottom() - vec2(16.0, 16.0))
            .pivot(Align2::RIGHT_BOTTOM)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(6)
                    .inner_margin(16)
                    .show(ui, |ui| {
                        ui.set_width(W);
                        ui.spacing_mut().item_spacing.y = 5.0;
                        ui.add(egui::Label::new(RichText::new(town.label(id, lang)).font(theme::bold(17.0))).wrap());
                        ui.label(RichText::new(lang.bytes(n.size)).font(theme::sign_font(34.0)).color(YELLOW).line_height(Some(34.0)));
                        let root = town.tree.node(town.city.root).size;
                        let of = match lang {
                            Lang::Tr if n.size.saturating_mul(100) < root => "bu şehrin %1'inden azı".into(),
                            Lang::Tr => format!("bu şehrin {} kadarı", lang.percent(n.size, root)),
                            Lang::En => format!("{} of this city", lang.percent(n.size, root)),
                        };
                        ui.label(RichText::new(of).color(MUTED));
                        ui.add_space(4.0);
                        egui::Grid::new("facts").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                            let mut row = |k: &str, v: String| {
                                ui.label(RichText::new(k).color(MUTED));
                                ui.add(egui::Label::new(v).wrap());
                                ui.end_row();
                            };
                            let what = match n.kind {
                                Kind::Dir if n.cat == Category::Other => lang.pick("Klasör", "Folder").into(),
                                Kind::Dir => match lang {
                                    Lang::Tr => format!("Klasör, çoğu {}", n.cat.label(lang).to_lowercase()),
                                    Lang::En => format!("Folder, mostly {}", n.cat.label(lang).to_lowercase()),
                                },
                                _ => n.cat.label(lang).to_owned(),
                            };
                            row(lang.pick("Tür", "Type"), what);
                            if n.kind != Kind::File {
                                row(lang.pick("Dosya", "Files"), lang.count(n.files.into()));
                            }
                            if n.modified != NO_TIME {
                                row(lang.pick("Değişiklik", "Changed"), lang.date(n.modified));
                            }
                            if n.accessed != NO_TIME {
                                row(lang.pick("Son açılma", "Last opened"), lang.date(n.accessed));
                            }
                            if let Some(c) = &town.changes {
                                let delta = lang.signed(c.delta(id));
                                let since = lang.pick("Fark", "Since then");
                                match c.state(id) {
                                    State::Same => {}
                                    State::New => row(since, format!("{delta} ({})", lang.pick("yeni", "new"))),
                                    _ => row(since, delta),
                                }
                            }
                        });
                        if n.kind != Kind::Rest {
                            let parent = town.tree.path(id);
                            let parent = parent.parent().unwrap_or(Path::new("")).display().to_string();
                            ui.add(egui::Label::new(RichText::new(parent).size(13.0).color(MUTED)).wrap());
                        }
                        ui.add_space(6.0);
                        let ok = can_trash(town, id);
                        let listed = town.doomed.contains(&id);
                        let mut buttons = Vec::new();
                        if n.kind == Kind::Dir {
                            buttons.push((Act::Enter, true, lang.pick("Mahalleye gir", "Enter")));
                        }
                        if !town.demo {
                            buttons.push((Act::Reveal, true, lang.pick("Klasörde göster", "Show in folder")));
                        }
                        if n.kind != Kind::Rest {
                            let free = ok && (listed || !town.is_doomed(id));
                            let text = if listed {
                                lang.pick("Listeden çıkar", "Take off list")
                            } else {
                                lang.pick("Yıkıma işaretle", "Mark for demolition")
                            };
                            buttons.push((Act::Mark, free, text));
                            buttons.push((Act::Bin, ok, lang.pick("Çöpe taşı", "Move to bin")));
                        }
                        // Two a row; a last single one gets the whole width.
                        for row in buttons.chunks(2) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.spacing_mut().button_padding.x = 4.0;
                                let width = (W - 8.0 * (row.len() - 1) as f32) / row.len() as f32;
                                for &(act, enabled, text) in row {
                                    let button = egui::Button::new(text);
                                    let r = ui.add_enabled_ui(enabled, |ui| ui.add_sized(vec2(width, 32.0), button)).inner;
                                    let r = match act {
                                        Act::Mark => r.on_hover_text(lang.pick("Yıkım listesi (X)", "Demolition list (X)")),
                                        Act::Bin => r.on_hover_text("Del").on_disabled_hover_text(lang.pick(
                                            "Sistem, program ya da ana klasör: buradan taşınmaz. Programları kendi kaldırma ekranından sil.",
                                            "System, program or main folder: not from here. Uninstall programs the regular way.",
                                        )),
                                        _ => r,
                                    };
                                    if r.clicked() {
                                        match act {
                                            Act::Enter => wish.enter = Some(id),
                                            Act::Reveal => {
                                                let target = if n.kind == Kind::Rest { n.parent } else { id };
                                                wish.reveal = Some(town.tree.path(target));
                                            }
                                            Act::Mark => toggle = true,
                                            Act::Bin => wish.ask_trash = Some(vec![id]),
                                        }
                                    }
                                }
                            });
                        }
                    });
                let corner = ui.min_rect().right_top() + vec2(-22.0, 22.0);
                let r = ui.interact(Rect::from_center_size(corner, vec2(28.0, 28.0)), ui.scope_id().with("x"), Sense::click());
                let s = Stroke::new(1.6, if r.hovered() { TEXT } else { MUTED });
                ui.painter().line_segment([corner - vec2(4.5, 4.5), corner + vec2(4.5, 4.5)], s);
                ui.painter().line_segment([corner + vec2(-4.5, 4.5), corner + vec2(4.5, -4.5)], s);
                close = r.clicked();
            });
        if toggle {
            town.toggle_doomed(id);
            wish.repaint = true;
        }
        if close {
            town.selected = None;
        }
    }

    fn ui_hint(&mut self, ui: &Ui, rect: Rect) {
        let Screen::City(town) = &self.screen else { return };
        let age = town.built.elapsed().as_secs_f32();
        let alpha = (1.0 - (age - HINT_SECONDS) / 2.0).clamp(0.0, 1.0);
        if self.settings.hint_seen {
            return;
        }
        if alpha <= 0.0 {
            // From now on it lives behind the question mark.
            self.settings.hint_seen = true;
            return;
        }
        let text = self.lang.pick(
            "Sürükle: döndür    Sağ tuş veya WASD: gez    Tekerlek: yaklaş    Çift tık: mahalleye gir",
            "Drag: rotate    Right button or WASD: move    Wheel: zoom    Double-click: enter district",
        );
        let p = ui.painter();
        let g = p.layout_no_wrap(text.into(), theme::body(14.0), TEXT);
        let box_ = Rect::from_min_size(
            rect.left_bottom() + vec2(16.0, -48.0),
            g.size() + vec2(24.0, 14.0),
        );
        p.rect_filled(box_, 4.0, PANEL.gamma_multiply(0.88 * alpha));
        p.galley_with_override_text_color(
            box_.min + vec2(12.0, 7.0),
            g,
            TEXT.gamma_multiply(alpha),
        );
    }

    fn ui_tooltip(&self, ui: &Ui, r: &egui::Response) {
        let Screen::City(town) = &self.screen else { return };
        let (Some(at), Some(hit)) = (r.hover_pos(), town.hovered) else { return };
        if matches!(hit, Hit::District(0)) {
            return;
        }
        let lang = self.lang;
        let (name, size, color) = if let Hit::Lot(i) = hit {
            let Some(g) = town.changes.as_ref().and_then(|c| c.gone.get(town.city.lots[i].gone))
            else {
                return;
            };
            let size = match lang {
                Lang::Tr => format!("{} yer kaplıyordu, artık yok", lang.bytes(g.size)),
                Lang::En => format!("took up {}, now gone", lang.bytes(g.size)),
            };
            (g.name.clone(), size, rgb(scene::GONE))
        } else {
            let Some(id) = town.node_of(hit) else { return };
            let n = town.tree.node(id);
            let mut size = lang.bytes(n.size);
            let mut color = theme::category_color(n.cat);
            if let (Tab::Changes, Some(c)) = (town.tab, &town.changes)
                && c.state(id) != State::Same
            {
                size = format!("{size}  ({})", lang.signed(c.delta(id)));
                color = state_color(c.state(id));
            }
            (town.label(id, lang), size, color)
        };
        let p = ui.painter();
        let name = theme::fit(ui, &name, &theme::bold(15.0), 340.0);
        let name = p.layout_no_wrap(name, theme::bold(15.0), TEXT);
        let size = p.layout_no_wrap(size, theme::body(14.0), MUTED);
        let w = name.size().x.max(size.size().x) + 30.0;
        let mut min = at + vec2(16.0, 18.0);
        min.x = min.x.min(ui.max_rect().right() - w - 8.0);
        min.y = min.y.min(ui.max_rect().bottom() - 60.0);
        let b = Rect::from_min_size(min, vec2(w, 48.0));
        p.rect(b, 4.0, PANEL, Stroke::new(1.0, LINE), StrokeKind::Inside);
        p.rect_filled(Rect::from_min_size(b.min + vec2(8.0, 9.0), vec2(4.0, 30.0)), 1.0, color);
        p.galley(b.min + vec2(20.0, 5.0), name, TEXT);
        p.galley(b.min + vec2(20.0, 25.0), size, MUTED);
    }

    fn ui_confirm(&mut self, ctx: &egui::Context, wish: &mut Wishes) {
        let lang = self.lang;
        let Screen::City(town) = &mut self.screen else { return };
        let Some(ids) = &town.confirm else { return };
        let mut cancel = false;
        let m = egui::Modal::new(egui::Id::unique("trash")).frame(theme::dialog()).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new(lang.pick("Çöp kutusuna taşınsın mı?", "Move to the recycle bin?")).font(theme::sign_font(28.0)));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(230.0).show(ui, |ui| {
                for &id in ids {
                    let n = town.tree.node(id);
                    let path = town.tree.path(id).display().to_string();
                    ui.add(egui::Label::new(RichText::new(path).font(theme::bold(15.0))).wrap());
                    let what = match (n.kind, lang) {
                        (Kind::Dir, Lang::Tr) => format!("Klasör, içinde {} dosya, {}", lang.count(n.files.into()), lang.bytes(n.size)),
                        (Kind::Dir, Lang::En) => format!("Folder with {} files, {}", lang.count(n.files.into()), lang.bytes(n.size)),
                        _ => lang.bytes(n.size),
                    };
                    ui.label(RichText::new(what).color(MUTED));
                }
            });
            if ids.len() > 1 {
                ui.add_space(4.0);
                let total = lang.bytes(town.size_of(ids));
                let line = match lang {
                    Lang::Tr => format!("Toplam {} öğe, {total}", ids.len()),
                    Lang::En => format!("{} items, {total} in all", ids.len()),
                };
                ui.label(RichText::new(line).font(theme::bold(16.0)).color(YELLOW));
            }
            if ids.iter().any(|&id| os::guard(&town.tree.path(id)) == Guard::Careful) {
                ui.add_space(4.0);
                ui.label(RichText::new(lang.pick(
                    "Burada programların ayar ve verileri var. Taşırsan bir program ayarlarını kaybedebilir.",
                    "Programs keep settings and data here. One of them may lose its settings.",
                )).color(YELLOW));
            }
            ui.add_space(4.0);
            ui.label(RichText::new(lang.pick(
                "Çöp kutusunu boşaltana kadar geri alabilirsin; disk alanı da o zaman açılır.",
                "You can restore it until you empty the bin; that is also when the space is freed.",
            )).color(MUTED));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let go = RichText::new(lang.pick("Çöpe taşı", "Move to bin")).font(theme::bold(15.0)).color(INK);
                if ui.add_sized(vec2(130.0, 34.0), egui::Button::new(go).fill(theme::DANGER).stroke(Stroke::NONE)).clicked() {
                    wish.trash = Some(ids.clone());
                }
                cancel = ui.add_sized(vec2(100.0, 34.0), egui::Button::new(lang.pick("Vazgeç", "Cancel"))).clicked();
            });
        });
        if cancel || (m.should_close() && wish.trash.is_none()) {
            town.confirm = None;
        }
    }

    fn ui_poster(&mut self, ctx: &egui::Context, wish: &mut Wishes) {
        let lang = self.lang;
        let Some(poster) = &self.poster else { return };
        let screen = ctx.content_rect();
        let h = (screen.height() - 150.0).clamp(300.0, 900.0);
        let size = vec2(h * report::SIZE[0] as f32 / report::SIZE[1] as f32, h);
        let mut names = poster.names;
        let m =
            egui::Modal::new(egui::Id::unique("poster")).frame(theme::dialog()).show(ctx, |ui| {
                ui.add(egui::Image::new((poster.texture.id(), size)).corner_radius(4));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if theme::primary(ui, lang.pick("PNG kaydet", "Save PNG"), 130.0).clicked() {
                        wish.save_poster = true;
                    }
                    if ui
                        .add_sized(vec2(80.0, 38.0), egui::Button::new(lang.pick("Kapat", "Close")))
                        .clicked()
                    {
                        wish.close_poster = true;
                    }
                    ui.checkbox(&mut names, lang.pick("Dosya adlarını göster", "Show file names"));
                });
            });
        if names != poster.names {
            wish.poster = Some(names);
        } else if m.should_close() {
            wish.close_poster = true;
        }
    }

    /// Controls, version and license.
    fn ui_help(&mut self, ctx: &egui::Context) {
        if !self.help {
            return;
        }
        let lang = self.lang;
        let rows: [(&str, &str); 13] = match lang {
            Lang::Tr => [
                ("Sürükle", "döndür"),
                ("Sağ tuş, W A S D", "gez"),
                ("Tekerlek, + −", "yaklaş, uzaklaş"),
                ("Tıkla", "bu bina ne?"),
                ("Çift tıkla", "mahalleye gir, dosyaya uç"),
                ("Ctrl+F", "ara"),
                ("X", "yıkıma işaretle"),
                ("Del", "çöp kutusuna taşı"),
                ("Backspace", "üst klasör"),
                ("Home", "kuşbakışı"),
                ("F5", "yeniden tara"),
                ("N", "gece, gündüz, akşamüstü"),
                ("T", "trafiği aç, kapat"),
            ],
            Lang::En => [
                ("Drag", "rotate"),
                ("Right button, W A S D", "move"),
                ("Wheel, + −", "zoom"),
                ("Click", "what is this building?"),
                ("Double-click", "enter a district, fly to a file"),
                ("Ctrl+F", "search"),
                ("X", "mark for demolition"),
                ("Del", "move to the recycle bin"),
                ("Backspace", "parent folder"),
                ("Home", "overview"),
                ("F5", "scan again"),
                ("N", "night, day, dusk"),
                ("T", "traffic on or off"),
            ],
        };
        let mut close = false;
        let mut failed = None;
        let m = egui::Modal::new(egui::Id::unique("help")).frame(theme::dialog()).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.label(
                RichText::new(lang.pick("Kontroller", "Controls")).font(theme::sign_font(28.0)),
            );
            ui.add_space(4.0);
            egui::Grid::new("controls").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
                for (key, what) in rows {
                    ui.label(RichText::new(key).font(theme::bold(15.0)).color(YELLOW));
                    ui.label(what);
                    ui.end_row();
                }
            });
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(4.0);
            ui.label(
                RichText::new(concat!("Diskopolis ", env!("CARGO_PKG_VERSION")))
                    .font(theme::bold(15.0)),
            );
            let about = lang.pick(
                "© 2026 Hüseyin Kutsi Balcı ve katkıda bulunanlar. GPL-3.0 lisanslı özgür yazılım.",
                "© 2026 Hüseyin Kutsi Balcı and contributors. Free software under the GPL-3.0.",
            );
            ui.label(RichText::new(about).size(13.0).color(MUTED));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                close = ui
                    .add_sized(vec2(110.0, 34.0), egui::Button::new(lang.pick("Kapat", "Close")))
                    .clicked();
                let source = egui::Button::new(lang.pick("GitHub sayfası", "GitHub page"));
                if ui.add_sized(vec2(140.0, 34.0), source).clicked() {
                    failed = os::open_link(env!("CARGO_PKG_REPOSITORY")).err();
                }
            });
        });
        if close || m.should_close() {
            self.help = false;
        }
        if let Some(e) = failed {
            self.say(format!(
                "{}: {e}",
                lang.pick("Tarayıcı açılamadı", "Could not open the browser")
            ));
        }
    }

    fn ui_toast(&mut self, ctx: &egui::Context) {
        let Some((text, since)) = &self.toast else { return };
        let age = since.elapsed().as_secs_f32();
        if age > 4.5 {
            self.toast = None;
            return;
        }
        egui::Area::new(egui::Id::unique("toast"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(146.0, 74.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(RAISED)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(4)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_max_width(520.0);
                        ui.label(RichText::new(text).font(theme::bold(15.0)));
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

/// The buttons on the details card.
#[derive(Clone, Copy)]
enum Act {
    Enter,
    Reveal,
    Mark,
    Bin,
}

fn can_trash(town: &Town, id: u32) -> bool {
    id != Tree::ROOT
        && town.trashing.is_none()
        && town.sinking().is_none()
        && town.tree.node(id).kind != Kind::Rest
        && (town.demo || os::guard(&town.tree.path(id)) != Guard::Blocked)
}

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn state_color(s: State) -> Color32 {
    rgb(match s {
        State::New => scene::NEW,
        State::Grown => scene::GROWN,
        State::Shrunk => scene::SHRUNK,
        State::Same => return MUTED,
    })
}

/// A row of joined buttons, one of them pressed. Returns a newly chosen one.
fn segments<T: Copy + PartialEq>(ui: &mut Ui, all: &[(T, &str)], now: T) -> Option<T> {
    let mut chosen = None;
    let (row, _) = ui.allocate_exact_size(vec2(260.0, 32.0), Sense::hover());
    ui.painter().rect_filled(row, 4.0, INK);
    let w = row.width() / all.len() as f32;
    for (i, &(value, text)) in all.iter().enumerate() {
        let cell = Rect::from_min_size(row.min + vec2(i as f32 * w, 0.0), vec2(w, 32.0));
        let r = ui.interact(cell, ui.scope_id().with(text), Sense::click());
        let on = value == now;
        if on || r.hovered() {
            let fill = if on { theme::SIGN } else { RAISED };
            ui.painter().rect_filled(cell.shrink(3.0), 3.0, fill);
        }
        let ink = if on { TEXT } else { MUTED };
        ui.painter().text(cell.center(), Align2::CENTER_CENTER, text, theme::bold(15.0), ink);
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
            chosen = Some(value);
        }
    }
    chosen
}

/// The demolition list: how much, go, never mind.
fn demolition_box(ui: &mut Ui, town: &mut Town, lang: Lang, wish: &mut Wishes) {
    let size = lang.bytes(town.size_of(&town.doomed));
    let busy = town.trashing.is_some() || town.sinking().is_some();
    let (rect, _) = ui.allocate_exact_size(vec2(260.0, 78.0), Sense::hover());
    let edge = Stroke::new(1.0, rgb(scene::GONE));
    ui.painter().rect(rect, 4.0, INK, edge, StrokeKind::Inside);
    let inner = egui::UiBuilder::new().max_rect(rect.shrink(10.0));
    ui.scope_builder(inner.layout(Layout::top_down(Align::Min)), |ui| {
        let n = town.doomed.len();
        let line = match lang {
            Lang::Tr => format!("Yıkım listesi: {n} bina, {size}"),
            Lang::En => format!("Demolition list: {n}, {size}"),
        };
        ui.label(RichText::new(line).font(theme::bold(15.0)));
        ui.horizontal(|ui| {
            let go = RichText::new(lang.pick("Hepsini çöpe taşı", "Move all to bin"));
            let go = egui::Button::new(go.font(theme::bold(14.0)).color(INK))
                .fill(theme::DANGER)
                .stroke(Stroke::NONE);
            if ui.add_enabled(!busy, go).clicked() {
                wish.ask_trash = Some(town.doomed.clone());
            }
            if ui.button(lang.pick("Boşalt", "Clear")).clicked() {
                town.doomed.clear();
                wish.repaint = true;
            }
        });
    });
}

fn list_types(ui: &mut Ui, town: &mut Town, lang: Lang, wish: &mut Wishes) {
    let total = town.tree.node(town.city.root).size;
    let mut order: Vec<usize> = (0..category::COUNT).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(town.cats[i]));
    for i in order.into_iter().filter(|&i| town.cats[i] > 0) {
        let on = town.category == Some(i);
        let share = town.cats[i] as f32 / total.max(1) as f32;
        let c = Category::from_index(i);
        let size = lang.bytes(town.cats[i]);
        if legend_row(ui, c.label(lang), &size, theme::category_color(c), share, on).clicked() {
            town.category = if on { None } else { Some(i) };
        }
    }
    ui.add_space(12.0);
    ui.label(
        RichText::new(lang.pick("En yüksek kuleler", "Tallest towers"))
            .font(theme::sign_font(20.0)),
    );
    for &id in &town.largest {
        let n = town.tree.node(id);
        let color = theme::category_color(n.cat);
        let on = town.selected == Some(id);
        if tower_row(ui, &town.tree.name(id), &lang.bytes(n.size), color, on).clicked() {
            wish.look_at = Some(id);
        }
    }
}

fn list_hits(ui: &mut Ui, town: &Town, lang: Lang, wish: &mut Wishes) {
    if town.hits.is_empty() {
        let text = lang.pick("Buna uyan bir şey yok.", "Nothing matches.");
        ui.label(RichText::new(text).color(MUTED));
        return;
    }
    // A folder that matches already contains its matching files.
    let line = match lang {
        Lang::Tr => format!("{} sonuç, büyükten küçüğe", lang.count(town.hits.len() as u64)),
        Lang::En => format!("{} results, largest first", lang.count(town.hits.len() as u64)),
    };
    ui.label(RichText::new(line).color(MUTED));
    for &id in town.hits.iter().take(100) {
        let n = town.tree.node(id);
        let on = town.selected == Some(id);
        let color = theme::category_color(n.cat);
        let r = tower_row(ui, &town.tree.name(id), &lang.bytes(n.size), color, on);
        if r.on_hover_text(town.tree.path(id).display().to_string()).clicked() {
            wish.look_at = Some(id);
        }
    }
}

fn list_changes(ui: &mut Ui, town: &Town, lang: Lang, wish: &mut Wishes) {
    let Some(c) = &town.changes else {
        ui.add_space(4.0);
        ui.label(
            RichText::new(lang.pick(
                "Bu tarama aklımda. Birkaç gün sonra aynı klasörü yeniden tara; nelerin geldiğini, büyüdüğünü ve gittiğini burada göstereyim.",
                "This scan is saved. Scan the same folder again in a few days and see here what arrived, grew and went away.",
            ))
            .color(MUTED),
        );
        return;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(lang.pick("Şununla:", "Since:")).color(MUTED));
        egui::ComboBox::from_id_salt("past")
            .width(170.0)
            .selected_text(lang.moment(c.since))
            .show_ui(ui, |ui| {
                for p in &town.past {
                    let on = p.taken == c.since;
                    if ui.selectable_label(on, lang.moment(p.taken)).clicked() && !on {
                        wish.compare_with = Some(p.clone());
                    }
                }
            });
    });
    ui.label(RichText::new(lang.signed(c.net())).font(theme::sign_font(34.0)).color(YELLOW));
    let line = match lang {
        Lang::Tr => format!("{} geldi, {} gitti", lang.bytes(c.added), lang.bytes(c.removed)),
        Lang::En => format!("{} came, {} went", lang.bytes(c.added), lang.bytes(c.removed)),
    };
    ui.label(RichText::new(line).color(MUTED));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (color, text) in [
            (scene::NEW, lang.pick("yeni", "new")),
            (scene::GROWN, lang.pick("büyüdü", "grew")),
            (scene::SHRUNK, lang.pick("küçüldü", "shrank")),
            (scene::GONE, lang.pick("gitti", "gone")),
        ] {
            let (r, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
            ui.painter().rect_filled(r, 2.0, rgb(color));
            ui.label(RichText::new(text).size(13.0));
            ui.add_space(5.0);
        }
    });
    ui.add_space(6.0);
    if c.items.is_empty() {
        let text =
            lang.pick("1 MB'tan büyük bir değişiklik yok.", "Nothing changed by more than 1 MB.");
        ui.label(RichText::new(text).color(MUTED));
    }
    let alive = |id: u32| town.tree.ancestry(id).iter().all(|&a| !town.tree.node(a).removed);
    for &(what, delta) in c.items.iter().take(150) {
        let (name, color, id) = match what {
            What::Node(id) if !alive(id) => continue,
            What::Node(id) => (town.label(id, lang), state_color(c.state(id)), id),
            What::Gone(i) => (c.gone[i].name.clone(), rgb(scene::GONE), c.gone[i].parent),
            What::Scattered(id) => {
                let name = town.tree.name(id);
                let name = match lang {
                    Lang::Tr => format!("{name}: ufak dosyalar"),
                    Lang::En => format!("{name}: small files"),
                };
                (name, if delta > 0 { rgb(scene::GROWN) } else { rgb(scene::SHRUNK) }, id)
            }
        };
        let on = matches!(what, What::Node(_)) && town.selected == Some(id);
        let r = tower_row(ui, &name, &lang.signed(delta), color, on);
        if r.on_hover_text(town.tree.path(id).display().to_string()).clicked() && alive(id) {
            wish.look_at = Some(id);
        }
    }
    ui.add_space(10.0);
    // Two clicks: the first one only changes the label.
    let armed = ui.scope_id().with("forget");
    let sure = ui.data(|d| d.get_temp::<bool>(armed)).unwrap_or(false);
    let text = if sure {
        lang.pick("Emin misin? Geçmişi sil", "Sure? Delete history")
    } else {
        lang.pick("Bu klasörün geçmişini sil", "Delete this folder's history")
    };
    if ui.button(RichText::new(text).size(13.0)).clicked() {
        ui.data_mut(|d| d.insert_temp(armed, !sure));
        wish.forget = sure;
    }
}

fn legend_row(
    ui: &mut Ui,
    label: &str,
    size: &str,
    color: Color32,
    share: f32,
    on: bool,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let p = ui.painter();
    if on || r.hovered() {
        p.rect_filled(rect, 4.0, if on { RAISED } else { RAISED.gamma_multiply(0.6) });
    }
    let (l, r_) = (rect.left() + 6.0, rect.right() - 6.0);
    p.rect_filled(Rect::from_min_size(pos2(l, rect.top() + 6.0), vec2(11.0, 11.0)), 2.0, color);
    p.text(pos2(l + 20.0, rect.top() + 11.5), Align2::LEFT_CENTER, label, theme::body(15.0), TEXT);
    p.text(pos2(r_, rect.top() + 11.5), Align2::RIGHT_CENTER, size, theme::bold(14.0), TEXT);
    let bar = Rect::from_min_size(pos2(l, rect.bottom() - 3.0), vec2(r_ - l, 2.0));
    p.rect_filled(bar, 0.0, LINE);
    p.rect_filled(
        Rect::from_min_size(bar.min, vec2((bar.width() * share).max(2.0), 2.0)),
        0.0,
        color,
    );
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn tower_row(ui: &mut Ui, name: &str, size: &str, color: Color32, on: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    let p = ui.painter();
    if on || r.hovered() {
        p.rect_filled(rect, 4.0, if on { RAISED } else { RAISED.gamma_multiply(0.6) });
    }
    let y = rect.center().y;
    p.rect_filled(Rect::from_center_size(pos2(rect.left() + 8.0, y), vec2(4.0, 14.0)), 1.0, color);
    let size =
        p.text(pos2(rect.right() - 6.0, y), Align2::RIGHT_CENTER, size, theme::body(14.0), MUTED);
    let name = theme::fit(ui, name, &theme::body(14.0), size.left() - rect.left() - 28.0);
    p.text(pos2(rect.left() + 18.0, y), Align2::LEFT_CENTER, name, theme::body(14.0), TEXT);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}
