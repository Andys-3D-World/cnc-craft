//! CNC CRAFT OHNE WEB-ANSICHT – PROBESTÜCK (12.12.2026: weg von Tauri, alles in Rust, die
//! Grafikkarte nutzen). Läuft NEBEN der Tauri-App und wird nicht mit ausgeliefert. Zeigt, wie es ginge:
//! - Fenster und Bedienung mit egui, gezeichnet über wgpu (Metal, DirectX 12, Vulkan) auf der stärksten Grafikkarte
//!   oder einer gewählten (auch eGPU),
//! - das Hauptfenster wie die App (shell.rs, Farben/Schrift/Symbole aus theme.rs und icons.rs): Kopfleiste, Werkzeuge
//!   links, Befehlsleiste, Betten, Verlauf, rechtes Feld; was noch fehlt, ist grau mit Hinweis,
//! - die 2D-Ansicht einer .cncc-Projektdatei auf der Grafikkarte (view2d.rs) mit Auswählen, Verschieben, Zeichnen,
//!   Rückgängig, Kopieren, Drehen, Ausrichten (edit.rs),
//! - ein Fenster der App nachgebaut: der Zahnrad-Generator (gearwin.rs),
//! - „G-Code speichern“ im Reiter Auftrag (jobtab.rs, gcode.rs) für Fräse, Laser und Plasma: derselbe G-Code wie die App,
//!   mit Werkzeugen und Einstellungen aus ihrer settings.json (settings.rs, nur gelesen). Was es noch nicht genauso kann
//!   (Sperrzonen, Drehachse, zweiseitig, Bildgravur, andere Steuerungen, Drehbank, Plotter), gibt keinen G-Code.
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
#[path = "../../src-tauri/src/generators.rs"]
#[allow(dead_code)]
mod generators;
#[path = "../../src-tauri/src/geargen.rs"]
#[allow(dead_code)]
mod geargen;
#[path = "../../src-wasm/icons.rs"]
#[allow(dead_code)]
mod appicons;
#[path = "../../src-ui/histkind.rs"]
#[allow(dead_code)]
mod histkind;
// G-Code (Auftrag-Reiter, gcode.rs): dieselben Rechnungen wie die App – Auftrag bauen, G-Code, Schritte danach
#[path = "../../src-tauri/src/arcfit.rs"]
#[allow(dead_code)]
mod arcfit;
#[path = "../../src-tauri/src/cutdata.rs"]
#[allow(dead_code)]
mod cutdata;
#[path = "../../src-tauri/src/cutorder.rs"]
#[allow(dead_code)]
mod cutorder;
#[path = "../../src-tauri/src/cutplan.rs"]
#[allow(dead_code)]
mod cutplan;
#[path = "../../src-tauri/src/feedadapt.rs"]
#[allow(dead_code)]
mod feedadapt;
#[path = "../../src-tauri/src/gcodefinish.rs"]
#[allow(dead_code)]
mod gcodefinish;
#[path = "../../src-tauri/src/gcodelines.rs"]
#[allow(dead_code)]
mod gcodelines;
#[path = "../../src-tauri/src/gcodelint.rs"]
#[allow(dead_code)]
mod gcodelint;
#[path = "../../src-tauri/src/inputs.rs"]
#[allow(dead_code)]
mod inputs;
#[path = "../../src-tauri/src/jobtext.rs"]
#[allow(dead_code)]
mod jobtext;
#[path = "../../src-tauri/src/keepout.rs"]
#[allow(dead_code)]
mod keepout;
#[path = "../../src-tauri/src/lasergcode.rs"]
#[allow(dead_code)]
mod lasergcode;
#[path = "../../src-tauri/src/laserjob.rs"]
#[allow(dead_code)]
mod laserjob;
#[path = "../../src-tauri/src/layercuts.rs"]
#[allow(dead_code)]
mod layercuts;
#[path = "../../src-tauri/src/magazine.rs"]
#[allow(dead_code)]
mod magazine;
#[path = "../../src-tauri/src/millgcode.rs"]
#[allow(dead_code)]
mod millgcode;
#[path = "../../src-tauri/src/milljob.rs"]
#[allow(dead_code)]
mod milljob;
#[path = "../../src-tauri/src/milllead.rs"]
#[allow(dead_code)]
mod milllead;
#[path = "../../src-tauri/src/onionskin.rs"]
#[allow(dead_code)]
mod onionskin;
#[path = "../../src-tauri/src/pathops.rs"]
#[allow(dead_code)]
mod pathops;
#[path = "../../src-tauri/src/plasmagcode.rs"]
#[allow(dead_code)]
mod plasmagcode;
#[path = "../../src-tauri/src/plasmajob.rs"]
#[allow(dead_code)]
mod plasmajob;
#[path = "../../src-tauri/src/plasmaspot.rs"]
#[allow(dead_code)]
mod plasmaspot;
#[path = "../../src-tauri/src/pocket.rs"]
#[allow(dead_code)]
mod pocket;
#[path = "../../src-tauri/src/polyoffset.rs"]
#[allow(dead_code)]
mod polyoffset;
#[path = "../../src-tauri/src/rotarywrap.rs"]
#[allow(dead_code)]
mod rotarywrap;
#[path = "../../src-tauri/src/spindlestart.rs"]
#[allow(dead_code)]
mod spindlestart;
#[path = "../../src-tauri/src/startheight.rs"]
#[allow(dead_code)]
mod startheight;
#[path = "../../src-tauri/src/stockgrid.rs"]
#[allow(dead_code)]
mod stockgrid;
#[path = "../../src-tauri/src/trim.rs"]
#[allow(dead_code)]
mod trim;
#[path = "../../src-tauri/src/twosided.rs"]
#[allow(dead_code)]
mod twosided;
#[path = "../../src-tauri/src/vcarve.rs"]
#[allow(dead_code)]
mod vcarve;
// nur für die mitbenutzten Tests der Module oben (exact_diff aus ornament.rs)
#[cfg(test)]
#[path = "../../src-tauri/src/boxgen.rs"]
#[allow(dead_code)]
mod boxgen;
#[cfg(test)]
#[path = "../../src-tauri/src/joints.rs"]
#[allow(dead_code)]
mod joints;
#[cfg(test)]
#[path = "../../src-tauri/src/landscape.rs"]
#[allow(dead_code)]
mod landscape;
#[cfg(test)]
#[path = "../../src-tauri/src/nameconnect.rs"]
#[allow(dead_code)]
mod nameconnect;
#[cfg(test)]
#[path = "../../src-tauri/src/ornament.rs"]
#[allow(dead_code)]
mod ornament;
#[cfg(test)]
#[path = "../../src-tauri/src/seasonshapes.rs"]
#[allow(dead_code)]
mod seasonshapes;
#[cfg(test)]
#[path = "../../src-tauri/src/shapebox.rs"]
#[allow(dead_code)]
mod shapebox;

mod edit;
mod gcode;
mod gearwin;
mod gens;
mod gpu;
mod icons;
mod jobtab;
mod project;
mod settings;
mod shell;
mod texts;
mod theme;
mod view2d;

use eframe::egui::{self, RichText};
use eframe::egui_wgpu::{self, wgpu};
use project::{LoadError, Project, Seg};
use std::path::PathBuf;
use texts::Texts;

/// Texte, die nur das Probestück braucht (in allen 7 Sprachdateien; geprüft in texts.rs)
pub const KEYS: &[&str] = &[
    "nat.title", "nat.trial", "nat.open", "nat.saveAs", "nat.fit", "nat.gpu", "nat.gpuNow", "nat.gpuList", "nat.gpuAuto",
    "nat.gpuSaved", "nat.gpuMac", "nat.gpuRestart", "nat.type.discrete", "nat.type.integrated", "nat.type.virtual",
    "nat.type.cpu", "nat.type.other", "nat.status", "nat.frame", "nat.cursor", "nat.empty", "nat.boxes", "nat.opened",
    "nat.saved", "nat.errOpen", "nat.errSave", "nat.lang", "nat.notYet", "nat.gc.refuse", "nat.gc.settings", "nat.gc.noSettings",
    "nat.gc.badSettings",
];

fn main() -> eframe::Result {
    let wanted = gpu::load_choice();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("CNC Craft").with_inner_size([1440.0, 900.0]).with_min_inner_size([980.0, 600.0]),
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
    gens: gens::GenWin,
    gpu_open: bool,
    /// Karte im Einsatz (Name, Art, Weg)
    gpu_now: Option<wgpu::AdapterInfo>,
    gpu_list: Vec<wgpu::AdapterInfo>,
    instance: Option<wgpu::Instance>,
    /// gespeicherte Wahl (gilt ab dem nächsten Start)
    gpu_choice: Option<String>,
    gpu_note: Option<String>,
    frame_ms: f32,
    seed: u64,
    bench: Option<Bench>,
    /// Zahnrad-Werte zum Speichern (nach „Aufs Bett“, wie die App)
    gear_saved: Option<String>,
    icons: icons::Icons,
    ed: edit::Editor,
    st: shell::UiState,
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
        theme::apply(&cc.egui_ctx);
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
        let mut app = App {
            tx: Texts::new(&lang),
            project: Project::empty(),
            path: None,
            view: view2d::View::new(),
            boxes: 0,
            gear: gearwin::GearWin::new(get(gearwin::STORE_KEY)),
            gens: gens::GenWin::new(get),
            gpu_open: false,
            gpu_now,
            gpu_list: Vec::new(),
            instance,
            gpu_choice: wanted,
            gpu_note: None,
            frame_ms: 0.0,
            seed,
            bench: None,
            gear_saved: None,
            icons: icons::Icons::default(),
            ed: edit::Editor::new(seed.rotate_left(17)),
            st: shell::UiState::new(),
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
                    self.ed.reset();
                    self.refresh(true);
                    let m = self.tx.tv("nat.opened", &[("name", name)]);
                    self.log(m);
                }
                Err(LoadError::Broken) => self.log(self.tx.t("proj.errBroken")),
                Err(LoadError::Invalid) => self.log(self.tx.t("proj.errInvalid")),
            },
            Err(e) => self.log(self.tx.tv("nat.errOpen", &[("e", e.to_string())])),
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
                let m = self.tx.tv("nat.saved", &[("name", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())]);
                self.log(m);
                self.path = Some(p);
            }
            Err(e) => self.log(self.tx.tv("nat.errSave", &[("e", e.to_string())])),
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

    fn gpu_window(&mut self, ctx: &egui::Context) {
        if !self.gpu_open {
            return;
        }
        let mut open = true;
        let tx = &self.tx;
        let mut choice = self.gpu_choice.clone();
        let shapes = self.project.shapes().len();
        let segs = self.view.segments();
        let (frame_ms, boxes) = (self.frame_ms, self.boxes);
        egui::Window::new(format!("CNC Craft – {}", tx.t("nat.title"))).open(&mut open).collapsible(false).resizable(false).default_width(520.0).show(ctx, |ui| {
            ui.label(RichText::new(tx.t("nat.trial")).color(theme::MUTED));
            ui.label(format!("{}  ·  {}", tx.tv("nat.status", &[("n", shapes.to_string()), ("segs", segs.to_string())]), tx.tv("nat.frame", &[("ms", format!("{frame_ms:.2}"))])));
            if boxes > 0 {
                ui.label(RichText::new(tx.tv("nat.boxes", &[("n", boxes.to_string())])).color(theme::MUTED));
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tx.t("nat.gpu")).font(theme::font(11.0, theme::W::Bold)));
            if let Some(g) = &self.gpu_now {
                ui.label(tx.tv("nat.gpuNow", &[("name", g.name.clone()), ("type", tx.t(gpu::kind_key(g.device_type))), ("backend", g.backend.to_string())]));
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tx.t("nat.gpuList")).font(theme::font(10.2, theme::W::Semi)));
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
            ui.label(RichText::new(tx.t("nat.gpuRestart")).color(theme::MUTED));
            ui.label(RichText::new(tx.t("nat.gpuMac")).color(theme::MUTED));
            if let Some(n) = &self.gpu_note {
                ui.label(RichText::new(n).color(theme::SUCCESS));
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
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.shell(ui));
        let mode = self.project.bed_mode(self.project.active).to_string();
        let gctx = gearwin::Ctx { mill: !matches!(mode.as_str(), "laser" | "plasma" | "plotter"), tool: None };
        if let Some(p) = self.gear.ui(&ctx, &self.tx, &gctx) {
            let names = gearwin::labels(&self.tx, &p.o, &p.r);
            let layer = self.project.cut_layer();
            let shapes = gearwin::place(&p.r, self.project.bed, &names, layer.as_deref(), &mut self.seed);
            let k = p.r["parts"].as_array().map_or(0, |a| a.len());
            self.ed.add(&mut self.project, shapes);
            self.refresh(false);
            let what = self.tx.t(&format!("gear.kind.{}", p.o.kind));
            let m = self.tx.tv("gear.placed", &[("n", k.to_string()), ("what", what)]);
            self.log(m);
            self.gear_saved = Some(gearwin::GearWin::stored(&p.o));
        }
        let gc = gens::Ctx { tx: &self.tx, bed: self.project.bed, mode: &mode, tool_d: None };
        let layer = self.project.cut_layer();
        if let Some(p) = self.gens.ui(&ctx, &gc, layer.as_deref(), &mut self.seed) {
            self.ed.add(&mut self.project, p.shapes);
            self.refresh(false);
            self.log(p.done);
        }
        self.gpu_window(&ctx);
        self.bench_step(&ctx, frame);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("lang", self.tx.lang.clone());
        if let Some(g) = &self.gear_saved {
            storage.set_string(gearwin::STORE_KEY, g.clone());
        }
        for (k, v) in &self.gens.stored {
            storage.set_string(k, v.clone());
        }
    }
}
