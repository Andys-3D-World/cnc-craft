//! GLEICHE ABSTÄNDE UND GLEICHE HÖHE BEIM VERSCHIEBEN: zieht man eine Form neben andere, rastet sie ein, sobald der Abstand zum Nachbarn
//! so groß ist wie einer, den es in der Reihe schon gibt, oder wenn sie genau in der Mitte zwischen zwei Nachbarn liegt.
//! Die gleichen Abstände stehen dabei als Maß in der Zeichnung. Ebenso rasten Kanten an Kanten und Mitten an Mitten der
//! nächsten Teile ein; eine gestrichelte Linie zeigt, woran.
//!
//! - Gerechnet wird mit den Rahmen. Eine Gruppe zählt als ein Teil. Zur Reihe gehört, was auf gleicher Höhe liegt (bzw.
//!   für Spalten übereinander).
//! - Was das gezogene Teil umgibt oder überdeckt (Löcher in einer Platte), ist kein Nachbar.
//! - Gehört zum Objektfang. Punkte der Zeichnung und Hilfslinien gehen vor, das Raster nicht.
use crate::drawtools::label_box;
use crate::project::MM_TO_PX;
use crate::shapes::{self, Bounds};
use crate::App;
use eframe::egui::{self, vec2, Color32, Rect, Stroke};
use serde_json::Value;
use std::collections::HashMap;

const COLOR: Color32 = Color32::from_rgb(0xff, 0x3d, 0xf0);
/// kleinster Abstand, der zählt (Welt-Pixel), und Spielraum beim Vergleichen
const LEAST: f64 = 0.02;
const EPS: f64 = 1e-6;
/// mehr Maße zeigt das Bild nicht
const MAX_MARKS: usize = 12;
/// an so vielen nächsten Teilen wird ausgerichtet, mit diesem Anteil des Fangradius
const NEAREST: usize = 12;
const ALIGN: f64 = 0.6;

/// Rahmen als [x von, x bis], [y von, y bis]
pub type Frame = [[f64; 2]; 2];

/// ein gleicher Abstand (oder eine Linie beim Ausrichten) zum Zeichnen: Achse (0 = waagerecht), von, bis und die Lage quer dazu
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub axis: usize,
    pub from: f64,
    pub to: f64,
    pub at: f64,
}

// ------------------------------------------------------------------ Rechnung (ohne Fenster)

pub fn frame(b: &Bounds) -> Frame {
    [[b.min_x, b.max_x], [b.min_y, b.max_y]]
}

/// Rahmen aller Teile außer denen, die gerade gezogen werden (`taken` = Nummern in der Liste); Gruppen als ein Teil
pub fn frames(list: &[Value], taken: impl Fn(usize) -> bool) -> Vec<Frame> {
    let mut out: Vec<Frame> = Vec::new();
    let mut groups: HashMap<&str, usize> = HashMap::new();
    for (i, s) in list.iter().enumerate() {
        if taken(i) || crate::project::not_shown(s) {
            continue;
        }
        let Some(f) = shapes::shape_bounds(s).map(|b| frame(&b)).filter(|f| f.iter().flatten().all(|v| v.is_finite())) else { continue };
        let gid = s.get("groupId").and_then(Value::as_str).filter(|g| !g.is_empty());
        match gid.and_then(|g| groups.get(g)) {
            Some(&k) => {
                for (o, n) in out[k].iter_mut().zip(f) {
                    *o = [o[0].min(n[0]), o[1].max(n[1])];
                }
            }
            None => {
                if let Some(g) = gid {
                    groups.insert(g, out.len());
                }
                out.push(f);
            }
        }
    }
    out
}

fn overlap(a: [f64; 2], b: [f64; 2]) -> bool {
    a[0] <= b[1] && b[0] <= a[1]
}

/// Teile in einer Reihe mit `m`, sortiert nach dem Anfang, dazu der größte Endwert bis hierher
struct Row {
    list: Vec<Frame>,
    axis: usize,
}

impl Row {
    fn new(all: &[Frame], m: &Frame, axis: usize) -> Row {
        // was das gezogene Teil ganz umgibt, ist die Platte und kein Nachbar
        let around = |f: &Frame| (0..2).all(|a| f[a][0] <= m[a][0] + EPS && f[a][1] >= m[a][1] - EPS);
        let mut list: Vec<Frame> = all.iter().filter(|f| overlap(f[1 - axis], m[1 - axis]) && !around(f)).copied().collect();
        list.sort_by(|a, b| a[axis][0].total_cmp(&b[axis][0]));
        Row { list, axis }
    }
    /// Nachbarn ohne etwas dazwischen und ihr Abstand
    fn pairs(&self) -> Vec<(Frame, Frame)> {
        let a = self.axis;
        let mut out = Vec::new();
        let mut left: Option<Frame> = None;
        for f in &self.list {
            if let Some(l) = left.filter(|l| f[a][0] - l[a][1] >= LEAST) {
                out.push((l, *f));
            }
            if left.is_none_or(|l| f[a][1] > l[a][1]) {
                left = Some(*f);
            }
        }
        out
    }
    /// nächster Nachbar vor und nach dem Stück `m`; es darf sie um `slack` überdecken (so weit zieht der Fang)
    fn sides(&self, m: [f64; 2], slack: f64) -> (Option<Frame>, Option<Frame>) {
        let a = self.axis;
        let mid = (m[0] + m[1]) / 2.0;
        let l = self.list.iter().filter(|f| f[a][1] <= m[0] + slack && f[a][1] <= mid).max_by(|x, y| x[a][1].total_cmp(&y[a][1]));
        let r = self.list.iter().filter(|f| f[a][0] >= m[1] - slack && f[a][0] >= mid).min_by(|x, y| x[a][0].total_cmp(&y[a][0]));
        (l.copied(), r.copied())
    }
}

/// Verschiebung entlang einer Achse bis zum nächsten gleichen Abstand, höchstens `radius`
fn shift(all: &[Frame], m: &Frame, axis: usize, radius: f64) -> Option<f64> {
    let row = Row::new(all, m, axis);
    let me = m[axis];
    let (l, r) = row.sides(me, radius);
    let mut best: Option<f64> = None;
    let mut take = |d: f64| {
        if d.abs() <= radius && best.is_none_or(|b| d.abs() < b.abs() - EPS) {
            best = Some(d);
        }
    };
    if let (Some(l), Some(r)) = (l, r) {
        if r[axis][0] - l[axis][1] - (me[1] - me[0]) >= 2.0 * LEAST {
            take((l[axis][1] + r[axis][0] - me[0] - me[1]) / 2.0);
        }
    }
    for (a, b) in row.pairs() {
        let g = b[axis][0] - a[axis][1];
        if let Some(l) = l {
            take(l[axis][1] + g - me[0]);
        }
        if let Some(r) = r {
            take(r[axis][0] - g - me[1]);
        }
    }
    best
}

/// alle Abstände der Reihe, die so groß sind wie der zu einem Nachbarn von `m` (mindestens zwei, sonst leer)
fn marks(all: &[Frame], m: &Frame, axis: usize) -> Vec<Gap> {
    let row = Row::new(all, m, axis);
    let (l, r) = row.sides(m[axis], EPS);
    let size = |p: &(Frame, Frame)| p.1[axis][0] - p.0[axis][1];
    let mine: Vec<(Frame, Frame)> = [l.map(|l| (l, *m)), r.map(|r| (*m, r))].into_iter().flatten().filter(|p| size(p) >= LEAST).collect();
    // der Platz, in dem das Teil jetzt liegt, ist kein Abstand mehr
    let rest: Vec<(Frame, Frame)> = row.pairs().into_iter().filter(|p| p.1[axis][0] <= m[axis][0] + EPS || p.0[axis][1] >= m[axis][1] - EPS).collect();
    let mut best: Vec<(Frame, Frame)> = Vec::new();
    for one in &mine {
        let g = size(one);
        let same: Vec<(Frame, Frame)> = mine.iter().chain(&rest).filter(|p| (size(p) - g).abs() < 1e-4).copied().collect();
        if same.len() > best.len().max(1) {
            best = same;
        }
    }
    let mid = |p: &(Frame, Frame)| {
        let (a, b) = (p.0[1 - axis], p.1[1 - axis]);
        let (lo, hi) = (a[0].max(b[0]), a[1].min(b[1]));
        if lo <= hi { (lo + hi) / 2.0 } else { (m[1 - axis][0] + m[1 - axis][1]) / 2.0 }
    };
    let far = |g: &Gap| ((g.from + g.to) / 2.0 - (m[axis][0] + m[axis][1]) / 2.0).abs();
    let mut out: Vec<Gap> = best.iter().map(|p| Gap { axis, from: p.0[axis][1], to: p.1[axis][0], at: mid(p) }).collect();
    out.sort_by(|a, b| far(a).total_cmp(&far(b)));
    out.truncate(MAX_MARKS);
    out
}

/// die nächsten Teile um `m` (Abstand der Rahmen): nur an ihnen wird ausgerichtet, sonst hinge die Form überall fest
pub fn nearest(all: &[Frame], m: &Frame) -> Vec<Frame> {
    let d = |f: &Frame| -> f64 { (0..2).map(|a| (f[a][0] - m[a][1]).max(m[a][0] - f[a][1]).max(0.0).powi(2)).sum() };
    let mut l: Vec<(f64, Frame)> = all.iter().map(|f| (d(f), *f)).collect();
    if l.len() > NEAREST {
        l.select_nth_unstable_by(NEAREST, |a, b| a.0.total_cmp(&b.0));
        l.truncate(NEAREST);
    }
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    l.into_iter().map(|v| v.1).collect()
}

/// Anfang, Mitte und Ende eines Stücks
fn three(v: [f64; 2]) -> [f64; 3] {
    [v[0], (v[0] + v[1]) / 2.0, v[1]]
}
/// Kanten passen zu Kanten, Mitten nur zu Mitten
fn fits(i: usize, k: usize) -> bool {
    (i == 1) == (k == 1)
}

/// Verschiebung bis zur nächsten gleichen Kante oder Mitte
fn align(near: &[Frame], m: &Frame, axis: usize, radius: f64) -> Option<f64> {
    let me = three(m[axis]);
    let mut best: Option<f64> = None;
    for f in near {
        for (k, v) in three(f[axis]).into_iter().enumerate() {
            for (i, w) in me.into_iter().enumerate() {
                let d = v - w;
                if fits(i, k) && d.abs() <= radius && best.is_none_or(|b| d.abs() < b.abs() - EPS) {
                    best = Some(d);
                }
            }
        }
    }
    best
}

/// Linien durch gleiche Kanten und Mitten, von Teil zu Teil (`axis` = Richtung, in der ausgerichtet ist)
fn lines(near: &[Frame], m: &Frame, axis: usize) -> Vec<Gap> {
    let o = 1 - axis;
    let mut out: Vec<(usize, Gap)> = Vec::new();
    for (i, w) in three(m[axis]).into_iter().enumerate() {
        let mut span: Option<[f64; 2]> = None;
        for f in near {
            if three(f[axis]).into_iter().enumerate().any(|(k, v)| fits(i, k) && (v - w).abs() < 1e-4) {
                let s = span.unwrap_or(m[o]);
                span = Some([s[0].min(f[o][0]), s[1].max(f[o][1])]);
            }
        }
        if let Some(s) = span {
            out.push((i, Gap { axis: o, from: s[0], to: s[1], at: w }));
        }
    }
    // gleich große Teile: beide Kanten reichen, die Mitte dazu wäre nur mehr Strich
    if out.len() == 3 {
        out.remove(1);
    }
    out.into_iter().map(|v| v.1).collect()
}

/// Ergebnis beim Verschieben: neuer Weg, gleiche Abstände und Linien durch gleiche Kanten oder Mitten
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hit {
    pub way: [f64; 2],
    pub gaps: Vec<Gap>,
    pub lines: Vec<Gap>,
}

/// Weg beim Verschieben: `m` = Rahmen vor dem Ziehen, `raw` = Weg der Maus, `base` = Weg, wie er sonst wäre (Raster,
/// Hilfslinie); nur Achsen mit `free` rasten ein. `near` = Teile zum Ausrichten (`nearest`). Je Achse gewinnt, was näher
/// liegt. None = nichts in der Nähe
pub fn snap_move(all: &[Frame], near: &[Frame], m: &Frame, raw: [f64; 2], base: [f64; 2], free: [bool; 2], radius: f64) -> Option<Hit> {
    let mut d = base;
    let mut hit = [false; 2];
    for a in 0..2 {
        if !free[a] {
            continue;
        }
        let mut way = d;
        way[a] = raw[a];
        let now = moved(m, way);
        let found = [shift(all, &now, a, radius), align(near, &now, a, radius * ALIGN)];
        if let Some(s) = found.into_iter().flatten().min_by(|x, y| x.abs().total_cmp(&y.abs())) {
            d[a] = raw[a] + s;
            hit[a] = true;
        }
    }
    if !hit.contains(&true) {
        return None;
    }
    let now = moved(m, d);
    let of = |f: &dyn Fn(usize) -> Vec<Gap>| (0..2).filter(|a| hit[*a]).flat_map(f).collect();
    Some(Hit { way: d, gaps: of(&|a| marks(all, &now, a)), lines: of(&|a| lines(near, &now, a)) })
}

/// Rahmen nach dem Weg `d`
pub fn moved(m: &Frame, d: [f64; 2]) -> Frame {
    std::array::from_fn(|a| m[a].map(|v| v + d[a]))
}

// ------------------------------------------------------------------ Bild

impl App {
    /// die gleichen Abstände mit ihrem Maß, solange das Teil eingerastet ist
    pub(crate) fn even_overlay(&self, p: &egui::Painter, vr: Rect) {
        let st = Stroke::new(1.5, COLOR);
        let ends = |g: &Gap| {
            let w = |v: f64, at: f64| if g.axis == 0 { self.view.to_screen(vr, v as f32, at as f32) } else { self.view.to_screen(vr, at as f32, v as f32) };
            (w(g.from, g.at), w(g.to, g.at))
        };
        for g in &self.dt.grip.even.lines {
            let (a, b) = ends(g);
            // ein Stück über die Teile hinaus, damit man sie neben der Kontur sieht
            let out = (b - a).normalized() * 12.0;
            p.extend(egui::Shape::dashed_line(&[a - out, b + out], Stroke::new(1.0, COLOR), 5.0, 3.0));
        }
        for g in &self.dt.grip.even.gaps {
            let (a, b) = ends(g);
            p.line_segment([a, b], st);
            let tick = if g.axis == 0 { vec2(0.0, 5.0) } else { vec2(5.0, 0.0) };
            for e in [a, b] {
                p.line_segment([e - tick, e + tick], st);
            }
            let text = crate::unitfld::fmt_len((g.to - g.from) / MM_TO_PX, 2.0);
            let mid = a + (b - a) * 0.5;
            let wide = text.chars().count() as f32 * 6.6 + 10.0;
            // waagerecht: Maß über der Linie, senkrecht: rechts daneben
            let at = if g.axis == 0 { mid + vec2(-wide / 2.0, -26.0) } else { mid + vec2(9.0, -8.0) };
            label_box(p, at, &text, COLOR);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ALL: [bool; 2] = [true, true];
    fn f(x: f64, y: f64, w: f64, h: f64) -> Frame {
        [[x, x + w], [y, y + h]]
    }
    fn go(all: &[Frame], m: Frame, raw: [f64; 2]) -> Option<([f64; 2], Vec<Gap>)> {
        snap_move(all, &[], &m, raw, raw, ALL, 5.0).map(|h| (h.way, h.gaps))
    }

    /// Reihe mit 10 Abstand: das dritte Teil landet bei 10, dahinter wie davor
    #[test]
    fn third_part_takes_the_gap_of_the_row() {
        let row = [f(0.0, 0.0, 20.0, 20.0), f(30.0, 0.0, 20.0, 20.0)];
        let (d, g) = go(&row, f(0.0, 0.0, 20.0, 20.0), [63.0, 4.0]).unwrap();
        assert_eq!(d, [60.0, 4.0]);
        assert_eq!(g, [Gap { axis: 0, from: 50.0, to: 60.0, at: 12.0 }, Gap { axis: 0, from: 20.0, to: 30.0, at: 10.0 }]);
        assert_eq!(go(&row, f(0.0, 0.0, 20.0, 20.0), [-28.0, 0.0]).unwrap().0, [-30.0, 0.0]);
        // zu weit weg, oder nicht auf gleicher Höhe
        assert!(go(&row, f(0.0, 0.0, 20.0, 20.0), [66.0, 0.0]).is_none());
        assert!(go(&row, f(0.0, 0.0, 20.0, 20.0), [61.0, 40.0]).is_none());
    }

    /// in der Mitte zwischen zwei verschieden großen Nachbarn
    #[test]
    fn centred_between_two() {
        let two = [f(0.0, 0.0, 10.0, 50.0), f(80.0, 10.0, 40.0, 20.0)];
        let (d, g) = go(&two, f(0.0, 0.0, 30.0, 10.0), [28.0, 15.0]).unwrap();
        assert_eq!(d, [30.0, 15.0]);
        assert_eq!(g.iter().map(|g| (g.from, g.to)).collect::<Vec<_>>(), [(10.0, 30.0), (60.0, 80.0)]);
        // kein Platz dazwischen: nichts
        assert!(go(&two, f(0.0, 0.0, 70.0, 10.0), [12.0, 15.0]).is_none());
    }

    /// Spalte und Reihe zugleich (Raster aus vier Teilen)
    #[test]
    fn both_directions() {
        let l = [f(0.0, 0.0, 20.0, 20.0), f(25.0, 0.0, 20.0, 20.0), f(0.0, 30.0, 20.0, 20.0), f(25.0, 30.0, 20.0, 20.0), f(50.0, 0.0, 20.0, 20.0), f(0.0, 60.0, 20.0, 20.0)];
        let (d, g) = go(&l, f(0.0, 0.0, 20.0, 20.0), [52.0, 28.0]).unwrap();
        // waagerecht 5 wie in der Reihe; senkrecht gibt es in dieser Spalte nur einen Nachbarn und kein Vorbild
        assert_eq!((d, g.len()), ([50.0, 28.0], 2));
        assert_eq!(go(&l, f(0.0, 0.0, 20.0, 20.0), [2.0, 88.0]).unwrap().0, [2.0, 90.0]);
    }

    /// die Platte um die Löcher ist kein Nachbar, ein Teil über zwei anderen zählt nicht als Lücke
    #[test]
    fn the_plate_around_is_no_neighbour() {
        let l = [f(0.0, 0.0, 200.0, 60.0), f(20.0, 20.0, 10.0, 10.0), f(60.0, 20.0, 10.0, 10.0)];
        let (d, g) = go(&l, f(0.0, 0.0, 10.0, 10.0), [98.0, 21.0]).unwrap();
        assert_eq!((d, g.len()), ([100.0, 21.0], 2));
        let l = [f(0.0, 0.0, 20.0, 20.0), f(30.0, 0.0, 20.0, 20.0), f(10.0, 0.0, 30.0, 20.0)];
        assert!(go(&l, f(0.0, 0.0, 20.0, 20.0), [61.0, 0.0]).is_none());
    }

    /// gesperrte Achse bleibt, das Raster gibt nach, die andere Richtung behält den Weg vom Raster
    #[test]
    fn locked_axis_and_grid() {
        let row = [f(0.0, 0.0, 20.0, 20.0), f(30.0, 0.0, 20.0, 20.0)];
        let m = f(0.0, 0.0, 20.0, 20.0);
        assert!(snap_move(&row, &[], &m, [61.0, 0.0], [61.0, 0.0], [false, true], 5.0).is_none());
        assert_eq!(snap_move(&row, &[], &m, [61.0, 3.0], [64.0, 4.0], ALL, 5.0).unwrap().way, [60.0, 4.0]);
    }

    /// Kante an Kante, Mitte an Mitte, aber nie Kante an Mitte; Umkreis 3 (0,6 × 5)
    #[test]
    fn edges_and_centres_line_up() {
        let one = [f(0.0, 0.0, 40.0, 20.0)];
        let go = |m: Frame, raw: [f64; 2]| snap_move(&one, &one, &m, raw, raw, ALL, 5.0);
        let s = f(0.0, 0.0, 10.0, 10.0);
        // Unterkanten: Linie von Teil zu Teil
        let h = go(s, [100.0, 2.0]).unwrap();
        assert_eq!((h.way, h.lines), ([100.0, 0.0], vec![Gap { axis: 0, from: 0.0, to: 110.0, at: 0.0 }]));
        // Mitten auf 10
        let h = go(s, [100.0, 6.0]).unwrap();
        assert_eq!((h.way, h.lines[0].at), ([100.0, 5.0], 10.0));
        // Oberkante auf Unterkante
        assert_eq!(go(s, [100.0, -12.0]).unwrap().way, [100.0, -10.0]);
        // Unterkante auf der Mitte (10) zählt nicht: dort ist die Oberkante auf 20 gemeint
        assert_eq!(go(f(0.0, 0.0, 10.0, 100.0), [100.0, 10.0]), None);
        assert!(go(s, [100.0, 24.0]).is_none());
        // beide Richtungen zugleich
        assert_eq!(go(s, [13.0, 4.0]).unwrap().way, [15.0, 5.0]);
        // gleich groß: zwei Linien statt drei
        assert_eq!(go(f(0.0, 0.0, 40.0, 20.0), [100.0, 1.0]).unwrap().lines.len(), 2);
    }

    /// drittes Teil: gleicher Abstand waagerecht und gleiche Höhe senkrecht, auf einmal
    #[test]
    fn gap_and_height_together() {
        let row = [f(0.0, 0.0, 20.0, 20.0), f(30.0, 0.0, 20.0, 20.0)];
        let h = snap_move(&row, &row, &f(0.0, 0.0, 20.0, 20.0), [63.0, 2.0], [63.0, 2.0], ALL, 5.0).unwrap();
        assert_eq!((h.way, h.gaps.len(), h.lines.len()), ([60.0, 0.0], 2, 2));
        assert_eq!(h.lines[0], Gap { axis: 0, from: 0.0, to: 80.0, at: 0.0 });
    }

    /// ausgerichtet wird nur an den nächsten Teilen
    #[test]
    fn only_the_nearest_parts() {
        let l: Vec<Frame> = (0..100).rev().map(|i| f(i as f64 * 30.0, 0.0, 20.0, 20.0)).collect();
        let n = nearest(&l, &f(0.0, 40.0, 20.0, 20.0));
        assert_eq!(n.iter().map(|v| v[0][0]).collect::<Vec<_>>(), (0..NEAREST).map(|i| i as f64 * 30.0).collect::<Vec<_>>());
    }

    /// Gruppen sind ein Teil, Gezogenes und die Rückseite zählen nicht
    #[test]
    fn groups_count_as_one() {
        let r = |x: f64, g: Option<&str>| {
            let mut s = json!({ "type": "rect", "x": x, "y": 0.0, "w": 10.0, "h": 10.0 });
            if let Some(g) = g {
                s["groupId"] = json!(g);
            }
            s
        };
        let l = [r(0.0, Some("a")), r(50.0, None), r(20.0, Some("a")), r(90.0, None)];
        assert_eq!(frames(&l, |i| i == 1), [f(0.0, 0.0, 30.0, 10.0), f(90.0, 0.0, 10.0, 10.0)]);
    }

    /// 20 000 Teile: ein Schritt der Maus muss flott bleiben
    #[test]
    fn many_parts() {
        let l: Vec<Frame> = (0..20_000).map(|i| f((i % 200) as f64 * 30.0, (i / 200) as f64 * 30.0, 20.0, 20.0)).collect();
        let (d, g) = go(&l, f(0.0, 0.0, 20.0, 20.0), [6002.0, 0.0]).unwrap();
        assert_eq!((d, g.len()), ([6000.0, 0.0], MAX_MARKS));
    }
}
