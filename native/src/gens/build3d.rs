//! ZUSAMMENGEBAUT: Lagen von Platten in der 3D-Ansicht (liegend, stehend), Ritzlinien als schmale Streifen und gefaltete
//! Schachteln. Welt wie in box3d.rs: x nach rechts, y nach hinten, z nach oben, mm.
use super::XY;
use crate::kit::Piece;
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;
use crate::texts::Texts;
use eframe::egui;
use serde_json::{json, Value};

pub type V3 = [f64; 3];

/// liegt: x nach rechts, y nach hinten, die Dicke nach oben
pub fn flat(o: V3) -> Value {
    json!({ "o": o, "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] })
}
/// steht quer: x nach rechts, y nach oben; `o` liegt auf der Rückseite, die Dicke kommt nach vorn
pub fn front(o: V3) -> Value {
    json!({ "o": o, "u": [1, 0, 0], "v": [0, 0, 1], "n": [0, -1, 0] })
}
/// steht längs: x nach hinten, y nach oben, die Dicke nach rechts
pub fn side(o: V3) -> Value {
    json!({ "o": o, "u": [0, 1, 0], "v": [0, 0, 1], "n": [1, 0, 0] })
}

/// Ritzlinien als Streifen der Breite `w` (Gravuren sind in der 3D-Ansicht Flächen)
pub fn strokes(lines: &[ScoreLine], w: f64) -> Vec<Vec<XY>> {
    let mut out = vec![];
    for l in lines {
        let mut p = l.pts.clone();
        p.dedup();
        if l.closed && p.len() > 1 && p.first() == p.last() {
            p.pop();
        }
        let n = p.len();
        if n < 2 {
            continue;
        }
        let side = |s: f64| -> Vec<XY> {
            (0..n)
                .map(|i| {
                    let (a, b) = if l.closed { (p[(i + n - 1) % n], p[(i + 1) % n]) } else { (p[i.saturating_sub(1)], p[(i + 1).min(n - 1)]) };
                    let len = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                    [p[i][0] - (b[1] - a[1]) / len * s, p[i][1] + (b[0] - a[0]) / len * s]
                })
                .collect()
        };
        let (a, b) = (side(w / 2.0), side(w / -2.0));
        if l.closed && n > 2 {
            out.extend([a, b]);
        } else {
            out.push(a.into_iter().chain(b.into_iter().rev()).collect());
        }
    }
    out
}

/// alle Linien eines Teils, wo sie in der Rechnung liegen
pub fn lines_of(p: &Piece) -> Vec<super::Line> {
    let mut l = super::boxkit::area_lines(&p.area, [0.0; 2]);
    l.extend(super::boxkit::area_lines(&p.pocket, [0.0; 2]).into_iter().map(|l| super::Line { mode: "pocket", ..l }));
    l.extend(super::orn::engrave_lines(&p.marks, [0.0; 2]));
    l.extend(p.lines.iter().map(|q| super::Line { pts: q.pts.clone(), closed: q.closed, mode: "engrave" }));
    l
}
/// Teile, die beim Schneiden ineinander liegen (wie in der Rechnung), als ein Stück aufs Bett legen
pub fn laid_nested(tx: &Texts, list: &[Piece], bed: XY) -> super::platelist::Laid {
    let sets: Vec<(Vec<super::Line>, String)> = list.iter().map(|p| (lines_of(p), tx.t(&format!("gen.3d.p.{}", p.name)))).collect();
    let mut l = super::platelist::lay(vec![(sets.iter().flat_map(|s| s.0.clone()).collect(), String::new())], bed);
    let mut lines = std::mem::take(&mut l.parts).into_iter().flat_map(|p| p.lines);
    l.parts = sets.into_iter().map(|(s, label)| super::Part { lines: lines.by_ref().take(s.len()).collect(), label }).collect();
    l
}
/// Baukasten (kit.rs) für die 3D-Ansicht: je Stück eine Platte, in derselben Reihenfolge wie `laid`
pub fn view(list: &[Piece]) -> Value {
    let mut out = vec![];
    for p in list {
        let mut marks: Vec<Vec<XY>> = p.marks.iter().flatten().cloned().collect();
        marks.extend(strokes(&p.lines, 0.4));
        for a in &p.at {
            out.extend(super::platelist::panels(p.name, &p.area, &json!({ "o": a.o, "u": a.u, "v": a.v, "n": a.n() }), p.tint, &marks));
        }
    }
    Value::Array(out)
}
/// Schnur oder Faden von `a` nach `b`, `d` mm dick: nur in der 3D-Ansicht, wird nicht geschnitten
pub fn string(name: &str, a: V3, b: V3, d: f64, tint: [u8; 3]) -> Value {
    let u = [0, 1, 2].map(|k| b[k] - a[k]);
    let l = u.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-9);
    let u = u.map(|v| v / l);
    // quer dazu, möglichst waagerecht
    let v = if u[2].abs() > 0.99 { [1.0, 0.0, 0.0] } else { cross([0.0, 0.0, 1.0], u) };
    let k = v.iter().map(|v| v * v).sum::<f64>().sqrt();
    let v = v.map(|v| v / k);
    let n = cross(u, v);
    let o = [0, 1, 2].map(|k| a[k] - v[k] * d / 2.0 - n[k] * d / 2.0);
    let q = |x: f64, y: f64| json!({ "x": x, "y": y });
    json!({ "name": name, "pts": [q(0.0, 0.0), q(l, 0.0), q(l, d), q(0.0, d)], "holes": [], "at": { "o": o, "u": u, "v": v, "n": n }, "t": d, "tint": tint, "still": true })
}
/// ein Stück mit eigener Dicke, das nicht geschnitten wird (Rundholz, Rolle): nur in der 3D-Ansicht, rundum in seiner Farbe
pub fn extra(name: &str, area: &Multi, at: &crate::kit::Place, t: f64, tint: [u8; 3]) -> Vec<Value> {
    let mut l = super::platelist::panels(name, area, &json!({ "o": at.o, "u": at.u, "v": at.v, "n": at.n() }), Some(tint), &[]);
    for p in &mut l {
        (p["t"], p["still"], p["clear"]) = (json!(t), json!(true), json!(true));
    }
    l
}
/// Rundholz: `at` ist die Mitte eines Endes, die Länge geht in Richtung der Dicke
pub fn dowel(at: &crate::kit::Place, d: f64, len: f64) -> Vec<Value> {
    extra("rod", &crate::flatkit::area_of(crate::flatkit::circle([0.0; 2], d / 2.0)), at, len, [205, 160, 104])
}
/// Baukasten aufs Bett: Schnitt, Taschen, Gravur, Ritzlinien
pub fn laid(tx: &Texts, list: &[Piece], bed: XY) -> super::platelist::Laid {
    let mut out = vec![];
    for p in list {
        let l = lines_of(p);
        for _ in &p.at {
            out.push((l.clone(), tx.t(&format!("gen.3d.p.{}", p.name))));
        }
    }
    super::platelist::lay(out, bed)
}

/// Text mit Schrift, wie ihn viele Generatoren gravieren
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub text: String,
    pub font: String,
    pub bold: bool,
}
impl Words {
    pub fn new(text: &str) -> Words {
        Words { text: text.into(), font: crate::textshape::FALLBACK_FONT.into(), bold: false }
    }
    pub fn load(&mut self, s: &Value) {
        super::take_text(s, "text", &mut self.text, 60);
        super::take_text(s, "font", &mut self.font, 60);
        super::take_bool(s, "bold", &mut self.bold);
    }
    pub fn save(&self, s: &mut Value) {
        (s["text"], s["font"], s["bold"]) = (json!(self.text), json!(self.font), json!(self.bold));
    }
    pub fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts, id: &str, label: String) {
        super::deco_text(ui, tx, label, &mut self.text, 60, &tx.t("gen.textEmpty"));
        self.font_fields(ui, tx, id);
    }
    pub fn font_fields(&mut self, ui: &mut egui::Ui, tx: &Texts, id: &str) {
        ui.label(tx.t("text.font"));
        crate::textwin::font_combo(ui, tx, id, &mut self.font);
        ui.end_row();
        super::check(ui, tx.t("text.bold"), &mut self.bold);
    }
    /// Flächen eines Textes in dieser Schrift (Großbuchstaben 40 mm hoch); jeder Hinweis nur einmal
    pub fn area(&self, tx: &Texts, text: &str, warn: &mut Vec<String>) -> Multi {
        self.area_wide(tx, text, [40.0, 0.0], warn)
    }
    /// … `size` = Höhe und zusätzlicher Abstand der Zeichen
    pub fn area_wide(&self, tx: &Texts, text: &str, size: [f64; 2], warn: &mut Vec<String>) -> Multi {
        let mut w = vec![];
        let t = super::orn::trace_wide(tx, text, &self.font, self.bold, 130.0, size, &mut w);
        if t.area.is_empty() && !t.lines.is_empty() {
            w.push(tx.t("osg.warnLines"));
        }
        w.into_iter().for_each(|w| if !warn.contains(&w) { warn.push(w) });
        t.area
    }
    /// ein anderer Text mittig in das Feld x0, y0, x1, y1: Großbuchstaben `high` hoch, kleiner nur, wenn er sonst nicht passt
    pub fn small(&self, tx: &Texts, text: &str, b: [f64; 4], high: f64, warn: &mut Vec<String>) -> Multi {
        let mut a = self.area_wide(tx, text, [high, 0.0], warn);
        if a.is_empty() {
            return a;
        }
        let s = crate::flatkit::span(&a);
        let k = ((b[2] - b[0]) / (s[2] - s[0])).min((b[3] - b[1]) / (s[3] - s[1])).min(1.0);
        a.iter_mut().flatten().flatten().for_each(|q| *q = [q[0] * k, q[1] * k]);
        crate::flatkit::moved(&a, [(b[0] + b[2] - (s[0] + s[2]) * k) / 2.0, (b[1] + b[3] - (s[1] + s[3]) * k) / 2.0])
    }
    /// der eigene Text, so groß wie möglich mittig in das Feld x0, y0, x1, y1; auch Schriften nur aus Strichen
    pub fn fit(&self, tx: &Texts, b: [f64; 4], warn: &mut Vec<String>) -> (Multi, Vec<ScoreLine>) {
        self.fit_wide(tx, b, &|_| 0.0, warn)
    }
    /// … `gap` = zusätzlicher Abstand der Zeichen bei dieser Schrifthöhe, für durchgeschnittene Schrift
    pub fn fit_wide(&self, tx: &Texts, b: [f64; 4], gap: &dyn Fn(f64) -> f64, warn: &mut Vec<String>) -> (Multi, Vec<ScoreLine>) {
        const H: f64 = 40.0;
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if self.text.trim().is_empty() || w <= 1.0 || h <= 1.0 {
            return Default::default();
        }
        let trace = |more: f64, warn: &mut Vec<String>| super::orn::trace_wide(tx, self.text.trim(), &self.font, self.bold, 130.0, [H, more], warn);
        let scale = |t: &crate::ornament::OrnamentText| {
            let s = t.area.iter().flatten().flatten().chain(t.lines.iter().flat_map(|l| &l.pts)).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
            (w / (s[2] - s[0])).min(h / (s[3] - s[1]).max(1e-6))
        };
        let mut t = trace(0.0, warn);
        // mehr Abstand macht die Schrift kleiner, dann braucht sie wieder etwas mehr
        for _ in 0..4 {
            let k = scale(&t);
            let more = gap(k * H) / k;
            if !(more > 0.0 && more < H) {
                break;
            }
            t = trace(more, &mut vec![]);
        }
        let all = || t.area.iter().flatten().flatten().chain(t.lines.iter().flat_map(|l| &l.pts));
        let s = all().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
        if !(s[2] > s[0]) {
            return Default::default();
        }
        let k = (w / (s[2] - s[0])).min(h / (s[3] - s[1]).max(1e-6));
        let (dx, dy) = ((b[0] + b[2]) / 2.0 - (s[0] + s[2]) / 2.0 * k, (b[1] + b[3]) / 2.0 - (s[1] + s[3]) / 2.0 * k);
        let go = |r: &Vec<XY>| r.iter().map(|q| [q[0] * k + dx, q[1] * k + dy]).collect::<Vec<_>>();
        (t.area.iter().map(|p| p.iter().map(go).collect()).collect(), t.lines.iter().map(|l| ScoreLine { pts: go(&l.pts), closed: l.closed }).collect())
    }
    /// Feld auf einer Wand: ohne Text eine Reihe Motive, sonst der Text mit einem Motiv links und rechts
    pub fn banner(&self, tx: &Texts, b: [f64; 4], tiles: &[Vec<XY>], warn: &mut Vec<String>) -> (Multi, Vec<ScoreLine>) {
        use crate::{flatkit::area_of, motifs};
        if self.text.trim().is_empty() {
            return (motifs::row(b, tiles).into_iter().flat_map(area_of).collect(), vec![]);
        }
        let s = if tiles.is_empty() { 0.0 } else { (b[3] - b[1]).min(0.18 * (b[2] - b[0])) };
        let g = 1.25 * s;
        let (mut marks, lines) = self.fit(tx, [b[0] + g, b[1], b[2] - g, b[3]], warn);
        if s > 0.0 {
            let y = (b[1] + b[3]) / 2.0;
            for (k, x) in [b[0] + s / 2.0, b[2] - s / 2.0].into_iter().enumerate() {
                marks.extend(area_of(motifs::put(&tiles[k % tiles.len()], [x, y], s, 0.0)));
            }
        }
        (marks, lines)
    }
}
/// die Vorlagen (Ø 1) eines Anlasses
pub fn tiles(theme: &str) -> Vec<Vec<XY>> {
    crate::boxpattern::theme(theme).map(|t| t.0.iter().filter_map(|s| crate::boxpattern::tile(s)).collect()).unwrap_or_default()
}

/// eine ebene Fläche der Faltschachtel in der Welt: Punkt (x, y) des Zuschnitts liegt bei o + u·x + v·y
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub o: V3,
    pub u: V3,
    pub v: V3,
}
fn add(a: V3, b: V3, k: f64) -> V3 {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn turn(v: V3, axis: V3, ang: f64) -> V3 {
    let (s, c) = ang.sin_cos();
    let d = axis[0] * v[0] + axis[1] * v[1] + axis[2] * v[2];
    let x = cross(axis, v);
    [0, 1, 2].map(|k| v[k] * c + x[k] * s + axis[k] * d * (1.0 - c))
}
impl Plane {
    pub fn at(&self, q: XY) -> V3 {
        add(add(self.o, self.u, q[0]), self.v, q[1])
    }
    /// Seite, zu der gefaltet wird (innen)
    pub fn n(&self) -> V3 {
        cross(self.u, self.v)
    }
    /// die Fläche hinter der Falzlinie durch `hinge` (der Zuschnitt geht dort in Richtung `away` weiter), um `deg` Grad
    /// nach innen gefaltet und danach `lift` weiter nach innen geschoben (liegt auf einer anderen Lage)
    pub fn fold(&self, hinge: XY, away: XY, deg: f64, lift: f64) -> Plane {
        let out = [0, 1, 2].map(|k| self.u[k] * away[0] + self.v[k] * away[1]);
        let axis = cross(out, self.n());
        let a = deg.to_radians();
        let h = self.at(hinge);
        let (u, v) = (turn(self.u, axis, a), turn(self.v, axis, a));
        let o = add(add(h, u, -hinge[0]), v, -hinge[1]);
        Plane { o: add(o, self.n(), lift), u, v }
    }
    pub fn json(&self) -> Value {
        json!({ "o": self.o, "u": self.u, "v": self.v, "n": self.n() })
    }
}

/// Prüfung für die Tests der Generatoren: jedes Teil ein Stück, Gravur auf dem Teil, nichts steckt im anderen, die 3D-Ansicht hat
/// so viele Platten wie Teile geschnitten werden, und jedes Teil hat einen Namen
#[cfg(test)]
pub fn check_kit(name: &str, list: &[Piece], t: f64) {
    let tx = Texts::new("de");
    for p in list {
        assert_eq!(p.area.len(), 1, "{name}: {}", p.name);
        assert!(p.marks.iter().flatten().flatten().all(|q| crate::kit::inside(&p.area, q[0], q[1])), "{name}: engraving beside {}", p.name);
        let key = format!("gen.3d.p.{}", p.name);
        assert_ne!(tx.t(&key), key, "{name}");
    }
    assert_eq!(crate::kit::clash(list, t, 0.03), None, "{name}");
    let n: usize = list.iter().map(|p| p.at.len()).sum();
    assert_eq!((view(list).as_array().unwrap().len(), laid(&tx, list, [600.0, 600.0]).parts.len()), (n, n), "{name}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: V3, b: V3) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9)
    }
    #[test]
    fn a_folded_flap_stands_up_and_folds_over() {
        // Boden 10 × 20 liegt, die Wand dahinter (y > 20) klappt hoch
        let floor = Plane { o: [0.0; 3], u: [1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0] };
        let wall = floor.fold([0.0, 20.0], [0.0, 1.0], 90.0, 0.0);
        assert!(near(wall.at([3.0, 25.0]), [3.0, 20.0, 5.0]), "{:?}", wall.at([3.0, 25.0]));
        // innen ist vorn
        assert!(near(wall.n(), [0.0, -1.0, 0.0]));
        // der Deckel an der Wand liegt über dem Boden
        let lid = wall.fold([0.0, 30.0], [0.0, 1.0], 90.0, 0.0);
        assert!(near(lid.at([3.0, 34.0]), [3.0, 16.0, 10.0]), "{:?}", lid.at([3.0, 34.0]));
        // linke Wand (x < 0), umgeschlagen und 2 mm nach innen versetzt
        let left = floor.fold([0.0, 0.0], [-1.0, 0.0], 90.0, 0.0);
        assert!(near(left.at([-6.0, 5.0]), [0.0, 5.0, 6.0]));
        let back = left.fold([-6.0, 0.0], [-1.0, 0.0], 180.0, 2.0);
        assert!(near(back.at([-10.0, 5.0]), [2.0, 5.0, 2.0]), "{:?}", back.at([-10.0, 5.0]));
    }
    #[test]
    fn lines_become_narrow_bands() {
        let sq = ScoreLine { closed: true, pts: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]] };
        let open = ScoreLine { closed: false, pts: vec![[0.0, 0.0], [10.0, 0.0]] };
        assert_eq!(strokes(&[sq], 0.5).len(), 2);
        assert_eq!(strokes(&[open], 0.5), vec![vec![[0.0, 0.25], [10.0, 0.25], [10.0, -0.25], [0.0, -0.25]]]);
        assert!(strokes(&[ScoreLine { closed: false, pts: vec![[1.0, 1.0]] }], 0.5).is_empty());
    }
}
