//! FENSTER „3D-MODELL REPARIEREN UND BEARBEITEN“ im Probestück – wie src-ui/mesheditw.rs: Lücken schließen, drehen,
//! spiegeln, in zwei Teile schneiden, einen Körper oder ein zweites Modell anfügen, abziehen oder die Schnittmenge
//! nehmen, als STL speichern. Gerechnet wird in src-tauri/src/meshfix.rs (unverändert eingebunden), im Hintergrund.
//! „Übernehmen“ öffnet das Import-Fenster (stlwin.rs) mit dem neuen Modell (wie reopen in stlins.rs).
//! Nur Anzeige und Datei – an die Maschine geht nichts.
use crate::meshfix::{self as mf, Op, T, V};
use crate::meshview::{Item, MeshView};
use crate::texts::Texts;
use crate::theme::{MUTED, SUCCESS, WARNING};
use crate::App;
use eframe::egui::{self, vec2, Color32};
use std::sync::mpsc;

/// so viele Schritte merkt „Rückgängig“ (UNDO in mesheditw.rs)
const UNDO: usize = 12;
const BLUE: [f32; 3] = [0.55, 0.62, 0.72];
const ORANGE: [f32; 3] = [0.95, 0.45, 0.3];
const YELLOW: [f32; 3] = [0.95, 0.75, 0.25];

/// was links im Formular steht (Form in mesheditw.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub axis: usize,
    pub at: f64,
    pub keep: String,
    pub plane: bool,
    pub kind: String,
    pub a: f64,
    pub b: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub op: String,
    pub angle: f64,
    pub name2: String,
    /// steht die Vorschau des zweiten Körpers im Bild?
    pub ghost: bool,
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Größe X, Y, Z (0 ohne Dreiecke)
fn size_of(t: &[T]) -> V {
    let (lo, hi) = mf::bounds(t);
    [0, 1, 2].map(|k| if lo[k].is_finite() { hi[k] - lo[k] } else { 0.0 })
}

impl Form {
    /// Startwerte beim Öffnen (open in mesheditw.rs)
    pub fn new(cur: &[T]) -> Self {
        let size = size_of(cur);
        Form {
            axis: 2,
            at: r2(size[2] / 2.0),
            keep: "low".into(),
            plane: false,
            kind: "cyl".into(),
            a: 10.0,
            b: 10.0,
            h: r2(size[2].max(1.0)),
            x: r2(size[0] / 2.0),
            y: r2(size[1] / 2.0),
            z: 0.0,
            op: "cut".into(),
            angle: 90.0,
            name2: String::new(),
            ghost: false,
        }
    }
    /// andere Schnitt-Richtung: Lage auf die Mitte (on:change von mesh-axis)
    pub fn set_axis(&mut self, cur: &[T], k: usize) {
        self.axis = k;
        self.plane = true;
        let (lo, hi) = mf::bounds(cur);
        if lo[k].is_finite() {
            self.at = ((hi[k] - lo[k]) * 50.0).round() / 100.0;
        }
    }
}

/// zweiter Körper an seinem Platz (Maße und Lage aus dem Formular) – second() in mesheditw.rs
pub fn second(cur: &[T], f: &Form, file2: Option<&Vec<T>>) -> Vec<T> {
    let mut t = if f.kind == "file" { file2.cloned().unwrap_or_default() } else { mf::body(&f.kind, f.a, f.b, f.h) };
    let lo = mf::bounds(cur).0;
    if lo[0].is_finite() {
        mf::shift(&mut t, [lo[0] + f.x, lo[1] + f.y, lo[2] + f.z]);
    }
    t
}

/// drehen oder spiegeln, danach in die Ecke (place in mesheditw.rs)
pub fn place(cur: &[T], what: &str, axis: usize, angle: f64) -> Vec<T> {
    let mut t = cur.to_vec();
    match what {
        "turn" => {
            // Vierteldrehungen ohne Rundung
            if (angle / 90.0).fract() == 0.0 {
                mf::turn(&mut t, axis, (angle / 90.0) as i32);
            } else {
                mf::rotate(&mut t, axis, angle);
            }
        }
        "mirror" => mf::mirror(&mut t, axis),
        _ => {}
    }
    mf::to_origin(&mut t);
    t
}

/// in zwei Teile schneiden und den gewählten Teil behalten (cut in mesheditw.rs)
pub fn cut_keep(cur: &[T], ax: usize, at: f64, keep: &str) -> Vec<T> {
    let lo = mf::bounds(cur).0;
    let (low, mut high) = mf::cut(cur, ax, lo[ax] + at);
    match keep {
        "low" => low,
        "high" => {
            mf::to_origin(&mut high);
            high
        }
        _ => {
            if low.is_empty() || high.is_empty() {
                return vec![];
            }
            let (a, b) = (mf::bounds(&low), mf::bounds(&high));
            mf::shift(&mut high, [a.1[0] + 10.0 - b.0[0], a.0[1] - b.0[1], a.0[2] - b.0[2]]);
            [low, high].concat()
        }
    }
}

/// mit dem zweiten Körper verrechnen (combine in mesheditw.rs); None = unbekannte Rechenart
pub fn combine(cur: &[T], f: &Form, file2: Option<&Vec<T>>) -> Option<Vec<T>> {
    let op = Op::parse(&f.op)?;
    let b = second(cur, f, file2);
    let b = if f.kind == "file" { mf::repair(&b) } else { b };
    let a = if mf::check(cur).clean() { cur.to_vec() } else { mf::repair(cur) };
    Some(mf::boolean(&a, &b, op))
}

/// Ergebnis einer Änderung annehmen (change in mesheditw.rs): leer = abgelehnt; war das Modell dicht, bleibt es das
/// (rechnerische Splitter an den Schnittkanten werden repariert), nur bei Schritten mit eigener Meldung
pub fn settle(old: &[T], new: Vec<T>, with_msg: bool) -> Option<Vec<T>> {
    if new.is_empty() {
        return None;
    }
    let mut new = new;
    if with_msg && mf::check(old).clean() && !mf::check(&new).clean() {
        let fixed = mf::repair(&new);
        if mf::check(&fixed).clean() {
            new = fixed;
        }
    }
    Some(new)
}

/// zweites Modell aus einer Datei: Dreiecke, repariert wenn nötig, Mitte unten auf 0/0/0 (pick in mesheditw.rs)
pub fn load_second(tx: &Texts, name: &str, bytes: &[u8]) -> Result<Vec<T>, String> {
    let (m, _) = crate::modelcore::read(tx, name, bytes)?;
    second_of(tx, &m)
}

/// dasselbe mit einem schon gelesenen Modell (STEP kommt aus dem Hintergrund, stepjob.rs)
pub fn second_of(tx: &Texts, m: &crate::modelcore::Model) -> Result<Vec<T>, String> {
    let mut t = mf::tris_of(&m.positions);
    if t.is_empty() {
        return Err(tx.t("stl.errNoTriangles"));
    }
    if !mf::check(&t).clean() {
        t = mf::repair(&t);
    }
    let (lo, hi) = mf::bounds(&t);
    mf::shift(&mut t, [-(lo[0] + hi[0]) / 2.0, -(lo[1] + hi[1]) / 2.0, -lo[2]]);
    Ok(t)
}

/// Kopfzeilen: Größe und Zustand (refresh in mesheditw.rs): (Größe, dicht?, Zustand)
pub fn info(tx: &Texts, cur: &[T]) -> (String, bool, String) {
    let c = mf::check(cur);
    let s = size_of(cur);
    let mm = |k: usize| format!("{:.1}", s[k]);
    let info = tx.tv("mesh.info", &[("x", mm(0)), ("y", mm(1)), ("z", mm(2)), ("n", c.triangles.to_string())]);
    let state = if c.clean() {
        tx.t("mesh.tight")
    } else {
        tx.tv("mesh.leaky", &[("h", c.holes.to_string()), ("e", (c.open + c.crowded + c.flipped + c.bad).to_string())])
    };
    (info, c.clean(), state)
}

/// rote Schnittebene als vier Linien (draw in mesheditw.rs)
pub fn plane_lines(cur: &[T], ax: usize, at: f64) -> Vec<(V, V)> {
    if cur.is_empty() {
        return vec![];
    }
    let (lo, hi) = mf::bounds(cur);
    let (i, j) = ((ax + 1) % 3, (ax + 2) % 3);
    let pad = 3.0;
    let c = |u: f64, v: f64| {
        let mut p = [0.0; 3];
        p[ax] = lo[ax] + at;
        p[i] = u;
        p[j] = v;
        p
    };
    let r = [c(lo[i] - pad, lo[j] - pad), c(hi[i] + pad, lo[j] - pad), c(hi[i] + pad, hi[j] + pad), c(lo[i] - pad, hi[j] + pad)];
    (0..4).map(|k| (r[k], r[(k + 1) % 4])).collect()
}

/// laufende Rechnung: Ergebnis (None = leer) und Meldung bei Erfolg
type Job = mpsc::Receiver<(Option<Vec<T>>, Option<&'static str>)>;

pub struct MeshEd {
    pub name: String,
    pub cur: Vec<T>,
    pub undo: Vec<Vec<T>>,
    pub file2: Option<Vec<T>>,
    pub f: Form,
    pub note: String,
    head: (String, bool, String),
    view: MeshView,
    job: Option<Job>,
}

impl MeshEd {
    /// zweites Modell übernehmen, sonst den Grund zeigen
    pub fn take_second(&mut self, name: String, t: Result<Vec<T>, String>) {
        match t {
            Ok(t) => {
                self.file2 = Some(t);
                self.f.name2 = name;
                self.f.ghost = true;
            }
            Err(e) => self.note = e,
        }
    }

    pub fn new(tx: &Texts, name: &str, pos: &[f32]) -> Self {
        let cur = mf::tris_of(pos);
        let f = Form::new(&cur);
        let head = info(tx, &cur);
        MeshEd { name: name.to_string(), cur, undo: vec![], file2: None, f, note: String::new(), head, view: MeshView::default(), job: None }
    }

    /// neues Modell übernehmen (mit Rückgängig)
    pub fn take(&mut self, tx: &Texts, new: Vec<T>) {
        let old = std::mem::replace(&mut self.cur, new);
        self.undo.push(old);
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
        self.head = info(tx, &self.cur);
    }

    pub fn undo(&mut self, tx: &Texts) {
        if let Some(o) = self.undo.pop() {
            self.cur = o;
        }
        self.note.clear();
        self.head = info(tx, &self.cur);
    }

    /// Änderung im Hintergrund rechnen
    fn change(&mut self, tx: &Texts, msg: Option<&'static str>, fun: impl FnOnce(&[T]) -> Vec<T> + Send + 'static) {
        if self.job.is_some() {
            return;
        }
        self.note = tx.t("mesh.busy");
        let cur = self.cur.clone();
        let (s, r) = mpsc::channel();
        std::thread::spawn(move || {
            let new = fun(&cur);
            let _ = s.send((settle(&cur, new, msg.is_some()), msg));
        });
        self.job = Some(r);
    }

    /// fertige Rechnung abholen
    fn poll(&mut self, tx: &Texts) {
        let Some(r) = &self.job else { return };
        match r.try_recv() {
            Ok((res, msg)) => {
                self.job = None;
                match res {
                    Some(t) => {
                        self.take(tx, t);
                        self.note = msg.map(|k| tx.t(k)).unwrap_or_default();
                    }
                    None => self.note = tx.t("mesh.empty"),
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.job = None;
                self.note.clear();
            }
        }
    }
}

enum Act {
    None,
    Close,
    Use,
    Save,
    Pick,
}

/// Zahl mit Einheit; true = geändert
fn num(ui: &mut egui::Ui, label: &str, v: &mut f64, min: f64, unit: &str) -> bool {
    match crate::reliefwin::num_row(ui, label, "", *v, 0.5, unit) {
        Some(n) if n.is_finite() => {
            *v = n.max(min);
            true
        }
        _ => false,
    }
}

impl App {
    /// Fenster öffnen (aus dem Import-Fenster)
    pub(crate) fn mesh_edit_open(&mut self, name: &str, pos: &[f32]) {
        self.st.models.mesh = Some(MeshEd::new(&self.tx, name, pos));
    }

    pub(crate) fn mesh_edit_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.st.models.mesh.take() else { return };
        w.poll(&self.tx);
        if w.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
        let tx = &self.tx;
        let busy = w.job.is_some();
        let mut act = Act::None;
        let mut open = true;
        let title = format!("{}  {}", crate::imgwin::no_icons(&tx.t("mesh.title")), crate::simtab::clean_line(&w.name));
        crate::theme::window(title).id(egui::Id::unique("mesh-edit-win")).open(&mut open).collapsible(false).default_width(980.0).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                egui::ScrollArea::vertical().id_salt("mesh-form").max_height(560.0).show(ui, |ui| {
                    ui.set_width(330.0);
                    ui.add_enabled_ui(!busy, |ui| self_form(ui, tx, &mut w, &mut act));
                });
                ui.vertical(|ui| {
                    let mut items = vec![];
                    let ghost = if w.f.ghost { second(&w.cur, &w.f, w.file2.as_ref()) } else { vec![] };
                    items.push(Item { tris: &w.cur, color: BLUE, look: None });
                    if !ghost.is_empty() {
                        items.push(Item { tris: &ghost, color: if w.f.op == "cut" { ORANGE } else { YELLOW }, look: None });
                    }
                    let red = Color32::from_rgb(255, 89, 89);
                    let lines: Vec<(V, V, Color32)> = if w.f.plane { plane_lines(&w.cur, w.f.axis, w.f.at).into_iter().map(|(a, b)| (a, b, red)).collect() } else { vec![] };
                    let mut view = std::mem::take(&mut w.view);
                    view.ui(ui, vec2(600.0, 440.0), &items, &lines);
                    w.view = view;
                    ui.label(egui::RichText::new(&w.note).color(MUTED));
                    ui.label(egui::RichText::new(tx.t("mesh.hint")).color(MUTED).small());
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    if ui.button(egui::RichText::new(tx.t("mesh.use")).strong()).clicked() {
                        act = Act::Use;
                    }
                    if ui.add_enabled(!w.undo.is_empty(), egui::Button::new(tx.t("mesh.undo"))).clicked() {
                        w.undo(tx);
                    }
                    if ui.button(tx.t("mesh.save")).clicked() {
                        act = Act::Save;
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tx.t("dlg.cancel")).clicked() {
                        act = Act::Close;
                    }
                });
            });
        });
        if !open {
            act = Act::Close;
        }
        match act {
            Act::Close => {}
            Act::Use => {
                // wie apply: Import-Fenster darunter schließen und mit dem neuen Modell wieder öffnen
                let pos = mf::pos_of(&w.cur);
                let (m, line) = crate::modelcore::from_positions(&self.tx, &w.name, pos);
                self.log(line);
                self.st.models.stl = Some(crate::stlwin::StlWin::new(m));
            }
            Act::Save => {
                self.mesh_save(&mut w);
                self.st.models.mesh = Some(w);
            }
            Act::Pick => {
                if let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("stl.dlgTitle")).add_filter(self.tx.t("stl.dlgFilter"), &crate::modelcore::EXTS).pick_file() {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    match std::fs::read(&p) {
                        Ok(b) if crate::stepjob::is_step(&name) => self.step_open(name, b, crate::stepjob::Goal::Second),
                        b => w.take_second(name.clone(), b.map_err(|e| e.to_string()).and_then(|b| load_second(&self.tx, &name, &b))),
                    }
                }
                self.st.models.mesh = Some(w);
            }
            Act::None => self.st.models.mesh = Some(w),
        }
    }

    fn mesh_save(&mut self, w: &mut MeshEd) {
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("stl.saveTitle")).add_filter("STL", &["stl"]).set_file_name("cnc-craft.stl").save_file() else { return };
        let data = mf::stl(&w.cur);
        w.note = match std::fs::write(&p, &data) {
            Ok(()) => self.tx.tv("stl.saved", &[("n", ((data.len() - 84) / 50).to_string()), ("p", p.display().to_string())]),
            Err(e) => format!("{} {e}", self.tx.t("log.error")),
        };
    }
}

/// das Formular links
fn self_form(ui: &mut egui::Ui, tx: &Texts, w: &mut MeshEd, act: &mut Act) {
    ui.label(egui::RichText::new(&w.head.0).color(MUTED));
    ui.label(egui::RichText::new(&w.head.2).color(if w.head.1 { SUCCESS } else { WARNING }));
    if !w.head.1 && ui.add_sized([ui.available_width(), 24.0], egui::Button::new(tx.t("mesh.repair"))).clicked() {
        w.change(tx, Some("mesh.repaired"), |c| mf::repair(c));
    }
    let axes = ["X", "Y", "Z"];
    ui.separator();
    ui.label(egui::RichText::new(tx.t("mesh.place")).strong());
    let mut ang = w.f.angle;
    if num(ui, &tx.t("mesh.angle"), &mut ang, f64::NEG_INFINITY, "°") {
        w.f.angle = ang.clamp(-360.0, 360.0);
    }
    for what in ["turn", "mirror"] {
        ui.horizontal(|ui| {
            for (k, a) in axes.iter().enumerate() {
                if ui.button(format!("{} {a}", tx.t(&format!("mesh.{what}")))).clicked() {
                    let angle = w.f.angle;
                    w.change(tx, None, move |c| place(c, what, k, angle));
                }
            }
        });
    }
    ui.separator();
    ui.label(egui::RichText::new(tx.t("mesh.split")).strong());
    ui.horizontal(|ui| {
        ui.label(tx.t("mesh.axis"));
        let names = [(2usize, "mesh.axisZ"), (0, "mesh.axisX"), (1, "mesh.axisY")];
        let cur = names.iter().find(|n| n.0 == w.f.axis).map_or("", |n| n.1);
        egui::ComboBox::from_id_salt("mesh-axis").selected_text(tx.t(cur)).show_ui(ui, |ui| {
            for (k, key) in names {
                if ui.selectable_label(w.f.axis == k, tx.t(key)).clicked() {
                    let c = w.cur.clone();
                    w.f.set_axis(&c, k);
                }
            }
        });
    });
    if num(ui, &tx.t("mesh.at"), &mut w.f.at, 0.0, "mm") {
        w.f.plane = true;
    }
    combo(ui, "mesh-keep", &tx.t("mesh.keep"), &mut w.f.keep, &[("low", tx.t("mesh.keep.low")), ("high", tx.t("mesh.keep.high")), ("both", tx.t("mesh.keep.both"))]);
    if ui.add_sized([ui.available_width(), 24.0], egui::Button::new(tx.t("mesh.doCut"))).clicked() {
        w.f.plane = true;
        let (ax, at, keep) = (w.f.axis, w.f.at, w.f.keep.clone());
        w.change(tx, Some("mesh.cutDone"), move |c| cut_keep(c, ax, at, &keep));
    }
    ui.separator();
    ui.label(egui::RichText::new(tx.t("mesh.second")).strong());
    let kinds: Vec<(&str, String)> = ["cyl", "box", "cone", "ball", "file"].iter().map(|k| (*k, tx.t(&format!("mesh.kind.{k}")))).collect();
    if combo(ui, "mesh-kind", &tx.t("mesh.kind"), &mut w.f.kind, &kinds) {
        w.f.ghost = true;
    }
    let mut ghost = false;
    if w.f.kind == "file" {
        if ui.add_sized([ui.available_width(), 24.0], egui::Button::new(tx.t("mesh.pick"))).clicked() {
            *act = Act::Pick;
        }
        ui.label(egui::RichText::new(&w.f.name2).color(MUTED));
    } else {
        ghost |= num(ui, &tx.t("mesh.wide"), &mut w.f.a, 0.1, "mm");
        if w.f.kind == "box" {
            ghost |= num(ui, &tx.t("mesh.deep"), &mut w.f.b, 0.1, "mm");
        }
        if w.f.kind != "ball" {
            ghost |= num(ui, &tx.t("mesh.high"), &mut w.f.h, 0.1, "mm");
        }
    }
    ghost |= num(ui, &tx.t("mesh.posX"), &mut w.f.x, f64::NEG_INFINITY, "mm");
    ghost |= num(ui, &tx.t("mesh.posY"), &mut w.f.y, f64::NEG_INFINITY, "mm");
    ghost |= num(ui, &tx.t("mesh.posZ"), &mut w.f.z, f64::NEG_INFINITY, "mm");
    ghost |= combo(ui, "mesh-op", &tx.t("mesh.op"), &mut w.f.op, &[("cut", tx.t("mesh.op.cut")), ("join", tx.t("mesh.op.join")), ("common", tx.t("mesh.op.common"))]);
    if ghost {
        w.f.ghost = true;
    }
    if ui.add_sized([ui.available_width(), 24.0], egui::Button::new(tx.t("mesh.apply"))).clicked() && Op::parse(&w.f.op).is_some() {
        let (f, file2) = (w.f.clone(), w.file2.clone());
        w.change(tx, Some("mesh.opDone"), move |c| combine(c, &f, file2.as_ref()).unwrap_or_default());
        w.f.ghost = false;
    }
}

/// Auswahlliste; true = geändert
fn combo(ui: &mut egui::Ui, id: &str, label: &str, v: &mut String, opts: &[(&str, String)]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        let cur = opts.iter().find(|o| o.0 == v.as_str()).map(|o| o.1.clone()).unwrap_or_default();
        egui::ComboBox::from_id_salt(id).selected_text(cur).width(170.0).show_ui(ui, |ui| {
            for (k, l) in opts {
                if ui.selectable_label(v == k, l).clicked() && v != k {
                    *v = k.to_string();
                    changed = true;
                }
            }
        });
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(s: f64) -> Vec<T> {
        let mut t = mf::body("box", s, s, s);
        mf::to_origin(&mut t);
        t
    }

    #[test]
    fn start_values_like_the_app() {
        let c = cube(20.0);
        let f = Form::new(&c);
        assert_eq!((f.axis, f.at, f.h, f.x, f.y, f.z), (2, 10.0, 20.0, 10.0, 10.0, 0.0));
        assert_eq!((f.keep.as_str(), f.kind.as_str(), f.op.as_str(), f.angle), ("low", "cyl", "cut", 90.0));
        let mut f = f;
        f.set_axis(&c, 0);
        assert_eq!((f.axis, f.at, f.plane), (0, 10.0, true));
    }

    #[test]
    fn mesh_edit_steps_like_the_app() {
        let c = cube(20.0);
        // Vierteldrehung ohne Rundung: der Würfel bleibt in der Ecke
        let t = place(&c, "turn", 2, 90.0);
        let (lo, hi) = mf::bounds(&t);
        assert_eq!((lo, hi), ([0.0; 3], [20.0; 3]));
        // spiegeln bleibt dicht
        assert!(mf::check(&place(&c, "mirror", 0, 0.0)).clean());
        // in zwei Teile, beide nebeneinander: 10 mm Abstand in X
        let both = cut_keep(&c, 2, 10.0, "both");
        let (lo, hi) = mf::bounds(&both);
        assert!((hi[0] - lo[0] - 50.0).abs() < 1e-9 && (hi[2] - 10.0).abs() < 1e-9, "{lo:?} {hi:?}");
        let low = cut_keep(&c, 2, 5.0, "low");
        assert!(mf::check(&low).clean());
        assert!((mf::volume(&low) - 2000.0).abs() < 1e-6);
        let high = cut_keep(&c, 2, 5.0, "high");
        assert!((mf::bounds(&high).0[2]).abs() < 1e-12);
        // Schnitt außerhalb: „beide“ ist leer und wird abgelehnt
        assert!(settle(&c, cut_keep(&c, 2, 25.0, "both"), true).is_none());
        // Zylinder Ø 10 mitten durch abziehen
        let f = Form::new(&c);
        let r = combine(&c, &f, None).unwrap();
        assert!(mf::check(&r).clean());
        let hole = mf::volume(&mf::body("cyl", 10.0, 10.0, 20.0));
        assert!((mf::volume(&r) - (8000.0 - hole)).abs() < 1e-3, "{}", mf::volume(&r));
        // zweiter Körper sitzt an seinem Platz
        let s = second(&c, &f, None);
        let (lo, hi) = mf::bounds(&s);
        assert!((lo[0] - 5.0).abs() < 1e-9 && (hi[0] - 15.0).abs() < 1e-9 && lo[2] == 0.0 && hi[2] == 20.0);
    }

    #[test]
    fn undo_keeps_twelve_steps() {
        let tx = Texts::new("en");
        let pos = mf::pos_of(&cube(10.0));
        let mut e = MeshEd::new(&tx, "a.stl", &pos);
        assert!(e.head.1);
        for i in 0..15 {
            let t = cube(10.0 + i as f64);
            e.take(&tx, t);
        }
        assert_eq!(e.undo.len(), UNDO);
        e.undo(&tx);
        assert_eq!(size_of(&e.cur)[0], 23.0);
        assert_eq!(e.head.0, "23.0 × 23.0 × 23.0 mm, 12 triangles");
    }

    #[test]
    fn leaky_model_gets_repaired() {
        let tx = Texts::new("de");
        let mut c = cube(10.0);
        c.pop();
        let (_, tight, state) = info(&tx, &c);
        assert!(!tight);
        assert!(state.contains('1'), "{state}");
        let r = settle(&c, mf::repair(&c), true).unwrap();
        assert!(mf::check(&r).clean());
    }
}
