//! 3D-MODELL ALS STECKMODELL – zwei Bauarten neben den gestapelten Schichten (meshlayers.rs):
//!
//! - **Steck-Gitter**: Scheiben quer zu X (A1, A2 …) und quer zu Y (B1, B2 …), über Kreuz gesteckt. Wo sich zwei
//!   Scheiben kreuzen, bekommt die A-Scheibe einen Schlitz von oben bis zur Mitte, die B-Scheibe einen von unten.
//! - **Fächer**: halbe Scheiben stehen rund um eine senkrechte Achse (A1 …, gegen den Uhrzeigersinn), waagerechte
//!   Ringe (B1 … von unten) halten sie. Die Ringe haben Schlitze von außen bis zur Mitte, die halben Scheiben von
//!   innen – jede Scheibe wird von außen auf die Ringe geschoben. An der Achse halten die Scheiben so viel Abstand,
//!   dass sich ihre Kanten nicht berühren.
//!
//! Geschnitten wird das Modell mit stlslice.rs in jeder Ebene (gedrehte Blickrichtung), die Schlitze zieht polyclip.rs
//! ab. Die Schlitzbreite ist Materialdicke + Spiel. Dazu die Lage jedes Teils im fertigen Modell für die 3D-Vorschau.
//! Nur Rechnung, keine Oberfläche (die ist native/src/stllay.rs). Achsen wie im Fenster „3D-Modell in Schichten“:
//! u, v liegen, w ist oben.

use crate::meshlayers::{arrange, label_spot, number_lines, Layers, Opts, Sheet};
use crate::polyclip::{self, Multi, Op, Poly};
use crate::polyoffset::point_in_poly;
use crate::stlslice::{slab_index, slice_mesh, View, Welded};

pub type V3 = [f64; 3];

/// höchstens so viele Scheiben oder Ringe je Richtung
pub const MAX_PLATES: usize = 60;
/// kürzere Kreuzungen bekommen keinen Schlitz (sie halten nichts)
const MIN_CROSS: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Grid,
    Radial,
}

#[derive(Clone, Debug)]
pub struct WOpts {
    pub kind: Kind,
    /// Materialdicke (mm)
    pub thickness: f64,
    /// Größe des Modells (1 = wie in der Datei)
    pub scale: f64,
    /// Spiel im Schlitz (mm): Schlitz = Dicke + Spiel
    pub play: f64,
    /// Gitter: Scheiben quer zu X; Fächer: halbe Scheiben
    pub count_a: usize,
    /// Gitter: Scheiben quer zu Y; Fächer: Ringe
    pub count_b: usize,
    /// Fächer: Drehung der ersten Scheibe (Grad, 0 = in Richtung +u)
    pub turn: f64,
    pub numbers: bool,
    pub bed_w: f64,
    pub gap: f64,
    pub margin: f64,
}

/// Lage einer Platte im fertigen Modell: Punkt = o + u·x + v·y + n·s, s von 0 bis Dicke (wie gens/box3d.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub o: V3,
    pub u: V3,
    pub v: V3,
    pub n: V3,
}

/// ein Teil im fertigen Modell (Umriss und Löcher in Platten-Koordinaten)
#[derive(Clone, Debug)]
pub struct Part3 {
    /// Name wie auf dem Bett (für Prüfungen und spätere Beschriftung in 3D)
    #[allow(dead_code)]
    pub name: String,
    pub rings: Poly,
    pub at: Place,
    /// Felder zwischen den Kreuzungen (Platten-Koordinaten): die 3D-Vorschau malt jedes Feld für sich, damit sich
    /// gekreuzte Platten beim Malen von hinten nach vorne richtig verdecken
    pub cells: Vec<Poly>,
}

#[derive(Clone, Debug, Default)]
pub struct Weave {
    /// Teile auf dem Bett
    pub layers: Layers,
    pub parts: Vec<Part3>,
    /// Schlitze (Kreuzungen)
    pub slots: usize,
    /// Scheiben ohne einen einzigen Schlitz (halten nicht)
    pub loose: usize,
}

struct Plane {
    c: V3,
    a: V3,
    b: V3,
    n: V3,
}

/// eine Scheibe mit ihrem Schnitt und den Schlitzen, die noch abgezogen werden
struct Plate {
    name: String,
    plane: Plane,
    area: Multi,
    cuts: Vec<Poly>,
    cells: Vec<Poly>,
}

/// so weit reichen die Felder (mm) – größer als jedes Modell
const FAR: f64 = 1e5;

/// Streifen zwischen den Stellen (quer zu u, wenn across, sonst quer zu v)
fn strips(at: &[f64], across: bool) -> Vec<Poly> {
    let mut e = vec![-FAR];
    e.extend_from_slice(at);
    e.push(FAR);
    e.windows(2)
        .map(|w| {
            let r = if across { vec![[w[0], -FAR], [w[1], -FAR], [w[1], FAR], [w[0], FAR]] } else { vec![[-FAR, w[0]], [FAR, w[0]], [FAR, w[1]], [-FAR, w[1]]] };
            vec![r]
        })
        .collect()
}

/// Tortenstücke zwischen den Richtungen (gegen den Uhrzeigersinn sortiert)
fn sectors(dirs: &[[f64; 2]]) -> Vec<Poly> {
    let n = dirs.len();
    (0..n)
        .map(|i| {
            let (a, b) = (dirs[i], dirs[(i + 1) % n]);
            let (mut m, ml) = ([a[0] + b[0], a[1] + b[1]], (a[0] + b[0]).hypot(a[1] + b[1]));
            // genau gegenüber (zwei Scheiben): Mitte senkrecht dazu
            m = if ml < 1e-9 { [-a[1], a[0]] } else { [m[0] / ml, m[1] / ml] };
            vec![vec![[0.0, 0.0], [a[0] * FAR, a[1] * FAR], [m[0] * FAR, m[1] * FAR], [b[0] * FAR, b[1] * FAR]]]
        })
        .collect()
}

fn dot(p: V3, q: V3) -> f64 {
    p[0] * q[0] + p[1] * q[1] + p[2] * q[2]
}

fn ring_area(r: &[[f64; 2]]) -> f64 {
    let n = r.len();
    (0..n).map(|i| r[i][0] * r[(i + 1) % n][1] - r[(i + 1) % n][0] * r[i][1]).sum::<f64>() / 2.0
}

/// Schnitt des Modells (Punkte in mm) mit einer Ebene: Fläche in Ebenen-Koordinaten; dazu offene Linien
fn section(m: &Welded, pts: &[V3], pl: &Plane) -> (Multi, usize) {
    let rel = |p: &V3| [p[0] - pl.c[0], p[1] - pl.c[1], p[2] - pl.c[2]];
    let u: Vec<f64> = pts.iter().map(|p| dot(rel(p), pl.a)).collect();
    let v: Vec<f64> = pts.iter().map(|p| dot(rel(p), pl.b)).collect();
    let w: Vec<f64> = pts.iter().map(|p| dot(rel(p), pl.n)).collect();
    let min_w = w.iter().cloned().fold(f64::INFINITY, f64::min);
    let max_w = w.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    // ein wenig neben der Ebene: Eckpunkte genau darauf (z. B. Kugel mit Punkten auf der Achse) stören nicht
    let at = 1e-5;
    if !(min_w < at && max_w > at) {
        return (vec![], 0);
    }
    let vc = View { u, v, w, min_w, max_w };
    let slab = slab_index(m, &vc);
    let s = slice_mesh(m, &vc, &slab, at);
    let mut outers: Vec<Poly> = vec![];
    let mut holes: Vec<Vec<[f64; 2]>> = vec![];
    for l in s.loops.iter().filter(|l| l.closed) {
        let r: Vec<[f64; 2]> = l.points.iter().map(|p| [p.u, p.v]).collect();
        // Krümel unter 1 mm² brennen nur weg
        if r.len() < 3 || ring_area(&r).abs() < 1.0 {
            continue;
        }
        if l.is_hole {
            holes.push(r);
        } else {
            outers.push(vec![r]);
        }
    }
    // jedes Loch in den kleinsten Umriss, der es enthält
    for h in holes {
        let q = h[0];
        let best = outers.iter().enumerate().filter(|(_, o)| point_in_poly(q[0], q[1], &o[0])).min_by(|a, b| ring_area(&a.1[0]).abs().total_cmp(&ring_area(&b.1[0]).abs())).map(|(i, _)| i);
        if let Some(i) = best {
            outers[i].push(h);
        }
    }
    // überlappende Umrisse (undichte Modelle) zu einer Fläche
    let area = if outers.len() > 1 { polyclip::run(Op::Union, &outers.iter().map(|p| vec![p.clone()]).collect::<Vec<Multi>>()).unwrap_or(outers) } else { outers };
    (area, s.open_count)
}

/// Stücke einer Geraden p + t·d (d Länge 1), die in der Fläche liegen: (t0, t1) aufsteigend
fn line_runs(area: &Multi, p: [f64; 2], d: [f64; 2]) -> Vec<(f64, f64)> {
    let nrm = [-d[1], d[0]];
    let mut ts: Vec<f64> = vec![];
    for r in area.iter().flatten() {
        let n = r.len();
        for i in 0..n {
            let (a, b) = (r[i], r[(i + 1) % n]);
            let ha = (a[0] - p[0]) * nrm[0] + (a[1] - p[1]) * nrm[1];
            let hb = (b[0] - p[0]) * nrm[0] + (b[1] - p[1]) * nrm[1];
            if (ha > 0.0) != (hb > 0.0) {
                let ta = (a[0] - p[0]) * d[0] + (a[1] - p[1]) * d[1];
                let tb = (b[0] - p[0]) * d[0] + (b[1] - p[1]) * d[1];
                ts.push(ta + (tb - ta) * ha / (ha - hb));
            }
        }
    }
    ts.sort_by(f64::total_cmp);
    ts.chunks_exact(2).map(|c| (c[0], c[1])).filter(|c| c.1 > c.0).collect()
}

/// gemeinsame Stücke zweier Listen
fn common(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = vec![];
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (lo, hi) = (a[i].0.max(b[j].0), a[i].1.min(b[j].1));
        if hi > lo {
            out.push((lo, hi));
        }
        if a[i].1 < b[j].1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Schlitz entlang der Geraden von t0 bis t1, halbe Breite hw
fn slot(p: [f64; 2], d: [f64; 2], t0: f64, t1: f64, hw: f64) -> Poly {
    let at = |t: f64, s: f64| [p[0] + d[0] * t - d[1] * s, p[1] + d[1] * t + d[0] * s];
    vec![vec![at(t0, -hw), at(t1, -hw), at(t1, hw), at(t0, hw)]]
}

/// Schlitz bis über den Rand hinaus: so weit, dass er sicher offen ist, aber nicht in das nächste Stück Material
fn reach(runs: &[(f64, f64)], mid: f64, up: bool, w: f64) -> f64 {
    let room = 2.0 * w + 2.0;
    let Some(k) = runs.iter().position(|r| r.0 <= mid && mid <= r.1) else { return mid };
    if up {
        let next = runs.get(k + 1).map_or(f64::INFINITY, |r| (r.0 - runs[k].1) / 2.0);
        runs[k].1 + room.min(next)
    } else {
        let prev = if k > 0 { (runs[k].0 - runs[k - 1].1) / 2.0 } else { f64::INFINITY };
        runs[k].0 - room.min(prev)
    }
}

/// Stellen zwischen lo und hi, gleich verteilt, ohne die Enden
fn spread(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    (0..n).map(|i| lo + (hi - lo) * (i + 1) as f64 / (n + 1) as f64).collect()
}

/// Abstand der halben Scheiben von der Achse, damit sich benachbarte Scheiben (Winkel step) nicht berühren
pub fn axis_gap(count: usize, thickness: f64, play: f64) -> f64 {
    if count < 3 {
        return 0.0;
    }
    let step = std::f64::consts::TAU / count as f64;
    (thickness / 2.0 + play) / (step / 2.0).tan() + 0.5
}

pub fn weave(m: &Welded, vc: &View, o: &WOpts) -> Result<Weave, String> {
    if !(o.thickness > 0.0 && o.thickness.is_finite() && o.scale > 0.0) {
        return Err("thickness".into());
    }
    let min_a = if o.kind == Kind::Radial { 2 } else { 1 };
    if o.count_a < min_a || o.count_b < 1 {
        return Err("count".into());
    }
    if o.count_a > MAX_PLATES || o.count_b > MAX_PLATES {
        return Err("manyPlates".into());
    }
    let k = o.scale;
    let pts: Vec<V3> = (0..vc.u.len()).map(|i| [vc.u[i] * k, vc.v[i] * k, vc.w[i] * k]).collect();
    if pts.is_empty() {
        return Err("empty".into());
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &pts {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let w = o.thickness + o.play.max(0.0);
    let hw = w / 2.0;
    let mut out = Weave::default();
    let mut open = 0;
    let mut plates: Vec<Plate> = vec![];
    // Kreuzungen: (Scheibe A, Scheibe B, Gerade in A, Gerade in B)
    let up = [0.0, 0.0, 1.0];
    match o.kind {
        Kind::Grid => {
            let xs = spread(lo[0], hi[0], o.count_a);
            let ys = spread(lo[1], hi[1], o.count_b);
            for (i, x) in xs.iter().enumerate() {
                plates.push(Plate { name: format!("A{}", i + 1), plane: Plane { c: [*x, 0.0, 0.0], a: [0.0, 1.0, 0.0], b: up, n: [1.0, 0.0, 0.0] }, area: vec![], cuts: vec![], cells: vec![] });
            }
            for (j, y) in ys.iter().enumerate() {
                plates.push(Plate { name: format!("B{}", j + 1), plane: Plane { c: [0.0, *y, 0.0], a: [1.0, 0.0, 0.0], b: up, n: [0.0, -1.0, 0.0] }, area: vec![], cuts: vec![], cells: vec![] });
            }
            for p in plates.iter_mut() {
                let (a, op) = section(m, &pts, &p.plane);
                p.area = a;
                open += op;
            }
            let na = xs.len();
            for (i, p) in plates.iter_mut().enumerate() {
                p.cells = if i < na { strips(&ys, true) } else { strips(&xs, true) };
            }
            for i in 0..na {
                for j in 0..ys.len() {
                    // senkrechte Gerade bei (x_i, y_j): in A bei u = y, in B bei u = x; t = Höhe
                    let (pa, pb) = ([ys[j], 0.0], [xs[i], 0.0]);
                    let ra = line_runs(&plates[i].area, pa, [0.0, 1.0]);
                    let rb = line_runs(&plates[na + j].area, pb, [0.0, 1.0]);
                    for (t0, t1) in common(&ra, &rb) {
                        if t1 - t0 < MIN_CROSS {
                            continue;
                        }
                        let mid = (t0 + t1) / 2.0;
                        // A von oben bis zur Mitte, B von unten bis zur Mitte
                        plates[i].cuts.push(slot(pa, [0.0, 1.0], mid, reach(&ra, mid, true, w), hw));
                        plates[na + j].cuts.push(slot(pb, [0.0, 1.0], reach(&rb, mid, false, w), mid, hw));
                        out.slots += 1;
                    }
                }
            }
        }
        Kind::Radial => {
            let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
            let r0 = axis_gap(o.count_a, o.thickness, o.play.max(0.0));
            let big = (hi[0] - lo[0]).hypot(hi[1] - lo[1]) + (hi[2] - lo[2]) + 100.0;
            let dirs: Vec<[f64; 2]> = (0..o.count_a)
                .map(|i| {
                    let t = o.turn.to_radians() + std::f64::consts::TAU * i as f64 / o.count_a as f64;
                    [t.cos(), t.sin()]
                })
                .collect();
            for (i, d) in dirs.iter().enumerate() {
                let plane = Plane { c: [cx, cy, 0.0], a: [d[0], d[1], 0.0], b: up, n: [d[1], -d[0], 0.0] };
                let (a, op) = section(m, &pts, &plane);
                open += op;
                // nur die Hälfte in Blickrichtung, ab dem Abstand zur Achse
                let half: Multi = vec![vec![vec![[r0, lo[2] - big], [big, lo[2] - big], [big, hi[2] + big], [r0, hi[2] + big]]]];
                let area = if a.is_empty() { a } else { polyclip::run(Op::Intersection, &[a, half]).map_err(|_| "clip".to_string())? };
                plates.push(Plate { name: format!("A{}", i + 1), plane, area, cuts: vec![], cells: vec![] });
            }
            let zs = spread(lo[2], hi[2], o.count_b);
            for (j, z) in zs.iter().enumerate() {
                let plane = Plane { c: [cx, cy, *z], a: [1.0, 0.0, 0.0], b: [0.0, 1.0, 0.0], n: up };
                let (a, op) = section(m, &pts, &plane);
                open += op;
                plates.push(Plate { name: format!("B{}", j + 1), plane, area: a, cuts: vec![], cells: vec![] });
            }
            let na = dirs.len();
            for (i, p) in plates.iter_mut().enumerate() {
                p.cells = if i < na { strips(&zs, false) } else { sectors(&dirs) };
            }
            for (i, d) in dirs.iter().enumerate() {
                for (j, z) in zs.iter().enumerate() {
                    // Strahl von der Achse nach außen: in A waagerecht auf Höhe z, im Ring in Richtung d; t = Abstand
                    let (pa, pb) = ([0.0, *z], [0.0, 0.0]);
                    let ra = line_runs(&plates[i].area, pa, [1.0, 0.0]);
                    let rb = line_runs(&plates[na + j].area, pb, *d);
                    for (t0, t1) in common(&ra, &rb) {
                        if t1 - t0 < MIN_CROSS {
                            continue;
                        }
                        let mid = (t0 + t1) / 2.0;
                        // Scheibe von innen bis zur Mitte, Ring von außen bis zur Mitte
                        plates[i].cuts.push(slot(pa, [1.0, 0.0], reach(&ra, mid, false, w), mid, hw));
                        plates[na + j].cuts.push(slot(pb, *d, mid, reach(&rb, mid, true, w), hw));
                        out.slots += 1;
                    }
                }
            }
        }
    }
    let mut sheets: Vec<Sheet> = vec![];
    for p in plates {
        if p.area.is_empty() {
            continue;
        }
        if p.cuts.is_empty() {
            out.loose += 1;
        }
        let area = if p.cuts.is_empty() { p.area } else { polyclip::run(Op::Difference, &[p.area, p.cuts]).map_err(|_| "clip".to_string())? };
        let mut pieces: Vec<Poly> = area.into_iter().filter(|q| q.first().is_some_and(|r| r.len() >= 3 && ring_area(r).abs() >= 1.0)).collect();
        // größtes Stück zuerst; mehrere Stücke einer Scheibe heißen A3a, A3b …
        pieces.sort_by(|a, b| ring_area(&b[0]).abs().total_cmp(&ring_area(&a[0]).abs()));
        let many = pieces.len() > 1;
        for (q, piece) in pieces.into_iter().enumerate() {
            let name = if many { format!("{}{}", p.name, (b'a' + (q % 26) as u8) as char) } else { p.name.clone() };
            let pl = &p.plane;
            let o3 = [0, 1, 2].map(|i| pl.c[i] - pl.n[i] * o.thickness / 2.0);
            out.parts.push(Part3 { name: name.clone(), rings: piece.clone(), at: Place { o: o3, u: pl.a, v: pl.b, n: pl.n }, cells: p.cells.clone() });
            let mut it = piece.into_iter();
            let outer = it.next().unwrap_or_default();
            let mut s = Sheet { no: sheets.len() + 1, name, outers: vec![outer], holes: it.collect(), ..Default::default() };
            if o.numbers {
                if let Some((at, room)) = label_spot(&s) {
                    s.number = number_lines(&s.name, at, room);
                }
            }
            sheets.push(s);
        }
    }
    if sheets.is_empty() {
        return Err("empty".into());
    }
    out.layers = Layers { sheets, open, ..Default::default() };
    let lay = Opts { thickness: o.thickness, scale: o.scale, bed_w: o.bed_w, gap: o.gap, margin: o.margin, numbers: o.numbers, outline: false, pins: false, pin_dia: 0.0 };
    arrange(&mut out.layers, &lay);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quader als verschweißtes Netz (12 Dreiecke)
    fn cuboid(b: [f64; 6]) -> Welded {
        let mut w = Welded { x: vec![], y: vec![], z: vec![], tris: vec![] };
        for i in 0..8 {
            w.x.push(if i & 1 == 0 { b[0] } else { b[3] });
            w.y.push(if i & 2 == 0 { b[1] } else { b[4] });
            w.z.push(if i & 4 == 0 { b[2] } else { b[5] });
        }
        for t in [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]] {
            w.tris.extend(t.iter().map(|k| *k as u32));
        }
        w
    }

    /// Kugel (Radius r, Mitte 0,0,r) aus Breiten- und Längenkreisen
    fn ball(r: f64, rows: usize, cols: usize) -> Welded {
        let mut w = Welded { x: vec![], y: vec![], z: vec![], tris: vec![] };
        let pi = std::f64::consts::PI;
        w.x.push(0.0);
        w.y.push(0.0);
        w.z.push(0.0);
        for i in 1..rows {
            let a = pi * i as f64 / rows as f64;
            for j in 0..cols {
                let b = std::f64::consts::TAU * (j as f64 + 0.37) / cols as f64;
                w.x.push(r * a.sin() * b.cos());
                w.y.push(r * a.sin() * b.sin());
                w.z.push(r - r * a.cos());
            }
        }
        w.x.push(0.0);
        w.y.push(0.0);
        w.z.push(2.0 * r);
        let top = (w.x.len() - 1) as u32;
        let at = |i: usize, j: usize| (1 + (i - 1) * cols + j % cols) as u32;
        for j in 0..cols {
            w.tris.extend([0, at(1, j + 1), at(1, j)]);
            w.tris.extend([top, at(rows - 1, j), at(rows - 1, j + 1)]);
        }
        for i in 1..rows - 1 {
            for j in 0..cols {
                w.tris.extend([at(i, j), at(i, j + 1), at(i + 1, j)]);
                w.tris.extend([at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)]);
            }
        }
        w
    }

    fn view(m: &Welded) -> View {
        crate::stlslice::view_coords(m, "top").unwrap()
    }

    fn opts(kind: Kind, a: usize, b: usize) -> WOpts {
        WOpts { kind, thickness: 3.0, scale: 1.0, play: 0.0, count_a: a, count_b: b, turn: 0.0, numbers: false, bed_w: 600.0, gap: 4.0, margin: 10.0 }
    }

    fn area_of(s: &Sheet) -> f64 {
        s.outers.iter().map(|r| ring_area(r).abs()).sum::<f64>() - s.holes.iter().map(|r| ring_area(r).abs()).sum::<f64>()
    }

    #[test]
    fn line_runs_and_common_parts() {
        let sq: Multi = vec![vec![vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], vec![[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]]]];
        let r = line_runs(&sq, [5.0, 0.0], [0.0, 1.0]);
        assert_eq!(r, vec![(0.0, 4.0), (6.0, 10.0)]);
        assert_eq!(common(&r, &[(2.0, 8.0)]), vec![(2.0, 4.0), (6.0, 8.0)]);
        // the slot of the lower piece may reach at most half way into the gap
        assert_eq!(reach(&r, 2.0, true, 3.0), 5.0);
        assert_eq!(reach(&r, 8.0, true, 3.0), 18.0);
        assert_eq!(reach(&r, 8.0, false, 3.0), 5.0);
    }

    #[test]
    fn axis_gap_keeps_neighbours_apart() {
        // eight slices, 3 mm: corners at (r0, ±1.5) must stay 1.5 mm away from the next plane at 45°
        let r0 = axis_gap(8, 3.0, 0.0);
        let s = (std::f64::consts::TAU / 8.0).sin();
        let c = (std::f64::consts::TAU / 8.0).cos();
        assert!(r0 * s - 1.5 * c >= 1.5);
        assert_eq!(axis_gap(2, 3.0, 0.0), 0.0);
    }

    #[test]
    fn a_block_as_a_grid_has_matching_slots() {
        // 60 × 40 × 30 block, two plates across X, one across Y
        let m = cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]);
        let r = weave(&m, &view(&m), &opts(Kind::Grid, 2, 1)).unwrap();
        assert_eq!(r.slots, 2);
        assert_eq!(r.loose, 0);
        let names: Vec<&str> = r.layers.sheets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["A1", "A2", "B1"]);
        // A: 40 × 30 minus one slot 3 × 15; B: 60 × 30 minus two slots 3 × 15
        let a = area_of(&r.layers.sheets[0]);
        let b = area_of(&r.layers.sheets[2]);
        assert!((a - (1200.0 - 45.0)).abs() < 0.5, "{a}");
        assert!((b - (1800.0 - 90.0)).abs() < 0.5, "{b}");
        // A's slot comes from the top, B's from the bottom (plate coordinates: u across, v = height)
        let inside = |name: &str, u: f64, v: f64| point_in_poly(u, v, &r.parts.iter().find(|p| p.name == name).unwrap().rings[0]);
        assert!(!inside("A1", 20.0, 29.0) && inside("A1", 20.0, 1.0) && inside("A1", 25.0, 29.0));
        assert!(inside("B1", 20.0, 29.0) && !inside("B1", 20.0, 1.0) && !inside("B1", 40.0, 14.0) && inside("B1", 40.0, 16.0));
        // 3D: every part sits where it was cut
        assert_eq!(r.parts.len(), 3);
        assert_eq!(r.parts[0].at.o, [20.0 - 1.5, 0.0, 0.0]);
        assert_eq!(r.parts[2].at.n, [0.0, -1.0, 0.0]);
    }

    #[test]
    fn play_widens_the_slots() {
        let m = cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]);
        let r = weave(&m, &view(&m), &WOpts { play: 0.2, ..opts(Kind::Grid, 1, 1) }).unwrap();
        let a = area_of(&r.layers.sheets[0]);
        assert!((a - (1200.0 - 3.2 * 15.0)).abs() < 0.5, "{a}");
    }

    #[test]
    fn a_ball_as_a_fan_with_rings() {
        let m = ball(40.0, 24, 48);
        let o = WOpts { numbers: true, ..opts(Kind::Radial, 8, 3) };
        let r = weave(&m, &view(&m), &o).unwrap();
        // every half slice crosses every ring once
        assert_eq!(r.slots, 24);
        assert_eq!(r.loose, 0);
        assert_eq!(r.layers.sheets.len(), 11);
        assert!(r.layers.sheets.iter().all(|s| !s.number.is_empty()));
        let r0 = axis_gap(8, 3.0, 0.0);
        for p in r.parts.iter().filter(|p| p.name.starts_with('A')) {
            // half slices start at the gap from the axis and stay inside the ball
            let umin = p.rings[0].iter().fold(f64::INFINITY, |a, q| a.min(q[0]));
            let umax = p.rings[0].iter().fold(f64::NEG_INFINITY, |a, q| a.max(q[0]));
            assert!((umin - r0).abs() < 1e-6, "{umin}");
            assert!(umax <= 40.0 + 1e-6 && umax > 38.0, "{umax}");
        }
        // the middle ring is nearly a full circle of radius 40 with 8 slots of 3 mm
        let mid = r.parts.iter().find(|p| p.name == "B2").unwrap();
        let a = ring_area(&mid.rings[0]).abs();
        let full = std::f64::consts::PI * 40.0 * 40.0;
        assert!(a < full && a > full * 0.85, "{a}");
        // rings keep a solid hub: the centre is material
        assert!(point_in_poly(0.0, 0.0, &mid.rings[0]));
        // slices are arranged counter-clockwise from +u
        let a2 = r.parts.iter().find(|p| p.name == "A3").unwrap();
        assert!(a2.at.u[1] > 0.99);
    }

    #[test]
    fn cells_split_the_plates_at_the_crossings() {
        assert_eq!(strips(&[1.0, 2.0], true).len(), 3);
        let s = sectors(&[[1.0, 0.0], [-1.0, 0.0]]);
        // two opposite slices: the halves above and below
        assert!(point_in_poly(0.0, 5.0, &s[0][0]) && point_in_poly(0.0, -5.0, &s[1][0]));
        let m = cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]);
        let r = weave(&m, &view(&m), &opts(Kind::Grid, 2, 1)).unwrap();
        assert_eq!(r.parts[0].cells.len(), 2);
        assert_eq!(r.parts[2].cells.len(), 3);
    }

    #[test]
    fn refuses_nonsense() {
        let m = cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]);
        let vc = view(&m);
        assert_eq!(weave(&m, &vc, &WOpts { thickness: 0.0, ..opts(Kind::Grid, 1, 1) }).unwrap_err(), "thickness");
        assert_eq!(weave(&m, &vc, &opts(Kind::Grid, 0, 1)).unwrap_err(), "count");
        assert_eq!(weave(&m, &vc, &opts(Kind::Radial, 1, 1)).unwrap_err(), "count");
        assert_eq!(weave(&m, &vc, &opts(Kind::Grid, 61, 1)).unwrap_err(), "manyPlates");
    }

    #[test]
    fn a_plate_without_a_crossing_is_loose() {
        // two towers side by side: the plate across Y in the gap row crosses nothing … here: B lies only in one tower
        let mut m = cuboid([0.0, 0.0, 0.0, 20.0, 20.0, 20.0]);
        let n = cuboid([40.0, 0.0, 0.0, 60.0, 20.0, 20.0]);
        let off = m.x.len() as u32;
        m.x.extend(n.x);
        m.y.extend(n.y);
        m.z.extend(n.z);
        m.tris.extend(n.tris.iter().map(|t| t + off));
        // one plate across X at x = 30 cuts nothing; plates across Y go through both towers
        let r = weave(&m, &view(&m), &opts(Kind::Grid, 1, 1)).unwrap();
        assert_eq!(r.slots, 0);
        assert_eq!(r.loose, 1);
        // B1 is cut in two pieces
        let names: Vec<&str> = r.layers.sheets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["B1a", "B1b"]);
    }
}
