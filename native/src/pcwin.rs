//! PRINT & CUT und SCHIEFE PLATTE im Probestück (Extras → „Print & Cut“) – wie open_print_cut_dialog und
//! open_plate_align_dialog in src-ui/edtools.rs. Gerechnet wird in editmath.rs der App (unverändert eingebunden, Aufträge
//! „printCut“ und „plate“). Das Fenster schickt NICHTS an die Maschine: „Position lesen“ liest nur die zuletzt gemeldete
//! Lage (nur im Stillstand), gefahren wird mit den normalen Jog-Knöpfen.
use crate::editmath;
use crate::jsmath::to_fixed;
use crate::project::MM_TO_PX;
use crate::shapes::{shape_bounds, shape_to_paths, Path, Pt};
use crate::texts::Texts;
use crate::theme;
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::f64::consts::PI;

const MM: f64 = MM_TO_PX;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Laser: zwei Passmarken (Mitte), Reihenfolge links vor rechts
    PrintCut { m1: Pt, m2: Pt, ids: [usize; 2] },
    /// Plasma: Ecke und Punkt auf der unteren Kante
    Plate,
}

/// Antwort von editmath: { fit, problem, moved, order? }; None = keine brauchbare Antwort (dann bewegt sich nichts)
pub fn align(job: Value, probe: &[Pt]) -> Option<Value> {
    let mut j = job;
    j["unitsPerMm"] = json!(MM);
    j["probe"] = json!(probe.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect::<Vec<_>>());
    let job: editmath::Job = serde_json::from_value(j).ok()?;
    let r = editmath::run(&job);
    (r.get("fit").is_some_and(|f| !f.is_null()) && r["moved"].as_array().map(|a| a.len()) == Some(probe.len())).then_some(r)
}

fn pt_json(p: Pt) -> Value {
    json!({ "x": p.x, "y": p.y })
}

/// Mitte des Kastens einer Form
pub fn center_of(s: &Value) -> Option<Pt> {
    let b = shape_bounds(s)?;
    Some(Pt { x: (b.min_x + b.max_x) / 2.0, y: (b.min_y + b.max_y) / 2.0 })
}

/// Umriss für die Vorschau: Punktezüge, sonst der Kasten (outline_of)
pub fn outline_of(s: &Value) -> Vec<Path> {
    let p = shape_to_paths(s);
    if !p.is_empty() {
        return p;
    }
    let Some(b) = shape_bounds(s) else { return vec![] };
    vec![Path { closed: true, pts: vec![Pt { x: b.min_x, y: b.min_y }, Pt { x: b.max_x, y: b.min_y }, Pt { x: b.max_x, y: b.max_y }, Pt { x: b.min_x, y: b.max_y }], raw: None }]
}

/// Print & Cut öffnen: Err = Meldung (pc.laserOnly / pc.select / plate.empty)
pub fn open(mode: &str, shapes: &[Value], sel: &[usize]) -> Result<Kind, &'static str> {
    if mode == "plasma" {
        if shapes.is_empty() {
            return Err("plate.empty");
        }
        return Ok(Kind::Plate);
    }
    if mode != "laser" {
        return Err("pc.laserOnly");
    }
    let marks: Vec<usize> = sel.iter().copied().filter(|&i| shapes.get(i).is_some_and(|s| s["type"] != "image")).collect();
    if marks.len() != 2 {
        return Err("pc.select");
    }
    let c = [center_of(&shapes[marks[0]]).ok_or("pc.select")?, center_of(&shapes[marks[1]]).ok_or("pc.select")?];
    let first = align(json!({ "op": "printCut", "marks": [pt_json(c[0]), pt_json(c[1])], "b1": pt_json(c[0]), "b2": pt_json(c[1]) }), &[]).ok_or("pc.select")?;
    let swap = first["order"][0].as_f64() == Some(1.0);
    let (i1, i2) = if swap { (1, 0) } else { (0, 1) };
    Ok(Kind::PrintCut { m1: c[i1], m2: c[i2], ids: [marks[i1], marks[i2]] })
}

fn job(kind: &Kind, a: Pt, b: Pt) -> Value {
    match kind {
        Kind::PrintCut { m1, m2, .. } => json!({ "op": "printCut", "marks": [pt_json(*m1), pt_json(*m2)], "b1": pt_json(a), "b2": pt_json(b) }),
        Kind::Plate => json!({ "op": "plate", "c": pt_json(a), "e": pt_json(b) }),
    }
}

fn mm_txt(v: f64) -> String {
    to_fixed(v / MM, 2)
}
fn deg_txt(f: &Value) -> String {
    to_fixed(f["angle"].as_f64().unwrap_or(f64::NAN) * 180.0 / PI, 2)
}
fn n(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}

pub struct PcWin {
    pub kind: Kind,
    /// x1 y1 x2 y2 in mm, wie getippt
    pub f: [String; 4],
    pub del: bool,
}

/// Was das Fenster will
pub enum Act {
    None,
    Close,
    /// Position der Maschine in Punkt 1 bzw. 2 lesen
    Read(usize),
    Run,
}

/// Vorschau und Hinweis
pub struct Look {
    pub paths: Vec<Path>,
    pub dots: Vec<Pt>,
    pub info: String,
    pub warn: bool,
}

impl PcWin {
    pub fn new(kind: Kind) -> Self {
        PcWin { kind, f: Default::default(), del: true }
    }

    /// die vier Felder als zwei Punkte (Welt-Pixel); fehlt eins, keine
    pub fn two_points(&self) -> Option<(Pt, Pt)> {
        let v: Vec<f64> = self.f.iter().map(|s| crate::rpanel::parse_float(s) * MM).collect();
        v.iter().all(|x| x.is_finite()).then(|| (Pt { x: v[0], y: v[1] }, Pt { x: v[2], y: v[3] }))
    }

    /// Vorschau: alle Formen (ohne die Marken) umgerechnet, Hinweis (on_change)
    pub fn look(&self, shapes: &[Value], tx: &Texts) -> Look {
        let marks = match self.kind {
            Kind::PrintCut { ids, .. } => ids.to_vec(),
            Kind::Plate => vec![],
        };
        let dots = match self.kind {
            Kind::PrintCut { m1, m2, .. } => vec![m1, m2],
            Kind::Plate => vec![],
        };
        let wait = if matches!(self.kind, Kind::Plate) { "plate.waiting" } else { "pc.waiting" };
        let empty = |info: String, warn: bool| Look { paths: vec![], dots: dots.clone(), info, warn };
        let Some((a, b)) = self.two_points() else { return empty(tx.t(wait), false) };
        let outlines: Vec<Path> = shapes.iter().enumerate().filter(|(i, _)| !marks.contains(i)).flat_map(|(_, s)| outline_of(s)).collect();
        let mut pts: Vec<Pt> = outlines.iter().flat_map(|q| q.pts.iter().copied()).collect();
        if matches!(self.kind, Kind::Plate) {
            pts.push(Pt { x: 0.0, y: 0.0 }); // zuletzt der Nullpunkt der Zeichnung (für die Anzeige)
        }
        let Some(r) = align(job(&self.kind, a, b), &pts) else { return empty(tx.t(wait), false) };
        let moved: Vec<Pt> = r["moved"].as_array().into_iter().flatten().map(|q| Pt { x: n(q, "x"), y: n(q, "y") }).collect();
        let mut it = moved.iter().copied();
        let paths: Vec<Path> = outlines.iter().map(|q| Path { closed: q.closed, pts: it.by_ref().take(q.pts.len()).collect(), raw: None }).collect();
        let (f, problem) = (&r["fit"], r["problem"].as_str().unwrap_or(""));
        let (info, warn) = match self.kind {
            Kind::Plate => {
                let deg = deg_txt(f);
                if !problem.is_empty() {
                    let k = if problem == "angle" { "plate.angle" } else { "pc.tooClose" };
                    (tx.tv(k, &[("deg", deg)]), true)
                } else {
                    let o = moved.last().copied().unwrap_or(Pt { x: 0.0, y: 0.0 });
                    (tx.tv("plate.info", &[("deg", deg), ("x", mm_txt(o.x)), ("y", mm_txt(o.y))]), false)
                }
            }
            Kind::PrintCut { .. } => {
                let err = n(f, "lengthError").abs();
                if problem == "tooClose" {
                    (tx.t("pc.tooClose"), true)
                } else if problem == "lengthOff" {
                    (tx.tv("pc.lengthOff", &[("err", mm_txt(err))]), true)
                } else {
                    let info = tx.tv("pc.info", &[("deg", deg_txt(f)), ("dx", mm_txt(n(f, "dx"))), ("dy", mm_txt(n(f, "dy"))), ("err", mm_txt(err))]);
                    (info, err > 2.0 * MM)
                }
            }
        };
        Look { paths, dots, info, warn }
    }

    /// Ausrichten (on_ok): neue Formen und Meldungen; None = noch nicht möglich (Fenster bleibt offen)
    pub fn run(&self, shapes: &[Value], bed: (f64, f64)) -> Option<(Vec<Value>, Vec<(String, Vec<(&'static str, String)>)>)> {
        let (a, b) = self.two_points()?;
        let r = align(job(&self.kind, a, b), &[])?;
        if r["problem"].as_str().is_some_and(|p| !p.is_empty()) {
            return None;
        }
        let f = &r["fit"];
        let (cx, cy, ang, dx, dy) = (n(&f["center"], "x"), n(&f["center"], "y"), n(f, "angle"), n(f, "dx"), n(f, "dy"));
        let gone: Vec<usize> = match (self.kind, self.del) {
            (Kind::PrintCut { ids, .. }, true) => ids.to_vec(),
            _ => vec![],
        };
        let mut out: Vec<Value> = shapes.iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, s)| s.clone()).collect();
        for s in out.iter_mut() {
            crate::shapes::rotate_shape(s, cx, cy, ang);
            crate::shapes::translate_shape(s, dx, dy);
        }
        let mut msgs = Vec::new();
        match self.kind {
            Kind::PrintCut { .. } => msgs.push(("pc.done".to_string(), vec![("deg", deg_txt(f))])),
            Kind::Plate => {
                msgs.push(("plate.done".to_string(), vec![("deg", deg_txt(f))]));
                let (w, h) = (bed.0 * MM, bed.1 * MM);
                let outside = out.iter().any(|s| shape_bounds(s).is_some_and(|b| b.min_x < -0.1 || b.min_y < -0.1 || b.max_x > w + 0.1 || b.max_y > h + 0.1));
                if outside {
                    msgs.push(("plate.out".to_string(), vec![]));
                }
            }
        }
        Some((out, msgs))
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, look: &Look) -> Act {
        let (mut open, mut act) = (true, Act::None);
        let plate = matches!(self.kind, Kind::Plate);
        let title = tx.t(if plate { "plate.title" } else { "pc.title" });
        crate::theme::window(title).id(egui::Id::unique("print-cut")).open(&mut open).collapsible(false).resizable(false).default_width(420.0).show(ctx, |ui| {
            ui.add(egui::Label::new(RichText::new(tx.t(if plate { "plate.steps" } else { "pc.steps" })).color(theme::MUTED)).wrap());
            ui.add(egui::Label::new(RichText::new(tx.t(if plate { "plate.safety" } else { "pc.lowPower" })).color(theme::WARNING)).wrap());
            ui.add_space(4.0);
            for k in 0..2 {
                let title = match self.kind {
                    Kind::Plate => tx.t(&format!("plate.p{}", k + 1)),
                    Kind::PrintCut { m1, m2, .. } => {
                        let q = if k == 0 { m1 } else { m2 };
                        format!("{} {}", tx.tv("pc.mark", &[("n", (k + 1).to_string())]), tx.tv("pc.inDrawing", &[("x", mm_txt(q.x)), ("y", mm_txt(q.y))]))
                    }
                };
                ui.label(RichText::new(title).strong());
                ui.horizontal(|ui| {
                    for (j, axis) in ["X", "Y"].iter().enumerate() {
                        ui.label(*axis);
                        let buf = &mut self.f[k * 2 + j];
                        let r = ui.add(egui::TextEdit::singleline(buf).desired_width(80.0));
                        if r.lost_focus() {
                            *buf = crate::calcnum::resolve(buf);
                        }
                    }
                    ui.label("mm");
                    if ui.button(tx.t("pc.read")).clicked() {
                        act = Act::Read(k);
                    }
                });
            }
            if !plate {
                ui.checkbox(&mut self.del, tx.t("pc.deleteMarks"));
            }
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(&look.info).color(if look.warn { theme::WARNING } else { theme::MUTED })).wrap());
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(format!("✓ {}", tx.t("pc.run"))).clicked() {
                    act = Act::Run;
                }
                if ui.button(tx.t("dlg.cancel")).clicked() {
                    act = Act::Close;
                }
            });
        });
        if !open || (ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input()) {
            return Act::Close;
        }
        act
    }

    /// Position der Maschine (Werkstück-Koordinaten) in Punkt k eintragen: to_fixed(3) wie die App
    pub fn set_read(&mut self, k: usize, wpos: [f64; 3]) {
        self.f[k * 2] = to_fixed(wpos[0], 3);
        self.f[k * 2 + 1] = to_fixed(wpos[1], 3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(seed: &mut u64, x: f64, y: f64, w: f64) -> Value {
        crate::edit::polyline(seed, &crate::shapes::make_rect_points(x, y, x + w, y + w, 0.0), true, "on-line")
    }

    #[test]
    fn print_and_cut_like_the_app() {
        let tx = Texts::new("en");
        let mut seed = 3u64;
        // Marken bei 10/10 mm und 110/10 mm (Mitte), dazu ein Teil
        let shapes = vec![rect(&mut seed, 16.0, 16.0, 8.0), rect(&mut seed, 216.0, 16.0, 8.0), rect(&mut seed, 40.0, 40.0, 200.0)];
        assert_eq!(open("mill", &shapes, &[0, 1]), Err("pc.laserOnly"));
        assert_eq!(open("laser", &shapes, &[0]), Err("pc.select"));
        assert_eq!(open("plasma", &[], &[]), Err("plate.empty"));
        // rechts zuerst gewählt: Marke 1 ist trotzdem die linke
        let k = open("laser", &shapes, &[1, 0]).unwrap();
        let Kind::PrintCut { m1, ids, .. } = k else { panic!() };
        assert_eq!((m1.x, ids), (20.0, [0, 1]));
        let mut w = PcWin::new(k);
        assert_eq!(w.look(&shapes, &tx).info, tx.t("pc.waiting"));
        // gemessen 5 mm weiter rechts, sonst gleich: nur verschoben
        w.f = ["15".into(), "10".into(), "115".into(), "10".into()];
        let l = w.look(&shapes, &tx);
        assert!(!l.warn, "{}", l.info);
        assert_eq!(l.paths.len(), 1);
        assert!((l.paths[0].pts[0].x - 50.0).abs() < 1e-6, "{:?}", l.paths[0].pts[0]);
        let (out, msgs) = w.run(&shapes, (400.0, 300.0)).unwrap();
        assert_eq!(out.len(), 1); // Marken entfernt
        assert_eq!(msgs[0].0, "pc.done");
        // zu nah beieinander gemessen
        w.f = ["15".into(), "10".into(), "16".into(), "10".into()];
        assert!(w.look(&shapes, &tx).warn);
        assert!(w.run(&shapes, (400.0, 300.0)).is_none());
        // schiefe Platte: Ecke 10/5, Kante waagerecht
        let mut p = PcWin::new(Kind::Plate);
        p.f = ["10".into(), "5".into(), "200".into(), "5".into()];
        let l = p.look(&shapes, &tx);
        assert!(l.info.contains("10.00") && l.info.contains("5.00"), "{}", l.info);
        let (out, msgs) = p.run(&shapes, (2000.0, 2000.0)).unwrap();
        assert_eq!((out.len(), msgs.len()), (3, 1));
        p.set_read(1, [1.23456, -2.0, 0.0]);
        assert_eq!(p.f[2..], ["1.235".to_string(), "-2.000".to_string()]);
        for l in ["de", "en", "fr", "es", "it", "nl", "pl"] {
            let t = Texts::new(l);
            for k in ["plate.title", "plate.empty", "plate.steps", "plate.safety", "plate.p1", "plate.p2", "plate.waiting", "plate.info", "plate.angle", "plate.done", "plate.out", "pc.title", "pc.laserOnly", "pc.select", "pc.steps", "pc.lowPower", "pc.mark", "pc.inDrawing", "pc.read", "pc.deleteMarks", "pc.run", "pc.waiting", "pc.info", "pc.tooClose", "pc.lengthOff", "pc.notIdle", "pc.done", "conn.connectFirst"] {
                assert!(t.has(k), "{l}: {k}");
            }
        }
    }
}
