//! DREHACHSE – Form des Rohteils: Zwilling von `src/rotaryStock.ts` (rund, rechteckig, Vieleck, Kegel: Flächen, Umfang,
//! Eck- und Bezugsradius, Kegelradius, Fläche im Band, Querschnitt, Abstand Achse–Oberfläche).
//! Fehlende Zahlen zählen wie in JavaScript als „keine Zahl“ (NaN). Gebraucht von rotarysim.rs; Fälle in
//! `tests/fixtures/rotarysim-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use serde::{Deserialize, Deserializer, Serialize};
use std::f64::consts::PI;

fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}
fn nan() -> f64 {
    f64::NAN
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RotaryStock {
    #[serde(default)]
    pub shape: String,
    #[serde(default = "nan", deserialize_with = "nan_num")]
    pub diameter: f64,
    #[serde(default = "nan", deserialize_with = "nan_num")]
    pub width: f64,
    #[serde(default = "nan", deserialize_with = "nan_num")]
    pub height: f64,
    #[serde(default = "nan", deserialize_with = "nan_num")]
    pub sides: f64,
    #[serde(default = "nan", deserialize_with = "nan_num")]
    pub flats: f64,
    #[serde(default = "nan", deserialize_with = "nan_num")]
    pub d0: f64,
    #[serde(default = "nan", deserialize_with = "nan_num")]
    pub d1: f64,
    #[serde(default = "nan", deserialize_with = "nan_num")]
    pub cone_len: f64,
    /// eckig: Schnitte dürfen um die Ecken laufen, `corner` = äußerer Eckenradius (sonst jede Fläche für sich)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub around: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner: Option<f64>,
}

/// kleinster Eckenradius, mit dem um die Ecken geschnitten wird: An einer ganz scharfen Kante stünde der Strahl beim Drehen
/// auf einer Stelle. Der Unterschied zur scharfen Kante ist 0,2 mm Abstand
pub const BEND_MIN: f64 = 0.5;

/// Eckenradius, wenn Schnitte um die Ecken laufen dürfen, sonst 0 (nur quadratisch/rechteckig)
pub fn bend(s: &RotaryStock) -> f64 {
    let half = mn(s.width, s.height) / 2.0;
    if s.shape != "rect" || !s.around || !(half > BEND_MIN) {
        return 0.0;
    }
    s.corner.filter(|r| r.is_finite()).unwrap_or(0.0).clamp(BEND_MIN, half)
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Face {
    pub k: f64,
    pub width: f64,
    pub apothem: f64,
    pub angle: f64,
    pub start: f64,
    pub end: f64,
    pub center: f64,
}

pub fn is_prism(s: &RotaryStock) -> bool {
    s.shape == "rect" || s.shape == "poly"
}

/// Flächen in Reihenfolge rundherum (rund und Kegel: keine)
pub fn faces(s: &RotaryStock) -> Vec<Face> {
    let mut list: Vec<(f64, f64)> = vec![];
    if s.shape == "rect" {
        list.extend([(s.width, s.height / 2.0), (s.height, s.width / 2.0), (s.width, s.height / 2.0), (s.height, s.width / 2.0)]);
    } else if s.shape == "poly" {
        let n = mx(3.0, mn(12.0, js_round(s.sides)));
        // NaN Seiten: Math.max(3, NaN) = NaN → die Schleife läuft nicht
        let mut k = 0.0;
        while k < n {
            list.push((s.flats * jsmath::tan(PI / n), s.flats / 2.0));
            k += 1.0;
        }
    }
    let mut at = 0.0;
    let r = bend(s);
    // mit Radius: erst der ebene Teil, dann der Bogen zur nächsten Fläche (R = 0: wie immer)
    let len = list.len() as f64;
    list.iter()
        .enumerate()
        .map(|(k, &(width, apothem))| {
            let (flat, arc) = (width - 2.0 * r, r * PI / 2.0);
            let f = Face { k: k as f64, width, apothem, angle: (k as f64 * 360.0) / len, start: at, end: at + flat + arc, center: at + flat / 2.0 };
            at += flat + arc;
            f
        })
        .collect()
}

/// Weg einmal rundherum (Kegel: am dicksten Ende)
pub fn perimeter(s: &RotaryStock) -> f64 {
    if s.shape == "cone" {
        return PI * mx(s.d0, s.d1);
    }
    if s.shape == "round" {
        return PI * s.diameter;
    }
    faces(s).iter().fold(0.0, |a, f| a + (f.width - bend(s) * (2.0 - PI / 2.0)))
}

/// Radius der Stelle, die beim Drehen am weitesten herausragt
#[allow(dead_code)] // im Fenster anderswo gebraucht (Einstellungen, Ansicht): nur vom Test verglichen
pub fn corner_radius(s: &RotaryStock) -> f64 {
    if s.shape == "rect" {
        let r = bend(s);
        if r > 0.0 {
            return hypot2(s.width / 2.0 - r, s.height / 2.0 - r) + r;
        }
        return hypot2(s.width, s.height) / 2.0;
    }
    if s.shape == "poly" {
        return (s.flats / 2.0) / jsmath::cos(PI / mx(3.0, js_round(s.sides)));
    }
    if s.shape == "cone" {
        mx(s.d0, s.d1) / 2.0
    } else {
        s.diameter / 2.0
    }
}

/// Abstand Achse – Z 0. faces(s)[0] fehlt (Vieleck mit NaN Seiten): im Fenster ein Fehler, hier NaN
#[allow(dead_code)] // im Fenster anderswo gebraucht (Einstellungen, Ansicht): nur vom Test verglichen
pub fn ref_radius(s: &RotaryStock) -> f64 {
    if is_prism(s) {
        return faces(s).first().map_or(f64::NAN, |f| f.apothem);
    }
    if s.shape == "cone" {
        s.d0 / 2.0
    } else {
        s.diameter / 2.0
    }
}

/// Bis hierhin ist Material bis zur Achse (Math.min(...[]) = Infinity)
#[allow(dead_code)] // im Fenster anderswo gebraucht (Einstellungen, Ansicht): nur vom Test verglichen
pub fn min_radius(s: &RotaryStock) -> f64 {
    if is_prism(s) {
        return faces(s).iter().fold(f64::INFINITY, |a, f| mn(a, f.apothem));
    }
    if s.shape == "cone" {
        mn(s.d0, s.d1) / 2.0
    } else {
        s.diameter / 2.0
    }
}

/// Kegel: Radius an der Stelle entlang der Achse (außerhalb der Länge bleibt es beim Endmaß)
pub fn cone_radius(s: &RotaryStock, along: f64) -> f64 {
    let u = mx(0.0, mn(1.0, along / mx(1e-9, s.cone_len)));
    mx(0.01, (s.d0 + (s.d1 - s.d0) * u) / 2.0)
}

/// Kegel: Mitte des Bands (u), liegt bei A = 0 oben
pub fn cone_center(s: &RotaryStock) -> f64 {
    perimeter(s) / 2.0
}

/// Rahmen einer Form in Zeichen-Einheiten (2 je mm)
#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FitBox {
    #[serde(deserialize_with = "nan_num")]
    pub min_x: f64,
    #[serde(deserialize_with = "nan_num")]
    pub min_y: f64,
    #[serde(deserialize_with = "nan_num")]
    pub max_x: f64,
    #[serde(deserialize_with = "nan_num")]
    pub max_y: f64,
}

/// Hinweise beim Erzeugen, Anzahl Formen: außerhalb des Bands (Umfang), über einer Kante (eckig), außerhalb der Länge
/// (Kegel). ay = Drehachse entlang Y; None = Form ohne Maße
#[allow(dead_code)] // nur im Fenster (WebAssembly)
pub fn fit(s: &RotaryStock, ay: bool, boxes: &[Option<FitBox>]) -> (usize, usize, usize) {
    const PX: f64 = 2.0;
    let c = perimeter(s) * PX;
    let fs = faces(s);
    let cone = s.shape == "cone";
    // laufen Schnitte um die Ecken, darf ein Teil über mehrere Flächen gehen
    let round = bend(s) > 0.0;
    let (mut outside, mut across, mut beyond) = (0, 0, 0);
    for b in boxes.iter().flatten() {
        // lo/hi rundherum, a0/a1 entlang der Achse (mm)
        let (lo, hi, a0, a1) = if ay { (b.min_x, b.max_x, b.min_y, b.max_y) } else { (b.min_y, b.max_y, b.min_x, b.max_x) };
        let (lo, hi, a0, a1) = (lo / PX, hi / PX, a0 / PX, a1 / PX);
        let out = if cone {
            // Kegel: das Band ist dort am schmalsten, wo das Teil am dünnen Ende liegt
            let (half, m) = (PI * mn(cone_radius(s, a0), cone_radius(s, a1)), cone_center(s));
            lo < m - half - 0.01 || hi > m + half + 0.01
        } else {
            lo * PX < -0.01 || hi * PX > c + 0.01
        };
        outside += usize::from(out);
        across += usize::from(!round && fs.iter().any(|f| lo < f.end - 0.01 && hi > f.end + 0.01));
        beyond += usize::from(cone && (a0 < -0.01 || a1 > s.cone_len + 0.01));
    }
    (outside, across, beyond)
}

/// Fläche zu einer Stelle im Band und Lage ihrer Mitte (auch außerhalb 0 … Umfang)
#[allow(dead_code)] // im Fenster anderswo gebraucht (Einstellungen, Ansicht): nur vom Test verglichen
pub fn face_at(fs: &[Face], u: f64) -> (usize, f64) {
    let p = fs[fs.len() - 1].end;
    let m = (u / p).floor();
    let w = u - m * p;
    let i = fs.iter().position(|f| w < f.end).unwrap_or(fs.len() - 1);
    (i, fs[i].center + m * p)
}

/// Querschnitt bei A = 0 (y, z um die Achse)
#[allow(dead_code)] // im Fenster anderswo gebraucht (Einstellungen, Ansicht): nur vom Test verglichen
pub fn section_at(s: &RotaryStock, along: f64, n: f64) -> Vec<[f64; 2]> {
    if is_prism(s) {
        if s.shape == "rect" {
            let (w, h) = (s.width / 2.0, s.height / 2.0);
            let r = bend(s);
            if r > 0.0 {
                return faces(s).iter().flat_map(|f| (0..=8).map(move |k| turned(bent(s, f, f.width / 2.0 - r + r * PI / 16.0 * k as f64), f.angle))).collect();
            }
            return vec![[-w, h], [w, h], [w, -h], [-w, -h]];
        }
        let c = mx(3.0, js_round(s.sides));
        let r = corner_radius(s);
        return circle(c, r, -0.5);
    }
    let r = if s.shape == "cone" { cone_radius(s, along) } else { s.diameter / 2.0 };
    circle(n, r, 0.0)
}
/// Punkt (quer, hoch) an einer Fläche, die um `deg` Grad verdreht liegt, im Querschnitt (y, z)
fn turned(p: [f64; 2], deg: f64) -> [f64; 2] {
    let (s, c) = (jsmath::sin(deg * PI / 180.0), jsmath::cos(deg * PI / 180.0));
    [p[0] * c + p[1] * s, p[1] * c - p[0] * s]
}

/// Mitte des Bogens hinter der Fläche `f`, gemessen an ihr: quer zur Achse, Höhe über der Achse
pub fn bend_mid(s: &RotaryStock, f: &Face) -> [f64; 2] {
    let r = bend(s);
    [f.width / 2.0 - r, f.apothem - r]
}
/// Punkt der Oberfläche bei `off` neben der Mitte der Fläche `f` (hinter dem ebenen Teil läuft er um die Ecke),
/// gemessen an dieser Fläche: quer zur Achse, Höhe über der Achse
fn bent(s: &RotaryStock, f: &Face, off: f64) -> [f64; 2] {
    let (r, m) = (bend(s), bend_mid(s, f));
    if r <= 0.0 || off <= m[0] {
        return [off, f.apothem];
    }
    let t = (off - m[0]) / r;
    [m[0] + r * jsmath::sin(t), m[1] + r * jsmath::cos(t)]
}

/// Array.from({ length: n }): Länge = ToLength(n) (abgeschnitten, NaN = 0)
fn circle(n: f64, r: f64, shift: f64) -> Vec<[f64; 2]> {
    let len = if n.is_nan() || n <= 0.0 { 0 } else { n.trunc().min(1e7) as usize };
    (0..len)
        .map(|k| {
            let t = ((k as f64 + shift) * 2.0 * PI) / n;
            [r * jsmath::sin(t), r * jsmath::cos(t)]
        })
        .collect()
}

/// Abstand Achse – Oberfläche in Richtung phi (von +Z nach +Y)
pub fn surface_radius(s: &RotaryStock, fs: &[Face], along: f64, phi: f64) -> f64 {
    if is_prism(s) {
        let mut best = f64::INFINITY;
        for f in fs {
            let c = jsmath::cos(phi - (f.angle * PI) / 180.0);
            if c > 1e-6 {
                best = mn(best, f.apothem / c);
            }
        }
        let r = bend(s);
        if r > 0.0 && best.is_finite() {
            // im Bereich einer runden Ecke: Schnitt mit dem Bogen
            let (d, m) = ([jsmath::sin(phi).abs(), jsmath::cos(phi).abs()], [s.width / 2.0 - r, s.height / 2.0 - r]);
            if best * d[0] > m[0] && best * d[1] > m[1] {
                let along = d[0] * m[0] + d[1] * m[1];
                return along + mx(0.0, along * along - m[0] * m[0] - m[1] * m[1] + r * r).sqrt();
            }
        }
        return best;
    }
    if s.shape == "cone" {
        cone_radius(s, along)
    } else {
        s.diameter / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::io::Read;

    fn num(v: f64) -> Value {
        if v.is_finite() {
            json!(v)
        } else {
            json!(if v.is_nan() { "NaN" } else if v > 0.0 { "Infinity" } else { "-Infinity" })
        }
    }
    fn answer(c: &Value) -> Value {
        let st: RotaryStock = serde_json::from_value(c["stock"].clone()).unwrap();
        let f = |k: &str| c[k].as_f64().unwrap_or(f64::NAN);
        match c["what"].as_str().unwrap() {
            "faces" => faces(&st).iter().map(|x| json!({ "k": num(x.k), "width": num(x.width), "apothem": num(x.apothem), "angle": num(x.angle), "start": num(x.start), "end": num(x.end), "center": num(x.center) })).collect(),
            "perimeter" => num(perimeter(&st)),
            "cornerRadius" => num(corner_radius(&st)),
            "refRadius" => num(ref_radius(&st)),
            "minRadius" => num(min_radius(&st)),
            "coneRadius" => num(cone_radius(&st, f("along"))),
            "coneCenter" => num(cone_center(&st)),
            "sectionAt" => section_at(&st, f("along"), f("n")).iter().map(|q| json!([num(q[0]), num(q[1])])).collect(),
            "surfaceRadius" => num(surface_radius(&st, &faces(&st), f("along"), f("phi"))),
            w => panic!("{w}"),
        }
    }
    /// gleich bis auf `tol` (0 = genau)
    fn same(a: &Value, b: &Value, tol: f64) -> bool {
        match (a, b) {
            (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q, tol)),
            (Value::Object(x), Value::Object(y)) => x.len() == y.len() && y.iter().all(|(k, q)| x.get(k).is_some_and(|p| same(p, q, tol))),
            _ => match (a.as_f64(), b.as_f64()) {
                (Some(p), Some(q)) => (p - q).abs() <= tol * q.abs().max(1.0),
                _ => a == b,
            },
        }
    }

    /// Rohr 40 × 20 mit Radius 3: ebene Teile 34 und 14, Bögen 4,712 – von Hand nachgerechnet
    #[test]
    fn a_square_tube_with_round_corners() {
        let sharp: RotaryStock = serde_json::from_value(json!({ "shape": "rect", "width": 40, "height": 20, "corner": 3 })).unwrap();
        assert_eq!((bend(&sharp), perimeter(&sharp)), (0.0, 120.0));
        let s = RotaryStock { around: true, ..sharp.clone() };
        let (f, arc) = (faces(&s), 1.5 * PI);
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
        near(perimeter(&s), 96.0 + 4.0 * arc);
        near(f[0].center, 17.0);
        near(f[1].start, 34.0 + arc);
        near(f[1].center, 41.0 + arc);
        near(f[3].end, perimeter(&s));
        near(corner_radius(&s), 17f64.hypot(7.0) + 3.0);
        // rundherum: auf den Flächen der Abstand, an der Ecke der Bogen
        near(surface_radius(&s, &f, 0.0, 0.0), 10.0);
        near(surface_radius(&s, &f, 0.0, PI / 2.0), 20.0);
        near(surface_radius(&s, &f, 0.0, 17f64.atan2(7.0)), corner_radius(&s));
        near(surface_radius(&s, &f, 0.0, -17f64.atan2(-7.0)), corner_radius(&s));
        for q in section_at(&s, 0.0, 0.0) {
            near(surface_radius(&s, &f, 0.0, q[0].atan2(q[1])), q[0].hypot(q[1]));
        }
        // kein Radius angegeben oder zu groß; andere Formen kennen keinen
        assert_eq!(bend(&RotaryStock { corner: None, ..s.clone() }), BEND_MIN);
        assert_eq!(bend(&RotaryStock { corner: Some(99.0), ..s.clone() }), 10.0);
        assert_eq!(bend(&RotaryStock { shape: "poly".into(), ..s }), 0.0);
    }

    /// Aufgezeichnete Ergebnisse der Fassung vor 0.6.0: runde, eckige, vieleckige und kegelige Rohteile, auch mit unsinnigen Zahlen.
    /// Winkelfunktionen dürfen in der letzten Stelle abweichen; der kleinste Radius (geht in den G-Code) muss genau stimmen.
    #[test]
    fn recorded_stock_shapes() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/rotarystock-cases.json.gz")).unwrap();
        let mut text = String::new();
        flate2::read::GzDecoder::new(f).read_to_string(&mut text).unwrap();
        let cases: Vec<(Value, Value)> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() > 2000);
        for (c, want) in &cases {
            let got = answer(c);
            // Vieleck ohne Seitenzahl: das alte Fenster brach ab, hier „keine Zahl“
            if want == &json!({ "err": true }) && got == "NaN" {
                assert_eq!(c["what"], "refRadius");
                continue;
            }
            let tol = if c["what"] == "minRadius" { 0.0 } else { 1e-12 };
            assert!(same(&got, want, tol), "{c}\n got {got}\nwant {want}");
        }
    }
}
