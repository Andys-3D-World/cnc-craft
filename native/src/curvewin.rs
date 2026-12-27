//! GEWÖLBTES TEIL (Auftrag → Material, nur Laser-Bett): Der Laser folgt einem Zylinder, einer Kugel oder gemessenen Höhen.
//! Rechnung in core/src/curved.rs, eingesetzt in gcodefinish.rs. Die Einstellung gehört zum Bett (Feld `curve`), ohne sie
//! bleibt der G-Code, wie er war. Von hier fährt nichts: Höhen trägt man ein oder übernimmt das Z, auf dem der Kopf steht.
use crate::project::MM_TO_PX;
use crate::rpanel::parse_float;
use crate::rpjob::{check, hint, num_in, row};
use crate::settings::Settings;
use crate::texts::{plain, Texts};
use crate::theme::{self, WARNING};
use crate::{hmap, jsmath, rpsect, shapes, App};
use eframe::egui::{self, pos2, Align2, Stroke};
use serde_json::{json, Value};

pub const KEY: &str = "curve";
const KINDS: [&str; 4] = ["cyl", "dome", "points", "map"];
/// so nah muss der Kopf an einem Punkt stehen, damit „Z übernehmen“ geht (mm)
const NEAR: f64 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub on: bool,
    pub kind: String,
    pub dia: f64,
    pub along_x: bool,
    /// eigene Mitte statt der Mitte der Zeichnung
    pub own: bool,
    pub c: [f64; 2],
    /// Abstand Kopf–Teil im Fokus und Breite des Kopfs unten
    pub gap: f64,
    pub width: f64,
    /// Punkte: Anzahl je Richtung, Rechteck x, y, Breite, Höhe, Höhen Zeile für Zeile von vorn
    pub n: [usize; 2],
    pub rect: [f64; 4],
    pub z: Vec<Option<f64>>,
}
impl Default for Curve {
    fn default() -> Self {
        Curve { on: false, kind: "cyl".into(), dia: 80.0, along_x: true, own: false, c: [0.0; 2], gap: 6.0, width: 30.0, n: [3, 3], rect: [0.0, 0.0, 60.0, 60.0], z: vec![None; 9] }
    }
}
impl Curve {
    pub fn of(bed: Option<&Value>) -> Curve {
        let mut c = Curve::default();
        let Some(v) = bed.and_then(|b| b.get(KEY)).filter(|v| v.is_object()) else { return c };
        let f = |k: &Value, min: f64, max: f64, d: f64| k.as_f64().filter(|x| (min..=max).contains(x)).unwrap_or(d);
        c.on = v["on"] == json!(true);
        if let Some(k) = v["kind"].as_str().filter(|k| KINDS.contains(k)) {
            c.kind = k.into();
        }
        c.dia = f(&v["dia"], 1.0, 5000.0, c.dia);
        c.along_x = v["alongX"] != json!(false);
        c.own = v["own"] == json!(true);
        c.gap = f(&v["gap"], 0.0, 500.0, c.gap);
        c.width = f(&v["width"], 0.0, 500.0, c.width);
        for i in 0..2 {
            c.c[i] = f(&v["c"][i], -1e4, 1e4, c.c[i]);
            c.n[i] = f(&v["n"][i], 2.0, 5.0, 3.0) as usize;
            c.rect[i] = f(&v["rect"][i], -1e4, 1e4, c.rect[i]);
            c.rect[i + 2] = f(&v["rect"][i + 2], 1.0, 1e4, c.rect[i + 2]);
        }
        c.z = (0..c.n[0] * c.n[1]).map(|k| v["z"][k].as_f64().filter(|z| z.abs() <= 1000.0)).collect();
        c
    }
    pub fn json(&self) -> Value {
        json!({ "on": self.on, "kind": self.kind, "dia": self.dia, "alongX": self.along_x, "own": self.own, "c": self.c, "gap": self.gap, "width": self.width,
            "n": self.n, "rect": self.rect, "z": self.z })
    }
    /// Lage eines Punkts auf dem Bett (mm)
    fn at(&self, k: usize) -> [f64; 2] {
        let (i, j) = (k % self.n[0], k / self.n[0]);
        [self.rect[0] + self.rect[2] * i as f64 / (self.n[0] - 1) as f64, self.rect[1] + self.rect[3] * j as f64 / (self.n[1] - 1) as f64]
    }
    /// Punkt unter dem Kopf
    fn under(&self, w: [f64; 2]) -> Option<usize> {
        let far = |k: usize| (self.at(k)[0] - w[0]).hypot(self.at(k)[1] - w[1]);
        (0..self.z.len()).min_by(|a, b| far(*a).total_cmp(&far(*b))).filter(|k| far(*k) <= NEAR)
    }
    /// Mitte des Zylinders oder der Kugel
    fn mid(&self, shapes: &[Value]) -> [f64; 2] {
        if self.own {
            return self.c;
        }
        area(shapes).map_or(self.c, |b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0])
    }
}

/// Rechteck um die Zeichnung in mm
fn area(shapes: &[Value]) -> Option<[f64; 4]> {
    let made = |s: &&Value| crate::drawlayers::made(s) && s.get("keepOut") != Some(&json!(true));
    let b = shapes.iter().filter(made).filter_map(shapes::shape_bounds).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, b| [a[0].min(b.min_x), a[1].min(b.min_y), a[2].max(b.max_x), a[3].max(b.max_y)]);
    (b[0] <= b[2]).then(|| b.map(|v| v / MM_TO_PX))
}

/// Schritt für gcodefinish.rs. None = nichts eingestellt, Err = so entsteht kein Programm
pub fn step(bed: Option<&Value>, used: &[Value], st: &Settings, tx: &Texts) -> Option<Result<Value, String>> {
    let c = Curve::of(bed);
    if !c.on {
        return None;
    }
    let m = c.mid(used);
    let surface = match c.kind.as_str() {
        "cyl" => json!({ "kind": "cyl", "dia": c.dia, "alongX": c.along_x, "c": m[if c.along_x { 1 } else { 0 }] }),
        "dome" => json!({ "kind": "dome", "dia": c.dia, "cx": m[0], "cy": m[1] }),
        "points" => {
            let gone = c.z.iter().filter(|z| z.is_none()).count();
            if gone > 0 {
                return Some(Err(tx.tv("curve.missing", &[("n", gone.to_string())])));
            }
            let d = [0, 1].map(|i| c.rect[i + 2] / (c.n[i] - 1) as f64);
            json!({ "kind": "points", "map": { "x0": c.rect[0], "y0": c.rect[1], "dx": d[0], "dy": d[1], "nx": c.n[0], "ny": c.n[1], "z": c.z, "smooth": true } })
        }
        _ => match hmap::load(st).0 {
            Some(m) => json!({ "kind": "points", "map": m.to_json() }),
            None => return Some(Err(tx.t("curve.noMap"))),
        },
    };
    let head = format!("({})", crate::jobtext::ascii(&tx.gc_tv("curve.gcHeader", &[("kind", tx.gc(&format!("curve.kind.{}", c.kind)))])));
    Some(Ok(json!({ "surface": surface, "gap": c.gap, "half": c.width / 2.0, "head": [head] })))
}

/// Satz zu einem Fehler aus curved.rs (`line` ab 0)
pub fn refused(e: &Value, tx: &Texts) -> String {
    let n = e["line"].as_f64().unwrap_or(0.0) + 1.0;
    tx.tv(e["error"].as_str().unwrap_or("curve.errCode"), &[("n", jsmath::js_num(n)), ("v", jsmath::to_fixed(e["value"].as_f64().unwrap_or(0.0), 1))])
}
pub fn note(r: &Value, tx: &Texts) -> String {
    // „+ 0.0“: aus −0.00 wird 0.00
    let f = |k: &str| jsmath::to_fixed((r[k].as_f64().unwrap_or(0.0) * 100.0).round() / 100.0 + 0.0, 2);
    tx.tv("curve.note", &[("min", f("min")), ("max", f("max")), ("deg", jsmath::to_fixed(r["steep"].as_f64().unwrap_or(0.0), 0))])
}

impl App {
    pub(crate) fn curve_section(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("curve.title");
        rpsect::show(ui, "curve.title", &t, true, |ui| self.curve_body(ui));
    }

    /// Lage des Kopfs in der Zeichnung und sein Z
    fn curve_head(&self) -> Option<[f64; 3]> {
        let w = self.link.wpos.filter(|w| self.link.connected() && !self.link.inches() && w.iter().all(|v| v.is_finite()))?;
        Some(self.runner.drawn(w))
    }

    fn curve_body(&mut self, ui: &mut egui::Ui) {
        let i = self.project.active;
        let was = Curve::of(self.project.bed_entry(i));
        let mut c = was.clone();
        let head = self.curve_head();
        let tx = &self.tx;
        if let Some(v) = check(ui, tx, "curve.on", "curve.onTip", c.on, true) {
            c.on = v;
        }
        if !c.on {
            hint(ui, &tx.t("curve.off"));
        } else {
            let num = |ui: &mut egui::Ui, key: &str, tip: &str, name: &str, v: &mut f64, min: f64| {
                let t = if tip.is_empty() { String::new() } else { tx.t(tip) };
                if let Some(n) = row(ui, &tx.t(key), &t, |ui| num_in(ui, name, jsmath::js_num(*v), true)).map(|s| parse_float(&s)).filter(|n| n.is_finite() && *n >= min && n.abs() <= 5000.0) {
                    *v = n;
                }
            };
            let shown = tx.t(&format!("curve.kind.{}", c.kind));
            row(ui, &tx.t("curve.kind"), "", |ui| {
                rpsect::combo("curve-kind").width(150.0).selected_text(rpsect::combo_text(shown)).show_ui(ui, |ui| {
                    for k in KINDS {
                        ui.selectable_value(&mut c.kind, k.into(), tx.t(&format!("curve.kind.{k}")));
                    }
                });
            });
            match c.kind.as_str() {
                "cyl" | "dome" => {
                    num(ui, "curve.dia", "curve.diaTip", "curve-dia", &mut c.dia, 1.0);
                    if c.kind == "cyl" {
                        let shown = tx.t(if c.along_x { "curve.along.x" } else { "curve.along.y" });
                        row(ui, &tx.t("curve.along"), "", |ui| {
                            rpsect::combo("curve-along").width(150.0).selected_text(rpsect::combo_text(shown)).show_ui(ui, |ui| {
                                ui.selectable_value(&mut c.along_x, true, tx.t("curve.along.x"));
                                ui.selectable_value(&mut c.along_x, false, tx.t("curve.along.y"));
                            });
                        });
                    }
                    if let Some(v) = check(ui, tx, "curve.own", "curve.ownTip", c.own, true) {
                        // beim Einschalten steht dort, was bisher galt
                        c.c = c.mid(self.project.shapes()).map(|v| (v * 100.0).round() / 100.0);
                        c.own = v;
                    }
                    if c.own && (c.kind == "dome" || !c.along_x) {
                        num(ui, "curve.cx", "", "curve-cx", &mut c.c[0], -5000.0);
                    }
                    if c.own && (c.kind == "dome" || c.along_x) {
                        num(ui, "curve.cy", "", "curve-cy", &mut c.c[1], -5000.0);
                    }
                }
                "points" => {
                    for (k, key) in ["curve.nx", "curve.ny"].into_iter().enumerate() {
                        let mut v = c.n[k] as f64;
                        num(ui, key, "", key, &mut v, 2.0);
                        c.n[k] = v.round().clamp(2.0, 5.0) as usize;
                    }
                    for (k, key) in ["curve.x0", "curve.y0", "curve.w", "curve.h"].into_iter().enumerate() {
                        num(ui, key, "", key, &mut c.rect[k], if k > 1 { 1.0 } else { -5000.0 });
                    }
                    let b = area(self.project.shapes());
                    if rpsect::wide(ui, &mut self.icons, Some("frame"), &tx.t("curve.fromDrawing"), b.is_some()).clicked() {
                        if let Some(b) = b {
                            c.rect = [b[0], b[1], (b[2] - b[0]).max(1.0), (b[3] - b[1]).max(1.0)].map(|v| (v * 100.0).round() / 100.0);
                        }
                    }
                    // andere Punkte: die alten Höhen gelten dort nicht
                    if c.n != was.n || c.rect != was.rect {
                        c.z = vec![None; c.n[0] * c.n[1]];
                    }
                    let here = head.and_then(|w| c.under([w[0], w[1]]));
                    let text = match here {
                        Some(k) => tx.tv("curve.take", &[("n", (k + 1).to_string())]),
                        None => tx.t("curve.takeNone"),
                    };
                    if rpsect::wide(ui, &mut self.icons, Some("arrowDown"), &text, here.is_some()).on_hover_text(plain(&tx.t("curve.takeTip"))).clicked() {
                        if let (Some(k), Some(w)) = (here, head) {
                            c.z[k] = Some((w[2] * 1000.0).round() / 1000.0);
                        }
                    }
                    for k in 0..c.z.len() {
                        let q = c.at(k);
                        let label = tx.tv("curve.point", &[("n", (k + 1).to_string()), ("x", jsmath::to_fixed(q[0], 1)), ("y", jsmath::to_fixed(q[1], 1))]);
                        let shown = c.z[k].map_or(String::new(), jsmath::js_num);
                        if let Some(s) = row(ui, &label, "", |ui| num_in(ui, &format!("curve-z{k}"), shown, true)) {
                            c.z[k] = Some(parse_float(&s)).filter(|v| v.is_finite() && v.abs() <= 1000.0);
                        }
                    }
                }
                _ => match hmap::load(&Settings::load()).0 {
                    Some(m) => hint(ui, &tx.tv("curve.mapInfo", &[("nx", m.nx.to_string()), ("ny", m.ny.to_string()), ("date", crate::rpstock::short_date(&m.date))])),
                    None => rpsect::hint(ui, &tx.t("curve.noMap"), WARNING),
                },
            }
            num(ui, "curve.gap", "curve.gapTip", "curve-gap", &mut c.gap, 0.0);
            num(ui, "curve.width", "curve.widthTip", "curve-width", &mut c.width, 0.0);
            if crate::gcodesteps::Rotary::load(&Settings::load()).on {
                rpsect::hint(ui, &tx.t("curve.noRotary"), WARNING);
            }
            hint(ui, &tx.t(if matches!(c.kind.as_str(), "cyl" | "dome") { "curve.zeroTop" } else if c.kind == "points" { "curve.zeroPoints" } else { "curve.zeroMap" }));
            rpsect::hint(ui, &tx.t("curve.safe"), WARNING);
        }
        if c != was {
            self.project.set_bed_field(i, KEY, (c != Curve::default()).then(|| c.json()));
        }
    }

    /// Mittellinie, Rand oder Messpunkte auf dem Bett
    pub(crate) fn curve_overlay(&self, p: &egui::Painter, vr: egui::Rect) {
        let c = Curve::of(self.project.bed_entry(self.project.active));
        if !c.on || self.project.machine_mode(self.project.active) != "laser" {
            return;
        }
        let at = |x: f64, y: f64| self.view.to_screen(vr, (x * MM_TO_PX) as f32, (y * MM_TO_PX) as f32);
        let st = Stroke::new(1.2, theme::ACCENT);
        let m = c.mid(self.project.shapes());
        let bed = self.project.bed;
        match c.kind.as_str() {
            "cyl" => {
                for (d, w) in [(-c.dia / 2.0, 1.0), (0.0, 2.0), (c.dia / 2.0, 1.0)] {
                    let l = if c.along_x { [at(0.0, m[1] + d), at(bed[0], m[1] + d)] } else { [at(m[0] + d, 0.0), at(m[0] + d, bed[1])] };
                    p.add(egui::Shape::dashed_line(&l, Stroke::new(w, theme::ACCENT), 8.0, 5.0));
                }
            }
            "dome" => {
                let o = at(m[0], m[1]);
                p.circle_stroke(o, (at(m[0] + c.dia / 2.0, m[1]).x - o.x).abs(), st);
                p.line_segment([o - egui::vec2(6.0, 0.0), o + egui::vec2(6.0, 0.0)], st);
                p.line_segment([o - egui::vec2(0.0, 6.0), o + egui::vec2(0.0, 6.0)], st);
            }
            "points" => {
                for (k, z) in c.z.iter().enumerate() {
                    let q = c.at(k);
                    let o = at(q[0], q[1]);
                    let col = if z.is_some() { theme::ACCENT } else { WARNING };
                    p.circle_filled(o, 4.0, col);
                    let text = z.map_or(format!("{}", k + 1), |z| format!("{} · {}", k + 1, jsmath::to_fixed(z, 2)));
                    p.text(pos2(o.x + 7.0, o.y - 5.0), Align2::LEFT_CENTER, text, theme::font(10.0, theme::W::Semi), col);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(kv: &[(&str, &str)]) -> Settings {
        Settings::from_map(kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
    }
    fn rect(x: f64, y: f64, w: f64, h: f64) -> Value {
        json!({ "id": "r", "type": "rect", "x": x * 2.0, "y": y * 2.0, "w": w * 2.0, "h": h * 2.0 })
    }

    #[test]
    fn broken_values_fall_back_and_good_ones_come_back() {
        assert_eq!(Curve::of(None), Curve::default());
        let bad = json!({ "curve": { "on": "yes", "kind": "cube", "dia": -4, "n": [99, 1], "rect": ["a", 0, 0, -3], "z": [1, "x", null, 1e9] } });
        let c = Curve::of(Some(&bad));
        assert_eq!(c, Curve { z: vec![Some(1.0), None, None, None, None, None, None, None, None], ..Default::default() });
        let good = Curve { on: true, kind: "points".into(), n: [2, 3], rect: [5.0, 6.0, 40.0, 20.0], z: vec![Some(0.5); 6], own: true, c: [3.0, 4.0], along_x: false, ..Default::default() };
        assert_eq!(Curve::of(Some(&json!({ "curve": good.json() }))), good);
    }

    #[test]
    fn the_middle_is_the_drawing_unless_set_by_hand() {
        let tx = Texts::new("en");
        let bed = |c: Curve| json!({ "curve": c.json() });
        let s = [rect(10.0, 20.0, 40.0, 10.0)];
        let on = Curve { on: true, ..Default::default() };
        assert!(step(Some(&bed(Curve::default())), &s, &settings(&[]), &tx).is_none());
        let v = step(Some(&bed(on.clone())), &s, &settings(&[]), &tx).unwrap().unwrap();
        assert_eq!((v["surface"]["c"].as_f64(), v["half"].as_f64()), (Some(25.0), Some(15.0)));
        let v = step(Some(&bed(Curve { along_x: false, ..on.clone() })), &s, &settings(&[]), &tx).unwrap().unwrap();
        assert_eq!(v["surface"]["c"].as_f64(), Some(30.0));
        let v = step(Some(&bed(Curve { kind: "dome".into(), own: true, c: [1.0, 2.0], ..on })), &s, &settings(&[]), &tx).unwrap().unwrap();
        assert_eq!((v["surface"]["cx"].as_f64(), v["surface"]["cy"].as_f64()), (Some(1.0), Some(2.0)));
        // so versteht es die Rechnung
        assert!(serde_json::from_value::<crate::curved::Step>(v).is_ok());
    }

    #[test]
    fn points_need_every_height_and_a_map_must_exist() {
        let tx = Texts::new("en");
        let mut c = Curve { on: true, kind: "points".into(), n: [2, 2], z: vec![Some(0.0), Some(1.0), None, Some(2.0)], ..Default::default() };
        let run = |c: &Curve, st: &Settings| step(Some(&json!({ "curve": c.json() })), &[], st, &tx).unwrap();
        assert_eq!(run(&c, &settings(&[])).unwrap_err(), tx.tv("curve.missing", &[("n", "1".into())]));
        c.z[2] = Some(3.0);
        let v = run(&c, &settings(&[])).unwrap();
        assert_eq!((v["surface"]["map"]["dx"].as_f64(), v["surface"]["map"]["z"][2].as_f64()), (Some(60.0), Some(3.0)));
        assert!(serde_json::from_value::<crate::curved::Step>(v).is_ok());
        c.kind = "map".into();
        assert_eq!(run(&c, &settings(&[])).unwrap_err(), tx.t("curve.noMap"));
        let map = r#"{"x0":0,"y0":0,"dx":10,"dy":10,"nx":2,"ny":2,"z":[0,1,2,3],"date":"x"}"#;
        assert!(serde_json::from_value::<crate::curved::Step>(run(&c, &settings(&[(hmap::KEY, map)])).unwrap()).is_ok());
    }

    #[test]
    fn the_point_under_the_head() {
        let c = Curve { n: [3, 2], rect: [10.0, 20.0, 40.0, 30.0], z: vec![None; 6], ..Default::default() };
        assert_eq!((c.at(1), c.at(5)), ([30.0, 20.0], [50.0, 50.0]));
        assert_eq!((c.under([31.0, 21.0]), c.under([50.0, 48.5]), c.under([20.0, 20.0])), (Some(1), Some(5), None));
    }
}
