//! FENSTER „3D-FRÄSEN“ FÜR EIN MODELL im Probestück (Rechnung in modelcam.rs), geöffnet aus dem Fenster „3D-Modell“
//! (stlwin.rs). Wie src-ui/cam3dw.rs beim flachen Fräsen: Lage und Größe, Materialdicke, Außenkante freifräsen, von beiden
//! Seiten (Seite, Wenden, Trennhöhe, Haltestege, Passstifte), Schruppen und Schlichten mit Restbearbeitung, Neigung,
//! Richtung. Rechnen im Hintergrund, dann „Als Job laden“ (Prüfungen in run.rs, es startet nichts), „G-Code speichern“
//! und „Simulation“ (zeigt nur). Ohne Drehachse, Flächenwahl und Gravieren (nur in der App).
use crate::imgwin::no_icons;
use crate::jsmath::js_num;
use crate::modelcam::{self as mc, MCam};
use crate::reliefcam::{self as rc};
use crate::reliefwin::{num_row, warn_lines, CamWin, Running};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT};
use crate::{cam3d, gcode, gcode3d, twoside3d, App};
use eframe::egui;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

pub struct ModelCamWin {
    name: String,
    tools: Vec<Value>,
    m: MCam,
    run: Option<Running>,
    side: Option<twoside3d::Side>,
    paths: Option<Vec<gcode3d::Path>>,
    gcode: String,
    info: String,
    warn: Vec<String>,
}

enum Act {
    None,
    Close,
    Compute,
    Load,
    Save,
    Sim,
}

impl ModelCamWin {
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
        s.set(rc::CAM_KEY, self.m.stored_text());
        let _ = s.save();
    }
}

impl App {
    /// aus dem Fenster „3D-Modell“: Dreiecke in Blickrichtung
    pub(crate) fn open_model_cam(&mut self, name: String, pos: Vec<f32>) {
        let st = Settings::load();
        let tools = gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_now();
        let stored = st.json(rc::CAM_KEY);
        let m = mc::defaults(&pos, &tools, stored.as_ref());
        self.st.models.cam = Some(ModelCamWin { name, tools, m, run: None, side: None, paths: None, gcode: String::new(), info: String::new(), warn: vec![] });
    }

    pub(crate) fn model_cam_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.st.models.cam.take() else { return };
        if let Some(r) = &w.run {
            match r.rx.try_recv() {
                Ok(res) => {
                    w.run = None;
                    match res {
                        Ok(paths) => self.model_cam_done(&mut w, paths),
                        Err(e) => w.info = if e == "cancelled" { self.tx.t("c3d.cancelled") } else { self.tx.tv("c3d.error", &[("e", e)]) },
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
        let mut act = Act::None;
        let mut open = true;
        let title = format!("{} – {}", no_icons(&tx.t("c3d.title")), crate::simtab::clean_line(&w.name));
        let warns = if w.run.is_none() { mc::warnings(&mut w.m, &w.tools, tx) } else { vec![] };
        egui::Window::new(title).id(egui::Id::unique("model-cam-win")).open(&mut open).collapsible(false).default_width(440.0).show(ctx, |ui| {
            ui.label(egui::RichText::new(tx.t("c3d.toolHint")).color(MUTED).small());
            let changed = egui::ScrollArea::vertical().max_height(540.0).show(ui, |ui| form(ui, tx, &mut w)).inner;
            if changed {
                w.stale();
                w.keep();
            }
            ui.separator();
            warn_lines(ui, &warns);
            warn_lines(ui, &w.warn);
            if !w.info.is_empty() {
                ui.label(egui::RichText::new(&w.info).color(TEXT));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(tx.t("dlg.close")).clicked() {
                    act = Act::Close;
                }
                if w.run.is_some() {
                    if ui.button(tx.t("c3d.cancel")).clicked() {
                        if let Some(r) = &w.run {
                            r.cancel.store(true, Ordering::Relaxed);
                        }
                    }
                } else if ui.button(egui::RichText::new(tx.t("c3d.compute")).strong()).clicked() {
                    act = Act::Compute;
                }
                let has = !w.gcode.is_empty() && w.run.is_none();
                if ui.add_enabled(has, egui::Button::new(tx.t("c3d.load"))).clicked() {
                    act = Act::Load;
                }
                if ui.add_enabled(has, egui::Button::new(tx.t("c3d.save"))).clicked() {
                    act = Act::Save;
                }
                if ui.add_enabled(has, egui::Button::new(tx.t("nat.c3d.sim"))).on_hover_text(tx.t("nat.c3d.simTip")).clicked() {
                    act = Act::Sim;
                }
            });
        });
        if !open {
            act = Act::Close;
        }
        let job_name = || self.tx.tv("c3d.jobName", &[("name", mc::job_name(&w.m, &w.tools, &w.name, &self.tx))]);
        match act {
            Act::Close => {
                if let Some(r) = &w.run {
                    r.cancel.store(true, Ordering::Relaxed);
                }
                w.keep();
                return;
            }
            Act::Compute => self.model_cam_compute(ctx, &mut w),
            Act::Load => {
                let name = job_name();
                if self.load_text_job(&name, &w.gcode) {
                    let n = w.gcode.split('\n').count();
                    self.log(self.tx.tv("c3d.loaded", &[("n", n.to_string())]));
                }
            }
            Act::Save => self.model_cam_save(&w),
            Act::Sim => {
                let name = job_name();
                self.sim_load_text(&name, w.gcode.clone());
                self.st.page = crate::shell::Page::Sim;
            }
            Act::None => {}
        }
        self.st.models.cam = Some(w);
    }

    fn model_cam_compute(&mut self, ctx: &egui::Context, w: &mut ModelCamWin) {
        w.stale();
        if let Some(m) = mc::refuse(&w.m, &w.tools, &self.tx) {
            // leer = die Warnungen über den Knöpfen sagen schon, was fehlt
            if !m.is_empty() {
                w.warn = vec![m];
            }
            return;
        }
        w.keep();
        let (pos, job, side) = match mc::compute_input(&w.m, &w.tools) {
            Ok(x) => x,
            Err(e) => {
                w.info = self.tx.tv("c3d.error", &[("e", e)]);
                return;
            }
        };
        w.side = side;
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

    fn model_cam_text(&self, w: &ModelCamWin, st: &Settings, table: bool, foreign: bool) -> Result<String, String> {
        let job = gcode::Job { project: &self.project, settings: st, tx: &self.tx, grbl: None };
        let change = |n: usize, t: bool, f: bool| job.tool_change(n, t, f);
        let spindle = if st.get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
        let own = st.get("cnc_craft_gcode_lines");
        let mill = st.get("cnc_craft_mill_spindle");
        let g = rc::GcCtx { table, foreign, spindle, own: own.as_deref(), mill_spindle: mill.as_deref(), change: &change };
        let name = mc::job_name(&w.m, &w.tools, &w.name, &self.tx);
        rc::gcode(w.paths.as_deref().unwrap_or(&[]), &mc::as_cam(&w.m), &w.tools, &name, &g, &self.tx)
    }

    fn model_cam_done(&mut self, w: &mut ModelCamWin, paths: Vec<cam3d::Path>) {
        let gp = mc::finish_paths(&w.m, &w.tools, w.side.as_ref(), &paths);
        let n = gp.len();
        w.paths = Some(gp);
        let st = Settings::load();
        match self.model_cam_text(w, &st, false, false) {
            Ok(text) => {
                w.gcode = text;
                let s = rc::stats(w.paths.as_deref().unwrap_or(&[]), &mc::as_cam(&w.m), &w.tools);
                let mut info = rc::result_text(n, s, &self.tx);
                let hint = mc::two_hint(&w.m, &w.tools, &self.tx);
                if !hint.is_empty() {
                    info = format!("{info}\n{hint}");
                }
                w.info = info;
                let l = w.gcode.split('\n').count();
                self.log(self.tx.tv("c3d.done", &[("n", n.to_string()), ("l", l.to_string())]));
            }
            Err(e) => {
                w.paths = None;
                w.info = self.tx.tv("c3d.error", &[("e", e)]);
            }
        }
    }

    fn model_cam_save(&mut self, w: &ModelCamWin) {
        let st = Settings::load();
        let post = gcode::ActivePost::of(&st, true);
        let (table, foreign) = (post.rewrite() && post.tool_table, post.rewrite());
        let neutral = match self.model_cam_text(w, &st, table, foreign) {
            Ok(t) => t,
            Err(e) => return self.log(self.tx.tv("c3d.error", &[("e", e)])),
        };
        self.save_posted(&neutral, &post, &mc::file_name(&w.m, &w.tools, &w.name));
    }
}

fn field(k: &str) -> (&'static str, f64, &'static str) {
    mc::NUMS.iter().find(|f| f.0 == k).map(|f| (f.1, f.2, f.3)).unwrap_or(("", 0.1, "mm"))
}

/// Auswahl aus festen Werten (Schlüssel, Text). true = geändert
fn choice(ui: &mut egui::Ui, tx: &Texts, m: &mut MCam, k: &str, label: &str, opts: &[(&str, String)]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tx.t(label)).color(TEXT));
        let cur = m.s(k);
        let shown = opts.iter().find(|o| o.0 == cur).map_or(cur.clone(), |o| o.1.clone());
        egui::ComboBox::from_id_salt(("mc-choice", k)).selected_text(shown).show_ui(ui, |ui| {
            for (v, t) in opts {
                if ui.selectable_label(cur == *v, t).clicked() && cur != *v {
                    m.set(k, json!(v));
                    changed = true;
                }
            }
        });
    });
    changed
}

fn form(ui: &mut egui::Ui, tx: &Texts, w: &mut ModelCamWin) -> bool {
    let ch = std::cell::Cell::new(false);
    let tools = w.tools.clone();
    let m = &mut w.m;
    let num = |ui: &mut egui::Ui, m: &mut MCam, k: &str| {
        let (label, step, unit) = field(k);
        if let Some(v) = num_row(ui, &tx.t(label), "", m.n(k), step, unit) {
            if mc::input(m, k, v) {
                ch.set(true);
            }
        }
    };
    let check = |ui: &mut egui::Ui, m: &mut MCam, k: &str, label: &str, tip: &str, strong: bool| {
        let mut on = m.b(k);
        let text = if strong { egui::RichText::new(tx.t(label)).strong() } else { egui::RichText::new(tx.t(label)) };
        let r = ui.checkbox(&mut on, text);
        let r = if tip.is_empty() { r } else { r.on_hover_text(tx.t(tip)) };
        if r.changed() {
            m.set(k, json!(on));
            ch.set(true);
        }
    };
    // Werkzeug (rest = mit „— (alles)“)
    let tool_pick = |ui: &mut egui::Ui, m: &mut MCam, k: &str, rest: bool| -> bool {
        let id = m.v(k);
        let shown = rc::tool(&tools, &id).map(CamWin::tool_label).unwrap_or_else(|| if rest { tx.t("c3d.restNone") } else { String::new() });
        let mut changed = false;
        egui::ComboBox::from_id_salt(("mc-tool", k)).width(if rest { 220.0 } else { 300.0 }).selected_text(shown).show_ui(ui, |ui| {
            if rest && ui.selectable_label(!crate::gcode::truthy(Some(&id)), tx.t("c3d.restNone")).clicked() && crate::gcode::truthy(Some(&id)) {
                m.set(k, json!(""));
                changed = true;
            }
            for t in &tools {
                let tid = t.get("id").cloned().unwrap_or(Value::Null);
                if ui.selectable_label(id == tid, CamWin::tool_label(t)).clicked() && id != tid {
                    m.set(k, tid);
                    changed = true;
                }
            }
        });
        changed
    };
    let rest_row = |ui: &mut egui::Ui, m: &mut MCam, k: &str| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tx.t("c3d.restAfter")).color(TEXT)).on_hover_text(tx.t("c3d.restTip"));
            if tool_pick(ui, m, k, true) {
                ch.set(true);
            }
        });
    };

    crate::theme::section(ui, &tx.t("c3d.model"));
    for k in ["x0", "y0", "sizeX", "sizeY"] {
        num(ui, m, k);
    }
    check(ui, m, "keep", "c3d.keep", "", false);
    num(ui, m, "height");
    num(ui, m, "thick");
    check(ui, m, "margin", "c3d.margin", "c3d.marginTip", false);

    ui.add_space(4.0);
    check(ui, m, "two", "c3d.two", "c3d.twoTip", true);
    if m.b("two") {
        if choice(ui, tx, m, "side", "c3d.twoSide", &[("front", tx.t("c3d.twoFront")), ("back", tx.t("c3d.twoBack"))]) {
            ch.set(true);
        }
        if choice(ui, tx, m, "flip", "c3d.twoFlip", &[("lr", tx.t("c3d.twoLr")), ("fb", tx.t("c3d.twoFb"))]) {
            ch.set(true);
        }
        num(ui, m, "under");
        num(ui, m, "part");
        if choice(ui, tx, m, "tabs", "c3d.twoTabs", &[("0", "0".into()), ("2", "2".into()), ("4", "4".into())]) {
            ch.set(true);
        }
        for k in ["tabW", "tabH", "pinDia", "pinDepth"] {
            num(ui, m, k);
        }
        ui.label(egui::RichText::new(mc::two_hint(m, &tools, tx)).color(MUTED).small());
    }

    ui.add_space(4.0);
    check(ui, m, "rough", "c3d.rough", "", true);
    if m.b("rough") {
        if tool_pick(ui, m, "roughTool", false) {
            m.tool_defaults(&tools, true);
            ch.set(true);
        }
        for k in ["roughDown", "roughOver", "allow"] {
            num(ui, m, k);
        }
        check(ui, m, "flats", "c3d.flats", "c3d.flatsTip", false);
        check(ui, m, "adaptive", "c3d.adaptive", "c3d.adaptiveTip", false);
        rest_row(ui, m, "roughRest");
    }
    ui.add_space(4.0);
    check(ui, m, "finish", "c3d.finish", "", true);
    if m.b("finish") {
        if tool_pick(ui, m, "finishTool", false) {
            m.tool_defaults(&tools, false);
            ch.set(true);
        }
        num(ui, m, "finishOver");
        let dirs: Vec<(&str, String)> = rc::DIRS.iter().map(|d| (d.0, tx.t(d.1))).collect();
        if choice(ui, tx, m, "dir", "c3d.dir", &dirs) {
            ch.set(true);
        }
        let dir = m.s("dir");
        if dir == "z" {
            ui.label(egui::RichText::new(tx.t("c3d.dirZHint")).color(MUTED).small());
        }
        if dir == "angle" {
            num(ui, m, "angle");
        }
        check(ui, m, "curved", "c3d.curved", "c3d.curvedTip", false);
        num(ui, m, "tol");
        if !m.b("rough") {
            num(ui, m, "finishDown");
            ui.label(egui::RichText::new(tx.t("c3d.finishStepHint")).color(MUTED).small());
        }
        num(ui, m, "slopeMin");
        num(ui, m, "slopeMax");
        ui.label(egui::RichText::new(tx.t("c3d.slopeHint")).color(MUTED).small());
        rest_row(ui, m, "finishRest");
    }
    ch.get()
}
