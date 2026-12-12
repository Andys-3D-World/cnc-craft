//! CNC CRAFT OHNE WEB-ANSICHT – PROBESTÜCK (12.12.2026: weg von Tauri, alles in Rust, die
//! Grafikkarte nutzen). Läuft NEBEN der Tauri-App und wird nicht mit ausgeliefert. Zeigt, wie es ginge:
//! - Fenster und Bedienung mit egui, gezeichnet über wgpu (Metal, DirectX 12, Vulkan) auf der stärksten Grafikkarte
//!   oder einer gewählten (auch eGPU),
//! - die 2D-Ansicht einer .cncc-Projektdatei auf der Grafikkarte (view2d.rs),
//! - ein Fenster der App nachgebaut: der Zahnrad-Generator (gearwin.rs).
//! Rechnungen und Texte kommen unverändert aus der App: src-tauri/src (hier mit #[path] eingebunden) und src/i18n/lang.
//!
//! Start: `npm run native` (oder `cd native && cargo run --release -- [Datei.cncc]`).
//! Messen: `CNC_NATIVE_BENCH=400000 cargo run --release` legt 400 000 Linienstücke an, verschiebt die Ansicht 300 Bilder lang
//! und schreibt die Zeiten in die Konsole.

#[path = "../../src-tauri/src/gcodesim.rs"]
#[allow(dead_code)]
mod gcodesim;
#[path = "../../src-tauri/src/jsmath.rs"]
#[allow(dead_code)]
mod jsmath;
#[path = "../../src-tauri/src/shapes.rs"]
#[allow(dead_code)]
mod shapes;
#[path = "../../src-tauri/src/polyclip.rs"]
#[allow(dead_code)]
mod polyclip;
#[path = "../../src-tauri/src/geargen.rs"]
#[allow(dead_code)]
mod geargen;

mod gearwin;
mod gpu;
mod project;
mod texts;
mod view2d;

use eframe::egui::{self, Color32, RichText};
use eframe::egui_wgpu::{self, wgpu};
use project::{LoadError, Project, Seg};
use std::path::PathBuf;
use texts::Texts;

/// Texte, die nur das Probestück braucht (in allen 7 Sprachdateien; geprüft in texts.rs)
pub const KEYS: &[&str] = &[
    "nat.title", "nat.trial", "nat.open", "nat.saveAs", "nat.fit", "nat.gpu", "nat.gpuNow", "nat.gpuList", "nat.gpuAuto",
    "nat.gpuSaved", "nat.gpuMac", "nat.gpuRestart", "nat.type.discrete", "nat.type.integrated", "nat.type.virtual",
    "nat.type.cpu", "nat.type.other", "nat.status", "nat.frame", "nat.cursor", "nat.empty", "nat.boxes", "nat.opened",
    "nat.saved", "nat.errOpen", "nat.errSave", "nat.lang",
];

fn main() -> eframe::Result {
    let wanted = gpu::load_choice();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("CNC Craft").with_inner_size([1280.0, 820.0]).with_min_inner_size([720.0, 480.0]),
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(egui_wgpu::WgpuSetupCreateNew {
                power_preference: wgpu::PowerPreference::HighPerformance,
                native_adapter_selector: Some(gpu::selector(wanted.clone())),
                ..egui_wgpu::WgpuSetupCreateNew::without_display_handle()
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    let file = std::env::args().nth(1).map(PathBuf::from);
    eframe::run_native(gpu::APP_ID, options, Box::new(move |cc| Ok(Box::new(App::new(cc, wanted, file)))))
}

struct Bench {
    left: u32,
    cpu: Vec<f32>,
    wall: Vec<f64>,
    last: Option<f64>,
}

struct App {
    tx: Texts,
    project: Project,
    path: Option<PathBuf>,
    view: view2d::View,
    boxes: usize,
    gear: gearwin::GearWin,
    gpu_open: bool,
    /// Karte im Einsatz (Name, Art, Weg)
    gpu_now: Option<wgpu::AdapterInfo>,
    gpu_list: Vec<wgpu::AdapterInfo>,
    instance: Option<wgpu::Instance>,
    /// gespeicherte Wahl (gilt ab dem nächsten Start)
    gpu_choice: Option<String>,
    gpu_note: Option<String>,
    status: String,
    frame_ms: f32,
    seed: u64,
    bench: Option<Bench>,
    /// Zahnrad-Werte zum Speichern (nach „Aufs Bett“, wie die App)
    gear_saved: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, wanted: Option<String>, file: Option<PathBuf>) -> Self {
        let get = |k: &str| cc.storage.and_then(|s| s.get_string(k));
        let lang = get("lang").unwrap_or_else(texts::system_lang);
        let (mut gpu_now, mut instance) = (None, None);
        if let Some(rs) = &cc.wgpu_render_state {
            view2d::init(rs);
            gpu_now = Some(rs.adapter.get_info());
            instance = Some(rs.instance.clone());
        }
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
        let mut app = App {
            tx: Texts::new(&lang),
            project: Project::empty(),
            path: None,
            view: view2d::View::new(),
            boxes: 0,
            gear: gearwin::GearWin::new(get(gearwin::STORE_KEY)),
            gpu_open: false,
            gpu_now,
            gpu_list: Vec::new(),
            instance,
            gpu_choice: wanted,
            gpu_note: None,
            status: String::new(),
            frame_ms: 0.0,
            seed,
            bench: None,
            gear_saved: None,
        };
        if let Some(n) = std::env::var("CNC_NATIVE_BENCH").ok().and_then(|v| v.parse::<usize>().ok()) {
            app.bench_fill(n);
        } else if let Some(f) = file {
            app.open_path(f);
        } else {
            app.refresh(true);
        }
        app
    }

    /// Zeichnung neu an die Grafikkarte
    fn refresh(&mut self, fit: bool) {
        let (segs, boxes) = self.project.segments();
        self.boxes = boxes;
        self.view.set(&segs, self.project.bed, fit);
    }

    fn open_path(&mut self, p: PathBuf) {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        match std::fs::read_to_string(&p) {
            Ok(text) => match Project::parse(&text) {
                Ok(pr) => {
                    self.project = pr;
                    self.path = Some(p);
                    self.refresh(true);
                    self.status = self.tx.tv("nat.opened", &[("name", name)]);
                }
                Err(LoadError::Broken) => self.status = self.tx.t("proj.errBroken"),
                Err(LoadError::Invalid) => self.status = self.tx.t("proj.errInvalid"),
            },
            Err(e) => self.status = self.tx.tv("nat.errOpen", &[("e", e.to_string())]),
        }
    }

    fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("CNC Craft", &["cncc"]).pick_file() {
            self.open_path(p);
        }
    }

    fn save_as(&mut self) {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "cnc-craft.cncc".into());
        let mut d = rfd::FileDialog::new().add_filter("CNC Craft", &["cncc"]).set_file_name(&name);
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(p) = d.save_file() else { return };
        match std::fs::write(&p, self.project.to_text()) {
            Ok(()) => {
                self.status = self.tx.tv("nat.saved", &[("name", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())]);
                self.path = Some(p);
            }
            Err(e) => self.status = self.tx.tv("nat.errSave", &[("e", e.to_string())]),
        }
    }

    /// Messmodus: n Linienstücke als Zickzack-Linien über das Bett
    fn bench_fill(&mut self, n: usize) {
        let bed = [1000.0f64, 1000.0];
        self.project = Project::empty();
        self.project.bed = bed;
        let mut segs = Vec::with_capacity(n);
        let mut s = self.seed;
        let mut rnd = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % 1_000_000) as f32 / 1_000_000.0
        };
        let (w, h) = ((bed[0] * 2.0) as f32, (bed[1] * 2.0) as f32);
        let mut p = [rnd() * w, rnd() * h];
        for i in 0..n {
            if i % 200 == 0 {
                p = [rnd() * w, rnd() * h];
            }
            let q = [(p[0] + (rnd() - 0.5) * 12.0).clamp(0.0, w), (p[1] + (rnd() - 0.5) * 12.0).clamp(0.0, h)];
            segs.push(Seg { a: p, b: q, rgba: project::mode_color(["outside", "inside", "pocket", "on-line"][i / 200 % 4]) });
            p = q;
        }
        self.view.set(&segs, bed, true);
        self.bench = Some(Bench { left: 300, cpu: Vec::new(), wall: Vec::new(), last: None });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("CNC Craft").strong());
            ui.label(RichText::new(self.tx.t("nat.title")).weak()).on_hover_text(self.tx.t("nat.trial"));
            ui.separator();
            if ui.button(self.tx.t("nat.open")).clicked() {
                self.open_dialog();
            }
            if ui.button(self.tx.t("nat.saveAs")).clicked() {
                self.save_as();
            }
            if ui.button(self.tx.t("nat.fit")).clicked() {
                self.view.fit = true;
            }
            ui.separator();
            if ui.button(self.tx.t("gear.title")).clicked() {
                self.gear.open = true;
            }
            if ui.button(self.tx.t("nat.gpu")).clicked() {
                self.gpu_open = true;
                if let Some(i) = &self.instance {
                    self.gpu_list = gpu::list(i);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut lang = self.tx.lang.clone();
                let shown = texts::LANGS.iter().find(|l| l.0 == lang).map(|l| l.1).unwrap_or("English");
                egui::ComboBox::from_id_salt("lang").selected_text(shown).show_ui(ui, |ui| {
                    for (c, name) in texts::LANGS {
                        ui.selectable_value(&mut lang, c.to_string(), name);
                    }
                });
                ui.label(self.tx.t("nat.lang"));
                if lang != self.tx.lang {
                    self.tx = Texts::new(&lang);
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let shapes = self.project.shapes().len();
            ui.label(self.tx.tv("nat.status", &[("n", shapes.to_string()), ("segs", self.view.segments().to_string())]));
            ui.separator();
            ui.label(self.tx.tv("nat.frame", &[("ms", format!("{:.2}", self.frame_ms))]));
            if let Some(c) = self.view.cursor_mm {
                ui.separator();
                ui.label(self.tx.tv("nat.cursor", &[("x", format!("{:.2}", c[0])), ("y", format!("{:.2}", c[1]))]));
            }
            if self.boxes > 0 {
                ui.separator();
                ui.label(RichText::new(self.tx.tv("nat.boxes", &[("n", self.boxes.to_string())])).weak());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(g) = &self.gpu_now {
                    ui.label(RichText::new(g.name.as_str()).weak());
                }
                if !self.status.is_empty() {
                    ui.label(&self.status);
                    ui.separator();
                }
            });
        });
    }

    fn gpu_window(&mut self, ctx: &egui::Context) {
        if !self.gpu_open {
            return;
        }
        let mut open = true;
        let tx = &self.tx;
        let mut choice = self.gpu_choice.clone();
        egui::Window::new(tx.t("nat.gpu")).open(&mut open).collapsible(false).resizable(false).default_width(520.0).show(ctx, |ui| {
            if let Some(g) = &self.gpu_now {
                ui.label(tx.tv("nat.gpuNow", &[("name", g.name.clone()), ("type", tx.t(gpu::kind_key(g.device_type))), ("backend", g.backend.to_string())]));
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tx.t("nat.gpuList")).strong());
            ui.radio_value(&mut choice, None, tx.t("nat.gpuAuto"));
            let mut seen = std::collections::BTreeSet::new();
            for a in &self.gpu_list {
                if !seen.insert(a.name.clone()) {
                    continue;
                }
                let text = format!("{} – {} ({})", a.name, tx.t(gpu::kind_key(a.device_type)), a.backend);
                ui.radio_value(&mut choice, Some(a.name.clone()), text);
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tx.t("nat.gpuRestart")).weak());
            ui.label(RichText::new(tx.t("nat.gpuMac")).weak());
            if let Some(n) = &self.gpu_note {
                ui.label(RichText::new(n).color(Color32::from_rgb(0x8f, 0xd1, 0x8f)));
            }
        });
        if choice != self.gpu_choice {
            self.gpu_choice = choice;
            self.gpu_note = Some(match gpu::save_choice(self.gpu_choice.as_deref()) {
                Ok(()) => self.tx.t("nat.gpuSaved"),
                Err(e) => self.tx.tv("nat.errSave", &[("e", e)]),
            });
        }
        if !open {
            self.gpu_open = false;
            self.gpu_note = None;
        }
    }

    fn bench_step(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(b) = self.bench.as_mut() else { return };
        let now = ctx.input(|i| i.time);
        if let Some(l) = b.last {
            b.wall.push((now - l) * 1000.0);
        }
        b.last = Some(now);
        if let Some(c) = frame.info().cpu_usage {
            b.cpu.push(c * 1000.0);
        }
        // jedes Bild ein wenig verschieben, damit wirklich neu gezeichnet wird
        self.view.off.x += if b.left % 2 == 0 { 3.0 } else { -3.0 };
        b.left = b.left.saturating_sub(1);
        if b.left == 0 {
            let med = |v: &mut Vec<f64>| {
                v.sort_by(|a, b| a.total_cmp(b));
                v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
            };
            let mut cpu: Vec<f64> = b.cpu.iter().skip(20).map(|&v| v as f64).collect();
            let mut wall: Vec<f64> = b.wall.iter().skip(20).copied().collect();
            println!(
                "bench: {} segments, gpu {:?}, cpu per frame median {:.2} ms, time between frames median {:.2} ms",
                self.view.segments(),
                self.gpu_now.as_ref().map(|g| g.name.clone()),
                med(&mut cpu),
                med(&mut wall)
            );
            self.bench = None;
            if std::env::var("CNC_NATIVE_BENCH_EXIT").is_ok() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else {
            ctx.request_repaint();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(c) = frame.info().cpu_usage {
            self.frame_ms = self.frame_ms * 0.8 + c * 1000.0 * 0.2;
        }
        // Datei ins Fenster gezogen
        let dropped: Option<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cncc"))));
        if let Some(p) = dropped {
            self.open_path(p);
        }
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let r = ui.max_rect();
            self.view.ui(ui);
            // Hinweis erst nach der Zeichenfläche, sonst liegt sie darüber
            if self.project.shapes().is_empty() && self.bench.is_none() {
                let p = ui.painter();
                p.text(r.center_top() + egui::vec2(0.0, 40.0), egui::Align2::CENTER_CENTER, self.tx.t("nat.empty"), egui::FontId::proportional(14.0), Color32::from_gray(170));
                p.text(r.center_top() + egui::vec2(0.0, 62.0), egui::Align2::CENTER_CENTER, self.tx.t("nat.trial"), egui::FontId::proportional(12.0), Color32::from_gray(130));
            }
        });
        let mode = self.project.data.get("machineMode").and_then(|m| m.as_str()).unwrap_or("mill");
        let gctx = gearwin::Ctx { mill: !matches!(mode, "laser" | "plasma" | "plotter"), tool: None };
        if let Some(p) = self.gear.ui(&ctx, &self.tx, &gctx) {
            let names = gearwin::labels(&self.tx, &p.o, &p.r);
            let layer = self.project.cut_layer();
            let shapes = gearwin::place(&p.r, self.project.bed, &names, layer.as_deref(), &mut self.seed);
            let k = p.r["parts"].as_array().map_or(0, |a| a.len());
            self.project.add(shapes);
            self.refresh(false);
            let what = self.tx.t(&format!("gear.kind.{}", p.o.kind));
            self.status = self.tx.tv("gear.placed", &[("n", k.to_string()), ("what", what)]);
            self.gear_saved = Some(gearwin::GearWin::stored(&p.o));
        }
        self.gpu_window(&ctx);
        self.bench_step(&ctx, frame);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("lang", self.tx.lang.clone());
        if let Some(g) = &self.gear_saved {
            storage.set_string(gearwin::STORE_KEY, g.clone());
        }
    }
}
