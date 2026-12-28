//! FENSTER „3D-FRÄSEN“ FÜR EIN MODELL im Probestück (Rechnung in modelcam.rs / modelrot.rs, Bild in modelview.rs),
//! geöffnet aus dem Fenster „3D-Modell“ (stlwin.rs) oder aus dem Fenster „Relief“ (reliefwin.rs). Wie src-ui/cam3dw.rs + c3dh.rs: links Drehachse (rundum / mehrere
//! Seiten), Lage und Größe, Materialdicke, Außenkante freifräsen, von beiden Seiten, nur gewählte Flächen, Schruppen und
//! Schlichten mit Restbearbeitung, Neigung, Richtung, Gravieren der gewählten Formen auf der Fläche; rechts das 3D-Bild
//! (vorher das Modell auf dem Bett – Klick wählt Flächen –, danach das Fräsergebnis aus dem G-Code) mit Material.
//! Rechnen im Hintergrund, dann „Als Job laden“ (Prüfungen in run.rs, es startet nichts), „G-Code speichern“,
//! „Simulation“ (zeigt nur) und „Rohteil planen“ (facewin.rs; danach ist das Material dünner).
use crate::imgwin::no_icons;
use crate::jsmath::js_num;
use crate::meshview::MeshView;
use crate::modelcam::{self as mc, MCam, Picks};
use crate::modelrot::{self as mr, Field, RotSet};
use crate::reliefcam::{self as rc};
use crate::reliefwin::{num_row, warn_lines};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT};
use crate::view3dwin::Built;
use crate::{cam3d, carvesim, facepick, facewin, gcode, gcode3d, twoside3d, App};
use eframe::egui;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

/// höchstens so viele Zellen im Fräsergebnis (App 5 Mio., hier wie die 3D-Ansicht view3dwin.rs)
const MAX_CELLS: f64 = 1_200_000.0;

/// Fortschritt: Anteil, Abschnitt („rough“/„finish“), bei mehreren Seiten Seite k von n
#[derive(Clone, Default)]
struct Prog {
    f: f64,
    stage: String,
    side: Option<(usize, f64)>,
}

/// fertig gerechnet: flach (Bahnen aus cam3d.rs), rundum (Bahnen + letztes Höhenfeld), mehrere Seiten
enum Done {
    Flat(Vec<cam3d::Path>),
    /// nur der Umriss von oben, für die Zeichnung
    Outline(Vec<cam3d::Ring>),
    Wrap(Vec<gcode3d::Path>, Option<(Field, Vec<f32>)>),
    Index(Vec<gcode3d::Path>),
}

struct Running {
    cancel: Arc<AtomicBool>,
    prog: Arc<Mutex<Prog>>,
    rx: mpsc::Receiver<Result<Done, String>>,
}

/// Fräsergebnis aus dem G-Code im eigenen Faden
struct Carving {
    stop: Arc<AtomicBool>,
    prog: Arc<Mutex<f64>>,
    rx: mpsc::Receiver<Option<carvesim::CarveResult>>,
}

pub struct ModelCamWin {
    name: String,
    tools: Vec<Value>,
    m: MCam,
    rs: RotSet,
    run: Option<Running>,
    side: Option<twoside3d::Side>,
    paths: Option<Vec<gcode3d::Path>>,
    /// „wrap“ / „index“ = mit Drehachse gerechnet (gespeichert wird dann genau dieser G-Code)
    rot_kind: &'static str,
    gcode: String,
    info: String,
    warn: Vec<String>,
    /// gewählte Dreiecke (sortiert) und die Nachbarschaft dazu (beim ersten Klick gerechnet)
    picked: Vec<u32>,
    near: Option<facepick::Mesh>,
    near_rx: Option<NearRx>,
    /// Klicks, die auf die Nachbarschaft warten (Dreieck)
    clicked: Vec<usize>,
    /// Modell auf der Drehachse: Schlüssel, Dreiecke, größter Radius
    rmesh: Option<(String, Vec<f32>, f64)>,
    mat: String,
    view: MeshView,
    /// Bild: None = neu aufbauen
    scene: Option<Built>,
    /// rundum: letztes Höhenfeld (Ergebnis auf dem Zylinder)
    preview: Option<(Field, Vec<f32>)>,
    carving: Option<Carving>,
    /// Ergebnis aus dem G-Code statt des Modells
    result: Option<Built>,
    face: Option<facewin::FaceWin>,
    /// Material gewechselt: Ergebnis neu zeigen
    carve_again: bool,
    /// gleich rechnen (look_cam3d)
    look: String,
}

/// Name in der Werkzeug-Auswahl (tools in cam3dw.rs): Name, Durchmesser, Art
fn tool_label(t: &Value, tx: &Texts) -> String {
    let s = |k: &str| t.get(k).map(crate::jobtext::js_string).unwrap_or_default();
    format!("{} · Ø{} · {}", crate::simtab::clean_line(&s("name")), s("diameter"), tx.t(&format!("tl.type.{}", s("type"))))
}

/// Nachbarschaft der Dreiecke im eigenen Faden (bei einem feinen Relief sind es Millionen)
type NearRx = mpsc::Receiver<facepick::Mesh>;

enum Act {
    None,
    Close,
    Compute,
    Load,
    Save,
    Sim,
    Face,
    Outline,
    Dia(f64),
}

impl ModelCamWin {
    fn new(name: String, tools: Vec<Value>, m: MCam, rs: RotSet, mat: String) -> Self {
        ModelCamWin {
            name,
            tools,
            m,
            rs,
            run: None,
            side: None,
            paths: None,
            rot_kind: "",
            gcode: String::new(),
            info: String::new(),
            warn: vec![],
            picked: vec![],
            near: None,
            near_rx: None,
            clicked: vec![],
            rmesh: None,
            mat,
            view: MeshView::default(),
            scene: None,
            preview: None,
            carving: None,
            result: None,
            face: None,
            carve_again: false,
            look: String::new(),
        }
    }
    /// Eingabe geändert: Ergebnis weg, wieder das Modell zeigen
    fn stale(&mut self) {
        if let Some(r) = self.run.take() {
            r.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(c) = self.carving.take() {
            c.stop.store(true, Ordering::Relaxed);
        }
        self.paths = None;
        self.gcode.clear();
        self.info.clear();
        self.warn.clear();
        self.preview = None;
        self.result = None;
        self.scene = None;
        self.rot_kind = "";
    }
    fn keep(&self) {
        let mut s = crate::natstore::Store::load();
        s.set(rc::CAM_KEY, self.m.stored_text());
        let _ = s.save();
    }
    /// Modell auf der Drehachse (neu, wenn Achse oder Länge sich ändert)
    fn rot_mesh(&mut self) -> &(String, Vec<f32>, f64) {
        let key = mr::mesh_key(&self.m);
        if self.rmesh.as_ref().is_none_or(|r| r.0 != key) {
            let (t, max_r, _) = mr::mesh(&self.m);
            self.rmesh = Some((key, t, max_r));
        }
        self.rmesh.as_ref().expect("rotary mesh")
    }
    fn picks(&self, lines: Vec<Vec<[f64; 2]>>) -> Picks {
        Picks { faces: self.picked.clone(), lines }
    }
    /// Klick ins Bild: Fläche dazu oder wieder weg (pick in c3dh.rs)
    fn pick(&mut self, o: [f64; 3], d: [f64; 3]) {
        if !self.m.b("facesOn") || self.run.is_some() || !self.m.flat() {
            return;
        }
        // im Bild steht das Fräsergebnis: erst wieder das Modell zeigen
        if !self.gcode.is_empty() {
            return self.stale();
        }
        let side = mc::side(&self.m, &self.tools);
        let Some(t) = facepick::hit(&crate::modelview::view_pos(&self.m, side.as_ref()), o, d) else { return };
        self.clicked.push(t);
        if self.near.is_none() && self.near_rx.is_none() {
            let (pos, (txn, rx)) = (self.m.pos.clone(), mpsc::channel());
            std::thread::spawn(move || {
                let _ = txn.send(facepick::Mesh::new(&pos));
            });
            self.near_rx = Some(rx);
        }
    }
    /// Klicks einarbeiten, sobald die Nachbarschaft da ist. true = es wird noch gerechnet
    fn pick_poll(&mut self) -> bool {
        if let Some(rx) = &self.near_rx {
            match rx.try_recv() {
                Ok(m) => {
                    self.near = Some(m);
                    self.near_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.near_rx = None;
                    self.clicked.clear();
                }
            }
        }
        let list = std::mem::take(&mut self.clicked);
        if let (Some(mesh), false) = (&self.near, list.is_empty()) {
            for t in list {
                let patch = mesh.patch(t, self.m.n("fang"));
                facepick::toggle(&mut self.picked, t as u32, &patch);
            }
            self.stale();
        }
        false
    }
}

/// Material der Materialansicht, sonst Birke (mat_of in c3dh.rs, view_mesh in rlfh.rs)
pub(crate) fn view_mat(st: &Settings) -> String {
    st.get("cnc_craft_material_view")
        .filter(|v| !v.is_empty() && v != "off" && crate::mattable::table().as_array().is_some_and(|l| l.iter().any(|x| x["id"] == json!(v))))
        .unwrap_or_else(|| "birch".into())
}

impl App {
    /// Bett steht auf Drehbank: Relief, Foto und 3D-Fräsen gibt es dort nicht
    pub(crate) fn lathe_bed(&self) -> bool {
        self.project.bed_mode(self.project.active) == "lathe"
    }

    /// aus dem Fenster „3D-Modell“: Dreiecke in Blickrichtung
    pub(crate) fn open_model_cam(&mut self, name: String, pos: Vec<f32>) {
        self.open_cam_with(name, |tools, stored| mc::defaults(&pos, tools, stored));
    }

    /// aus dem Fenster „Gedrehter Stab“: gleich „Rundum“ an der Drehachse
    pub(crate) fn open_rod_cam(&mut self, name: String, pos: Vec<f32>, r: &crate::twistrod::Rod) {
        self.open_cam_with(name, |tools, stored| {
            let mut m = mc::defaults(&pos, tools, stored);
            crate::twistwin::setup_cam(&mut m, r);
            m
        });
    }

    /// aus dem Fenster „Relief“: dasselbe Fenster mit den Werten des Reliefs (cam3d_open mit `relief`)
    pub(crate) fn open_relief_cam(&mut self, name: String, p: rc::Preset, preview: Vec<f32>) {
        self.open_cam_with(name, |tools, stored| mc::relief_defaults(p, preview, tools, stored));
    }

    fn open_cam_with(&mut self, name: String, start: impl FnOnce(&[Value], Option<&Value>) -> MCam) {
        // an der Drehbank gibt es kein 3D-Fräsen (isLathe in cam3d_open)
        if self.lathe_bed() {
            return self.log(self.tx.t("deco.onlyMill"));
        }
        let st = Settings::load();
        let tools = gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_mill();
        let stored = st.json(rc::CAM_KEY);
        let mut m = start(&tools, stored.as_ref());
        let rs = RotSet::load(&st, &self.tx);
        m.rot_on = rs.on;
        // ein noch offenes Fenster samt seiner Rechnung beenden
        if let Some(mut old) = self.st.models.cam.take() {
            old.stale();
        }
        self.st.models.cam = Some(ModelCamWin::new(name, tools, m, rs, view_mat(&st)));
    }

    /// nur zum Ansehen ohne Maus (pagelook.rs): STL aus CNC_NATIVE_MODEL öffnen, auf Wunsch gleich rechnen
    pub(crate) fn look_cam3d(&mut self, what: &str) {
        let Some(tris) = std::env::var("CNC_NATIVE_MODEL").ok().and_then(|p| std::fs::read(p).ok()).and_then(|b| cam3d::parse_stl(&b).ok()) else { return };
        self.open_model_cam("test.stl".into(), tris.iter().flatten().flatten().map(|v| *v as f32).collect());
        if let Some(w) = self.st.models.cam.as_mut().filter(|_| !what.is_empty()) {
            w.m.set("cut", json!(true));
            w.look = what.into();
        }
    }

    /// … das offene Fenster gleich rechnen lassen
    pub(crate) fn look_cam3d_cut(&mut self) {
        if let Some(w) = self.st.models.cam.as_mut() {
            w.look = "cut".into();
        }
    }

    pub(crate) fn model_cam_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.st.models.cam.take() else { return };
        match w.look.as_str() {
            "cut" => {
                w.look.clear();
                self.model_cam_compute(ctx, &mut w, vec![]);
            }
            "outline" => {
                w.look = "close".into();
                self.model_cam_outline(ctx, &mut w);
            }
            _ => {}
        }
        self.model_cam_poll(ctx, &mut w);
        if w.look == "close" && w.run.is_none() {
            return;
        }
        if w.pick_poll() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
        // Linien zum Gravieren: gewählte Formen der Zeichnung
        let lines = mc::engrave_lines(&self.ed.selected(&self.project));
        let tx = &self.tx;
        let mut act = Act::None;
        let mut open = true;
        let title = format!("{} – {}", no_icons(&tx.t("c3d.title")), crate::simtab::clean_line(&w.name));
        let max_r = if w.m.flat() { 0.0 } else { w.rot_mesh().2 };
        let warns = if w.run.is_none() {
            let rs = w.rs.clone();
            mc::warnings(&mut w.m, &w.tools, tx, Some((&rs, max_r)))
        } else {
            vec![]
        };
        if w.scene.is_none() && w.result.is_none() {
            let rt = if w.m.flat() { None } else { Some(w.rot_mesh().1.clone()) };
            w.scene = Some(crate::modelview::model_scene(&w.m, &w.tools, &w.mat, &w.picked, rt.as_deref()));
        }
        let mut ray = None;
        crate::theme::window(title).id(egui::Id::unique("model-cam-win")).open(&mut open).collapsible(false).default_width(1000.0).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(430.0 + crate::theme::BAR);
                    ui.label(egui::RichText::new(tx.t("c3d.toolHint")).color(MUTED).small());
                    let (changed, a) = {
                        let mut sa = crate::theme::roll_area(ui, "mc-form", crate::theme::tall(ctx, 560.0, 70.0));
                        if w.look == "form" {
                            sa = sa.stick_to_bottom(true);
                        }
                        sa.show(ui, |ui| form(ui, tx, &mut w, lines.len())).inner
                    };
                    if changed {
                        w.stale();
                        w.keep();
                    }
                    if !matches!(a, Act::None) {
                        act = a;
                    }
                });
                ui.vertical(|ui| {
                    let built = w.result.as_ref().or(w.scene.as_ref());
                    let empty = Built::default();
                    let b = built.unwrap_or(&empty);
                    let items = b.items();
                    ray = w.view.ui_pick(ui, crate::theme::fit(ctx, egui::vec2(520.0, 440.0), egui::vec2(500.0, 280.0)), &items, &b.lines);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(tx.t("rot.material")).color(TEXT));
                        let table = crate::mattable::table();
                        let list = table.as_array().cloned().unwrap_or_default();
                        let cur = w.mat.clone();
                        crate::controls::combo("mc-mat").selected_text(tx.t(&format!("mat3d.{cur}"))).height(400.0).show_ui(ui, |ui| {
                            let mut group = String::new();
                            for m in &list {
                                let g = m["group"].as_str().unwrap_or("");
                                if g != group {
                                    group = g.to_string();
                                    ui.label(egui::RichText::new(tx.t(&format!("mat3d.g.{g}"))).color(MUTED).small());
                                }
                                let id = m["id"].as_str().unwrap_or("");
                                if ui.selectable_label(cur == id, tx.t(&format!("mat3d.{id}"))).clicked() && cur != id {
                                    w.mat = id.to_string();
                                    w.scene = None;
                                    if w.result.is_some() {
                                        w.result = None;
                                        w.carve_again = true;
                                    }
                                }
                            }
                        });
                    });
                    let info = if w.info.is_empty() && w.gcode.is_empty() && w.run.is_none() { tx.t("c3d.hintView") } else { w.info.clone() };
                    ui.add(egui::Label::new(egui::RichText::new(info).color(TEXT)).wrap());
                    warn_lines(ui, &warns);
                    warn_lines(ui, &w.warn);
                });
            });
            // violett ist immer der nächste Schritt: erst rechnen, dann laden
            use crate::pagelook::{button_w, footer_full, Tone};
            let (busy, has) = (w.run.is_some(), !w.gcode.is_empty() && w.run.is_none());
            let main = tx.t(if busy { "c3d.cancel" } else if has { "c3d.load" } else { "c3d.compute" });
            let (mut extra, mut ways) = (None, None);
            let left = |ui: &mut egui::Ui| {
                if w.m.flat() && button_w(ui, &no_icons(&tx.t("face.btn")), Tone::Plain, true, 61.0).on_hover_text(tx.t("face.btnTip")).clicked() {
                    ways = Some(Act::Face);
                }
                if w.m.flat() && !busy && button_w(ui, &tx.t("nat.cut3.curve"), Tone::Plain, true, 61.0).on_hover_text(tx.t("nat.cut3.curveTip")).clicked() {
                    ways = Some(Act::Outline);
                }
            };
            let (close, go) = footer_full(ui, &tx.t("dlg.close"), &main, if busy { Tone::Danger } else { Tone::Primary }, true, left, |ui| {
                if button_w(ui, &tx.t("c3d.save"), Tone::Plain, has, 61.0).clicked() {
                    extra = Some(Act::Save);
                }
                if button_w(ui, &tx.t("nat.c3d.sim"), Tone::Plain, has, 61.0).on_hover_text(tx.t("nat.c3d.simTip")).clicked() {
                    extra = Some(Act::Sim);
                }
                if has && button_w(ui, &tx.t("c3d.compute"), Tone::Plain, true, 61.0).clicked() {
                    extra = Some(Act::Compute);
                }
            });
            if let Some(a) = extra.or(ways) {
                act = a;
            }
            if go {
                match &w.run {
                    Some(r) => r.cancel.store(true, Ordering::Relaxed),
                    None => act = if has { Act::Load } else { Act::Compute },
                }
            }
            if close {
                act = Act::Close;
            }
        });
        if let Some((o, d)) = ray {
            w.pick(o, d);
        }
        if !open {
            act = Act::Close;
        }
        if std::mem::take(&mut w.carve_again) {
            self.model_cam_result(ctx, &mut w);
        }
        let job_name = |w: &ModelCamWin| self.tx.tv("c3d.jobName", &[("name", mc::job_name(&w.m, &w.tools, &w.name, &self.tx))]);
        match act {
            Act::Close => {
                if let Some(r) = &w.run {
                    r.cancel.store(true, Ordering::Relaxed);
                }
                if let Some(c) = &w.carving {
                    c.stop.store(true, Ordering::Relaxed);
                }
                w.keep();
                return;
            }
            Act::Compute => self.model_cam_compute(ctx, &mut w, lines),
            Act::Load => {
                let name = job_name(&w);
                if self.load_text_job(&name, &w.gcode) {
                    let n = w.gcode.split('\n').count();
                    self.log(self.tx.tv("c3d.loaded", &[("n", n.to_string())]));
                }
            }
            Act::Save => self.model_cam_save(&w),
            Act::Outline => self.model_cam_outline(ctx, &mut w),
            Act::Sim => {
                let name = job_name(&w);
                self.sim_load_text(&name, w.gcode.clone());
                self.st.page = crate::shell::Page::Sim;
            }
            Act::Face => {
                let start = facewin::Start {
                    x0: w.m.n("x0"),
                    y0: w.m.n("y0"),
                    w: w.m.n("sizeX"),
                    h: w.m.n("sizeY"),
                    thick: w.m.n("thick"),
                    height: w.m.n("height"),
                    spoil: false,
                    bed: None,
                };
                match facewin::open(start, &self.project, &Settings::load(), &self.tx) {
                    Ok(f) => w.face = Some(facewin::FaceWin::new(f)),
                    Err(e) => self.log(e),
                }
            }
            Act::Dia(v) => {
                // setRotary({ diameter }) – nur in die Datei des Probestücks
                let st = Settings::load();
                let mut r = crate::rpjob::rotary_load(&st);
                let patch = json!({ "diameter": v });
                crate::rpjob::rotary_set(&mut r, patch.as_object().expect("patch"));
                crate::rpanel::store_keys(self, &[("cnc_craft_rotary", r.to_string())]);
                w.rs = RotSet::load(&Settings::load(), &self.tx);
                w.stale();
            }
            Act::None => {}
        }
        self.model_cam_face(ctx, &mut w);
        self.st.models.cam = Some(w);
    }

    /// Fenster „Rohteil planen“: nach dem Laden ist das Material um zweimal die Tiefe dünner (face in c3dh.rs)
    fn model_cam_face(&mut self, ctx: &egui::Context, w: &mut ModelCamWin) {
        let Some(mut f) = w.face.take() else { return };
        match f.ui(ctx, &self.tx) {
            facewin::Act::None => w.face = Some(f),
            facewin::Act::Close => {}
            facewin::Act::Load => {
                let spindle = if Settings::load().get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
                let Some(g) = f.f.gcode(&self.tx, spindle) else { return w.face = Some(f) };
                let mut own = crate::natstore::Store::load();
                own.set(facewin::KEY, f.f.stored());
                if let Err(e) = own.save() {
                    self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                }
                let name = f.f.job_name(&self.tx);
                if self.load_text_job(&name, &g) {
                    self.log(f.f.loaded(&self.tx));
                    let t = (w.m.n("thick") - 2.0 * f.f.get("depth")).max(0.1);
                    mc::input(&mut w.m, "thick", rc::fix2(t));
                    w.stale();
                    w.keep();
                } else {
                    w.face = Some(f);
                }
            }
        }
    }

    /// Rechnung und Fräsergebnis abholen
    fn model_cam_poll(&mut self, ctx: &egui::Context, w: &mut ModelCamWin) {
        if let Some(r) = &w.run {
            match r.rx.try_recv() {
                Ok(res) => {
                    w.run = None;
                    match res {
                        Ok(done) => self.model_cam_done(ctx, w, done),
                        Err(e) => w.info = error_text(&e, &self.tx),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => w.run = None,
                Err(mpsc::TryRecvError::Empty) => {
                    let p = r.prog.lock().map(|g| g.clone()).unwrap_or_default();
                    let key = if p.stage == "finish" { "c3d.progFinish" } else { "c3d.progRough" };
                    let b = if p.stage == "cut" { self.tx.t("nat.cut3.prog") } else { self.tx.tv(key, &[("p", js_num(crate::jsmath::js_round(p.f * 100.0)))]) };
                    w.info = match p.side {
                        Some((k, n)) => format!("{} · {b}", self.tx.tv("r3d.progSide", &[("k", (k + 1).to_string()), ("n", js_num(n))])),
                        None => b,
                    };
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }
        if let Some(c) = &w.carving {
            match c.rx.try_recv() {
                Ok(res) => {
                    w.carving = None;
                    if let Some(r) = res {
                        let mut b = crate::view3dwin::carve_scene(&r, &w.mat, w.m.n("thick").max(0.2), None);
                        b.info.clear();
                        w.result = Some(b);
                        self.model_cam_info(w);
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => w.carving = None,
                Err(mpsc::TryRecvError::Empty) => {
                    let f = c.prog.lock().map(|g| *g).unwrap_or(0.0);
                    w.info = self.tx.tv("v3d.carving", &[("p", js_num(crate::jsmath::js_round(f * 100.0)))]);
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }
    }

    fn model_cam_compute(&mut self, ctx: &egui::Context, w: &mut ModelCamWin, lines: Vec<Vec<[f64; 2]>>) {
        w.stale();
        let pk = w.picks(lines);
        if let Some(m) = mc::refuse_with(&w.m, &w.tools, &self.tx, &pk) {
            // leer = die Warnungen über den Knöpfen sagen schon, was fehlt
            if !m.is_empty() {
                w.warn = vec![m];
            }
            return;
        }
        if !w.m.flat() && mr::blocking(&w.m, &w.rs) {
            return;
        }
        w.keep();
        let cancel = Arc::new(AtomicBool::new(false));
        let prog = Arc::new(Mutex::new(Prog { f: 0.0, stage: "rough".into(), side: None }));
        let (txc, rx) = mpsc::channel();
        let (c2, p2, ctx2) = (cancel.clone(), prog.clone(), ctx.clone());
        let pr = move |f: f64, s: &str, side: Option<(usize, f64)>| {
            if let Ok(mut g) = p2.lock() {
                *g = Prog { f, stage: s.to_string(), side };
            }
        };
        match w.m.rot().as_str() {
            "wrap" => {
                let (a, b) = mr::wrap_fields(&w.m, &w.tools, &w.rs);
                let head = mr::wrap_head(&w.m, &w.rs, a.as_ref(), b.as_ref());
                let tris = w.rot_mesh().1.clone();
                std::thread::spawn(move || {
                    let r = (|| -> Result<Done, String> {
                        let model = rc::model(&tris)?;
                        let mut data = vec![];
                        let mut last = None;
                        for (f, stage) in [(a, "rough"), (b, "finish")] {
                            let Some(f) = f else { continue };
                            let job = f.job()?;
                            let h = cam3d::rotary_field(&model, &job, &c2, &|p: f64, _: &str| pr(p, stage, None))?;
                            if c2.load(Ordering::Relaxed) {
                                return Err("cancelled".into());
                            }
                            data.extend_from_slice(&h);
                            last = Some((f, h));
                        }
                        Ok(Done::Wrap(mr::wrap_paths(&head, &data)?, last))
                    })();
                    let _ = txc.send(if c2.load(Ordering::Relaxed) { Err("cancelled".to_string()) } else { r });
                    ctx2.request_repaint();
                });
            }
            "index" => {
                let base = w.rot_mesh().1.clone();
                let sides = mr::index_sides(&w.m, &w.tools, &w.rs, &base);
                let (n, _) = mr::index_degs(&w.m);
                let rs = w.rs.clone();
                std::thread::spawn(move || {
                    let r = (|| -> Result<Done, String> {
                        let mut per = vec![];
                        for s in &sides {
                            pr(0.0, "rough", Some((s.k, n)));
                            let model = rc::model(&s.tris)?;
                            let job: cam3d::Job = serde_json::from_value(s.job.clone()).map_err(|e| e.to_string())?;
                            let k = s.k;
                            let paths = cam3d::compute(&model, &job, &c2, &|p: f64, st: &str| pr(p, st, Some((k, n))))?;
                            if c2.load(Ordering::Relaxed) {
                                return Err("cancelled".into());
                            }
                            per.push(mr::index_paths(s, &rs, &paths));
                        }
                        Ok(Done::Index(mr::index_merge(per)))
                    })();
                    let _ = txc.send(if c2.load(Ordering::Relaxed) { Err("cancelled".to_string()) } else { r });
                    ctx2.request_repaint();
                });
            }
            _ => {
                let (pos, job, side) = match mc::compute_input_with(&w.m, &w.tools, &pk) {
                    Ok(x) => x,
                    Err(e) => {
                        w.info = self.tx.tv("c3d.error", &[("e", e)]);
                        return;
                    }
                };
                w.side = side;
                std::thread::spawn(move || {
                    let r = rc::model(&pos).and_then(|tris| cam3d::compute(&tris, &job, &c2, &|p: f64, s: &str| pr(p, s, None)));
                    let r = if c2.load(Ordering::Relaxed) { Err("cancelled".to_string()) } else { r.map(Done::Flat) };
                    let _ = txc.send(r);
                    ctx2.request_repaint();
                });
            }
        }
        w.info = self.tx.t("c3d.progLoad");
        w.run = Some(Running { cancel, prog, rx });
    }

    /// Umriss des Modells von oben im Hintergrund rechnen; danach kommt er in die Zeichnung
    fn model_cam_outline(&mut self, ctx: &egui::Context, w: &mut ModelCamWin) {
        let cancel = Arc::new(AtomicBool::new(false));
        let (txc, rx) = mpsc::channel();
        let (c2, ctx2) = (cancel.clone(), ctx.clone());
        let pos: Vec<f32> = w.m.pos.iter().map(|v| *v as f32).collect();
        let [x0, y0, size_x, size_y, height] = ["x0", "y0", "sizeX", "sizeY", "height"].map(|k| w.m.n(k));
        std::thread::spawn(move || {
            let r = rc::model(&pos).and_then(|t| cam3d::outline(&t, &cam3d::Place { x0, y0, size_x, size_y, height }, &c2)).map(Done::Outline);
            let _ = txc.send(r);
            ctx2.request_repaint();
        });
        w.run = Some(Running { cancel, prog: Arc::new(Mutex::new(Prog { f: 0.0, stage: "cut".into(), side: None })), rx });
    }

    fn model_cam_text(&self, w: &ModelCamWin, st: &Settings, table: bool, foreign: bool) -> Result<String, String> {
        let job = gcode::Job { project: &self.project, settings: st, tx: &self.tx, grbl: None };
        let change = |n: usize, t: bool, f: bool| job.tool_change(n, t, f);
        let spindle = if st.get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
        let own = st.get("cnc_craft_gcode_lines");
        let mill = st.get("cnc_craft_mill_spindle");
        let g = rc::GcCtx { table, foreign, spindle, own: own.as_deref(), mill_spindle: mill.as_deref(), change: &change };
        let name = mc::job_name(&w.m, &w.tools, &w.name, &self.tx);
        let paths = w.paths.as_deref().unwrap_or(&[]);
        match w.rot_kind {
            "wrap" => mr::wrap_gcode(paths, &w.m, &w.tools, &w.rs, &name, &g, &self.tx),
            "index" => mr::index_gcode(paths, &w.m, &w.tools, &w.rs, &name, &g, &self.tx),
            _ => rc::gcode_ex(paths, &mc::as_cam(&w.m), &w.tools, &name, &g, &self.tx, &mc::extra(&w.m, &w.tools, "")),
        }
    }

    /// Zeile nach dem Rechnen: Bahnen, Längen, Zeit (bei zwei Seiten mit dem Hinweis dazu)
    fn model_cam_info(&self, w: &mut ModelCamWin) {
        let gp = w.paths.as_deref().unwrap_or(&[]);
        let s = rc::stats_ex(gp, &mc::as_cam(&w.m), &w.tools, &mc::extra(&w.m, &w.tools, w.rot_kind));
        let mut info = rc::result_text(gp.len(), s, &self.tx);
        let cut: Vec<_> = gp.iter().filter(|p| p.kind == 3).collect();
        if !cut.is_empty() {
            let m = cut.iter().map(|p| gcode3d::path_len(p)).sum::<f64>() / 1000.0;
            info = format!("{info}\n{}", self.tx.tv("nat.cut3.info", &[("n", cut.len().to_string()), ("m", crate::jsmath::to_fixed(m, 1))]));
        }
        let hint = mc::two_hint(&w.m, &w.tools, &self.tx);
        if !hint.is_empty() {
            info = format!("{info}\n{hint}");
        }
        w.info = info;
    }

    fn model_cam_done(&mut self, ctx: &egui::Context, w: &mut ModelCamWin, done: Done) {
        let (gp, kind) = match done {
            Done::Flat(paths) => (mc::finish_paths(&w.m, &w.tools, w.side.as_ref(), &paths), ""),
            Done::Wrap(p, last) => {
                w.preview = last;
                (p, "wrap")
            }
            Done::Index(p) => (p, "index"),
            Done::Outline(r) => {
                let shapes = mc::outline_shapes(&r, &mut self.seed);
                let n = shapes.len();
                self.ed.add(&mut self.project, shapes);
                self.refresh(false);
                w.info = self.tx.tv("nat.cut3.curveDone", &[("n", n.to_string())]);
                return self.log(w.info.clone());
            }
        };
        let n = gp.len();
        w.paths = Some(gp);
        w.rot_kind = kind;
        let st = Settings::load();
        match self.model_cam_text(w, &st, false, false) {
            Ok(text) => {
                w.gcode = text;
                self.model_cam_info(w);
                let l = w.gcode.split('\n').count();
                self.log(self.tx.tv("c3d.done", &[("n", n.to_string()), ("l", l.to_string())]));
                self.model_cam_result(ctx, w);
            }
            Err(e) => {
                w.paths = None;
                w.rot_kind = "";
                if kind == "wrap" {
                    // die Umrechnung auf die Drehachse geht nicht: Meldung bei den Warnungen
                    w.warn = vec![e];
                } else {
                    w.info = self.tx.tv("c3d.error", &[("e", e)]);
                }
            }
        }
    }

    /// Fräsergebnis zeigen (simulate in c3dh.rs): flach aus dem G-Code, rundum auf dem Zylinder, mehrere Seiten das Modell
    fn model_cam_result(&mut self, ctx: &egui::Context, w: &mut ModelCamWin) {
        if w.gcode.is_empty() {
            return;
        }
        match w.rot_kind {
            "wrap" => {
                if let Some((f, h)) = &w.preview {
                    let r = mr::wrap_preview(f, h, w.rs.r());
                    let mut b = crate::view3dwin::carve_scene(&r, &w.mat, 0.0, Some((w.rs.diameter, false)));
                    b.info.clear();
                    w.result = Some(b);
                } else {
                    let t = w.rot_mesh().1.clone();
                    w.result = Some(crate::modelview::index_scene(&w.mat, &t));
                }
            }
            "index" => {
                let t = w.rot_mesh().1.clone();
                w.result = Some(crate::modelview::index_scene(&w.mat, &t));
            }
            _ => {
                let kinds: Vec<u32> = w.paths.as_deref().unwrap_or(&[]).iter().map(|p| p.kind).collect();
                let tools = crate::modelview::carve_tools(&w.m, &w.tools, &kinds);
                let text = w.gcode.clone();
                let stop = Arc::new(AtomicBool::new(false));
                let prog = Arc::new(Mutex::new(0.0));
                let (txc, rx) = mpsc::channel();
                let (s2, p2, ctx2) = (stop.clone(), prog.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let job = carvesim::Job { tools, max_cells: Some(MAX_CELLS) };
                    let r = carvesim::carve(&text, &job, &mut |f| {
                        if let Ok(mut g) = p2.lock() {
                            *g = f;
                        }
                        ctx2.request_repaint();
                        !s2.load(Ordering::Relaxed)
                    });
                    let _ = txc.send(if s2.load(Ordering::Relaxed) { None } else { r });
                    ctx2.request_repaint();
                });
                if let Some(c) = w.carving.replace(Carving { stop, prog, rx }) {
                    c.stop.store(true, Ordering::Relaxed);
                }
                return;
            }
        }
        self.model_cam_info(w);
    }

    fn model_cam_save(&mut self, w: &ModelCamWin) {
        let st = Settings::load();
        let post = gcode::ActivePost::of(&st, true);
        let (table, foreign) = (post.rewrite() && post.tool_table, post.rewrite());
        // mit Drehachse genau der gezeigte G-Code (die App erzeugt ihn dann nicht neu)
        let neutral = if w.rot_kind.is_empty() {
            match self.model_cam_text(w, &st, table, foreign) {
                Ok(t) => t,
                Err(e) => return self.log(self.tx.tv("c3d.error", &[("e", e)])),
            }
        } else {
            w.gcode.clone()
        };
        self.save_posted(&neutral, &post, &mc::file_name(&w.m, &w.tools, &w.name));
    }
}

/// Meldung nach einem Fehler beim Rechnen (compute in c3dh.rs)
fn error_text(e: &str, tx: &Texts) -> String {
    if e.contains("cancelled") {
        tx.t("c3d.cancelled")
    } else if e.contains("no area") {
        tx.t("c3d.errArea")
    } else if e.contains("no outline") {
        tx.t("nat.cut3.none")
    } else if e.contains("engrave needs") {
        tx.t("c3d.engraveNeedsFinish")
    } else if e.contains("invalid slope") {
        tx.t("c3d.slopeBad")
    } else {
        tx.tv("c3d.error", &[("e", e.to_string())])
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
        crate::controls::combo(("mc-choice", k)).selected_text(shown).show_ui(ui, |ui| {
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

/// Formular links. Antwort: Werte geändert, Knopf im Formular (Durchmesser der Drehachse)
fn form(ui: &mut egui::Ui, tx: &Texts, w: &mut ModelCamWin, n_lines: usize) -> (bool, Act) {
    let ch = std::cell::Cell::new(false);
    let mut act = Act::None;
    let tools = w.tools.clone();
    let flat = w.m.flat();
    let two_on = mc::two(&w.m, &tools).is_some();
    let rs = w.rs.clone();
    let n_picked = w.picked.len();
    let mut clear = false;
    let mut refit = false;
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
        let r = crate::controls::check(ui, &mut on, text);
        let r = if tip.is_empty() { r } else { r.on_hover_text(tx.t(tip)) };
        if r.changed() {
            m.set(k, json!(on));
            ch.set(true);
        }
    };
    let hint = |ui: &mut egui::Ui, text: &str| {
        ui.add(egui::Label::new(egui::RichText::new(text).color(MUTED).small()).wrap());
    };
    // Werkzeug (rest = mit „— (alles)“)
    let tool_pick = |ui: &mut egui::Ui, m: &mut MCam, k: &str, rest: bool| -> bool {
        let id = m.v(k);
        let shown = rc::tool(&tools, &id).map(|t| tool_label(t, tx)).unwrap_or_else(|| if rest { tx.t("c3d.restNone") } else { String::new() });
        let mut changed = false;
        crate::controls::combo(("mc-tool", k)).width(if rest { 220.0 } else { 300.0 }).selected_text(shown).show_ui(ui, |ui| {
            if rest && ui.selectable_label(!crate::gcode::truthy(Some(&id)), tx.t("c3d.restNone")).clicked() && crate::gcode::truthy(Some(&id)) {
                m.set(k, json!(""));
                changed = true;
            }
            for t in &tools {
                let tid = t.get("id").cloned().unwrap_or(Value::Null);
                if ui.selectable_label(id == tid, tool_label(t, tx)).clicked() && id != tid {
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

    // Drehachse: rundum / mehrere Seiten (nur, wenn sie eingeschaltet ist)
    if rs.on {
        crate::theme::section(ui, &tx.t("rot.title"));
        let modes = [("flat", tx.t("r3d.mode.flat")), ("wrap", tx.t("r3d.mode.wrap")), ("index", tx.t("r3d.mode.index"))];
        if choice(ui, tx, m, "rmode", "rot.title", &modes) {
            ch.set(true);
            refit = true;
        }
        if m.s("rmode") != "flat" {
            let ax = [("0", "X".to_string()), ("1", "Y".to_string()), ("2", "Z".to_string())];
            let before = m.s("raxis");
            if choice(ui, tx, m, "raxis", "r3d.axis", &ax) {
                let a: usize = m.s("raxis").parse().unwrap_or(0);
                m.set("raxis", json!(a));
                if before != m.s("raxis") {
                    m.set("rlen", json!(rc::fix2(m.span[a.min(2)])));
                }
                ch.set(true);
                refit = true;
            }
            num(ui, m, "rlen");
            if let Some(v) = num_row(ui, &tx.t("rot.dia"), "", rs.diameter, 0.1, "mm") {
                if v > 0.0 {
                    act = Act::Dia(v);
                }
            }
            num(ui, m, "rcore");
            if m.s("rmode") == "index" {
                num(ui, m, "rsides");
            }
            hint(ui, &mr::hint(m, &rs, tx));
        }
    } else {
        hint(ui, &tx.t("r3d.offHint"));
    }

    if flat {
        crate::theme::section(ui, &tx.t("c3d.model"));
        for k in ["x0", "y0", "sizeX", "sizeY"] {
            num(ui, m, k);
        }
        check(ui, m, "keep", "c3d.keep", "", false);
        num(ui, m, "height");
        num(ui, m, "thick");
        check(ui, m, "margin", "c3d.margin", "c3d.marginTip", false);

        // von beiden Seiten: nur für ein Modell (bei einem Relief blendet auch die App den Block aus)
        if m.relief.is_none() {
            ui.add_space(4.0);
            check(ui, m, "two", "c3d.two", "c3d.twoTip", true);
        }
        if m.relief.is_none() && m.b("two") {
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
            hint(ui, &mc::two_hint(m, &tools, tx));
        }

        ui.add_space(4.0);
        check(ui, m, "facesOn", "c3d.faces", "c3d.facesTip", true);
        if m.b("facesOn") {
            hint(ui, &if n_picked == 0 { tx.t("c3d.facesHint") } else { tx.tv("c3d.facesN", &[("n", n_picked.to_string())]) });
            num(ui, m, "fang");
            num(ui, m, "fmore");
            if ui.button(tx.t("c3d.facesClear")).clicked() {
                clear = true;
            }
        }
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
        if flat {
            check(ui, m, "flats", "c3d.flats", "c3d.flatsTip", false);
            check(ui, m, "adaptive", "c3d.adaptive", "c3d.adaptiveTip", false);
            rest_row(ui, m, "roughRest");
        }
    }
    ui.add_space(4.0);
    check(ui, m, "finish", "c3d.finish", "", true);
    if m.b("finish") {
        if tool_pick(ui, m, "finishTool", false) {
            m.tool_defaults(&tools, false);
            ch.set(true);
        }
        num(ui, m, "finishOver");
        if flat {
            let dirs: Vec<(&str, String)> = rc::DIRS.iter().map(|d| (d.0, tx.t(d.1))).collect();
            if choice(ui, tx, m, "dir", "c3d.dir", &dirs) {
                ch.set(true);
            }
            let dir = m.s("dir");
            if dir == "z" {
                hint(ui, &tx.t("c3d.dirZHint"));
            }
            if dir == "angle" {
                num(ui, m, "angle");
            }
            check(ui, m, "curved", "c3d.curved", "c3d.curvedTip", false);
        } else if m.s("rmode") == "wrap" && choice(ui, tx, m, "rdir", "c3d.dir", &[("x", tx.t("r3d.dirX")), ("around", tx.t("r3d.dirAround"))]) {
            ch.set(true);
        }
        num(ui, m, "tol");
        if !m.b("rough") {
            num(ui, m, "finishDown");
            hint(ui, &tx.t("c3d.finishStepHint"));
        }
        if flat {
            num(ui, m, "slopeMin");
            num(ui, m, "slopeMax");
            hint(ui, &tx.t("c3d.slopeHint"));
            rest_row(ui, m, "finishRest");
        }
    }

    // Gravieren auf der Fläche (flach, nicht von beiden Seiten)
    if flat && !two_on {
        ui.add_space(4.0);
        check(ui, m, "engrave", "c3d.engrave", "c3d.engraveTip", true);
        if m.b("engrave") {
            if tool_pick(ui, m, "engraveTool", false) {
                ch.set(true);
            }
            num(ui, m, "engraveDepth");
            num(ui, m, "engraveDown");
            hint(ui, &if n_lines == 0 { tx.t("c3d.engraveNone") } else { tx.tv("c3d.engraveN", &[("n", n_lines.to_string())]) });
        }
    }
    // Ausschneiden mit Haltestegen (flach, nicht von beiden Seiten)
    if flat && !two_on {
        ui.add_space(4.0);
        check(ui, m, "cut", "nat.cut3.title", "nat.cut3.tip", true);
        if m.b("cut") {
            let id = m.v("cutTool");
            let shown = m.cut_tool(&tools).map(|t| tool_label(t, tx)).unwrap_or_default();
            crate::controls::combo("mc-tool-cut").width(300.0).selected_text(shown).show_ui(ui, |ui| {
                for t in tools.iter().filter(|t| t["type"].as_str().is_some_and(|k| mc::CUT_TYPES.contains(&k))) {
                    if ui.selectable_label(id == t["id"], tool_label(t, tx)).clicked() && id != t["id"] {
                        m.set("cutTool", t["id"].clone());
                        m.cut_defaults(&tools);
                        ch.set(true);
                    }
                }
            });
            num(ui, m, "cutDown");
            num(ui, m, "cutThrough");
            check(ui, m, "cutInner", "nat.cut3.inner", "nat.cut3.innerTip", false);
            num(ui, m, "cutTabs");
            if m.n("cutTabs") > 0.0 {
                num(ui, m, "cutTabW");
                num(ui, m, "cutTabH");
            }
            hint(ui, &tx.tv("nat.cut3.hint", &[("d", js_num(mc::cut_depth(m)))]));
        }
    }
    let changed = ch.get();
    if clear {
        w.picked.clear();
        w.clicked.clear();
    }
    if refit {
        w.view = MeshView::default();
    }
    (changed || clear, act)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts_of(s: &egui::Shape, out: &mut Vec<String>) {
        match s {
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|x| texts_of(x, out)),
            _ => {}
        }
    }

    /// Relief im Fenster des Modells: Restbearbeitung, Flächen, Gravieren und Drehachse sind da, „von beiden Seiten“ nicht
    #[test]
    fn a_relief_gets_the_whole_form_without_two_sides() {
        let tools = vec![
            json!({ "id": "e6", "name": "Flat 6", "type": "endmill", "diameter": 6, "stepZ": 2 }),
            json!({ "id": "b3", "name": "Ball 3", "type": "ball", "diameter": 3, "stepZ": 1 }),
        ];
        let gray: Vec<f32> = (0..600).map(|i| (i % 30) as f32 / 29.0).collect();
        let src = rc::Src::Image { small: gray.clone(), gray, w: 30, h: 20, pw: 30, ph: 20, exact: false };
        let mut o = rc::ReliefOpts::load(None);
        o.set("detail", json!("low"));
        let p = rc::preset(&o, &src).unwrap();
        let small = rc::preview_mesh(&o, &src, p.thick);
        let (pos, st) = (p.pos.clone(), Settings::from_map(Default::default()));
        let tx = Texts::new("de");
        let draw = |m: MCam, on: bool| {
            let mut rs = RotSet::load(&st, &tx);
            rs.on = on;
            let mut w = ModelCamWin::new("r".into(), tools.clone(), m, rs, "birch".into());
            w.m.rot_on = on;
            let mut out = vec![];
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 2400.0))), ..Default::default() };
            let ctx = egui::Context::default();
            let f = ctx.run_ui(input, |ui| {
                let _ = form(ui, &tx, &mut w, 0);
            });
            f.shapes.iter().for_each(|s| texts_of(&s.shape, &mut out));
            (w, out)
        };
        let has = |l: &[String], k: &str| l.iter().any(|t| *t == tx.t(k));
        let (mut w, l) = draw(mc::relief_defaults(p, small, &tools, None), true);
        for k in ["c3d.margin", "c3d.faces", "c3d.engrave", "c3d.restAfter", "r3d.mode.flat"] {
            assert!(has(&l, k), "{k} fehlt: {l:?}");
        }
        assert!(!has(&l, "c3d.two"));
        assert!(l.iter().any(|t| t.starts_with("Flat 6 · Ø6 · ")), "{l:?}");
        let (_, l) = draw(mc::defaults(&pos, &tools, None), false);
        assert!(has(&l, "c3d.two"));
        // Flächenwahl: Klick von oben wählt, sobald die Nachbarschaft im Hintergrund fertig ist
        w.m.set("facesOn", json!(true));
        w.pick([50.0, 40.0, 100.0], [0.0, 0.0, -1.0]);
        for _ in 0..500 {
            if !w.pick_poll() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!w.picked.is_empty());
    }

    /// alle Texte des Fensters gibt es in jeder Sprache
    #[test]
    fn texts_exist() {
        const USED: &[&str] = &[
            "c3d.title", "c3d.toolHint", "rot.title", "r3d.mode.flat", "r3d.mode.wrap", "r3d.mode.index", "r3d.axis", "rot.dia", "r3d.offHint", "r3d.hintWrap",
            "r3d.hintIndex", "r3d.hintAlongY", "c3d.faces", "c3d.facesTip", "c3d.facesHint", "c3d.facesN", "c3d.facesClear", "c3d.noFaces", "c3d.engrave",
            "c3d.engraveTip", "c3d.engraveN", "c3d.engraveNone", "c3d.engraveNeedsFinish", "r3d.dirX", "r3d.dirAround", "r3d.progSide", "r3d.needRound",
            "r3d.warnBig", "r3d.warnCore", "r3d.needA", "v3d.carving", "rot.material", "c3d.hintView", "face.btn", "face.btnTip", "c3d.errArea", "c3d.slopeBad",
            "c3d.cancelled", "c3d.error", "deco.onlyMill", "c3d.engraveDepth", "c3d.facesAngle", "c3d.facesMore", "r3d.len", "r3d.core", "r3d.sides", "nat.c3d.sim",
            "nat.cut3.title", "nat.cut3.tip", "nat.cut3.through", "nat.cut3.inner", "nat.cut3.innerTip", "nat.cut3.tabs", "nat.cut3.tabW", "nat.cut3.tabH", "nat.cut3.hint",
            "nat.cut3.noTool", "nat.cut3.tabHigh", "nat.cut3.noTabs", "nat.cut3.flute", "nat.cut3.gc", "nat.cut3.info", "nat.cut3.prog", "nat.cut3.none", "nat.cut3.curve",
            "nat.cut3.curveTip", "nat.cut3.curveDone",
        ];
        for l in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let t = Texts::new(l);
            let missing: Vec<&str> = USED.iter().copied().filter(|k| !t.has(k)).collect();
            assert!(missing.is_empty(), "{l}: {missing:?}");
        }
        for k in ["rlen", "rcore", "rsides", "fang", "fmore", "engraveDepth", "engraveDown"] {
            assert!(!field(k).0.is_empty(), "{k}");
        }
    }
}
