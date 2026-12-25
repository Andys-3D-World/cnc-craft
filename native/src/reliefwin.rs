//! FENSTER „RELIEF“ im Probestück (Rechnung in reliefcam.rs)
//! - Relief aus einem Bild (Einfügen eines Bildes an der Fräse) oder aus den gewählten geschlossenen Formen (Befehl
//!   „Relief“): dieselben Felder wie src-ui/relief.rs, rechts die 3D-Vorschau mit Material (draw/view_mesh in rlfh.rs)
//! - „Weiter“: das volle Raster rechnet im Hintergrund, danach öffnet sich das Fenster 3D-Fräsen (modelwin.rs) – dasselbe
//!   wie für ein 3D-Modell, also auch mit Drehachse, Flächenwahl, Gravieren, Restbearbeitung und dem Fräsergebnis in 3D
//! - dazu, was mehrere 3D-Fenster brauchen: Job laden (Prüfungen in run.rs, es startet nichts) und G-Code speichern
use crate::imgwin::no_icons;
use crate::meshview::{MeshView, T};
use crate::reliefcam::{self as rc, Preset, ReliefOpts, Src};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT, WARNING};
use crate::view3dwin::Built;
use crate::{gcode, relief, App};
use eframe::egui;
use serde_json::Value;
use std::sync::{mpsc, Arc};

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
                ui.label(egui::RichText::new(crate::unitfld::shown_unit(unit)).color(MUTED));
            }
            let dec = crate::jsmath::js_num(step).split_once('.').map_or(0, |(_, d)| d.len()).max(2);
            // mm zeigt bei Zoll Zoll (unitfld.rs), gerechnet wird in mm
            let kind = crate::unitfld::Kind::parse(unit);
            let dec = if kind.is_some() && crate::unitfld::inch() { crate::units::inch_decimals(dec as f64) as usize } else { dec };
            if crate::unitfld::drag_mm(ui, &mut x, step, None, kind, None, |d| d.max_decimals(dec)) && x != v {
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

/// Bild der Vorschau (view_mesh in rlfh.rs): Unterkante bei 0, Oberfläche und Seitenwände mit eigenem Aussehen
pub(crate) fn relief_scene(f: &relief::HeightField, thick: f64, mat: &str) -> Built {
    let p = relief::preview_tris(f, -thick);
    let top = (f.nx - 1) * (f.ny - 1) * 18;
    let tris = |q: &[f32]| -> Vec<T> { q.chunks_exact(9).map(|c| [0, 3, 6].map(|k| [c[k] as f64, c[k + 1] as f64, c[k + 2] as f64 + thick])).collect() };
    let color = [0.78, 0.62, 0.42];
    let mut b = Built::default();
    b.add(tris(&p[..top]), color, crate::matlook::look(mat, 0, thick, thick, 0.0, 0.0));
    b.add(tris(&p[top..]), color, crate::matlook::look(mat, 1, thick, 1.0, 0.0, 0.0));
    b
}

/// Fenster „Relief“
pub struct ReliefWin {
    name: String,
    src: Arc<Src>,
    title: &'static str,
    hint: &'static str,
    /// so viele verschiedene Höhen stecken in der Bilddatei
    tones: Option<usize>,
    o: ReliefOpts,
    /// Vorschau: Schlüssel der Werte, Feld, flach?
    prev: Option<(String, relief::HeightField, bool)>,
    scene: Built,
    mat: String,
    view: MeshView,
    err: Option<String>,
    /// „Weiter“ rechnet gerade das volle Raster
    busy: Option<mpsc::Receiver<Option<(Preset, Vec<f32>)>>>,
}

impl ReliefWin {
    fn new(name: String, src: Src, title: &'static str, hint: &'static str) -> Self {
        let st = Settings::load();
        let stored = st.json(rc::RELIEF_KEY);
        let mut o = ReliefOpts::load(stored.as_ref());
        rc::start(&mut o, &src);
        ReliefWin {
            name,
            src: Arc::new(src),
            title,
            hint,
            tones: None,
            o,
            prev: None,
            scene: Built::default(),
            mat: crate::modelwin::view_mat(&st),
            view: MeshView::default(),
            err: None,
            busy: None,
        }
    }
    /// Bild (Grauwerte 0…1) und die kleine Kopie für die Vorschau
    pub fn from_image(name: String, d: crate::depthimg::Depth) -> Self {
        let (gray, w, h) = (d.gray, d.w, d.h);
        let k = 1f64.min(480.0 / w.max(h) as f64);
        let pw = 2f64.max(crate::jsmath::js_round(w as f64 * k)) as usize;
        let ph = 2f64.max(crate::jsmath::js_round(h as f64 * k)) as usize;
        let small = relief::resample_gray(&gray, w, h, pw, ph);
        let mut win = ReliefWin::new(name, Src::Image { gray, w, h, small, pw, ph, exact: d.fine }, "rlf.titleImage", "rlf.honest");
        win.tones = Some(d.tones);
        win
    }
    /// 3D-Modell als Vertiefung: Oberseite als Graubild, Maße und Tiefe vom Modell, „Umkehren“ an (Modell fräst sich ein)
    pub fn from_model(name: String, pos: &[f32]) -> Option<Self> {
        let (gray, w, h, size) = relief::mesh_top_gray(pos, 800)?;
        let mut win = ReliefWin::from_heights(name, gray, (w, h), size, ("rlf.titleModel", "rlf.modelHint"));
        win.o.set("invert", serde_json::json!(true));
        Some(win)
    }
    /// fertiges Höhenbild (0 … 1, hell = hoch) mit Maßen [Breite, Länge, Tiefe] in mm, ohne Bild-Filter
    /// (3D-Modell als Vertiefung, 3D-Oberflächenmuster)
    pub fn from_heights(name: String, gray: Vec<f32>, (w, h): (usize, usize), size: [f64; 3], (title, hint): (&'static str, &'static str)) -> Self {
        let k = 1f64.min(480.0 / w.max(h) as f64);
        let pw = 2f64.max(crate::jsmath::js_round(w as f64 * k)) as usize;
        let ph = 2f64.max(crate::jsmath::js_round(h as f64 * k)) as usize;
        let small = relief::resample_gray(&gray, w, h, pw, ph);
        let mut win = ReliefWin::new(name, Src::Image { gray, w, h, small, pw, ph, exact: false }, title, hint);
        let r2 = |v: f64| (v * 100.0).round() / 100.0;
        for (k, v) in [("w", r2(size[0])), ("h", r2(size[1])), ("depth", r2(size[2]).clamp(0.01, 200.0))] {
            win.o.set(k, serde_json::json!(v));
        }
        for k in ["contrast", "gamma"] {
            win.o.set(k, serde_json::json!(1));
        }
        for k in ["sharpen", "steps", "cutoff", "border", "fade"] {
            win.o.set(k, serde_json::json!(0));
        }
        win.o.set("invert", serde_json::json!(false));
        win.o.set("smooth", serde_json::json!(0));
        win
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
        self.err = None;
        self.scene = match &self.prev {
            Some((_, f, _)) => relief_scene(f, relief::field_range(f) + self.o.n("base"), &self.mat),
            None => Built::default(),
        };
    }
    /// volles Raster im eigenen Faden (next in rlfh.rs)
    fn start(&mut self, ctx: &egui::Context) {
        let (o, src, ctx2, (txc, rx)) = (self.o.clone(), self.src.clone(), ctx.clone(), mpsc::channel());
        std::thread::spawn(move || {
            let r = rc::preset(&o, &src).map(|p| {
                let small = rc::preview_mesh(&o, &src, p.thick);
                (p, small)
            });
            let _ = txc.send(r);
            ctx2.request_repaint();
        });
        self.busy = Some(rx);
    }
    /// Das Fenster zeichnen; was danach zu tun ist
    fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> Act {
        self.preview();
        let w = self;
        let mut act = Act::None;
        let mut open = true;
        let busy = w.busy.is_some();
        let title = format!("{} – {}", no_icons(&tx.t(w.title)), crate::simtab::clean_line(&w.name));
        crate::theme::window(title).id(egui::Id::unique("relief-win")).open(&mut open).collapsible(false).default_width(760.0).show(ctx, |ui| {
            ui.label(egui::RichText::new(tx.t(w.hint)).color(MUTED));
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(270.0 + crate::theme::BAR);
                    // solange das volle Raster rechnet, bleiben die Werte stehen
                    ui.add_enabled_ui(!busy, |ui| crate::theme::roll_area(ui, "rlf-form", crate::theme::tall(ctx, 470.0, 40.0)).show(ui, |ui| self_form(ui, tx, w)));
                });
                ui.vertical(|ui| {
                    let items = w.scene.items();
                    w.view.ui(ui, crate::theme::fit(ctx, egui::vec2(460.0, 380.0), egui::vec2(340.0, 270.0)), &items, &[]);
                    if let Some((_, f, flat)) = &w.prev {
                        let (text, _) = rc::size_info(&w.o, &w.src, f, tx);
                        ui.label(egui::RichText::new(text).color(TEXT));
                        if let Some(n) = w.tones.filter(|n| *n > 1 && !*flat) {
                            let step = w.o.n("depth") / (n - 1) as f64;
                            let text = tx.tv("rlf.tones", &[("n", n.to_string()), ("s", step_text(step))]);
                            ui.add(egui::Label::new(egui::RichText::new(text).color(MUTED)).wrap()).on_hover_text(tx.t("rlf.tonesTip"));
                        }
                        if *flat {
                            ui.label(egui::RichText::new(tx.t("rlf.flat")).color(WARNING));
                        }
                    }
                    if let Some(e) = &w.err {
                        ui.label(egui::RichText::new(e).color(WARNING));
                    }
                });
            });
            let label = if busy { tx.t("rlf.building") } else { no_icons(&tx.t("rlf.next")) };
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &label, !busy, |ui| {
                if crate::pagelook::button(ui, &tx.t("rmx.take"), false, false, !busy && w.prev.as_ref().is_some_and(|p| !p.2)).on_hover_text(tx.t("rmx.takeTip")).clicked() {
                    act = Act::Take;
                }
                if crate::pagelook::button(ui, &tx.t("rbr.open"), false, false, !busy && w.prev.as_ref().is_some_and(|p| !p.2)).on_hover_text(tx.t("rbr.openTip")).clicked() {
                    act = Act::Brush;
                }
            });
            if c {
                act = Act::Close;
            }
            if k {
                act = Act::Next;
            }
        });
        if !open {
            act = Act::Close;
        }
        act
    }
}

/// Höhe einer Stufe: drei Stellen, ganz kleine mit einer Ziffer (0.0002)
fn step_text(mm: f64) -> String {
    let k = if mm >= 0.001 || mm <= 0.0 { 1000.0 } else { 10f64.powf(-mm.log10().floor()) };
    crate::jsmath::js_num((mm * k).round() / k)
}

enum Act {
    None,
    Close,
    Next,
    /// als Teil in „Relief zusammensetzen“
    Take,
    /// dasselbe, und dort gleich zum Pinsel
    Brush,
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

    /// Fenster „Relief“; „Weiter“ öffnet das Fenster 3D-Fräsen (modelwin.rs)
    pub(crate) fn relief_windows(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.iw.relief.take() else { return };
        // volles Raster fertig?
        if let Some(rx) = &w.busy {
            let got = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Disconnected) => Some(None),
                Err(mpsc::TryRecvError::Empty) => None,
            };
            match got {
                Some(Some((p, small))) => return self.open_relief_cam(w.name, p, small),
                Some(None) => {
                    w.busy = None;
                    w.err = Some(self.tx.tv("rlf.error", &[("e", "-".into())]));
                }
                None => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
        let act = w.ui(ctx, &self.tx);
        match act {
            // eine laufende Rechnung endet von selbst, ihr Ergebnis verfällt mit dem Fenster
            Act::Close => return w.keep(),
            Act::Take | Act::Brush => {
                // das volle Raster, wie es hier steht (Bild höchstens reliefmix::SIDE Punkte)
                if let Some(b) = rc::build(&w.o, &w.src, w.o.cells(), false) {
                    let done = match act {
                        Act::Brush => self.mix_brush(&w.name, &b.field, w.o.n("base"), &w.o.s("detail")),
                        _ => self.mix_take(&w.name, &b.field),
                    };
                    if done {
                        return w.keep();
                    }
                }
            }
            // flach: der Hinweis steht schon da, es geht nicht weiter
            Act::Next if w.prev.as_ref().is_none_or(|p| !p.2) => {
                w.keep();
                w.err = None;
                w.start(ctx);
            }
            _ => {}
        }
        self.iw.relief = Some(w);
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
        self.load_text_job_of(name, text, crate::run::fingerprint(&self.project))
    }

    /// dasselbe für ein Fenster, das länger offen steht: `print` = Zeichnung, aus der das Programm wirklich gemacht ist
    pub(crate) fn load_text_job_of(&mut self, name: &str, text: &str, print: String) -> bool {
        let st = Settings::load();
        let spin = crate::spindlestart::stored(st.get(crate::spindlestart::KEY).as_deref());
        let inp = crate::run::LoadIn {
            text,
            name,
            mode: "mill",
            print,
            s_max: gcode::laser_s_max(&st, &self.tx),
            spin,
            rotary: crate::gcodesteps::Rotary::load(&st).on,
            step: 0,
        };
        let (out, loaded) = self.runner.load(&mut self.link, inp, &self.tx);
        for l in out {
            self.log(l);
        }
        match loaded {
            Some(t) => {
                self.on_job_loaded(name, t);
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
    let image = matches!(*w.src, Src::Image { .. });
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
        if crate::controls::check(ui, &mut keep, tx.t("rlf.keep")).changed() {
            w.o.set("keep", keep.into());
            rc::keep_on(&mut w.o, &w.src);
        }
        crate::theme::section(ui, &tx.t("rlf.secHeight"));
        for f in &fields[2..4] {
            put(ui, w, f);
        }
        let mut inv = w.o.b("invert");
        if crate::controls::check(ui, &mut inv, tx.t("rlf.invert")).changed() {
            w.o.set("invert", inv.into());
        }
        for f in &fields[4..7] {
            put(ui, w, f);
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
        crate::controls::combo(("rlf", key)).selected_text(shown).show_ui(ui, |ui| {
            for (v, k) in opts {
                if ui.selectable_label(now == *v, tx.t(k)).clicked() {
                    w.o.set(key, (*v).into());
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_of_a_step() {
        assert_eq!([5.0 / 255.0, 0.0011, 5.0 / 30690.0, 20.0 / 65535.0, 0.0].map(step_text), ["0.02", "0.001", "0.0002", "0.0003", "0"]);
    }

    /// a 3D surface pattern goes into the relief window as a ready height picture
    #[test]
    fn surface_pattern_as_relief() {
        // waves 200 x 150, 3 mm deep: crest in the middle stays at the top, a trough half a period away is 3 mm down
        let o = crate::surfpat::Opts { vary: 0.0, ..Default::default() };
        let (pw, ph) = crate::surfpat::pixels(&o, 1200);
        let w = ReliefWin::from_heights("w".into(), crate::surfpat::render(&o, pw, ph), (pw, ph), [o.w, o.h, 3.0], ("surf.title", "sp.reliefHint"));
        assert_eq!((w.o.n("w"), w.o.n("h"), w.o.n("depth"), w.o.b("invert")), (200.0, 150.0, 3.0, false));
        let b = rc::build(&w.o, &w.src, 81.0, false).unwrap();
        let f = &b.field;
        let at = |x: f64, y: f64| f.z[(y / f.h * (f.ny - 1) as f64).round() as usize * f.nx + (x / f.w * (f.nx - 1) as f64).round() as usize] as f64;
        assert!(at(100.0, 75.0).abs() < 0.2, "crest {}", at(100.0, 75.0));
        assert!((at(100.0, 85.0) + 3.0).abs() < 0.2, "trough {}", at(100.0, 85.0));
    }

    /// a 40 × 20 plate with a 10 mm block on top: as a recess the block is the deepest part, the plate around stays at the top
    #[test]
    fn model_as_recess() {
        fn face(x0: f32, y0: f32, x1: f32, y1: f32, z: f32) -> Vec<f32> {
            vec![x0, y0, z, x1, y0, z, x1, y1, z, x0, y0, z, x1, y1, z, x0, y1, z]
        }
        let mut pos = face(0.0, 0.0, 40.0, 20.0, 0.0);
        pos.extend(face(15.0, 5.0, 25.0, 15.0, 10.0));
        let w = ReliefWin::from_model("m.stl".into(), &pos).unwrap();
        assert_eq!((w.o.n("w"), w.o.n("h"), w.o.n("depth"), w.o.b("invert")), (40.0, 20.0, 10.0, true));
        let b = rc::build(&w.o, &w.src, 81.0, false).unwrap();
        let f = &b.field;
        let at = |x: f64, y: f64| f.z[(y / f.h * (f.ny - 1) as f64).round() as usize * f.nx + (x / f.w * (f.nx - 1) as f64).round() as usize] as f64;
        assert!((at(20.0, 10.0) + 10.0).abs() < 0.2, "block centre {}", at(20.0, 10.0));
        assert!(at(5.0, 10.0).abs() < 0.2, "plate {}", at(5.0, 10.0));
        assert!(ReliefWin::from_model("flat".into(), &face(0.0, 0.0, 1.0, 1.0, 0.0)).is_none());
    }

    /// ohne Bildschirm: das Fenster zeichnet die 3D-Vorschau, „Weiter“ rechnet im Hintergrund das volle Relief
    #[test]
    fn the_window_draws_and_builds_in_the_background() {
        let (w0, h0) = (40usize, 30usize);
        let gray: Vec<f32> = (0..w0 * h0).map(|i| (i % w0) as f32 / (w0 - 1) as f32).collect();
        let src = Src::Image { small: gray.clone(), gray, w: w0, h: h0, pw: w0, ph: h0, exact: false };
        let mut w = ReliefWin::new("bild.png".into(), src, "rlf.titleImage", "rlf.honest");
        w.o = ReliefOpts::load(None);
        w.o.set("w", 40.into());
        w.o.set("h", 30.into());
        w.o.set("detail", "low".into());
        let (tx, ctx) = (Texts::new("de"), egui::Context::default());
        let frame = |w: &mut ReliefWin| {
            let mut act = Act::None;
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| act = w.ui(ui.ctx(), &tx));
            assert!(matches!(act, Act::None));
        };
        frame(&mut w);
        // Oberfläche (nach Höhe gefärbt) und Seitenwände, Unterkante bei 0, oben = Materialdicke (5 + 3)
        assert_eq!(w.scene.meshes.len(), 2);
        let z: Vec<f64> = w.scene.meshes.iter().flat_map(|m| m.0.iter().flatten().map(|p| p[2])).collect();
        let (lo, hi) = z.iter().fold((f64::MAX, f64::MIN), |r, v| (r.0.min(*v), r.1.max(*v)));
        assert!(lo.abs() < 1e-5 && (hi - 8.0).abs() < 0.1, "{lo} {hi}");
        w.start(&ctx);
        frame(&mut w);
        let (p, small) = w.busy.take().unwrap().recv().unwrap().unwrap();
        assert!(p.pos.len() > 9 && small.len() > 9 && p.x0.is_none());
        // andere Werte: neues Bild
        w.o.set("depth", 2.into());
        frame(&mut w);
        assert!(w.scene.meshes[0].0.iter().flatten().all(|p| p[2] < 5.01));
    }
}
