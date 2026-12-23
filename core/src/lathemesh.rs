//! DREHBANK IN 3D – Futter mit drei Backen, Reitstock (Körnerspitze + Pinole) und das Werkzeug (Wendeplatte mit Halter,
//! Stechplatte, Spiralbohrer). Wie chuckMeshes / tailMesh / insertOutline / toolMeshes in src/lathe/latheSim.ts, Zahl
//! für Zahl (der Vergleich im Fenster prüft die f32-Bits). Je Ecke 8 Zahlen: x, y, z, Normale, 0, 0. Nur Rechnen.
//! Welt: x = Drehachse (rechts = Reitstock), −y = vorne beim Bediener, z = oben.

use crate::gcodesim::hypot2;
use crate::jsmath::{atan2, cos, sin, tan};
use crate::toolmesh::{cutter_mesh, Look};
use serde_json::Value;
use std::f64::consts::PI;

type P3 = [f64; 3];

/// Netz: je Ecke 8 Zahlen, dazu die Eckennummern
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Tri {
    pub data: Vec<f32>,
    pub index: Vec<u32>,
}

#[derive(Default)]
struct Builder {
    d: Vec<f64>,
    ix: Vec<u32>,
}

impl Builder {
    fn n(&self) -> u32 {
        (self.d.len() / 8) as u32
    }
    /// Vieleck (konvex) mit einer Normale
    fn poly(&mut self, pts: &[P3], n: P3) {
        let o = self.n();
        for p in pts {
            self.d.extend([p[0], p[1], p[2], n[0], n[1], n[2], 0.0, 0.0]);
        }
        for k in 2..pts.len() as u32 {
            self.ix.extend([o, o + k - 1, o + k]);
        }
    }
    fn cuboid(&mut self, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) {
        self.poly(&[[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0.0, -1.0, 0.0]);
        self.poly(&[[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], [0.0, 1.0, 0.0]);
        self.poly(&[[x0, y0, z0], [x0, y1, z0], [x0, y1, z1], [x0, y0, z1]], [-1.0, 0.0, 0.0]);
        self.poly(&[[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]], [1.0, 0.0, 0.0]);
        self.poly(&[[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]], [0.0, 0.0, -1.0]);
        self.poly(&[[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0.0, 0.0, 1.0]);
    }
    /// Strecke (x, r) um die x-Achse drehen, ganz herum
    fn turn(&mut self, xa: f64, ra: f64, xb: f64, rb: f64, seg: usize) {
        let (a0, a1) = (0.0, 2.0 * PI);
        let l = hypot2(xb - xa, rb - ra);
        if l < 1e-9 || (ra < 1e-9 && rb < 1e-9) {
            return;
        }
        let (nx, nr, o) = (-(rb - ra) / l, (xb - xa) / l, self.n());
        for k in 0..=seg {
            let a = a0 + (a1 - a0) * k as f64 / seg as f64;
            let (c, s) = (cos(a), sin(a));
            self.d.extend([
                xa,
                ra * c,
                ra * s,
                nx,
                nr * c,
                nr * s,
                0.0,
                0.0,
                xb,
                rb * c,
                rb * s,
                nx,
                nr * c,
                nr * s,
                0.0,
                0.0,
            ]);
            if k > 0 {
                let q = o + (k as u32 - 1) * 2;
                self.ix.extend([q, q + 1, q + 2, q + 1, q + 3, q + 2]);
            }
        }
    }
    /// Vieleck in der x/y-Ebene zwischen den Höhen z0 und z1
    fn prism(&mut self, pts: &[[f64; 2]], z0: f64, z1: f64) {
        self.poly(&pts.iter().map(|p| [p[0], p[1], z1]).collect::<Vec<_>>(), [0.0, 0.0, 1.0]);
        self.poly(&pts.iter().map(|p| [p[0], p[1], z0]).collect::<Vec<_>>(), [0.0, 0.0, -1.0]);
        for k in 0..pts.len() {
            let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
            let l = hypot2(b[0] - a[0], b[1] - a[1]);
            let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
            self.poly(
                &[[a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1], [a[0], a[1], z1]],
                [(b[1] - a[1]) / l, -(b[0] - a[0]) / l, 0.0],
            );
        }
    }
    /// Dreiecke aus toolmesh.rs (je Ecke 10 Zahlen, Achse entlang z) – hier liegt die Achse entlang x
    fn swept(&mut self, v: &[f32]) {
        let o = self.n();
        for (k, c) in v.chunks_exact(10).enumerate() {
            self.d.extend([c[2], c[0], c[1], c[5], c[3], c[4], 0.0, 0.0].map(|x| x as f64));
            self.ix.push(o + k as u32);
        }
    }
    fn done(&self) -> Tri {
        Tri {
            data: self.d.iter().map(|&v| v as f32).collect(),
            index: self.ix.clone(),
        }
    }
}

/// Futter mit drei Backen; Vorderkante der Backen bei x = front. Antwort: Körper, Backen
pub fn chuck(front: f64, r: f64) -> (Tri, Tri) {
    let mut body = Builder::default();
    let rc = 38f64.max(r * 1.7 + 12.0);
    let jl = 10f64.max(22f64.min(r * 0.6));
    let xb = front - jl;
    let d = 22f64.max(rc * 0.55);
    body.turn(xb - d, rc, xb, rc, 96);
    body.turn(xb, rc, xb, r * 0.98, 96);
    body.turn(xb - d, 0.0, xb - d, rc, 96);
    body.turn(xb - d - 26.0, rc * 0.5, xb - d, rc * 0.5, 64);
    body.turn(xb - d - 26.0, 0.0, xb - d - 26.0, rc * 0.5, 64);
    let mut jaws = Tri::default();
    for k in 0..3 {
        let a = k as f64 * 2.0 * PI / 3.0 + PI / 2.0;
        let (c, s) = (cos(a), sin(a));
        let w = 5f64.max(11f64.min(r * 0.45));
        // Backe als Kasten in eigener Lage, dann gedreht (wie im Fenster: aus den f32-Zahlen)
        let mut b = Builder::default();
        b.cuboid(xb, front, r, rc * 0.82, -w, w);
        b.cuboid(xb - 0.5, xb + jl * 0.55, r, rc * 0.97, -w, w);
        let t = b.done();
        let mut off = t.data.clone();
        for i in (0..off.len()).step_by(8) {
            for o in [1, 4] {
                let (y, z) = (t.data[i + o] as f64, t.data[i + o + 1] as f64);
                off[i + o] = (y * c - z * s) as f32;
                off[i + o + 1] = (y * s + z * c) as f32;
            }
        }
        let o = (jaws.data.len() / 8) as u32;
        jaws.data.extend(off);
        jaws.index.extend(t.index.iter().map(|v| v + o));
    }
    (body.done(), jaws)
}

/// Körnerspitze (60°) mit Pinole ab x = front
pub fn tail(front: f64, dia: f64) -> Tri {
    let mut b = Builder::default();
    let r = 2f64.max(dia / 2.0);
    let l = r / tan(PI / 6.0);
    b.turn(front - l * 0.35, 0.0, front + l * 0.65, r, 48);
    b.turn(front + l * 0.65, r, front + l * 0.65 + 18.0, r, 48);
    b.turn(front + l * 0.65 + 18.0, r, front + l * 0.65 + 18.0, r * 1.6, 48);
    b.turn(front + l * 0.65 + 18.0, r * 1.6, front + l * 0.65 + 60.0, r * 1.6, 48);
    b.done()
}

/// Drehwerkzeug (wie LatheTool im Fenster, nur was das Bild braucht)
#[derive(Clone, Debug)]
pub struct Tool {
    pub kind: String,
    pub hand: String,
    pub nose: f64,
    pub kappa: f64,
    pub eps: f64,
    pub width: f64,
    pub dia: f64,
    /// Innen-Werkzeuge: Länge der Stange (fehlt = kurz)
    pub reach: f64,
}

fn ref_dz(t: &Tool) -> f64 {
    match t.kind.as_str() {
        "groove" => -t.width / 2.0,
        "drill" => 0.0,
        _ => match t.hand.as_str() {
            "R" => -t.nose,
            "L" => t.nose,
            _ => 0.0,
        },
    }
}

const SIN60: f64 = 0.866_025_403_784_438_6;
const TAN60: f64 = 1.732_050_807_568_877_2;

/// Umriss der Schneide in der Ebene (z, r), Ursprung = programmierte Spitze
pub fn insert_outline(t: &Tool, size: f64) -> Vec<[f64; 2]> {
    let dz = ref_dz(t);
    if t.kind == "groove" {
        return vec![[0.0, 0.0], [t.width, 0.0], [t.width, 22.0], [0.0, 22.0]];
    }
    if t.kind == "thread" || t.kind == "threadIn" {
        // Gewindeplatte: 60°-Zahn, links und rechts davon so weit Platte wie gerechnet
        let (w, r) = (t.width.max(0.3), t.nose);
        let hs = r * 0.5 + (w - r * SIN60).max(0.0) * TAN60;
        let mut out = vec![[-w, hs + 9.0], [-w, hs]];
        if r > 0.01 {
            out.extend((0..=8).map(|i| (i as f64 * 15.0 - 60.0) * PI / 180.0).map(|a| [r * sin(a), r - r * cos(a)]));
        } else {
            out.push([0.0, 0.0]);
        }
        out.extend([[w, hs], [w, hs + 9.0]]);
        return out;
    }
    let eps = 10f64.max(t.eps);
    let k = if t.hand == "N" { (180.0 - eps) / 2.0 } else { t.kappa };
    let m = if t.hand == "L" { -1.0 } else { 1.0 };
    let dir = |deg: f64| {
        let a = deg * PI / 180.0;
        [-cos(a) * m, sin(a)]
    };
    let (a, b) = (dir(k), dir(k + eps));
    let half = eps * PI / 360.0;
    let bl = hypot2(a[0] + b[0], a[1] + b[1]);
    let bis = [(a[0] + b[0]) / bl, (a[1] + b[1]) / bl];
    // Mitte des Schneidenradius liegt um die Nase über dem tiefsten Punkt
    let c = [-dz, t.nose];
    let apex = [c[0] - bis[0] * t.nose / sin(half), c[1] - bis[1] * t.nose / sin(half)];
    let q = t.nose / tan(half);
    let l = size.max(q * 2.5);
    let aa = [apex[0] + a[0] * l, apex[1] + a[1] * l];
    let bb = [apex[0] + b[0] * l, apex[1] + b[1] * l];
    let ta = [apex[0] + a[0] * q, apex[1] + a[1] * q];
    let tb = [apex[0] + b[0] * q, apex[1] + b[1] * q];
    let mut out = vec![aa, ta];
    let w0 = atan2(ta[1] - c[1], ta[0] - c[0]);
    let mut dw = atan2(tb[1] - c[1], tb[0] - c[0]) - w0;
    while dw > PI {
        dw -= 2.0 * PI;
    }
    while dw < -PI {
        dw += 2.0 * PI;
    }
    if t.nose > 0.01 {
        for i in 1..8 {
            let w = w0 + dw * i as f64 / 8.0;
            out.push([c[0] + t.nose * cos(w), c[1] + t.nose * sin(w)]);
        }
    }
    out.extend([tb, bb, [aa[0] + b[0] * l, aa[1] + b[1] * l]]);
    out
}

/// Spiralbohrer: Umriss (Spitze 118°), Nuten, Radius, Länge (wie drillSpec)
fn drill_spec(t: &Tool) -> (Vec<[f64; 2]>, Look, f64, f64) {
    let r = t.dia / 2.0;
    let l = r / tan(59.0 * PI / 180.0);
    let len = l + 30f64.max(t.dia * 5.0);
    let look = Look {
        flutes: 2.0,
        core: 0.34,
        rate: tan(28.0 * PI / 180.0) / 0.05f64.max(r),
        split: None,
    };
    (vec![[0.0, 0.0], [r, l], [r, len]], look, r, len)
}

fn mn(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::INFINITY, f64::min)
}
fn mx(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::NEG_INFINITY, f64::max)
}

/// Werkzeug: Schneide und Halter, Ursprung = programmierte Spitze. side −1 = vorne, +1 = hinten
pub fn tool(t: &Tool, side: f64) -> (Tri, Tri) {
    let (mut ins, mut hol) = (Builder::default(), Builder::default());
    if t.kind == "drill" {
        let (outline, look, r, len) = drill_spec(t);
        let mut v = Vec::new();
        cutter_mesh(&mut v, &outline, &look, [1.0, 1.0, 1.0], 1.0);
        ins.swept(&v);
        hol.turn(len, 0.0, len, r + 8.0, 40);
        hol.turn(len, r + 8.0, len + 34.0, r + 8.0, 40);
        return (ins.done(), hol.done());
    }
    if t.kind == "bore" || t.kind == "threadIn" {
        // Stange neben der Schneide, zur Drehmitte hin: passt mit ihr in die kleinste Bohrung
        let d = t.dia.max(3.0);
        let o = insert_outline(t, (d * 0.4).min(9.0));
        let top = (d * 0.55).min(mx(o.iter().map(|q| q[1])));
        let p: Vec<[f64; 2]> = o.iter().map(|q| [q[0], -side * q[1].min(top)]).collect();
        ins.prism(&p, -d * 0.12, 0.0);
        let (r, off, z0) = (d * 0.38, -side * d * 0.5, mn(o.iter().map(|q| q[0])) + 0.5);
        let len = z0 + if t.reach > 1.0 { t.reach } else { d * 3.0 } + 25.0;
        hol.turn(z0, 0.0, z0, r, 40);
        hol.turn(z0, r, len, r, 40);
        hol.turn(len, r, len, 0.0, 40);
        let mut h = hol.done();
        // die Oberkante der Platte liegt auf Höhe der Drehmitte und schaut etwas aus der Stange heraus
        for v in h.data.chunks_exact_mut(8) {
            v[1] += off as f32;
            v[2] = v[2].min((-d * 0.01) as f32);
        }
        return (ins.done(), h);
    }
    let o = insert_outline(t, 9.0);
    let p: Vec<[f64; 2]> = o.iter().map(|q| [q[0], side * q[1]]).collect();
    ins.prism(&p, -3.0, 0.0);
    let z0 = mn(o.iter().map(|q| q[0]));
    let z1 = mx(o.iter().map(|q| q[0]));
    let r1 = mx(o.iter().map(|q| q[1]));
    let r0 = if t.kind == "groove" { 16.0 } else { (t.nose + 2.0).max(r1 * 0.45) };
    if t.kind == "turn" {
        // Mitte der Platte (zwischen den beiden äußeren Ecken): erhöhte Fläche hinter der Spanleitstufe, darin die Schraube
        let (a, b) = (p[0], p[p.len() - 2]);
        let c = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        ins.prism(
            &p.iter()
                .map(|q| [c[0] + (q[0] - c[0]) * 0.7, c[1] + (q[1] - c[1]) * 0.7])
                .collect::<Vec<_>>(),
            0.0,
            0.3,
        );
        let rs = 0.8f64.max(2.2f64.min(hypot2(a[0] - b[0], a[1] - b[1]) * 0.16));
        let ring: Vec<[f64; 2]> = (0..18)
            .map(|k| [c[0] + rs * cos(k as f64 * PI / 9.0), c[1] + rs * sin(k as f64 * PI / 9.0)])
            .collect();
        hol.prism(&ring, 0.3, 0.75);
    }
    let w = (if t.kind == "groove" { t.width + 6.0 } else { 11.0 }).max(z1 - z0);
    let x0 = if t.kind == "groove" {
        z0 - 1.0
    } else if t.hand == "L" {
        z1 - w
    } else if t.hand == "N" {
        (z0 + z1) / 2.0 - w / 2.0
    } else {
        z0
    };
    let (ya, yb) = (side * r0, side * (r1 + 38.0));
    hol.cuboid(x0 + 0.4, x0 + w, ya.min(yb), ya.max(yb), -14.0, -3.0);
    let yc = side * (r1 + 2.0);
    hol.cuboid(x0 + 0.4, x0 + w, yc.min(yb), yc.max(yb), -3.0, 1.5);
    (ins.done(), hol.done())
}

/// Werkzeug aus JSON { type, hand, nose, kappa, eps, width, dia } (fehlende Zahlen = NaN)
fn tool_of(t: &Value) -> Tool {
    let f = |k: &str| t.get(k).and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
    let s = |k: &str| t.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    Tool { kind: s("type"), hand: s("hand"), nose: f("nose"), kappa: f("kappa"), eps: f("eps"), width: f("width"), dia: f("dia"), reach: f("reach") }
}

/// Umriss der Schneide (insert_outline, Größe 9) für ein Werkzeug als JSON – damit prüfen die Tests, dass die gezeichnete
/// Schneide die gerechnete ist
#[allow(dead_code)]
pub fn outline_of(t: &Value) -> Vec<[f64; 2]> {
    insert_outline(&tool_of(t), 9.0)
}

/// Teil nach Namen: "chuck" { front, R } → Körper, Backen; "tail" { front, dia }; "tool" { tool, side } → Platte, Halter
pub fn part(name: &str, spec: &str) -> Result<Vec<Tri>, String> {
    let v: Value = serde_json::from_str(spec).map_err(|e| e.to_string())?;
    let f = |o: &Value, k: &str| o.get(k).and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
    match name {
        "chuck" => {
            let (a, b) = chuck(f(&v, "front"), f(&v, "R"));
            Ok(vec![a, b])
        }
        "tail" => Ok(vec![tail(f(&v, "front"), f(&v, "dia"))]),
        "tool" => {
            let (a, b) = tool(&tool_of(v.get("tool").ok_or("tool")?), if f(&v, "side") < 0.0 { -1.0 } else { 1.0 });
            Ok(vec![a, b])
        }
        _ => Err(format!("unknown lathe part {name}")),
    }
}

/// Antwort als Bytes: Anzahl Netze (u32), je Netz Anzahl Zahlen und Nummern (u32), dann die Zahlen (f32) und Nummern (u32)
pub fn part_bytes(name: &str, spec: &str) -> Result<Vec<u8>, String> {
    let tris = part(name, spec)?;
    let mut out = (tris.len() as u32).to_le_bytes().to_vec();
    for t in &tris {
        out.extend((t.data.len() as u32).to_le_bytes());
        out.extend((t.index.len() as u32).to_le_bytes());
    }
    for t in &tris {
        for v in &t.data {
            out.extend(v.to_le_bytes());
        }
        for v in &t.index {
            out.extend(v.to_le_bytes());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(t: &Tri) {
        assert!(!t.index.is_empty() && t.index.len() % 3 == 0);
        let n = (t.data.len() / 8) as u32;
        assert!(t.index.iter().all(|&i| i < n));
        assert!(t.data.iter().all(|v| v.is_finite()));
    }

    fn turn_tool(hand: &str) -> Tool {
        Tool {
            kind: "turn".into(),
            hand: hand.into(),
            nose: 0.4,
            kappa: 93.0,
            eps: 55.0,
            width: 3.0,
            dia: 8.0,
            reach: f64::NAN,
        }
    }

    /// Gewindeplatte: Zahn 60°, Spitze bei 0. Innen: Schneide außen, Stange zur Mitte hin, zusammen höchstens die Bohrung
    #[test]
    fn thread_and_boring_tools() {
        let t = Tool { kind: "thread".into(), nose: 0.1, width: 1.0, ..turn_tool("N") };
        let o = insert_outline(&t, 9.0);
        assert!(o.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min).abs() < 1e-9);
        // 1 mm neben der Spitze: 0,05 + (1 − 0,0866) · 1,732 = 1,632
        assert!(o.iter().any(|p| (p[0] - 1.0).abs() < 1e-9 && (p[1] - 1.632).abs() < 1e-3), "{o:?}");
        let (ins, hol) = tool(&t, 1.0);
        valid(&ins);
        valid(&hol);
        for kind in ["bore", "threadIn"] {
            let t = Tool { kind: kind.into(), dia: 10.0, reach: 30.0, ..turn_tool(if kind == "bore" { "R" } else { "N" }) };
            for side in [1.0, -1.0] {
                let (ins, hol) = tool(&t, side);
                valid(&ins);
                valid(&hol);
                let y: Vec<f64> = ins.data.chunks_exact(8).chain(hol.data.chunks_exact(8)).map(|v| v[1] as f64 * side).collect();
                let (lo, hi) = (y.iter().copied().fold(f64::INFINITY, f64::min), y.iter().copied().fold(f64::NEG_INFINITY, f64::max));
                assert!(hi < 1e-3 && lo > -10.0, "{kind} {side}: {lo} … {hi}");
            }
        }
    }

    #[test]
    fn chuck_and_tail_are_closed_lists() {
        let (body, jaws) = chuck(-60.0, 15.0);
        valid(&body);
        valid(&jaws);
        // drei Backen aus je zwei Kästen (6 Flächen, 2 Dreiecke)
        assert_eq!(jaws.index.len(), 3 * 2 * 6 * 2 * 3);
        // Backen liegen vor x = −60 (Vorderkante)
        assert!(jaws.data.chunks_exact(8).all(|p| p[0] <= -60.0 + 1e-4));
        valid(&tail(0.0, 12.0));
    }

    #[test]
    fn insert_tip_sits_at_the_programmed_point() {
        for hand in ["R", "L", "N"] {
            let t = turn_tool(hand);
            let o = insert_outline(&t, 9.0);
            // tiefster Punkt (r) liegt bei 0 – das ist die Spitze, die das Programm führt (Bogen aus 8 Stücken: fast genau)
            let rmin = o.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
            assert!((0.0..1e-3).contains(&rmin), "{hand} {rmin}");
            let (ins, hol) = tool(&t, -1.0);
            valid(&ins);
            valid(&hol);
        }
        let g = Tool {
            kind: "groove".into(),
            ..turn_tool("N")
        };
        assert_eq!(insert_outline(&g, 9.0), vec![[0.0, 0.0], [3.0, 0.0], [3.0, 22.0], [0.0, 22.0]]);
        let d = Tool {
            kind: "drill".into(),
            ..turn_tool("N")
        };
        let (ins, hol) = tool(&d, 1.0);
        valid(&ins);
        valid(&hol);
        assert!(part("tool", r#"{"tool":{"type":"drill","dia":6},"side":1}"#).unwrap().len() == 2);
        assert!(part("nope", "{}").is_err());
    }
}
