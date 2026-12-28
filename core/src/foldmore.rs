//! WEITERE FALTSCHACHTELN (zu foldbox.rs): Banderole zum Überschieben, Umschlag und Pyramide. Ergebnis in derselben Form wie
//! `fold_box`, dazu `tree`: die Flächen mit ihrer Falzlinie, damit die 3D-Ansicht den Zuschnitt falten kann.
use crate::flatkit::{area_of, closed, filleted};
use crate::foldbox::{clean_ring, flap_poly, fmt, fold, msg, perforate, round_hole, snap, tab_poly, tab_width, window_hole, FoldBoxOptions, MAX_THICKNESS, MIN_FLAP, MIN_SIZE, THIN_LIMIT};
use crate::polyclip::{self, Op};
use serde_json::{json, Value};

type XY = [f64; 2];
pub const STYLES: [&str; 3] = ["sleeve", "envelope", "pyramid"];

struct Face {
    name: &'static str,
    rings: Vec<Vec<XY>>,
    /// Fläche, an der sie hängt, Punkt auf der Falz, Richtung nach außen, Winkel, so viele Pappen weiter innen
    from: Option<(usize, XY, XY, f64, f64)>,
}
#[derive(Default)]
struct Sheet {
    faces: Vec<Face>,
    folds: Vec<[XY; 2]>,
    holes: Vec<Vec<XY>>,
    errors: Vec<Value>,
    warnings: Vec<Value>,
    outer: [f64; 3],
    flap: f64,
    /// Umriss, wenn er schon der Reihe nach bekannt ist (schräge Kanten passen nach dem Runden nicht genau aneinander)
    ring: Vec<XY>,
}
impl Sheet {
    fn face(&mut self, name: &'static str, ring: Vec<XY>, from: Option<(usize, XY, XY, f64, f64)>) -> usize {
        self.faces.push(Face { name, rings: vec![ring], from });
        self.faces.len() - 1
    }
    fn flap(&mut self, a: XY, b: XY, n: XY, len: f64, on: usize, deg: f64, lift: f64) {
        self.face("foldFlap", flap_poly(a, b, n, len), Some((on, a, n, deg, lift)));
        fold(&mut self.folds, a, b);
    }
}
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<XY> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Maße innen (Breite, Tiefe, Höhe); beim Umschlag gibt es keine Tiefe, bei der Pyramide ist der Boden quadratisch
pub fn inner_sizes(o: &FoldBoxOptions) -> (f64, f64, f64) {
    let t = if o.outside { 2.0 * o.thickness } else { 0.0 };
    match o.style.as_str() {
        "envelope" => (o.width - t, 0.0, o.height - t),
        "pyramid" => (o.width - t, o.width - t, o.height - t),
        _ => (o.width - t, o.depth - t, o.height),
    }
}

fn sleeve(o: &FoldBoxOptions, (w, d, h): (f64, f64, f64)) -> Sheet {
    let (t, c) = (o.thickness, o.clearance);
    let mut s = Sheet { outer: [w + 2.0 * t, d + 2.0 * t, h], ..Default::default() };
    // von Falz zu Falz gemessen; die Klebelasche liegt innen an der Vorderseite
    let (wf, df) = (w + t, d + t);
    let x = [0.0, wf - t / 2.0, wf + df - t / 2.0, 2.0 * wf + df - t / 2.0, 2.0 * (wf + df) - t / 2.0];
    let back = s.face("back", rect(x[2], 0.0, x[3], h), None);
    let left = s.face("left", rect(x[1], 0.0, x[2], h), Some((back, [x[2], 0.0], [-1.0, 0.0], 90.0, 0.0)));
    let right = s.face("right", rect(x[3], 0.0, x[4], h), Some((back, [x[3], 0.0], [1.0, 0.0], 90.0, 0.0)));
    s.face("front", rect(x[0], 0.0, x[1], h), Some((left, [x[1], 0.0], [-1.0, 0.0], 90.0, 0.0)));
    for k in 1..4 {
        fold(&mut s.folds, [x[k], 0.0], [x[k], h]);
    }
    let most = w - 3.0;
    if o.flap > most {
        s.warnings.push(msg("fold.warn.glueLong", vec![("want", json!(fmt(o.flap))), ("max", json!(fmt(most)))]));
    }
    s.flap = o.flap.min(most).max(MIN_FLAP);
    s.flap([x[4], c], [x[4], h - c], [1.0, 0.0], s.flap, right, 90.0, 1.2);
    let cx = x[1] - wf / 2.0;
    if o.window_w > 0.0 && o.window_h > 0.0 {
        // das Fenster bleibt neben der Klebelasche
        let free = [2.0 * (x[1] - 3.0 - cx).min(cx - s.flap - 2.0), h - 10.0];
        if o.window_w > free[0] || o.window_h > free[1] {
            s.errors.push(msg("fold.err.window", vec![("w", json!(fmt(free[0].max(0.0)))), ("h", json!(fmt(free[1].max(0.0))))]));
        }
        s.holes.push(window_hole(cx, h / 2.0, o.window_w, o.window_h));
    }
    if o.hang_d > 0.0 {
        let most = (w - 6.0).min(h - 8.0);
        if o.hang_d > most {
            s.errors.push(msg("fold.err.hang", vec![("max", json!(fmt(most.max(0.0))))]));
        }
        s.holes.push(round_hole((x[2] + x[3]) / 2.0, h - 4.0 - o.hang_d / 2.0, o.hang_d));
    }
    s
}

fn envelope(o: &FoldBoxOptions, (w, _, h): (f64, f64, f64)) -> Sheet {
    let (t, c) = (o.thickness, o.clearance);
    let mut s = Sheet { outer: [w + 2.0 * t, 4.0 * t, h + 2.0 * t], ..Default::default() };
    let (wf, hf) = (w + 2.0 * t, h + 2.0 * t);
    let back = s.face("back", rect(0.0, 0.0, wf, hf), None);
    // die Vorderseite klappt hoch und wird auf die beiden Seitenlaschen geklebt
    let up = hf * 0.8;
    let front = rect(c + t, -up, wf - c - t, 0.0);
    s.face("front", front, Some((back, [0.0, 0.0], [0.0, -1.0], 180.0, 2.0)));
    fold(&mut s.folds, [c + t, 0.0], [wf - c - t, 0.0]);
    let most = w * 0.4;
    if o.flap > most {
        s.warnings.push(msg("fold.warn.glueLong", vec![("want", json!(fmt(o.flap))), ("max", json!(fmt(most)))]));
    }
    s.flap = o.flap.min(most).max(MIN_FLAP);
    for (x, n) in [(0.0, -1.0), (wf, 1.0)] {
        s.flap([x, c + t], [x, hf - 2.0 * t], [n, 0.0], s.flap, back, 180.0, 1.0);
    }
    // Klappe oben mit runder Spitze; ihre Lasche steckt in einem Schlitz der Vorderseite
    let long = (hf * 0.45).min(wf * 0.5);
    let tw = tab_width(wf * 0.5);
    let half = (wf * 0.12).max(tw / 2.0 + 6.0).min(wf / 2.0 - 1.0);
    let (a, b, m) = (c, wf - c, wf / 2.0);
    let lid = filleted(&[([a, hf], 0.0), ([b, hf], 0.0), ([m + half, hf + long], 5.0), ([m - half, hf + long], 5.0)]);
    let i = s.face("top", lid, Some((back, [0.0, hf], [0.0, 1.0], 118.0, 0.0)));
    fold(&mut s.folds, [a, hf], [b, hf]);
    if o.lock {
        s.faces[i].rings.push(tab_poly([m, hf + long], [0.0, 1.0], tw, t, c));
        let (y, thin) = (-(hf - long - (t + c) / 2.0), t + c);
        s.holes.push(rect(m - tw / 2.0 - c, y - thin / 2.0, m + tw / 2.0 + c, y + thin / 2.0));
    }
    s
}

fn pyramid(o: &FoldBoxOptions, (w, _, h): (f64, f64, f64)) -> Sheet {
    let t = o.thickness;
    let b = w + 2.0 * t;
    let tall = h + t;
    let mut s = Sheet { outer: [b, b, h + 2.0 * t], ..Default::default() };
    let slant = tall.hypot(b / 2.0);
    let lean = (2.0 * tall / b).atan();
    // Loch fürs Band knapp unter der Spitze, dort wo die Fläche breit genug dafür ist
    let d = if o.hang_d > 0.0 { o.hang_d } else { 4.0 };
    let room = d / 2.0 + 3.0;
    let down = room / ((b / 2.0) / slant).atan().sin();
    if down + room > slant * 0.6 {
        s.errors.push(msg("fold.err.hang", vec![("max", json!(fmt(((slant * 0.6) / (1.0 / ((b / 2.0) / slant).atan().sin() + 1.0) - 3.0).max(0.0) * 2.0)))]));
        return s;
    }
    let floor = s.face("bottom", rect(0.0, 0.0, b, b), None);
    let side = ((slant * slant + b * b / 4.0).sqrt() - 2.0 * down).max(1.0);
    let most = (b * 0.2).min(side * 0.4);
    if o.flap > most {
        s.warnings.push(msg("fold.warn.glueLong", vec![("want", json!(fmt(o.flap))), ("max", json!(fmt(most)))]));
    }
    s.flap = o.flap.min(most).max(MIN_FLAP);
    // Winkel zwischen zwei Nachbarflächen
    let bend = (lean.cos() * lean.cos()).acos().to_degrees();
    for (k, name) in ["front", "right", "back", "left"].into_iter().enumerate() {
        // Seite k: Kante a → e gegen den Uhrzeigersinn, nach außen n
        let corner = [[0.0, 0.0], [b, 0.0], [b, b], [0.0, b]];
        let (a, e) = (corner[k], corner[(k + 1) % 4]);
        let u = [(e[0] - a[0]) / b, (e[1] - a[1]) / b];
        let n = [u[1], -u[0]];
        let at = |x: f64, y: f64| [a[0] + u[0] * x + n[0] * y, a[1] + u[1] * x + n[1] * y];
        let tip = at(b / 2.0, slant);
        let side = filleted(&[(a, 0.0), (tip, 2.0), (e, 0.0)]);
        let peak: Vec<XY> = side.iter().filter(|q| (q[0] - tip[0]).hypot(q[1] - tip[1]) < slant * 0.4).copied().collect();
        let i = s.face(name, side, Some((floor, a, n, 180.0 - lean.to_degrees(), 0.0)));
        fold(&mut s.folds, a, e);
        s.holes.push(round_hole(at(b / 2.0, slant - down)[0], at(b / 2.0, slant - down)[1], d));
        // zwei gegenüberliegende Seiten bekommen Laschen, die hinter die Nachbarn greifen
        s.ring.push(a);
        let flaps = s.faces.len();
        if k % 2 == 1 {
            for (p, q, m) in [(a, tip, 1.0), (e, tip, -1.0)] {
                let l = (q[0] - p[0]).hypot(q[1] - p[1]);
                let v = [(q[0] - p[0]) / l, (q[1] - p[1]) / l];
                let out = [v[1] * m, -v[0] * m];
                let on = |f: f64| [p[0] + v[0] * f, p[1] + v[1] * f];
                s.flap(on(down * 0.5), on(l - 2.0 * down), out, s.flap, i, bend, 0.6);
            }
            // flap_poly: unten, oben, dann außen zurück
            let f = |s: &Sheet, k: usize, order: [usize; 6]| order.map(|j| s.faces[flaps + k].rings[0][j]);
            let (up, back) = (f(&s, 0, [0, 5, 4, 3, 2, 1]), f(&s, 1, [1, 2, 3, 4, 5, 0]));
            s.ring.extend(up);
            s.ring.extend(peak);
            s.ring.extend(back);
        } else {
            s.ring.extend(peak);
        }
    }
    s
}

pub fn fold_more(o: &FoldBoxOptions) -> Result<Value, String> {
    let t = o.thickness;
    let inner = inner_sizes(o);
    let (mut errors, mut warnings) = (vec![], vec![]);
    if !(t > 0.0) {
        errors.push(msg("fold.err.thickness", vec![]));
    } else if t > MAX_THICKNESS {
        errors.push(msg("fold.err.tooThick", vec![("max", json!(MAX_THICKNESS))]));
    } else if t > THIN_LIMIT {
        warnings.push(msg("fold.warn.thick", vec![("t", json!(fmt(t)))]));
    }
    let smallest = [inner.0, inner.2, if o.style == "sleeve" { inner.1 } else { inner.0 }].into_iter().fold(f64::MAX, |a, b| if b.is_nan() { f64::NAN } else { a.min(b) });
    if !(smallest >= MIN_SIZE) {
        errors.push(msg("fold.err.small", vec![("min", json!(MIN_SIZE))]));
    } else if t > 0.0 && t <= MAX_THICKNESS && smallest < 10.0 * t {
        errors.push(msg("fold.err.thickForSize", vec![("min", json!(fmt(10.0 * t)))]));
    }
    if !(o.flap >= MIN_FLAP) {
        errors.push(msg("fold.err.flapShort", vec![("min", json!(MIN_FLAP))]));
    }
    let size = |errors: Vec<Value>, warnings: Vec<Value>| {
        json!({ "outline": [], "holes": [], "folds": [], "dashes": [], "panels": [], "flaps": [], "locks": [], "tree": [], "w": 0, "h": 0,
            "inner": { "w": inner.0, "d": inner.1, "h": inner.2 }, "outer": { "w": 0, "d": 0, "h": 0 }, "lengths": { "tuck": 0, "side": 0 }, "errors": errors, "warnings": warnings })
    };
    if !errors.is_empty() {
        return Ok(size(errors, warnings));
    }
    if o.flap < 8.0 {
        warnings.push(msg("fold.warn.flapShort", vec![]));
    }
    if o.style == "sleeve" && (o.window_w > 0.0) != (o.window_h > 0.0) {
        warnings.push(msg("fold.warn.windowHalf", vec![]));
    }
    let s = match o.style.as_str() {
        "envelope" => envelope(o, inner),
        "pyramid" => pyramid(o, inner),
        _ => sleeve(o, inner),
    };
    warnings.extend(s.warnings);
    if !s.errors.is_empty() {
        return Ok(size(s.errors, warnings));
    }
    let round = |p: &[XY]| -> Vec<XY> { p.iter().map(|q| [snap(q[0]), snap(q[1])]).collect() };
    let u = if s.ring.is_empty() {
        let polys: Vec<_> = s.faces.iter().flat_map(|f| &f.rings).map(|r| area_of(closed(round(r)))).collect();
        polyclip::run(Op::Union, &polys)?
    } else {
        area_of(closed(round(&s.ring)))
    };
    if u.len() != 1 || u[0].len() != 1 {
        return Ok(size(vec![msg("fold.err.geometry", vec![])], warnings));
    }
    let outline = clean_ring(&u[0][0]);
    let b = crate::flatkit::span(&u);
    let mv = |p: &XY| [p[0] - b[0], p[1] - b[1]];
    let all = |p: &[XY]| p.iter().map(mv).collect::<Vec<_>>();
    let folds: Vec<[XY; 2]> = s.folds.iter().map(|l| [mv(&l[0]), mv(&l[1])]).collect();
    let tree: Vec<Value> = s.faces.iter().map(|f| json!({ "name": f.name, "rings": f.rings.iter().map(|r| all(r)).collect::<Vec<_>>(),
        "from": f.from.as_ref().map(|q| json!({ "on": q.0, "at": mv(&q.1), "away": q.2, "deg": q.3, "lift": q.4 })) })).collect();
    Ok(json!({
        "outline": all(&outline), "holes": s.holes.iter().map(|h| all(h)).collect::<Vec<_>>(), "folds": folds,
        "dashes": folds.iter().flat_map(|l| perforate(*l)).collect::<Vec<_>>(), "panels": [], "flaps": [], "locks": [], "tree": tree,
        "w": b[2] - b[0], "h": b[3] - b[1], "inner": { "w": inner.0, "d": inner.1, "h": inner.2 },
        "outer": { "w": s.outer[0], "d": s.outer[1], "h": s.outer[2] }, "lengths": { "tuck": s.flap, "side": s.flap }, "errors": [], "warnings": warnings
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{common, cut, material};

    pub fn opts(style: &str) -> FoldBoxOptions {
        FoldBoxOptions { style: style.into(), width: 80.0, depth: 40.0, height: 120.0, thickness: 0.5, flap: 14.0, clearance: 0.3, lock: true, fold_out: "score".into(), ..Default::default() }
    }
    fn ring(v: &Value) -> Vec<XY> {
        serde_json::from_value(v.clone()).unwrap()
    }
    /// numbers by hand: 80 × 40 mm inside, 0.5 mm card → folds 80.5 and 40.5 apart, glue flap 14
    #[test]
    fn sheets_have_the_right_size() {
        let r = fold_more(&opts("sleeve")).unwrap();
        assert!((r["w"].as_f64().unwrap() - (2.0 * (80.5 + 40.5) - 0.25 + 14.0)).abs() < 2e-3 && (r["h"].as_f64().unwrap() - 120.0).abs() < 1e-6);
        assert_eq!((r["folds"].as_array().unwrap().len(), r["tree"].as_array().unwrap().len()), (4, 5));
        let r = fold_more(&FoldBoxOptions { width: 160.0, height: 110.0, ..opts("envelope") }).unwrap();
        // Klappe: 0,45 · 111 = 49,95, dazu die Lasche (Hals 1,1 + Kopf 4)
        assert!((r["h"].as_f64().unwrap() - (111.0 * 1.8 + 49.95 + 5.1)).abs() < 0.01, "{}", r["h"]);
        assert_eq!((r["folds"].as_array().unwrap().len(), r["holes"].as_array().unwrap().len()), (4, 1));
        let r = fold_more(&FoldBoxOptions { height: 60.0, ..opts("pyramid") }).unwrap();
        // vier Bodenkanten und vier Laschen, vier Löcher fürs Band
        assert_eq!((r["folds"].as_array().unwrap().len(), r["holes"].as_array().unwrap().len(), r["tree"].as_array().unwrap().len()), (8, 4, 9));
    }
    #[test]
    fn sheets_are_one_piece_without_overlaps() {
        for style in STYLES {
            for (w, d, h, t, flap) in [(80.0, 40.0, 120.0, 0.5, 14.0), (30.0, 20.0, 25.0, 0.3, 20.0), (200.0, 90.0, 150.0, 1.2, 25.0), (60.0, 60.0, 60.0, 0.4, 5.0), (120.0, 30.0, 180.0, 0.5, 14.0)] {
                for lock in [true, false] {
                    let r = fold_more(&FoldBoxOptions { width: w, depth: d, height: h, thickness: t, flap, lock, ..opts(style) }).unwrap();
                    let name = format!("{style} {w} {h}");
                    assert_eq!(r["errors"].as_array().unwrap().len(), 0, "{name} {}", r["errors"]);
                    let sheet = area_of(closed(ring(&r["outline"])));
                    // keine zwei Flächen liegen übereinander, zusammen sind sie der Zuschnitt
                    let faces: f64 = r["tree"].as_array().unwrap().iter().flat_map(|f| f["rings"].as_array().unwrap()).map(|q| material(&area_of(closed(ring(q))))).sum();
                    assert!((faces - material(&sheet)).abs() < 0.002 * faces, "{name}: {faces} {}", material(&sheet));
                    // Löcher ganz im Zuschnitt, Falzlinien darauf
                    let holes: Vec<_> = r["holes"].as_array().unwrap().iter().map(|h| area_of(closed(ring(h)))).collect();
                    for h in &holes {
                        assert!((material(&common(h.clone(), sheet.clone()).unwrap()) - material(h)).abs() < 1e-3, "{name}");
                    }
                    assert_eq!(cut(sheet.clone(), &holes).unwrap().len(), 1, "{name}");
                    for f in r["folds"].as_array().unwrap() {
                        let l = ring(f);
                        assert!(crate::kit::inside(&sheet, (l[0][0] + l[1][0]) / 2.0, (l[0][1] + l[1][1]) / 2.0), "{name}");
                    }
                }
            }
        }
        assert_eq!(fold_more(&FoldBoxOptions { width: 10.0, ..opts("envelope") }).unwrap()["errors"].as_array().unwrap().len(), 1);
        assert_eq!(fold_more(&FoldBoxOptions { hang_d: 60.0, ..opts("pyramid") }).unwrap()["errors"].as_array().unwrap().len(), 1);
    }
}
