//! RICHTUNG DER BILDGRAVUR: Ein Bild kann Linienabstand, Winkel und „Über Kreuz“ von seiner Laser-Ebene nehmen
//! (`img.layerFill`, Issue #43). Ohne den Haken bleibt alles wie immer: eigener Linienabstand, Zeilen entlang der unteren
//! Bildkante. Für jede andere Richtung bekommt das Bild ein gedrehtes Raster: ein Rechteck in Fahrtrichtung um das ganze
//! Bild, die verbesserten Graustufen darauf umgerechnet und erst dort gerastert – so liegt jeder Punkt auf einer Zeile.
//! Den G-Code macht image_rows (lasergcode.rs) wie für jedes andere Bild.
use crate::gcodesim::{hypot2, mx};
use crate::imgextra::{grid_size, to_uv, MAX_CELLS};
use crate::jsmath::{self, js_round};
use serde_json::Value;

/// Ecken in Welt-Pixeln: unten links, unten rechts, oben rechts, oben links (wie das Bild gesehen wird)
pub type Quad = [[f64; 2]; 4];
const MM_TO_PIXEL: f64 = 2.0;
/// Schlüssel in `img`: true = die Füll-Einstellungen der Ebene gelten auch für dieses Bild
pub const KEY: &str = "layerFill";

/// Füll-Einstellungen einer Ebene, wie ein Bild sie nimmt („Ringe“ werden bei Bildern zu Linien)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    /// Linienabstand in mm
    pub interval: f64,
    /// Winkel der Zeilen zum Bett in Grad
    pub angle: f64,
    /// danach noch einmal um 90° gedreht
    pub cross: bool,
}

/// Soll das Bild die Einstellungen der Ebene nehmen?
pub fn wants(img: &Value) -> bool {
    img.get(KEY).and_then(Value::as_bool) == Some(true)
}

/// Was die Ebene für das Bild vorgibt; None = das Bild nimmt seinen eigenen Linienabstand (Haken aus, oder die Ebene
/// hat als reine Linien-Ebene gar keine Füll-Einstellungen)
pub fn fill_of(img: &Value, layer: Option<&Value>) -> Option<Fill> {
    let l = layer.filter(|_| wants(img))?;
    let text = |k: &str| l.get(k).and_then(Value::as_str).unwrap_or("");
    let num = |k: &str| l.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    if !matches!(text("mode"), "fill" | "fill+line") {
        return None;
    }
    Some(Fill { interval: num("interval").filter(|v| *v > 0.0)?, angle: num("angle").unwrap_or(0.0), cross: text("fillKind") == "cross" })
}

/// Winkel der Durchgänge: einer, bei „Über Kreuz“ zwei
pub fn angles(f: &Fill) -> Vec<f64> {
    if f.cross { vec![f.angle, f.angle + 90.0] } else { vec![f.angle] }
}

/// Gedrehtes Raster: Rechteck in Fahrtrichtung, das das ganze Bild umfasst
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub quad: Quad,
    pub gw: usize,
    pub gh: usize,
}

fn unit(a: [f64; 2], b: [f64; 2]) -> Option<[f64; 2]> {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    let l = hypot2(x, y);
    (l > 0.0 && l.is_finite()).then(|| [x / l, y / l])
}
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// Raster für Zeilen mit diesem Winkel; None = sie laufen ohnehin entlang der unteren Bildkante, also rechnen wie immer
pub fn turn(p: &Quad, step: f64, angle: f64) -> Option<Turn> {
    if !(step > 0.0 && step.is_finite() && angle.is_finite()) {
        return None;
    }
    let r = angle.rem_euclid(180.0) * std::f64::consts::PI / 180.0;
    // 90° genau: sonst stünde in jeder Zeile ein winziger Versatz
    let clean = |v: f64| if v.abs() < 1e-12 { 0.0 } else { v };
    let (a, b) = ([clean(jsmath::cos(r)), clean(jsmath::sin(r))], [-clean(jsmath::sin(r)), clean(jsmath::cos(r))]);
    let ex = unit(p[0], p[1])?;
    // 0,0003 = etwa 0,02°: auf 300 mm Breite weniger als ein Linienabstand
    if (a[0] * ex[1] - a[1] * ex[0]).abs() < 3e-4 {
        return None;
    }
    let far = [p[1][0] + p[3][0] - p[0][0], p[1][1] + p[3][1] - p[0][1]];
    let span = |d: [f64; 2]| [p[0], p[1], far, p[3]].iter().map(|q| dot(d, *q)).fold((f64::INFINITY, f64::NEG_INFINITY), |m, v| (m.0.min(v), m.1.max(v)));
    let ((a0, a1), (b0, b1)) = (span(a), span(b));
    let at = |s: f64, t: f64| [a[0] * s + b[0] * t, a[1] * s + b[1] * t];
    let cells = |len: f64| mx(1.0, js_round(len / MM_TO_PIXEL / step));
    let (gw, gh) = (cells(a1 - a0), cells(b1 - b0));
    (gw.is_finite() && gh.is_finite()).then(|| Turn { quad: [at(a0, b0), at(a1, b0), at(a1, b1), at(a0, b1)], gw: gw as usize, gh: gh as usize })
}

/// Linienabstand, mit dem wirklich gerechnet wird: wie immer gröber, wenn das Bild zu viele Punkte hätte – auch wenn erst
/// das gedrehte Rechteck zu groß wird (langes, schmales Bild schräg)
pub fn step_for(p: &Quad, f: &Fill) -> f64 {
    let (_, _, mut step) = grid_size(p, f.interval);
    for a in angles(f) {
        while turn(p, step, a).is_some_and(|t| t.gw as f64 * t.gh as f64 > 2.0 * MAX_CELLS) {
            step *= 1.25;
        }
    }
    step
}

/// Winkel des Musters (Linienraster, Punktraster …) im gedrehten Raster, damit es auf dem Bild so liegt wie vorher
pub fn pattern_angle(p: &Quad, t: &Turn, deg: f64) -> f64 {
    let (Some(ex), Some(ey), Some(a), Some(b)) = (unit(p[0], p[1]), unit(p[0], p[3]), unit(t.quad[0], t.quad[1]), unit(t.quad[0], t.quad[3])) else { return deg };
    let r = deg * std::f64::consts::PI / 180.0;
    // im Raster zeigt y nach unten, also entgegen der linken Bildkante
    let d = [ex[0] * r.cos() - ey[0] * r.sin(), ex[1] * r.cos() - ey[1] * r.sin()];
    (-dot(d, b)).atan2(dot(d, a)) * 180.0 / std::f64::consts::PI
}

/// Graustufen (gw × gh, Zeile 0 = oben) auf das gedrehte Raster umrechnen; neben dem Bild ist es weiß
pub fn turned(g: &[f32], gw: usize, gh: usize, p: &Quad, t: &Turn) -> Vec<f32> {
    let mut out = vec![1.0f32; t.gw * t.gh];
    if gw == 0 || gh == 0 || g.len() != gw * gh {
        return out;
    }
    let q = &t.quad;
    let at = |x: f64, y: f64| {
        let (u, v) = (x / t.gw as f64, 1.0 - y / t.gh as f64);
        to_uv(p, q[0][0] + (q[1][0] - q[0][0]) * u + (q[3][0] - q[0][0]) * v, q[0][1] + (q[1][1] - q[0][1]) * u + (q[3][1] - q[0][1]) * v)
    };
    // Mitte eines Punkts genau getroffen (90°): keine Mischung mit dem Nachbarn durch Rundung
    let snap = |v: f64| if (v - v.round()).abs() < 1e-6 { v.round() } else { v };
    for (y, row) in out.chunks_exact_mut(t.gw).enumerate() {
        let (a, b) = (at(0.5, y as f64 + 0.5), at(t.gw as f64 - 0.5, y as f64 + 0.5));
        let k = if t.gw > 1 { 1.0 / (t.gw as f64 - 1.0) } else { 0.0 };
        for (x, o) in row.iter_mut().enumerate() {
            let f = x as f64 * k;
            let (u, v) = (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let (px, py) = (snap(u * gw as f64 - 0.5).clamp(0.0, gw as f64 - 1.0), snap((1.0 - v) * gh as f64 - 0.5).clamp(0.0, gh as f64 - 1.0));
            let (x0, y0) = (px as usize, py as usize);
            let (x1, y1) = ((x0 + 1).min(gw - 1), (y0 + 1).min(gh - 1));
            let (fx, fy) = ((px - x0 as f64) as f32, (py - y0 as f64) as f32);
            let top = g[y0 * gw + x0] * (1.0 - fx) + g[y0 * gw + x1] * fx;
            let low = g[y1 * gw + x0] * (1.0 - fx) + g[y1 * gw + x1] * fx;
            *o = top * (1.0 - fy) + low * fy;
        }
    }
    out
}

/// Stelle im Bild (Anteile, u nach rechts, v nach oben) → Anteile im gedrehten Raster, für Bildrand und Maske
pub fn to_turn(p: &Quad, t: &Turn, u: f64, v: f64) -> (f64, f64) {
    let w = |k: usize| p[0][k] + (p[1][k] - p[0][k]) * u + (p[3][k] - p[0][k]) * v;
    to_uv(&t.quad, w(0), w(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 40 × 20 mm bei 10/10 mm
    const P: Quad = [[20.0, 20.0], [100.0, 20.0], [100.0, 60.0], [20.0, 60.0]];

    #[test]
    fn only_a_fill_layer_with_the_tick_decides() {
        let l = json!({ "mode": "fill", "interval": 0.2, "angle": 45, "fillKind": "cross" });
        let on = json!({ "layerFill": true, "interval": 0.1 });
        assert_eq!(fill_of(&on, Some(&l)), Some(Fill { interval: 0.2, angle: 45.0, cross: true }));
        assert_eq!(fill_of(&json!({ "interval": 0.1 }), Some(&l)), None, "old projects keep their own setting");
        assert_eq!(fill_of(&json!({ "layerFill": false }), Some(&l)), None);
        assert_eq!(fill_of(&on, None), None);
        assert_eq!(fill_of(&on, Some(&json!({ "mode": "line", "interval": 0.2 }))), None, "a line layer has no fill settings");
        assert_eq!(fill_of(&on, Some(&json!({ "mode": "fill", "interval": 0 }))), None);
        let rings = json!({ "mode": "fill+line", "interval": 0.3, "fillKind": "rings" });
        assert_eq!(fill_of(&on, Some(&rings)), Some(Fill { interval: 0.3, angle: 0.0, cross: false }));
        assert_eq!(angles(&Fill { interval: 0.1, angle: 30.0, cross: true }), [30.0, 120.0]);
    }

    #[test]
    fn along_the_edge_nothing_is_turned() {
        for a in [0.0, 180.0, -180.0, 360.0, 0.01] {
            assert_eq!(turn(&P, 0.1, a), None, "{a}");
        }
        // gedrehtes Bild: Zeilen mit seinem eigenen Winkel laufen entlang der Kante
        let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
        let r = P.map(|q| [q[0] * c - q[1] * s, q[0] * s + q[1] * c]);
        assert_eq!(turn(&r, 0.1, 30.0), None);
        assert!(turn(&r, 0.1, 0.0).is_some());
        // gespiegelt: dieselben Zeilen
        assert_eq!(turn(&[P[1], P[0], P[3], P[2]], 0.1, 0.0), None);
        assert_eq!(turn(&[P[0]; 4], 0.1, 45.0), None, "no size");
    }

    #[test]
    fn a_right_angle_only_swaps_rows_and_columns() {
        let t = turn(&P, 10.0, 90.0).unwrap();
        // Zeilen laufen nach oben: 20 mm lang, 40 mm nebeneinander, Reihe 0 ganz links
        assert_eq!((t.gw, t.gh), (2, 4));
        assert_eq!(t.quad, [[100.0, 20.0], [100.0, 60.0], [20.0, 60.0], [20.0, 20.0]]);
        let g = [0.0f32, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7]; // oben 0…0,3, unten 0,4…0,7
        assert_eq!(turned(&g, 4, 2, &P, &t), [0.4, 0.0, 0.5, 0.1, 0.6, 0.2, 0.7, 0.3]);
        assert_eq!(to_turn(&P, &t, 0.0, 0.0), (0.0, 1.0));
        assert_eq!(to_turn(&P, &t, 1.0, 0.25), (0.25, 0.0));
    }

    #[test]
    fn a_slanted_grid_covers_the_picture_and_is_white_around_it() {
        let t = turn(&P, 0.1, 45.0).unwrap();
        let side = (60.0f64 / 2f64.sqrt() / 0.1).round() as usize;
        assert_eq!((t.gw, t.gh), (side, side));
        let g = vec![0.25f32; 400 * 200];
        let b = turned(&g, 400, 200, &P, &t);
        let inside = b.iter().filter(|v| **v < 1.0).count() as f64 / b.len() as f64;
        // Fläche des Bildes zum Rechteck: 800 mm² zu 1800 mm²
        assert!((inside - 800.0 / 1800.0).abs() < 0.005, "{inside}");
        assert!(b.iter().all(|v| *v == 1.0 || (*v - 0.25).abs() < 1e-6));
        // links unten beginnt das Rechteck unter dem Bild
        let (u, v) = to_turn(&P, &t, 0.0, 0.0);
        assert!((u - 0.0).abs() < 1e-9 && (v - 40.0 / 60.0).abs() < 1e-9, "{u} {v}");
    }

    #[test]
    fn the_pattern_stays_where_it_was_on_the_picture() {
        let t = turn(&P, 0.1, 30.0).unwrap();
        // Zeilen um 30° nach links gedreht: im Raster (y nach unten) steht das Muster dann 30° weiter
        assert!((pattern_angle(&P, &t, 0.0) - 30.0).abs() < 1e-9);
        assert!((pattern_angle(&P, &t, 45.0) - 75.0).abs() < 1e-9);
        let t = turn(&P, 0.1, 90.0).unwrap();
        assert!((pattern_angle(&P, &t, -30.0) - 60.0).abs() < 1e-9);
    }

    #[test]
    fn a_long_thin_picture_does_not_blow_up_when_slanted() {
        let long: Quad = [[0.0, 0.0], [6000.0, 0.0], [6000.0, 100.0], [0.0, 100.0]];
        let f = Fill { interval: 0.1, angle: 45.0, cross: true };
        let step = step_for(&long, &f);
        let t = turn(&long, step, 45.0).unwrap();
        assert!(step > 0.1 && (t.gw * t.gh) as f64 <= 2.0 * MAX_CELLS, "{step} {} x {}", t.gw, t.gh);
        assert_eq!(step_for(&P, &f), 0.1);
    }
}
