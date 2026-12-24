//! TESTSCHNITTE FÜR PLASMA (Extras → Prüfen, auch in der Plasma-Bibliothek): Fenster zur Rechnung core/src/plasmatest.rs.
//! Die Tests kommen als gewöhnliche Formen in die Zeichnung und laufen wie jeder Auftrag durch Prüfung und Start. Nach dem
//! Schneiden wird hier die beste Nummer gewählt (und gemessen), ein Klick schreibt den Wert in den Schnitt der Bibliothek.
use crate::gens::{form, num, pick, stage};
use crate::jobtext::js_number;
use crate::jsmath::js_num;
use crate::libdata::{Kind, Libs};
use crate::plasmatest::{Now, Piece, Vals, SQUARE, TESTS};
use crate::project::MM_TO_PX;
use crate::settings::Settings;
use crate::shapes::Pt;
use crate::texts::Texts;
use crate::theme::{self, ACCENT, MUTED, SUCCESS, TEXT};
use crate::unitfld::fmt_len_u;
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Pos2, Rect, Stroke};
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_plasma_test";
/// Abstand zum Rand des Betts und zu anderen Formen
const RIM: f64 = 15.0;

pub struct TestWin {
    pub v: Vals,
    /// Kennung des Schnitts
    cut: String,
    cuts: Vec<Value>,
    settings: Value,
    /// Werte, mit denen gezeichnet wurde (Schnitt, Werte): daran misst sich das Ergebnis, auch wenn der Schnitt inzwischen anders ist
    drawn: Option<(String, Now)>,
    /// was die gezeichneten Formen testen (Test, von, bis, Anzahl, Ø) – passt nicht mehr, sobald ein Feld anders steht
    drawn_vals: Option<Vals>,
    /// freie Stelle für diese Größe bei so vielen Formen
    spot: Option<([f64; 2], usize, Option<[f64; 2]>)>,
}

/// Werte eines Schnitts, wie der Auftrag sie nimmt
pub fn now_of(cut: &Value, set: &Value) -> Now {
    let n = |v: &Value, k: &str, d: f64| v.get(k).map(|x| js_number(Some(x))).filter(|x| x.is_finite() && *x >= 0.0).unwrap_or(d);
    Now { speed: n(cut, "speed", 1000.0), pierce: n(cut, "pierceDelay", 0.5), kerf: n(cut, "kerf", 1.5), hole_kerf: n(cut, "holeKerf", 0.0), small_hole: n(set, "smallHole", 25.0), hole_speed: n(set, "holeSpeed", 60.0) }
}
fn now_json(n: &Now) -> Value {
    json!({ "speed": n.speed, "pierceDelay": n.pierce, "kerf": n.kerf, "holeKerf": n.hole_kerf, "smallHole": n.small_hole, "holeSpeed": n.hole_speed })
}

/// Formen für die Zeichnung, untere linke Ecke bei `at` (mm)
pub fn shapes_of(seed: &mut u64, v: &Vals, now: &Now, cut: &str, at: [f64; 2]) -> Vec<Value> {
    let group = format!("g_{}", crate::edit::new_id(seed));
    let px = |x: f64, y: f64| Pt { x: (x + at[0]) * MM_TO_PX, y: (y + at[1]) * MM_TO_PX };
    v.pieces(now)
        .into_iter()
        .map(|(p, own)| {
            let mut s = match p {
                Piece::Square { x, y, w } => crate::edit::polyline(seed, &[px(x, y), px(x + w, y), px(x + w, y + w), px(x, y + w)], true, "outside"),
                Piece::Line { a, b } => crate::edit::polyline(seed, &[px(a.x, a.y), px(b.x, b.y)], false, "on-line"),
                Piece::Hole { x, y, d } => {
                    let c = px(x, y);
                    let mut s = crate::edit::circle(seed, c.x, c.y, d / 2.0 * MM_TO_PX);
                    s["millingMode"] = json!("inside");
                    s["plasmaOp"] = json!("cut");
                    s
                }
            };
            s["plasmaTest"] = own;
            s["plasmaCutId"] = json!(cut);
            s["groupId"] = json!(group);
            s
        })
        .collect()
}

/// freie Stelle neben allem, was schon da ist (`boxes` = Rahmen der Formen), möglichst weit unten und links. None = kein Platz
pub fn place(size: [f64; 2], boxes: &[[f64; 4]], bed: [f64; 2]) -> Option<[f64; 2]> {
    let at = |room: f64| (0..=((room - 2.0 * RIM) / 10.0 + 1e-6).floor().max(-1.0) as i64).map(|i| RIM + i as f64 * 10.0);
    at(bed[1] - size[1]).find_map(|y| at(bed[0] - size[0]).find(|&x| !boxes.iter().any(|b| x - RIM < b[2] && x + size[0] + RIM > b[0] && y - RIM < b[3] && y + size[1] + RIM > b[1])).map(|x| [x, y]))
}

/// Zahl mit der Einheit des Tests
fn value(tx: &Texts, test: &str, v: f64) -> String {
    match test {
        "speed" => format!("{} mm/min", js_num(v)),
        "pierce" => tx.tv("ptw.sec", &[("t", js_num(v))]),
        _ => format!("{} %", js_num(v)),
    }
}

/// neuer Wert als Text, für die Ansage im Fenster und im Protokoll
pub fn told(tx: &Texts, f: &(Value, Value)) -> String {
    let mut out = vec![];
    let n = |v: &Value| js_num(v.as_f64().unwrap_or(0.0));
    for (k, v) in f.0.as_object().into_iter().flatten() {
        let (key, unit) = match k.as_str() {
            "speed" => ("laser.speed", "mm/min"),
            "kerf" => ("plasma.kerf", "mm"),
            "holeKerf" => ("plasma.holeKerf", "mm"),
            _ => ("plasma.pierceDelay", "s"),
        };
        out.push(format!("{} {} {unit}", tx.t(key), n(v)));
    }
    if let Some(v) = f.1.get("holeSpeed") {
        out.push(format!("{} {}", tx.t("thc.holeSpeed"), n(v)));
    }
    out.join(", ")
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    None,
    Close,
    Draw,
    /// Ergebnis in den Schnitt schreiben
    Take,
}

impl TestWin {
    fn cut(&self) -> Option<&Value> {
        self.cuts.iter().find(|c| c["id"].as_str() == Some(&self.cut))
    }
    fn now(&self) -> Now {
        self.cut().map(|c| now_of(c, &self.settings)).unwrap_or(now_of(&Value::Null, &self.settings))
    }
    /// Stehen in der Zeichnung genau diese Tests, gelten ihre Werte von damals
    fn base(&self) -> Now {
        let same = |d: &Vals| Vals { best: self.v.best, measured: self.v.measured, ..d.clone() } == self.v;
        match (&self.drawn, &self.drawn_vals) {
            (Some((c, n)), Some(d)) if *c == self.cut && same(d) => *n,
            _ => self.now(),
        }
    }
    fn load(st: &Settings, libs: &Libs) -> TestWin {
        let lib = libs.lib(Kind::Plasma);
        let v: Value = st.get(KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        let known = |id: &str| lib.items.iter().any(|c| c["id"].as_str() == Some(id));
        let cut = v["cut"].as_str().filter(|c| known(c)).map(String::from).or(lib.active_id().map(String::from)).unwrap_or_default();
        let mut w = TestWin { v: Vals::start("kerf", &now_of(&Value::Null, &lib.settings)), cut, cuts: lib.items.clone(), settings: lib.settings.clone(), drawn: None, drawn_vals: None, spot: None };
        let test = v["test"].as_str().filter(|t| TESTS.contains(t)).unwrap_or("kerf").to_string();
        w.v = Vals::start(&test, &w.now());
        let n = |k: &str, d: f64, lo: f64, hi: f64| v[k].as_f64().filter(|x| x.is_finite()).unwrap_or(d).clamp(lo, hi);
        w.v = Vals { from: n("from", w.v.from, 0.0, 30000.0), to: n("to", w.v.to, 0.0, 30000.0), n: n("n", w.v.n, 1.0, 12.0), dia: n("dia", w.v.dia, 3.0, 60.0), best: n("best", w.v.best, 1.0, 12.0), measured: n("measured", 0.0, 0.0, 200.0), test };
        if let (Some(c), true) = (v["drawn"]["cut"].as_str(), v["drawn"]["now"].is_object()) {
            w.drawn = Some((c.into(), now_of(&v["drawn"]["now"], &v["drawn"]["now"])));
            let d = &v["drawn"]["vals"];
            w.drawn_vals = d["test"].as_str().map(|t| Vals { test: t.into(), from: js_number(d.get("from")), to: js_number(d.get("to")), n: js_number(d.get("n")), dia: js_number(d.get("dia")), best: 1.0, measured: 0.0 });
        }
        w
    }
    fn stored(&self) -> String {
        let mut j = json!({ "test": self.v.test, "from": self.v.from, "to": self.v.to, "n": self.v.n, "dia": self.v.dia, "best": self.v.best, "measured": self.v.measured, "cut": self.cut });
        if let (Some((c, n)), Some(d)) = (&self.drawn, &self.drawn_vals) {
            j["drawn"] = json!({ "cut": c, "now": now_json(n), "vals": { "test": d.test, "from": d.from, "to": d.to, "n": d.n, "dia": d.dia } });
        }
        j.to_string()
    }

    fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts) -> bool {
        form::card_named(ui, tx.t("ptw.sec.test"), "plasmaTest");
        let opts: Vec<(String, String)> = self.cuts.iter().filter_map(|c| Some((c["id"].as_str()?.to_string(), crate::simtab::clean_line(crate::libdata::text(c, "name"))))).collect();
        let (test, cut) = (self.v.test.clone(), self.cut.clone());
        crate::gens::choose(ui, "ptw-cut", tx.t("ptw.cut"), &mut self.cut, &opts);
        pick(ui, tx, "ptw-test", tx.t("ptw.test"), &mut self.v.test, &TESTS, "ptw.test.");
        if test != self.v.test || cut != self.cut {
            // anderer Test: passende Vorschläge
            self.v = Vals::start(&self.v.test.clone(), &self.now());
        }
        let v = &mut self.v;
        let (step, hi, unit) = match v.test.as_str() {
            "speed" => (50.0, 30000.0, "mm/min"),
            "pierce" => (0.05, 10.0, "s"),
            _ => (5.0, 100.0, "%"),
        };
        if v.test != "kerf" {
            let lo = if v.test == "pierce" { 0.0 } else if v.test == "speed" { 50.0 } else { 10.0 };
            num(ui, tx.t("ptw.from"), &mut v.from, lo, hi, step, unit);
            num(ui, tx.t("ptw.to"), &mut v.to, lo, hi, step, unit);
            num(ui, tx.t("ptw.n"), &mut v.n, 2.0, 12.0, 1.0, "");
        }
        if v.test == "holes" {
            num(ui, tx.t("ptw.dia"), &mut v.dia, 3.0, 60.0, 0.5, "mm");
        }
        form::card_named(ui, tx.t("ptw.sec.result"), "check");
        if v.test != "kerf" {
            let n = v.row().len() as f64;
            v.best = v.best.min(n);
            num(ui, tx.t("ptw.best"), &mut v.best, 1.0, n, 1.0, "");
        }
        if matches!(v.test.as_str(), "kerf" | "holes") {
            num(ui, tx.t(if v.test == "kerf" { "ptw.part" } else { "ptw.hole" }), &mut v.measured, 0.0, 200.0, 0.05, "mm");
        }
        let f = self.v.found(&self.base()).filter(|_| self.cut().is_some());
        let say = match &f {
            Some(f) => told(tx, f),
            None => tx.t(if self.v.measured > 0.0 { "ptw.wrong" } else { "ptw.missing" }),
        };
        form::note(ui, say, if f.is_some() { SUCCESS } else { MUTED }, false);
        form::wide(ui, "ptw-take", |ui| crate::pagelook::button_w(ui, &tx.t("ptw.take"), crate::pagelook::Tone::Plain, f.is_some(), 200.0).clicked())
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, room: bool, free: bool) -> Act {
        let (mut act, mut open) = (Act::None, true);
        let mut take = false;
        crate::gens::big_window(ctx, tx.t("ptw.title"), "plasmaTest", &mut open, |ui, body_h| {
            crate::gens::two_sides(
                ui,
                "plasmaTest",
                body_h,
                Some(tx.t("ptw.desc")),
                self,
                |w, ui| take = w.fields(ui, tx),
                |w, ui| {
                    let info = vec![tx.t(&format!("ptw.how.{}", w.v.test)), tx.t(&format!("ptw.look.{}", w.v.test))];
                    let mut warn = vec![];
                    if !room {
                        warn.push(tx.t("ptw.noRoom"));
                    }
                    if !free {
                        warn.push(tx.t("pnl.jobRuns"));
                    }
                    if w.v.test == "holes" && !(w.settings["smallHole"].as_f64().unwrap_or(0.0) >= w.v.dia) {
                        warn.push(tx.tv("ptw.small", &[("d", js_num(w.v.dia))]));
                    }
                    let n = stage::Notes::new(ui, &info, &warn, tx.t("ptw.hint"));
                    let (rect, _) = n.stage(ui);
                    stage::field(ui.painter(), rect);
                    picture(&ui.painter().with_clip_rect(rect), rect.shrink2(vec2(30.0, 44.0)), tx, &w.v, &w.base());
                    ui.add_space(10.0);
                    n.show(ui);
                },
            );
            let (c, ok) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &tx.t("ptw.draw"), room && free, |_| {});
            if ok {
                act = Act::Draw;
            }
            if c {
                act = Act::Close;
            }
        });
        if take {
            act = Act::Take;
        }
        if !open || (act == Act::None && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            act = Act::Close;
        }
        act
    }
}

/// Die Tests von oben, jede Form mit Nummer und Wert; die gewählte grün
fn picture(p: &egui::Painter, area: Rect, tx: &Texts, v: &Vals, now: &Now) {
    let [w, h] = v.size();
    let k = (area.width() as f64 / w.max(1.0)).min(area.height() as f64 / h.max(1.0)).min(7.0);
    let from = pos2(area.center().x - (w * k / 2.0) as f32, area.center().y + (h * k / 2.0) as f32);
    let at = |x: f64, y: f64| -> Pos2 { from + vec2((x * k) as f32, (-y * k) as f32) };
    let row = v.row();
    // Werte schräg versetzt, wenn sie nebeneinander nicht passen
    let tight = v.test != "kerf" && (w * k / row.len() as f64) < 74.0;
    for (i, (piece, _)) in v.pieces(now).iter().enumerate() {
        let mine = v.test != "kerf" && i + 1 == v.best.round() as usize;
        let st = Stroke::new(if mine { 4.0 } else { 2.4 }, if mine { SUCCESS } else { ACCENT });
        let (x, top, low) = match piece {
            Piece::Square { x, y, w } => {
                let r = Rect::from_two_pos(at(*x, *y), at(x + w, y + w));
                p.rect_stroke(r, 0, st, egui::StrokeKind::Middle);
                p.text(r.center(), Align2::CENTER_CENTER, format!("{0} × {0}", fmt_len_u(SQUARE, 1.0)), FontId::proportional(16.0), TEXT);
                return;
            }
            Piece::Line { a, b } => {
                p.line_segment([at(a.x, a.y), at(b.x, b.y)], st);
                (a.x, b.y, a.y)
            }
            Piece::Hole { x, y, d } => {
                p.circle_stroke(at(*x, *y), (d / 2.0 * k) as f32, st);
                (*x, y + d / 2.0, y - d / 2.0)
            }
        };
        let col = if mine { SUCCESS } else { TEXT };
        p.text(at(x, top) - vec2(0.0, 8.0), Align2::CENTER_BOTTOM, (i + 1).to_string(), FontId::proportional(16.0), col);
        let down = if tight && i % 2 == 1 { 24.0 } else { 8.0 };
        p.text(at(x, low) + vec2(0.0, down), Align2::CENTER_TOP, value(tx, &v.test, row[i]), FontId::proportional(11.5), if mine { SUCCESS } else { theme::MUTED });
    }
}

impl App {
    pub(crate) fn ptest_open(&mut self) {
        if self.project.bed_mode(self.project.active) != "plasma" {
            return self.log(self.tx.t("ptw.onlyPlasma"));
        }
        let st = Settings::load();
        let libs = Libs::load(&st, &self.tx);
        self.ex.ptest = Some(TestWin::load(&st, &libs));
    }

    pub(crate) fn ptest_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.ptest.take() else { return };
        let free = !self.link.has_job() && !self.plot.sending();
        let key = (w.v.size(), self.project.shapes().len());
        let at = match w.spot {
            Some((s, n, at)) if (s, n) == key => at,
            _ => {
                let boxes: Vec<[f64; 4]> = self.project.shapes().iter().filter_map(|s| crate::shapes::bounds_of([s])).map(|b| [b.min_x, b.min_y, b.max_x, b.max_y].map(|v| v / MM_TO_PX)).collect();
                let at = place(key.0, &boxes, self.project.bed);
                w.spot = Some((key.0, key.1, at));
                at
            }
        };
        let act = w.ui(ctx, &self.tx, at.is_some(), free);
        let mut found = None;
        match act {
            Act::None => {
                self.ex.ptest = Some(w);
                return;
            }
            Act::Draw => {
                if let Some(at) = at {
                    let now = w.now();
                    w.v.measured = 0.0;
                    w.drawn = Some((w.cut.clone(), now));
                    w.drawn_vals = Some(w.v.clone());
                    let new = shapes_of(&mut self.seed, &w.v, &now, &w.cut, at);
                    self.ed.add(&mut self.project, new);
                    self.refresh(true);
                    self.st.page = crate::shell::Page::Design;
                    self.log(self.tx.t("ptw.drawn"));
                }
            }
            Act::Take => found = w.v.found(&w.base()),
            Act::Close => {}
        }
        let mut own = crate::natstore::Store::load();
        own.set(KEY, w.stored());
        if let Some(f) = &found {
            let st = Settings::load();
            let mut libs = Libs::load(&st, &self.tx);
            if let Some(c) = f.0.as_object().filter(|c| !c.is_empty()) {
                libs.update(Kind::Plasma, &w.cut, &Value::Object(c.clone()));
            }
            libs.set_settings(Kind::Plasma, &f.1);
            libs.store(Kind::Plasma, &mut own);
        }
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        if let Some(f) = found {
            crate::rpanel::reload();
            self.lib.forget_cache();
            let name = w.cut().map(|c| crate::simtab::clean_line(crate::libdata::text(c, "name"))).unwrap_or_default();
            self.log(self.tx.tv("ptw.taken", &[("name", name), ("v", told(&self.tx, &f))]));
            // offen lassen, mit den neuen Werten
            let libs = Libs::load(&Settings::load(), &self.tx);
            w.cuts = libs.lib(Kind::Plasma).items.clone();
            w.settings = libs.lib(Kind::Plasma).settings.clone();
            self.ex.ptest = Some(w);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_free_place() {
        let bed = [600.0, 400.0];
        assert_eq!(place([90.0, 75.0], &[], bed), Some([15.0, 15.0]));
        assert_eq!(place([90.0, 75.0], &[[10.0, 10.0, 200.0, 100.0]], bed), Some([215.0, 15.0]));
        assert_eq!(place([90.0, 75.0], &[[10.0, 10.0, 590.0, 100.0]], bed), Some([15.0, 115.0]));
        assert_eq!(place([90.0, 75.0], &[[10.0, 10.0, 590.0, 380.0]], bed), None);
        // zwischen zwei Formen
        assert_eq!(place([90.0, 75.0], &[[0.0, 0.0, 200.0, 400.0], [320.0, 0.0, 600.0, 400.0]], bed), Some([215.0, 15.0]));
        assert_eq!((place([700.0, 75.0], &[], bed), place([570.0, 370.0], &[], bed)), (None, Some([15.0, 15.0])));
    }

    /// Jeder Test wird zu einem Programm mit genau den Werten, die im Bild stehen
    #[test]
    fn the_program_runs_with_the_values_in_the_picture() {
        let tx = Texts::new("en");
        let cut = json!({ "id": "A", "name": "a", "color": "#fff", "speed": 2000, "kerf": 1.5, "pierceHeight": 3.8, "pierceDelay": 0.5, "cutHeight": 1.5, "leadIn": 3, "leadOut": 0 });
        let st = Settings::from_map([("cnc_craft_plasma_cuts".to_string(), json!([cut]).to_string())].into_iter().collect());
        for test in TESTS {
            let now = now_of(&cut, &json!({ "smallHole": 25, "holeSpeed": 60 }));
            let v = Vals::start(test, &now);
            let mut seed = 3;
            let mut project = crate::project::Project::parse(&json!({ "format": "cnc-craft-project", "version": 1, "bed": { "w": 600, "h": 400 }, "machineMode": "plasma", "shapes": [] }).to_string()).ok().unwrap();
            *project.shapes_mut() = shapes_of(&mut seed, &v, &now, "A", [15.0, 15.0]);
            let made = crate::gcode::Job { project: &project, settings: &st, tx: &tx, grbl: None }.make().unwrap();
            let g = made.gcode.as_deref().unwrap();
            match test {
                "speed" => v.row().iter().for_each(|f| assert!(g.contains(&format!("G1 F{}\n", js_num(*f))), "{f}\n{g}")),
                "pierce" => v.row().iter().filter(|t| **t > 0.0).for_each(|t| assert!(g.contains(&format!("G4 P{} ", js_num(*t))), "{t}\n{g}")),
                "holes" => [800, 1000, 1200, 1400, 1600].iter().for_each(|f| assert!(g.contains(&format!("G1 F{f}\n")), "{f}\n{g}")),
                _ => assert!(g.contains("X14.25"), "{g}"),
            }
        }
    }
}
