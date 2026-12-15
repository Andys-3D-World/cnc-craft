//! FENSTER „RELIEF“ UND „3D-FRÄSEN“ im Probestück (Rechnung in reliefcam.rs)
//! - Relief aus einem Bild (Einfügen eines Bildes an der Fräse) oder aus den gewählten geschlossenen Formen (Befehl
//!   „Relief“): dieselben Felder wie src-ui/relief.rs; die Vorschau zeigt das Höhenfeld von oben (hell = hoch) statt
//!   der 3D-Ansicht der App
//! - „Weiter“: volles Raster, dann das Fenster 3D-Fräsen mit den Werten des Reliefs (flach, nur im Rechteck). Bewusst nur,
//!   was ein Relief braucht: Lage, Größe, Höhe, Materialdicke, Schruppen und Schlichten. Weggelassen (nur in der App):
//!   Drehachse, zwei Seiten, Flächenwahl, Gravieren auf der Fläche, Restbearbeitung und die 3D-Ansicht
//! - Rechnen im Hintergrund (Abbrechen jederzeit), dann „Als Job laden“ (Prüfungen in run.rs, es startet nichts),
//!   „G-Code speichern“ (Post-Prozessor wie die App) und „Simulation“ (zeigt nur, schickt nichts an die Maschine)
use crate::imgwin::no_icons;
use crate::jsmath::js_num;
use crate::reliefcam::{self as rc, Cam, Preset, ReliefOpts, Src};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT, WARNING};
use crate::{cam3d, gcode, gcode3d, picture, relief, App};
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

/// Zahlenfeld mit Text, Einheit und Hinweis. Some(neuer Wert) nach einer Änderung
pub(crate) fn num_row(ui: &mut egui::Ui, label: &str, tip: &str, v: f64, step: f64, unit: &str) -> Option<f64> {
    let mut x = v;
    let mut out = None;
    ui.horizontal(|ui| {
        let l = ui.label(egui::RichText::new(label).color(TEXT));
        if !tip.is_empty() {
            l.on_hover_text(tip);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !unit.is_empty() {
                ui.label(egui::RichText::new(unit).color(MUTED));
            }
            let dec = crate::jsmath::js_num(step).split_once('.').map_or(0, |(_, d)| d.len()).max(2);
            if ui.add(crate::calcnum::dv(egui::DragValue::new(&mut x)).speed(step).max_decimals(dec)).changed() && x != v {
                out = Some(x);
            }
        });
    });
    out
}

pub(crate) fn warn_lines(ui: &mut egui::Ui, w: &[String]) {
    for l in w {
        ui.label(egui::RichText::new(l).color(WARNING));
    }
}

/// Höhenfeld von oben als Bild: hell = hoch, dazu Licht von links oben
fn field_image(f: &relief::HeightField) -> egui::ColorImage {
    let (nx, ny) = (f.nx, f.ny);
    let range = relief::field_range(f).max(1e-9);
    let dx = f.w / (nx.max(2) - 1) as f64;
    let mut px: Vec<u8> = Vec::with_capacity(nx * ny * 4);
    for r in 0..ny {
        let j = ny - 1 - r;
        for i in 0..nx {
            let z = |i: usize, j: usize| f.z[j * nx + i] as f64;
            let v = (z(i, j) + range) / range;
            let gx = z((i + 1).min(nx - 1), j) - z(i.saturating_sub(1), j);
            let gy = z(i, (j + 1).min(ny - 1)) - z(i, j.saturating_sub(1));
            let shade = (0.5 + (gy - gx) / (4.0 * dx)).clamp(0.0, 1.0);
            let g = (40.0 + 150.0 * v + 60.0 * shade).clamp(0.0, 255.0) as u8;
            px.extend_from_slice(&[g, (g as f64 * 0.92) as u8, (g as f64 * 0.8) as u8, 255]);
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([nx, ny], &px)
}

/// Fenster „Relief“
pub struct ReliefWin {
    name: String,
    src: Src,
    title: &'static str,
    hint: &'static str,
    o: ReliefOpts,
    /// Vorschau: Schlüssel der Werte, Feld, flach?, Bild
    prev: Option<(String, relief::HeightField, bool)>,
    tex: Option<(String, egui::TextureHandle)>,
    err: Option<String>,
}

impl ReliefWin {
    fn new(name: String, src: Src, title: &'static str, hint: &'static str) -> Self {
        let stored = Settings::load().json(rc::RELIEF_KEY);
        let mut o = ReliefOpts::load(stored.as_ref());
        rc::start(&mut o, &src);
        ReliefWin { name, src, title, hint, o, prev: None, tex: None, err: None }
    }
    /// Bild (Grauwerte 0…1 wie toGray/255) und die kleine Kopie für die Vorschau
    pub fn from_image(name: String, img: &picture::Rgba) -> Self {
        let (g, w, h, _) = crate::imgwin::trace_gray(img);
        let gray: Vec<f32> = g.iter().map(|v| (*v as f64 / 255.0) as f32).collect();
        let k = 1f64.min(480.0 / w.max(h) as f64);
        let pw = 2f64.max(crate::jsmath::js_round(w as f64 * k)) as usize;
        let ph = 2f64.max(crate::jsmath::js_round(h as f64 * k)) as usize;
        let small = relief::resample_gray(&gray, w, h, pw, ph);
        ReliefWin::new(name, Src::Image { gray, w, h, small, pw, ph }, "rlf.titleImage", "rlf.honest")
    }
    pub fn from_loops(name: String, loops: Vec<Vec<relief::VPt>>) -> Self {
        let b = rc::loop_bounds(&loops);
        ReliefWin::new(name, Src::Vector { loops, b }, "rlf.titleVector", "rlf.vectorHint")
    }
    fn keep(&self) {
        let mut s = crate::natstore::Store::load();
        s.set(rc::RELIEF_KEY, self.o.text());
        let _ = s.save();
    }
    fn preview(&mut self) {
        let key = self.o.text();
        if self.prev.as_ref().is_some_and(|p| p.0 == key) {
            return;
        }
        self.prev = rc::build(&self.o, &self.src, rc::PREVIEW_CELLS, true).map(|b| (key, b.field, b.flat));
    }
}

enum Act {
    None,
    Close,
    Next,
}

/// Was im Fenster 3D-Fräsen gerade läuft
pub(crate) struct Running {
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) prog: Arc<Mutex<(f64, String)>>,
    pub(crate) rx: mpsc::Receiver<Result<Vec<cam3d::Path>, String>>,
}

/// Fenster „3D-Fräsen“ für ein Relief
pub struct CamWin {
    name: String,
    p: Preset,
    tools: Vec<Value>,
    stored: Option<Value>,
    c: Cam,
    loss: Option<(String, f64, f64)>,
    run: Option<Running>,
    paths: Option<Vec<gcode3d::Path>>,
    gcode: String,
    info: String,
    warn: Vec<String>,
}

enum CamAct {
    None,
    Close,
    Compute,
    Load,
    Save,
    Sim,
}

impl CamWin {
    fn stale(&mut self) {
        if let Some(r) = self.run.take() {
            r.cancel.store(true, Ordering::Relaxed);
        }
        self.paths = None;
        self.gcode.clear();
        self.info.clear();
        self.warn.clear();
    }
    fn keep(&self) {
        let mut s = crate::natstore::Store::load();
        s.set(rc::CAM_KEY, rc::cam_stored_text(&self.c, self.stored.as_ref()));
        let _ = s.save();
    }
    pub(crate) fn tool_label(t: &Value) -> String {
        let name = t.get("name").map(crate::jobtext::js_string).unwrap_or_default();
        format!("{} · {} mm", crate::simtab::clean_line(&name), js_num(crate::jobtext::js_number(t.get("diameter"))))
    }
}

impl App {
    /// Befehl „Relief“: gewählte geschlossene Formen (relief_from_selection)
    pub(crate) fn relief_from_selection(&mut self) {
        if self.project.bed_mode(self.project.active) != "mill" {
            return self.log(self.tx.t("rlf.onlyMill"));
        }
        let shapes: Vec<&Value> = self.ed.sel.iter().filter_map(|&i| self.project.shapes().get(i)).collect();
        let (loops, open) = rc::selection_loops(&shapes);
        if loops.is_empty() {
            return self.log(self.tx.t("rlf.noClosed"));
        }
        if open > 0 {
            self.log(self.tx.tv("rlf.openSkipped", &[("n", open.to_string())]));
        }
        self.iw.relief = Some(ReliefWin::from_loops(self.tx.t("rlf.vectorName"), loops));
    }

    /// Fenster „Relief“ und „3D-Fräsen“
    pub(crate) fn relief_windows(&mut self, ctx: &egui::Context) {
        self.relief_window(ctx);
        self.cam_window(ctx);
    }

    fn relief_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.iw.relief.take() else { return };
        w.preview();
        let tx = &self.tx;
        let mut act = Act::None;
        let mut open = true;
        let title = format!("{} – {}", no_icons(&tx.t(w.title)), crate::simtab::clean_line(&w.name));
        egui::Window::new(title).id(egui::Id::unique("relief-win")).open(&mut open).collapsible(false).default_width(560.0).show(ctx, |ui| {
            ui.label(egui::RichText::new(tx.t(w.hint)).color(MUTED));
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(270.0);
                    egui::ScrollArea::vertical().max_height(470.0).show(ui, |ui| self_form(ui, tx, &mut w));
                });
                ui.vertical(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(260.0, 260.0), Sense::hover());
                    let p = ui.painter_at(rect);
                    p.rect_filled(rect, 6, Color32::from_rgb(0x22, 0x22, 0x28));
                    if let Some((key, f, _)) = &w.prev {
                        if w.tex.as_ref().is_none_or(|t| t.0 != *key) {
                            w.tex = Some((key.clone(), ctx.load_texture("relief-prev", field_image(f), egui::TextureOptions::LINEAR)));
                        }
                        if let Some((_, t)) = &w.tex {
                            let (fw, fh) = (f.w.max(1e-6) as f32, f.h.max(1e-6) as f32);
                            let s = (rect.width() / fw).min(rect.height() / fh);
                            let r = Rect::from_center_size(rect.center(), vec2(fw * s, fh * s));
                            p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                    }
                    ui.label(egui::RichText::new(tx.t("nat.rlf.preview")).color(MUTED).small());
                    if let Some((_, f, flat)) = &w.prev {
                        let (text, _) = rc::size_info(&w.o, &w.src, f, tx);
                        ui.label(egui::RichText::new(text).color(TEXT));
                        if *flat {
                            ui.label(egui::RichText::new(tx.t("rlf.flat")).color(WARNING));
                        }
                    }
                    if let Some(e) = &w.err {
                        ui.label(egui::RichText::new(e).color(WARNING));
                    }
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(tx.t("dlg.close")).clicked() {
                    act = Act::Close;
                }
                if ui.button(egui::RichText::new(no_icons(&tx.t("rlf.next"))).strong()).clicked() {
                    act = Act::Next;
                }
            });
        });
        if !open {
            act = Act::Close;
        }
        match act {
            Act::Close => w.keep(),
            Act::None => self.iw.relief = Some(w),
            Act::Next => {
                if w.prev.as_ref().is_some_and(|p| p.2) {
                    w.err = Some(self.tx.t("rlf.flat"));
                    self.iw.relief = Some(w);
                    return;
                }
                w.keep();
                match rc::preset(&w.o, &w.src) {
                    Some(p) => {
                        self.open_cam(w.name.clone(), p);
                    }
                    None => {
                        w.err = Some(self.tx.tv("rlf.error", &[("e", "-".into())]));
                        self.iw.relief = Some(w);
                    }
                }
            }
        }
    }

    fn open_cam(&mut self, name: String, p: Preset) {
        let st = Settings::load();
        let tools = gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_mill();
        let stored = st.json(rc::CAM_KEY);
        let c = rc::cam_defaults(&p.pos, &tools, stored.as_ref(), &p);
        self.iw.cam = Some(CamWin { name, p, tools, stored, c, loss: None, run: None, paths: None, gcode: String::new(), info: String::new(), warn: vec![] });
    }

    fn cam_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.iw.cam.take() else { return };
        // fertig gerechnet?
        if let Some(r) = &w.run {
            match r.rx.try_recv() {
                Ok(res) => {
                    w.run = None;
                    match res {
                        Ok(paths) => self.cam_done(&mut w, paths),
                        Err(e) => {
                            let m = if e == "cancelled" { self.tx.t("c3d.cancelled") } else { self.tx.tv("c3d.error", &[("e", e)]) };
                            w.info = m;
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => w.run = None,
                Err(mpsc::TryRecvError::Empty) => {
                    let (f, s) = r.prog.lock().map(|g| g.clone()).unwrap_or((0.0, String::new()));
                    let key = if s == "finish" { "c3d.progFinish" } else { "c3d.progRough" };
                    w.info = self.tx.tv(key, &[("p", js_num(crate::jsmath::js_round(f * 100.0)))]);
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }
        let tx = &self.tx;
        let mut act = CamAct::None;
        let mut open = true;
        let title = format!("{} – {}", no_icons(&tx.t("c3d.title")), crate::simtab::clean_line(&w.name));
        let warns = if w.run.is_none() { rc::warnings(&w.c, &w.tools, &w.p.field, &mut w.loss, tx) } else { vec![] };
        egui::Window::new(title).id(egui::Id::unique("relief-cam-win")).open(&mut open).collapsible(false).default_width(430.0).show(ctx, |ui| {
            ui.label(egui::RichText::new(tx.t("c3d.toolHint")).color(MUTED).small());
            let changed = egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| cam_form(ui, tx, &mut w)).inner;
            if changed {
                w.stale();
            }
            ui.separator();
            warn_lines(ui, &warns);
            warn_lines(ui, &w.warn);
            if !w.info.is_empty() {
                ui.label(egui::RichText::new(&w.info).color(TEXT));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(tx.t("dlg.close")).clicked() {
                    act = CamAct::Close;
                }
                if w.run.is_some() {
                    if ui.button(tx.t("c3d.cancel")).clicked() {
                        if let Some(r) = &w.run {
                            r.cancel.store(true, Ordering::Relaxed);
                        }
                    }
                } else if ui.button(egui::RichText::new(tx.t("c3d.compute")).strong()).clicked() {
                    act = CamAct::Compute;
                }
                let has = !w.gcode.is_empty() && w.run.is_none();
                if ui.add_enabled(has, egui::Button::new(tx.t("c3d.load"))).clicked() {
                    act = CamAct::Load;
                }
                if ui.add_enabled(has, egui::Button::new(tx.t("c3d.save"))).clicked() {
                    act = CamAct::Save;
                }
                if ui.add_enabled(has, egui::Button::new(tx.t("nat.c3d.sim"))).on_hover_text(tx.t("nat.c3d.simTip")).clicked() {
                    act = CamAct::Sim;
                }
            });
        });
        if !open {
            act = CamAct::Close;
        }
        match act {
            CamAct::Close => {
                if let Some(r) = &w.run {
                    r.cancel.store(true, Ordering::Relaxed);
                }
                w.keep();
                return;
            }
            CamAct::Compute => self.cam_compute(ctx, &mut w),
            CamAct::Load => {
                w.keep();
                let name = self.tx.tv("c3d.jobName", &[("name", w.name.clone())]);
                if self.load_text_job(&name, &w.gcode) {
                    let n = w.gcode.split('\n').count();
                    self.log(self.tx.tv("c3d.loaded", &[("n", n.to_string())]));
                }
            }
            CamAct::Save => {
                w.keep();
                self.cam_save(&w);
            }
            CamAct::Sim => {
                let name = self.tx.tv("c3d.jobName", &[("name", w.name.clone())]);
                self.sim_load_text(&name, w.gcode.clone());
                self.st.page = crate::shell::Page::Sim;
            }
            CamAct::None => {}
        }
        self.iw.cam = Some(w);
    }

    fn cam_compute(&mut self, ctx: &egui::Context, w: &mut CamWin) {
        w.stale();
        if let Some(m) = rc::refuse(&w.c, &w.tools, &self.tx) {
            w.warn = vec![m];
            return;
        }
        w.keep();
        let job: cam3d::Job = match serde_json::from_value(rc::cam_job(&w.c, &w.tools)) {
            Ok(j) => j,
            Err(e) => {
                w.info = self.tx.tv("c3d.error", &[("e", e.to_string())]);
                return;
            }
        };
        let pos = w.p.pos.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let prog = Arc::new(Mutex::new((0.0, "rough".to_string())));
        let (txc, rx) = mpsc::channel();
        let (c2, p2, ctx2) = (cancel.clone(), prog.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = rc::model(&pos).and_then(|tris| {
                let pr = |f: f64, s: &str| {
                    if let Ok(mut g) = p2.lock() {
                        *g = (f, s.to_string());
                    }
                };
                cam3d::compute(&tris, &job, &c2, &pr)
            });
            let r = if c2.load(Ordering::Relaxed) { Err("cancelled".to_string()) } else { r };
            let _ = txc.send(r);
            ctx2.request_repaint();
        });
        w.info = self.tx.t("c3d.progLoad");
        w.run = Some(Running { cancel, prog, rx });
    }

    /// G-Code-Einstellungen der App: Drehrichtung, eigene Zeilen, Umrichter über M8
    fn cam_text(&self, w: &CamWin, st: &Settings, table: bool, foreign: bool) -> Result<String, String> {
        let job = gcode::Job { project: &self.project, settings: st, tx: &self.tx, grbl: None };
        let change = |n: usize, t: bool, f: bool| job.tool_change(n, t, f);
        let spindle = if st.get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
        let own = st.get("cnc_craft_gcode_lines");
        let mill = st.get("cnc_craft_mill_spindle");
        let g = rc::GcCtx { table, foreign, spindle, own: own.as_deref(), mill_spindle: mill.as_deref(), change: &change };
        rc::gcode(w.paths.as_deref().unwrap_or(&[]), &w.c, &w.tools, &w.name, &g, &self.tx)
    }

    fn cam_done(&mut self, w: &mut CamWin, paths: Vec<cam3d::Path>) {
        let gp = rc::to_gcode_paths(&paths);
        w.paths = Some(gp);
        let st = Settings::load();
        match self.cam_text(w, &st, false, false) {
            Ok(text) => {
                w.gcode = text;
                let s = rc::stats(w.paths.as_deref().unwrap_or(&[]), &w.c, &w.tools);
                let n = paths.len();
                w.info = rc::result_text(n, s, &self.tx);
                let l = w.gcode.split('\n').count();
                self.log(self.tx.tv("c3d.done", &[("n", n.to_string()), ("l", l.to_string())]));
            }
            Err(e) => {
                w.paths = None;
                w.info = self.tx.tv("c3d.error", &[("e", e)]);
            }
        }
    }

    /// Speichern wie die App: mit der gewählten Steuerung neu geschrieben (withPost), dann postedText
    fn cam_save(&mut self, w: &CamWin) {
        let st = Settings::load();
        let post = gcode::ActivePost::of(&st, true);
        let (table, foreign) = (post.rewrite() && post.tool_table, post.rewrite());
        let neutral = match self.cam_text(w, &st, table, foreign) {
            Ok(t) => t,
            Err(e) => return self.log(self.tx.tv("c3d.error", &[("e", e)])),
        };
        let base = strip_ext(&w.name);
        self.save_posted(&neutral, &post, &format!("{base}-3d.gcode"));
    }

    /// Datei mit dem Post-Prozessor speichern (postedText, Dialog, schreiben). Schickt nichts an die Maschine
    pub(crate) fn save_posted(&mut self, neutral: &str, post: &gcode::ActivePost, name: &str) {
        let mut log = vec![];
        let text = gcode::posted_text(neutral, post, &self.tx, &mut log);
        for l in log {
            self.log(l);
        }
        let Some(text) = text else { return };
        let exts = post.extensions();
        let exts: Vec<&str> = exts.iter().map(String::as_str).collect();
        let mut d = crate::filedlg::FileDialog::new().set_title(self.tx.t("rp.saveGcode")).add_filter(self.tx.t("stream.dlgFilter"), &exts).set_file_name(post.file_name(name));
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(p) = d.save_file() else { return };
        let msg = match std::fs::write(&p, text.as_bytes()) {
            Ok(()) => self.tx.tv("gcw.saved", &[("p", p.display().to_string())]),
            Err(e) => self.tx.tv("gcw.saveError", &[("e", e.to_string())]),
        };
        self.log(msg);
    }

    /// G-Code als Job bereitlegen wie jr_load_text: Prüfungen in run.rs, es startet nichts. true = geladen
    pub(crate) fn load_text_job(&mut self, name: &str, text: &str) -> bool {
        let st = Settings::load();
        let spin = crate::spindlestart::stored(st.get(crate::spindlestart::KEY).as_deref());
        let inp = crate::run::LoadIn {
            text,
            name,
            mode: "mill",
            print: crate::run::fingerprint(&self.project),
            s_max: gcode::laser_s_max(&st, &self.tx),
            spin,
            rotary: crate::gcodesteps::Rotary::load(&st).on,
        };
        let (out, loaded) = self.runner.load(&mut self.link, inp, &self.tx);
        for l in out {
            self.log(l);
        }
        match loaded {
            Some(t) => {
                self.on_job_loaded(name, &t);
                true
            }
            None => false,
        }
    }
}

/// name.replace(/\.[^.]+$/, "")
pub(crate) fn strip_ext(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => &name[..i],
        _ => name,
    }
}

fn self_form(ui: &mut egui::Ui, tx: &Texts, w: &mut ReliefWin) {
    let image = matches!(w.src, Src::Image { .. });
    let fields: &[rc::Field] = if image { &rc::IMAGE_FIELDS } else { &rc::VECTOR_FIELDS };
    let put = |ui: &mut egui::Ui, w: &mut ReliefWin, f: &rc::Field| {
        let unit = if f.6.is_empty() { "" } else { "mm" };
        if let Some(v) = num_row(ui, &tx.t(f.1), &if f.2.is_empty() { String::new() } else { tx.t(f.2) }, w.o.n(f.0), f.5, unit) {
            rc::input(&mut w.o, &w.src, f.0, v);
        }
    };
    if image {
        crate::theme::section(ui, &tx.t("rlf.secSize"));
        for f in &fields[..2] {
            put(ui, w, f);
        }
        let mut keep = w.o.b("keep");
        if ui.checkbox(&mut keep, tx.t("rlf.keep")).changed() {
            w.o.set("keep", keep.into());
            rc::keep_on(&mut w.o, &w.src);
        }
        crate::theme::section(ui, &tx.t("rlf.secHeight"));
        for f in &fields[2..7] {
            put(ui, w, f);
        }
        let mut inv = w.o.b("invert");
        if ui.checkbox(&mut inv, tx.t("rlf.invert")).changed() {
            w.o.set("invert", inv.into());
        }
        crate::theme::section(ui, &tx.t("rlf.secEdge"));
        for f in &fields[7..] {
            put(ui, w, f);
        }
        pick(ui, tx, w, "fadeTo", "rlf.fadeTo", &[("top", "rlf.fadeTo.top"), ("bottom", "rlf.fadeTo.bottom")]);
    } else {
        crate::theme::section(ui, &tx.t("rlf.secHeight"));
        put(ui, w, &fields[0]);
        pick(ui, tx, w, "vProfile", "rlf.profile", &[("round", "rlf.profile.round"), ("slope", "rlf.profile.slope"), ("dome", "rlf.profile.dome")]);
        for f in &fields[1..] {
            put(ui, w, f);
        }
    }
    pick(ui, tx, w, "detail", "rlf.detail", &[("low", "rlf.detail.low"), ("mid", "rlf.detail.mid"), ("high", "rlf.detail.high")]);
}

fn pick(ui: &mut egui::Ui, tx: &Texts, w: &mut ReliefWin, key: &str, label: &str, opts: &[(&str, &str)]) {
    let now = w.o.s(key);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tx.t(label)).color(TEXT));
        let shown = opts.iter().find(|o| o.0 == now).map_or(now.clone(), |o| tx.t(o.1));
        egui::ComboBox::from_id_salt(("rlf", key)).selected_text(shown).show_ui(ui, |ui| {
            for (v, k) in opts {
                if ui.selectable_label(now == *v, tx.t(k)).clicked() {
                    w.o.set(key, (*v).into());
                }
            }
        });
    });
}

/// Felder des 3D-Fensters; true = etwas geändert
fn cam_form(ui: &mut egui::Ui, tx: &Texts, w: &mut CamWin) -> bool {
    let ch = std::cell::Cell::new(false);
    let tools = w.tools.clone();
    let c = &mut w.c;
    let num = |ui: &mut egui::Ui, c: &mut Cam, k: &str, label: &str, step: f64, unit: &str| {
        if let Some(v) = num_row(ui, &tx.t(label), "", c.val(k), step, unit) {
            if rc::cam_input(c, k, v) {
                ch.set(true);
            }
        }
    };
    crate::theme::section(ui, &tx.t("c3d.model"));
    num(ui, c, "x0", "c3d.posX", 0.5, "mm");
    num(ui, c, "y0", "c3d.posY", 0.5, "mm");
    num(ui, c, "sizeX", "c3d.sizeX", 0.5, "mm");
    num(ui, c, "sizeY", "c3d.sizeY", 0.5, "mm");
    let mut keep = c.keep;
    if ui.checkbox(&mut keep, tx.t("c3d.keep")).changed() {
        c.keep = keep;
    }
    num(ui, c, "height", "c3d.height", 0.1, "mm");
    num(ui, c, "thick", "c3d.thick", 0.1, "mm");

    let tool_pick = |ui: &mut egui::Ui, id: &mut Value, salt: &str| -> bool {
        let mut changed = false;
        let shown = rc::tool(&tools, id).map(CamWin::tool_label).unwrap_or_default();
        egui::ComboBox::from_id_salt(("c3d-tool", salt)).width(300.0).selected_text(shown).show_ui(ui, |ui| {
            for t in &tools {
                let tid = t.get("id").cloned().unwrap_or(Value::Null);
                if ui.selectable_label(*id == tid, CamWin::tool_label(t)).clicked() && *id != tid {
                    *id = tid;
                    changed = true;
                }
            }
        });
        changed
    };
    ui.add_space(4.0);
    let mut on = c.rough;
    if ui.checkbox(&mut on, egui::RichText::new(tx.t("c3d.rough")).strong()).changed() {
        c.rough = on;
        ch.set(true);
    }
    if c.rough {
        if tool_pick(ui, &mut c.rough_tool, "rough") {
            rc::tool_defaults(c, &tools, true);
            ch.set(true);
        }
        num(ui, c, "roughDown", "c3d.stepDown", 0.1, "mm");
        num(ui, c, "roughOver", "c3d.stepOver", 0.1, "mm");
        num(ui, c, "allow", "c3d.allow", 0.05, "mm");
        for (v, label, tip) in [(&mut c.flats, "c3d.flats", "c3d.flatsTip"), (&mut c.adaptive, "c3d.adaptive", "c3d.adaptiveTip")] {
            if ui.checkbox(v, tx.t(label)).on_hover_text(tx.t(tip)).changed() {
                ch.set(true);
            }
        }
    }
    ui.add_space(4.0);
    let mut on = c.finish;
    if ui.checkbox(&mut on, egui::RichText::new(tx.t("c3d.finish")).strong()).changed() {
        c.finish = on;
        ch.set(true);
    }
    if c.finish {
        if tool_pick(ui, &mut c.finish_tool, "finish") {
            rc::tool_defaults(c, &tools, false);
            ch.set(true);
        }
        num(ui, c, "finishOver", "c3d.stepOver", 0.05, "mm");
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tx.t("c3d.dir")).color(TEXT));
            let shown = rc::DIRS.iter().find(|d| d.0 == c.dir).map_or(c.dir.clone(), |d| tx.t(d.1));
            egui::ComboBox::from_id_salt("c3d-dir").selected_text(shown).show_ui(ui, |ui| {
                for (v, k) in rc::DIRS {
                    if ui.selectable_label(c.dir == v, tx.t(k)).clicked() && c.dir != v {
                        c.dir = v.to_string();
                        ch.set(true);
                    }
                }
            });
        });
        if c.dir == "z" {
            ui.label(egui::RichText::new(tx.t("c3d.dirZHint")).color(MUTED).small());
        }
        if c.dir == "angle" {
            num(ui, c, "angle", "c3d.angle", 5.0, "°");
        }
        if ui.checkbox(&mut c.curved, tx.t("c3d.curved")).on_hover_text(tx.t("c3d.curvedTip")).changed() {
            ch.set(true);
        }
        num(ui, c, "tol", "c3d.tol", 0.005, "mm");
        if !c.rough {
            num(ui, c, "finishDown", "c3d.stepDown", 0.1, "mm");
            ui.label(egui::RichText::new(tx.t("c3d.finishStepHint")).color(MUTED).small());
        }
        num(ui, c, "slopeMin", "c3d.slopeMin", 5.0, "°");
        num(ui, c, "slopeMax", "c3d.slopeMax", 5.0, "°");
        ui.label(egui::RichText::new(tx.t("c3d.slopeHint")).color(MUTED).small());
    }
    ch.get()
}
