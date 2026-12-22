//! MASCHINE IN DER SIMULATION (Schalter „Rust“): Bett (Opferplatte, Wabe, Lamellen), Portal, Schlitten, Spannpratzen,
//! Futter und Reitstock oder Rollen der Drehachse, dazu Laserkopf und Plasma-Brenner mit Strahl. Wie
//! früher src/sim/machineMesh.ts, Punkt für Punkt (Test unten gegen tests/fixtures/machmesh-cases.json – die festen Zahlen
//! der alten TypeScript-Fassung; nicht neu schreiben).
//! Nur gezeichnet, ohne Maße der echten Maschine. Je Punkt 10 Zahlen: Lage, Normale, Farbe mit Deckkraft.

use crate::jsmath::{cos, sin};
use serde::Deserialize;

type Col = [f64; 3];
const MDF: Col = [0.55, 0.43, 0.3];
const SLOT: Col = [0.2, 0.16, 0.12];
const ALU: Col = [0.62, 0.65, 0.7];
const DARK: Col = [0.24, 0.26, 0.31];
const STEEL: Col = [0.42, 0.44, 0.48];
const CLAMP: Col = [0.85, 0.3, 0.28];
const JAW: Col = [0.5, 0.52, 0.57];
const LASER_NOZZLE: Col = [0.25, 0.25, 0.28];
const LASER_BODY: Col = [0.12, 0.13, 0.16];
const LASER_BEAM: Col = [1.55, 1.45, 2.0];
const TORCH: Col = [0.72, 0.5, 0.25];
const TORCH_BODY: Col = [0.15, 0.15, 0.17];
const ARC: Col = [1.75, 1.85, 2.0];
/// Abstand Düse – Werkstück (mm), wie LASER_FOCUS in simCarveGl.ts
const LASER_FOCUS: f64 = 6.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Mill,
    Laser,
    Plasma,
}

impl Kind {
    fn from(s: &str) -> Kind {
        match s {
            "laser" => Kind::Laser,
            "plasma" => Kind::Plasma,
            _ => Kind::Mill,
        }
    }
}

/// Math.hypot wie im Fenster
fn hypot(a: f64, b: f64) -> f64 {
    crate::gcodesim::hypot(&[a, b])
}

fn push(o: &mut Vec<f64>, p: [f64; 3], n: [f64; 3], c: Col, a: f64) {
    o.extend_from_slice(&[p[0], p[1], p[2], n[0], n[1], n[2], c[0], c[1], c[2], a]);
}

/// Quader, sechs Seiten aus je zwei Dreiecken
#[allow(clippy::too_many_arguments)]
pub fn cube(o: &mut Vec<f64>, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64, c: Col, a: f64) {
    let mut q = |p: [[f64; 3]; 4], n: [f64; 3]| {
        for k in [0, 1, 2, 0, 2, 3] {
            push(o, p[k], n, c, a);
        }
    };
    q([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0.0, -1.0, 0.0]);
    q([[x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]], [0.0, 1.0, 0.0]);
    q([[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]], [-1.0, 0.0, 0.0]);
    q([[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]], [1.0, 0.0, 0.0]);
    q([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0.0, 0.0, 1.0]);
    q([[x0, y1, z0], [x1, y1, z0], [x1, y0, z0], [x0, y0, z0]], [0.0, 0.0, -1.0]);
}

/// Umriss (x, r) um die x-Achse gedreht
pub fn turned(o: &mut Vec<f64>, pts: &[[f64; 2]], c: Col, a: f64, seg: usize) {
    for k in 0..pts.len().saturating_sub(1) {
        let ([xa, ra], [xb, rb]) = (pts[k], pts[k + 1]);
        let l = hypot(xb - xa, rb - ra);
        let l = if l == 0.0 { 1.0 } else { l };
        let (nx, nr) = (-(rb - ra) / l, (xb - xa) / l);
        for s in 0..seg {
            let a0 = s as f64 / seg as f64 * 2.0 * std::f64::consts::PI;
            let a1 = (s + 1) as f64 / seg as f64 * 2.0 * std::f64::consts::PI;
            let mut v = |x: f64, r: f64, w: f64| {
                let (cw, sw) = (cos(w), sin(w));
                push(o, [x, r * cw, r * sw], [nx, nr * cw, nr * sw], c, a);
            };
            v(xa, ra, a0);
            v(xa, ra, a1);
            v(xb, rb, a1);
            v(xa, ra, a0);
            v(xb, rb, a1);
            v(xb, rb, a0);
        }
    }
}

/// Umriss (r, z) um die z-Achse gedreht (Werkzeugköpfe)
fn lathe(o: &mut Vec<f64>, pts: &[[f64; 2]], c: Col, alpha: f64, seg: usize) {
    for k in 0..pts.len().saturating_sub(1) {
        let ([r0, z0], [r1, z1]) = (pts[k], pts[k + 1]);
        let (dr, dz) = (r1 - r0, z1 - z0);
        let l = hypot(dr, dz);
        let l = if l == 0.0 { 1.0 } else { l };
        let (nr, nz) = (dz / l, -dr / l);
        for s in 0..seg {
            let a0 = (s as f64 / seg as f64) * std::f64::consts::PI * 2.0;
            let a1 = ((s + 1) as f64 / seg as f64) * std::f64::consts::PI * 2.0;
            let (c0, s0, c1, s1) = (cos(a0), sin(a0), cos(a1), sin(a1));
            let mut v = |r: f64, z: f64, cc: f64, sn: f64| push(o, [r * cc, r * sn, z], [nr * cc, nr * sn, nz], c, alpha);
            v(r0, z0, c0, s0);
            v(r0, z0, c1, s1);
            v(r1, z1, c1, s1);
            v(r0, z0, c0, s0);
            v(r1, z1, c1, s1);
            v(r1, z1, c0, s0);
        }
    }
}

/// Abstand der Streben: höchstens `max` Stück
fn pitch(len: f64, want: f64, max: f64) -> f64 {
    want.max(len / max)
}

fn frame(o: &mut Vec<f64>, w: f64, h: f64, z: f64, hh: f64) {
    cube(o, -14.0, w + 14.0, -14.0, -2.0, z - hh, z, DARK, 1.0);
    cube(o, -14.0, w + 14.0, h + 2.0, h + 14.0, z - hh, z, DARK, 1.0);
    cube(o, -14.0, -2.0, -2.0, h + 2.0, z - hh, z, DARK, 1.0);
    cube(o, w + 2.0, w + 14.0, -2.0, h + 2.0, z - hh, z, DARK, 1.0);
}

/// Bett unter dem Rohteil (Oberkante knapp unter der Unterseite)
pub fn bed(kind: Kind, w: f64, h: f64, t: f64) -> Vec<f64> {
    let mut o = vec![];
    let z = -t - 0.06;
    match kind {
        Kind::Mill => {
            cube(&mut o, -15.0, w + 15.0, -15.0, h + 15.0, z - 14.0, z, MDF, 1.0);
            let p = pitch(w, 75.0, 24.0);
            let mut x = p / 2.0;
            while x < w {
                cube(&mut o, x - 4.0, x + 4.0, -15.0, h + 15.0, z - 0.5, z + 0.03, SLOT, 1.0);
                x += p;
            }
            cube(&mut o, -30.0, w + 30.0, -30.0, h + 30.0, z - 34.0, z - 14.1, DARK, 1.0);
        }
        Kind::Laser => {
            let p = pitch(w, 10.0, 70.0).max(pitch(h, 10.0, 70.0));
            let mut x = 0.0;
            while x <= w + 1e-6 {
                cube(&mut o, x - 0.25, x + 0.25, 0.0, h, z - 10.0, z, ALU, 1.0);
                x += p;
            }
            let mut y = 0.0;
            while y <= h + 1e-6 {
                cube(&mut o, 0.0, w, y - 0.25, y + 0.25, z - 10.0, z, ALU, 1.0);
                y += p;
            }
            frame(&mut o, w, h, z, 14.0);
            cube(&mut o, -12.0, w + 12.0, -12.0, h + 12.0, z - 24.0, z - 22.0, DARK, 1.0);
        }
        Kind::Plasma => {
            let p = pitch(w, 50.0, 50.0);
            let mut x = p / 2.0;
            while x < w {
                cube(&mut o, x - 1.5, x + 1.5, -5.0, h + 5.0, z - 55.0, z, STEEL, 1.0);
                x += p;
            }
            frame(&mut o, w, h, z - 5.0, 60.0);
        }
    }
    o
}

/// Portal: bewegt sich mit Y. Steht hinter dem Werkzeug, halb durchsichtig. head: so hoch liegt der Kopf
pub fn gantry(kind: Kind, w: f64, t: f64, head: f64) -> Vec<f64> {
    let mut o = vec![];
    let mill = kind == Kind::Mill;
    let a = 0.34;
    let z0 = -t - if mill { 30.0 } else { 14.0 };
    let b = 30f64.max(head * 0.45);
    let tt = if mill { 60.0 } else { 34.0 };
    let y = if mill { 40.0 } else { 26.0 };
    for x in [-46.0, w + 28.0] {
        cube(&mut o, x, x + 18.0, y - 6.0, y + tt * 0.7 + 10.0, z0, b + tt + 6.0, ALU, a);
    }
    cube(&mut o, -28.0, w + 28.0, y, y + tt * 0.55, b, b + tt, ALU, a);
    o
}

/// Schlitten am Portal: bewegt sich mit X und Y
pub fn carriage(kind: Kind, head: f64) -> Vec<f64> {
    let mut o = vec![];
    let mill = kind == Kind::Mill;
    let b = 30f64.max(head * 0.45);
    let t = if mill { 60.0 } else { 34.0 };
    let y = if mill { 40.0 } else { 26.0 };
    let w = if mill { 38.0 } else { 22.0 };
    cube(&mut o, -w, w, y - 9.0, y - 0.5, b - 12.0, b + t + 14.0, DARK, 0.5);
    o
}

#[derive(Deserialize)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

#[derive(Deserialize)]
pub struct Zone {
    pub pts: Vec<Pt>,
    pub height: f64,
}

/// Spannpratzen (Sperrzonen) als Körper vom Bett bis zu ihrer Höhe
pub fn clamps(zones: &[Zone], t: f64) -> Vec<f64> {
    let mut o = vec![];
    let a = 0.62;
    for zn in zones {
        let n = zn.pts.len();
        let p: Vec<&Pt> = (0..n)
            .filter(|&i| {
                let (q, m) = (&zn.pts[i], &zn.pts[(i + 1) % n]);
                hypot(q.x - m.x, q.y - m.y) > 1e-6
            })
            .map(|i| &zn.pts[i])
            .collect();
        if p.len() < 3 {
            continue;
        }
        let (z0, z1) = (-t, (-t + 0.5).max(zn.height));
        let mut area = 0.0;
        for i in 0..p.len() {
            let (q, m) = (p[i], p[(i + 1) % p.len()]);
            area += q.x * m.y - m.x * q.y;
        }
        let flat: Vec<f64> = p.iter().flat_map(|q| [q.x, q.y]).collect();
        for i in crate::earcut::earcut(&flat, &[], 2) {
            push(&mut o, [p[i].x, p[i].y, z1], [0.0, 0.0, 1.0], CLAMP, a);
        }
        for i in 0..p.len() {
            let (q, m) = (p[i], p[(i + 1) % p.len()]);
            let l = hypot(m.x - q.x, m.y - q.y);
            let s = if area > 0.0 { 1.0 } else { -1.0 };
            let (nx, ny) = (s * (m.y - q.y) / l, -s * (m.x - q.x) / l);
            for (x, y, z) in [
                (q.x, q.y, z0),
                (m.x, m.y, z0),
                (m.x, m.y, z1),
                (q.x, q.y, z0),
                (m.x, m.y, z1),
                (q.x, q.y, z1),
            ] {
                push(&mut o, [x, y, z], [nx, ny, 0.0], CLAMP, a);
            }
        }
    }
    o
}

/// Drehachse mit Futter: dreht sich mit (Achse = x, Backen-Vorderkante bei x0). r = Umkreis des Rohteils
pub fn chuck(x0: f64, r: f64) -> Vec<f64> {
    let mut o = vec![];
    let rc = 28f64.max(r * 1.5 + 8.0);
    let jl = 8f64.max(18f64.min(r * 0.6));
    let xb = x0 - jl;
    let d = 16f64.max(rc * 0.4);
    turned(&mut o, &[[xb - d, 0.0], [xb - d, rc], [xb, rc], [xb, 0.0]], STEEL, 1.0, 40);
    for k in 0..3 {
        let w = 4f64.max(9f64.min(r * 0.45));
        let mut t = vec![];
        let ang = k as f64 * 2.0 * std::f64::consts::PI / 3.0;
        let (c, s) = (cos(ang), sin(ang));
        cube(&mut t, xb, x0 - 0.1, r, rc * 0.85, -w, w, JAW, 1.0);
        for i in (0..t.len()).step_by(10) {
            for q in [1, 4] {
                let (y, z) = (t[i + q], t[i + q + 1]);
                t[i + q] = y * c - z * s;
                t[i + q + 1] = y * s + z * c;
            }
        }
        o.extend_from_slice(&t);
    }
    o
}

/// fester Teil der Drehachse: Kopf hinter dem Futter und Körnerspitze am anderen Ende
pub fn rotary_fixed(x0: f64, x1: f64, r: f64) -> Vec<f64> {
    let mut o = vec![];
    let rc = 28f64.max(r * 1.5 + 8.0);
    let jl = 8f64.max(18f64.min(r * 0.6));
    let xb = x0 - jl - 16f64.max(rc * 0.4);
    let c = 8f64.min(3f64.max(r * 0.35));
    cube(&mut o, xb - 42.0, xb - 2.0, -rc * 0.75, rc * 0.75, -rc * 1.15, rc * 0.75, DARK, 1.0);
    let tip = x1 + c * 1.73;
    turned(
        &mut o,
        &[
            [x1 - 1.0, 0.0],
            [tip, c],
            [tip + 14.0, c],
            [tip + 14.0, c * 1.8],
            [tip + 40.0, c * 1.8],
            [tip + 40.0, 0.0],
        ],
        ALU,
        1.0,
        28,
    );
    cube(&mut o, tip + 16.0, tip + 38.0, -c * 2.4, c * 2.4, -rc * 1.15, c * 2.2, DARK, 1.0);
    o
}

/// Rollen-Drehachse: zwei Walzen unter dem Teil (Achse = x, Mitte des Teils bei 0)
pub fn rollers(x0: f64, x1: f64, r_part: f64, dia: f64) -> Vec<f64> {
    let mut o = vec![];
    let r = 4f64.max(dia / 2.0);
    let gap = (r_part + r - 1.0).min((r + 1.0).max(r_part * 0.62));
    let z = -(0f64.max((r_part + r).powi(2) - gap * gap)).sqrt();
    for s in [-1.0, 1.0] {
        let mut t = vec![];
        turned(
            &mut t,
            &[[x0 - 15.0, 0.0], [x0 - 15.0, r], [x1 + 15.0, r], [x1 + 15.0, 0.0]],
            DARK,
            1.0,
            28,
        );
        for i in (0..t.len()).step_by(10) {
            t[i + 1] += s * gap;
            t[i + 2] += z;
        }
        o.extend_from_slice(&t);
    }
    o
}

/// Laserkopf / Plasma-Brenner (Spitze bzw. Fokus bei 0): fester Teil, halb durchsichtiger Teil
pub fn head(kind: Kind) -> (Vec<f64>, Vec<f64>) {
    let (mut solid, mut ghost) = (vec![], vec![]);
    if kind == Kind::Laser {
        let z = LASER_FOCUS;
        lathe(
            &mut solid,
            &[[0.0, z], [1.2, z], [4.0, z + 6.0], [4.0, z + 10.0]],
            LASER_NOZZLE,
            1.0,
            24,
        );
        lathe(
            &mut ghost,
            &[[4.0, z + 10.0], [21.0, z + 10.0], [21.0, z + 70.0], [0.0, z + 70.0]],
            LASER_BODY,
            0.5,
            4,
        );
    } else {
        lathe(
            &mut solid,
            &[[0.0, 0.0], [1.4, 0.0], [5.0, 6.0], [8.0, 14.0], [11.0, 22.0]],
            TORCH,
            1.0,
            24,
        );
        lathe(
            &mut ghost,
            &[[11.0, 22.0], [12.0, 22.0], [12.0, 110.0], [0.0, 110.0]],
            TORCH_BODY,
            0.5,
            24,
        );
    }
    (solid, ghost)
}

/// Strahl / Lichtbogen: dünner Zylinder z = 0…1 (wird beim Zeichnen auf Länge gezogen)
pub fn beam(kind: Kind) -> Vec<f64> {
    let mut o = vec![];
    if kind == Kind::Laser {
        lathe(&mut o, &[[0.0, 0.0], [0.25, 0.0], [0.6, 1.0], [0.0, 1.0]], LASER_BEAM, 0.9, 12);
    } else {
        lathe(&mut o, &[[0.0, 0.0], [1.6, 0.0], [0.9, 1.0], [0.0, 1.0]], ARC, 0.85, 12);
    }
    o
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Spec {
    kind: String,
    w: f64,
    h: f64,
    t: f64,
    head: f64,
    x0: f64,
    x1: f64,
    r: f64,
    dia: f64,
    zones: Vec<Zone>,
}

/// Ein Teil nach Namen; Angaben als JSON (kind, w, h, t, head, x0, x1, r, dia, zones). Unbekannt/kaputt = leer.
/// "head" liefert festen Teil und durchsichtigen Teil hintereinander, davor ihre Eckenzahlen (zwei Zahlen).
pub fn part(name: &str, spec: &str) -> Vec<f64> {
    let Ok(s) = serde_json::from_str::<Spec>(spec) else { return vec![] };
    let k = Kind::from(&s.kind);
    match name {
        "bed" => bed(k, s.w, s.h, s.t),
        "gantry" => gantry(k, s.w, s.t, s.head),
        "carriage" => carriage(k, s.head),
        "clamps" => clamps(&s.zones, s.t),
        "chuck" => chuck(s.x0, s.r),
        "fixed" => rotary_fixed(s.x0, s.x1, s.r),
        "rollers" => rollers(s.x0, s.x1, s.r, s.dia),
        "head" => {
            let (a, b) = head(k);
            let mut o = vec![(a.len() / 10) as f64, (b.len() / 10) as f64];
            o.extend(a);
            o.extend(b);
            o
        }
        "beam" => beam(k),
        _ => vec![],
    }
}

/// Für das Fenster (simCarveGlRust.ts): ein Teil als Float32Array, leer = unbekannt
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn machine_part(name: &str, spec: &str) -> Vec<f32> {
    part(name, spec).into_iter().map(|v| v as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        spec: serde_json::Value,
        n: usize,
        sum: f64,
        /// [Stelle, Wert] – jede soundsovielte Zahl
        at: Vec<(usize, f64)>,
    }

    /// Float32 wie im Fenster: höchstens eine letzte Stelle daneben (Winkel über libm, siehe jsmath.rs)
    fn near(a: f64, b: f64) -> bool {
        let (a, b) = (a as f32 as f64, b as f32 as f64);
        (a - b).abs() <= 2.5e-7 * a.abs().max(1.0)
    }

    #[test]
    fn same_as_typescript_point_for_point() {
        let cases: Vec<Case> = serde_json::from_str(include_str!("../../tests/fixtures/machmesh-cases.json")).unwrap();
        assert!(cases.len() >= 15);
        for c in &cases {
            let got = part(&c.name, &c.spec.to_string());
            assert_eq!(got.len(), c.n, "{} {}: Anzahl", c.name, c.spec);
            for &(i, v) in &c.at {
                assert!(near(got[i], v), "{} {} [{}]: {} statt {}", c.name, c.spec, i, got[i], v);
            }
            let sum: f64 = got.iter().map(|&v| v as f32 as f64).sum();
            assert!(
                (sum - c.sum).abs() <= 1e-6 * c.sum.abs().max(1.0) + 1e-3,
                "{} {}: Summe {} statt {}",
                c.name,
                c.spec,
                sum,
                c.sum
            );
        }
    }

    #[test]
    fn bed_sits_just_below_the_stock() {
        let b = bed(Kind::Mill, 300.0, 200.0, 18.0);
        let top = (0..b.len()).step_by(10).map(|i| b[i + 2]).fold(f64::MIN, f64::max);
        assert!((top - (-18.06 + 0.03)).abs() < 1e-9);
        assert_eq!(b.len() % 60, 0);
    }

    #[test]
    fn clamp_without_area_is_skipped_and_square_has_top_and_four_walls() {
        let z = |pts: &[(f64, f64)]| Zone {
            pts: pts.iter().map(|&(x, y)| Pt { x, y }).collect(),
            height: 10.0,
        };
        assert!(clamps(&[z(&[(0.0, 0.0), (5.0, 0.0), (5.0, 0.0)])], 3.0).is_empty());
        let m = clamps(&[z(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)])], 3.0);
        assert_eq!(m.len(), (6 + 4 * 6) * 10);
        // Wände zeigen nach außen: erste Wand (y = 0) mit Normale −y
        assert_eq!((m[60 + 3], m[60 + 4]), (0.0, -1.0));
    }

    /// Dreiecke vollständig, Zahlen endlich, Normalen Länge 1, Deckkraft in (0, 1] (früher tests/machineMesh.test.ts)
    fn check(m: &[f64], name: &str) {
        assert!(m.len() % 30 == 0 && m.iter().all(|v| v.is_finite()), "{name}");
        for p in m.chunks_exact(10) {
            let n = (p[3] * p[3] + p[4] * p[4] + p[5] * p[5]).sqrt();
            assert!((n - 1.0).abs() < 1e-4, "{name} Normale {n}");
            assert!(p[9] > 0.0 && p[9] <= 1.0, "{name} Deckkraft {}", p[9]);
        }
    }
    fn range(m: &[f64], k: usize) -> (f64, f64) {
        m.chunks_exact(10).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p[k]), b.max(p[k])))
    }
    const KINDS: [Kind; 3] = [Kind::Mill, Kind::Laser, Kind::Plasma];

    #[test]
    fn beds_lie_under_the_stock_also_for_very_large_machines() {
        for k in KINDS {
            for (w, h) in [(300.0, 180.0), (3000.0, 1500.0), (40.0, 40.0)] {
                let m = bed(k, w, h, 12.0);
                check(&m, "bed");
                assert!(range(&m, 2).1 < -11.9, "{}", range(&m, 2).1);
                assert!(m.len() < 400000, "zu groß {}", m.len());
            }
        }
    }

    #[test]
    fn gantry_and_carriage_stay_behind_the_tool_and_above_the_stocks_middle() {
        for k in KINDS {
            let (g, c) = (gantry(k, 300.0, 10.0, 60.0), carriage(k, 60.0));
            check(&g, "gantry");
            check(&c, "carriage");
            assert!(range(&g, 1).0 > 10.0 && range(&c, 1).0 > 10.0);
            assert!(range(&c, 2).0 > 0.0);
        }
    }

    #[test]
    fn clamps_height_winding_and_degenerate_outlines() {
        let sq = vec![(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)];
        let mut rev = sq.clone();
        rev.reverse();
        let mut closed = sq.clone();
        closed.push(sq[0]);
        let zone = |pts: &[(f64, f64)], height: f64| Zone {
            pts: pts.iter().map(|&(x, y)| Pt { x, y }).collect(),
            height,
        };
        for pts in [&sq, &rev, &closed] {
            let m = clamps(&[zone(pts, 15.0)], 8.0);
            check(&m, "clamp");
            assert_eq!(range(&m, 2), (-8.0, 15.0));
            assert_eq!(range(&m, 0), (0.0, 20.0));
            // Seitenflächen zeigen nach außen
            for p in m.chunks_exact(10).filter(|p| p[5] == 0.0) {
                assert!((p[0] - 10.0) * p[3] + (p[1] - 5.0) * p[4] > 0.0);
            }
        }
        assert!(clamps(&[zone(&[(0.0, 0.0), (1.0, 0.0)], 3.0)], 5.0).is_empty());
        assert!(clamps(&[], 5.0).is_empty());
    }

    #[test]
    fn rotary_chuck_holds_outside_the_stock_rollers_touch_it_from_below() {
        for r in [3.0, 25.0, 120.0] {
            let c = chuck(0.0, r);
            check(&c, "chuck");
            assert!(range(&c, 0).1 <= 0.0);
            check(&rotary_fixed(0.0, 100.0, r), "fixed");
            let m = rollers(0.0, 100.0, r, 30.0);
            check(&m, "rollers");
            let min = m.chunks_exact(10).map(|p| (p[1] * p[1] + p[2] * p[2]).sqrt()).fold(f64::INFINITY, f64::min);
            assert!(min >= r - 0.3, "Rolle im Teil: {min} < {r}");
            assert!(min <= r + 1.5, "Rolle berührt nicht: {min} > {r}");
        }
    }

    #[test]
    fn unknown_part_or_broken_spec_is_empty() {
        assert!(part("nope", "{}").is_empty());
        assert!(part("bed", "{kaputt").is_empty());
    }
}
