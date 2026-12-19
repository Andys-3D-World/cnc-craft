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

use crate::meshlayers::{arrange, clearance, label_spot, number_lines, Layers, Opts, Sheet};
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
    /// Gitter: Drehung um die Hochachse (Grad)
    pub grid_turn: f64,
    /// Fächer: Loch für eine Stange durch die Mitte der Ringe (Durchmesser mm, 0 = keins)
    pub rod: f64,
    /// Anteil jeder Kreuzung, der aus der A-Scheibe geschnitten wird (0,2 … 0,8; 0,5 = bis zur Mitte)
    pub ratio: f64,
    /// Einführschräge am Schlitzeingang
    pub flare: bool,
    /// Dogbone-Ecken für einen Fräser mit diesem Durchmesser (mm, 0 = keine)
    pub bone_dia: f64,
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
    /// Name wie auf dem Bett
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
    /// Stücke, die an keinem Schlitz hängen (z. B. ein abgetrenntes Ohr)
    pub loose_parts: Vec<String>,
    /// Kreuzungen, bei denen neben dem Schlitz weniger als die Materialdicke stehen bleibt
    pub weak: usize,
    /// schmalster Steg zwischen zwei Schlitzen (mm)
    pub finger: Option<f64>,
    /// Reihenfolge beim Zusammenbau (Nummern in `parts`)
    pub order: Vec<usize>,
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
    /// geschlossene Enden der Schlitze (zum Prüfen, ob jedes Stück hängt)
    ends: Vec<[f64; 2]>,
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

/// Form eines Schlitzes: geschlossenes Ende `closed`, Rand des Materials `edge`, Ende hinter dem Rand `far`
/// (alles als t entlang der Geraden p + t·d), halbe Breite hw. Dazu Einführschräge und Dogbone-Ecken.
struct SlotShape {
    hw: f64,
    /// Einführschräge: so viel breiter je Seite am Rand, und so lang
    flare: f64,
    flare_len: f64,
    /// Fräser-Radius für die Dogbone-Ecken am geschlossenen Ende (0 = keine)
    bone: f64,
}

fn circle(c: [f64; 2], r: f64) -> Poly {
    vec![(0..40)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / 40.0;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()]
}

/// Flächen, die abgezogen werden (Schlitz, dazu die Kreise der Dogbone-Ecken)
fn slot_cuts(p: [f64; 2], d: [f64; 2], closed: f64, edge: f64, far: f64, sh: &SlotShape) -> Vec<Poly> {
    let at = |t: f64, s: f64| [p[0] + d[0] * t - d[1] * s, p[1] + d[1] * t + d[0] * s];
    let sg = if far >= closed { 1.0 } else { -1.0 };
    let hw = sh.hw;
    let ring = if sh.flare > 0.0 {
        let fl = sh.flare_len.min((edge - closed).abs() / 2.0);
        let f = sh.flare;
        vec![at(closed, -hw), at(edge - sg * fl, -hw), at(edge, -hw - f), at(far, -hw - f), at(far, hw + f), at(edge, hw + f), at(edge - sg * fl, hw), at(closed, hw)]
    } else {
        vec![at(closed, -hw), at(far, -hw), at(far, hw), at(closed, hw)]
    };
    let mut out = vec![vec![ring]];
    if sh.bone > 0.0 {
        // Fräser-Kreis im Schlitz, schräg in die Ecke geschoben, bis sein Rand die Ecke erreicht: so wird die Ecke
        // ganz frei und das andere Teil steckt bis zum Ende
        let k = sh.bone / std::f64::consts::SQRT_2;
        for s in [-1.0, 1.0] {
            out.push(circle(at(closed + sg * k, s * (hw - k)), sh.bone * 1.02));
        }
    }
    out
}

/// Schlitz bis über den Rand hinaus: Rand des Materials und Ende hinter dem Rand – so weit, dass er sicher offen ist,
/// aber nicht in das nächste Stück Material
fn reach(runs: &[(f64, f64)], mid: f64, up: bool, w: f64) -> (f64, f64) {
    let room = 2.0 * w + 2.0;
    let Some(k) = runs.iter().position(|r| r.0 <= mid && mid <= r.1) else { return (mid, mid) };
    if up {
        let next = runs.get(k + 1).map_or(f64::INFINITY, |r| (r.0 - runs[k].1) / 2.0);
        (runs[k].1, runs[k].1 + room.min(next))
    } else {
        let prev = if k > 0 { (runs[k].0 - runs[k - 1].1) / 2.0 } else { f64::INFINITY };
        (runs[k].0, runs[k].0 - room.min(prev))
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

/// Kreuzung zweier Platten: Gerade in A und in B, Stücke im Material
struct Cross {
    a: usize,
    b: usize,
    pa: [f64; 2],
    da: [f64; 2],
    pb: [f64; 2],
    db: [f64; 2],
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
    let play = o.play.max(0.0);
    let w = o.thickness + play;
    let hw = w / 2.0;
    let sh = SlotShape {
        hw,
        flare: if o.flare { (o.thickness * 0.15).clamp(0.2, 0.6) } else { 0.0 },
        flare_len: o.thickness * 0.6,
        bone: if o.bone_dia > 0.0 { o.bone_dia / 2.0 } else { 0.0 },
    };
    // Anteil der Kreuzung, den die A-Scheibe ausgeschnitten bekommt
    let ratio = if o.ratio.is_finite() { o.ratio.clamp(0.2, 0.8) } else { 0.5 };
    let mut out = Weave::default();
    let mut open = 0;
    let mut plates: Vec<Plate> = vec![];
    let mut crosses: Vec<Cross> = vec![];
    let up = [0.0, 0.0, 1.0];
    // kleinste Stege zwischen zwei Schlitzen (mm)
    let mut finger = f64::INFINITY;
    let na;
    match o.kind {
        Kind::Grid => {
            let f = o.grid_turn.to_radians();
            let (ex, ey) = ([f.cos(), f.sin()], [-f.sin(), f.cos()]);
            let along = |e: [f64; 2]| pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                let s = p[0] * e[0] + p[1] * e[1];
                (a.min(s), b.max(s))
            });
            let (rx, ry) = (along(ex), along(ey));
            let xs = spread(rx.0, rx.1, o.count_a);
            let ys = spread(ry.0, ry.1, o.count_b);
            for (i, s) in xs.iter().enumerate() {
                let plane = Plane { c: [ex[0] * s, ex[1] * s, 0.0], a: [ey[0], ey[1], 0.0], b: up, n: [ex[0], ex[1], 0.0] };
                plates.push(Plate { name: format!("A{}", i + 1), plane, area: vec![], cuts: vec![], cells: strips(&ys, true), ends: vec![] });
            }
            for (j, s) in ys.iter().enumerate() {
                let plane = Plane { c: [ey[0] * s, ey[1] * s, 0.0], a: [ex[0], ex[1], 0.0], b: up, n: [-ey[0], -ey[1], 0.0] };
                plates.push(Plate { name: format!("B{}", j + 1), plane, area: vec![], cuts: vec![], cells: strips(&xs, true), ends: vec![] });
            }
            for p in plates.iter_mut() {
                let (a, op) = section(m, &pts, &p.plane);
                p.area = a;
                open += op;
            }
            na = xs.len();
            for i in 0..na {
                for j in 0..ys.len() {
                    // senkrechte Gerade: in A bei u = y_j, in B bei u = x_i; t = Höhe
                    crosses.push(Cross { a: i, b: na + j, pa: [ys[j], 0.0], da: [0.0, 1.0], pb: [xs[i], 0.0], db: [0.0, 1.0] });
                }
            }
            // Stege: Abstand der Nachbarn minus Schlitz
            if ys.len() > 1 {
                finger = finger.min(ys[1] - ys[0] - w);
            }
            if xs.len() > 1 {
                finger = finger.min(xs[1] - xs[0] - w);
            }
        }
        Kind::Radial => {
            let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
            let rod = o.rod.max(0.0);
            let r0 = axis_gap(o.count_a, o.thickness, play).max(if rod > 0.0 { rod / 2.0 + play + 0.5 } else { 0.0 });
            let big = (hi[0] - lo[0]).hypot(hi[1] - lo[1]) + (hi[2] - lo[2]) + 100.0;
            let dirs: Vec<[f64; 2]> = (0..o.count_a)
                .map(|i| {
                    let t = o.turn.to_radians() + std::f64::consts::TAU * i as f64 / o.count_a as f64;
                    [t.cos(), t.sin()]
                })
                .collect();
            let zs = spread(lo[2], hi[2], o.count_b);
            for (i, d) in dirs.iter().enumerate() {
                let plane = Plane { c: [cx, cy, 0.0], a: [d[0], d[1], 0.0], b: up, n: [d[1], -d[0], 0.0] };
                let (a, op) = section(m, &pts, &plane);
                open += op;
                // nur die Hälfte in Blickrichtung, ab dem Abstand zur Achse
                let half: Multi = vec![vec![vec![[r0, lo[2] - big], [big, lo[2] - big], [big, hi[2] + big], [r0, hi[2] + big]]]];
                let area = if a.is_empty() { a } else { polyclip::run(Op::Intersection, &[a, half]).map_err(|_| "clip".to_string())? };
                plates.push(Plate { name: format!("A{}", i + 1), plane, area, cuts: vec![], cells: strips(&zs, false), ends: vec![] });
            }
            for (j, z) in zs.iter().enumerate() {
                let plane = Plane { c: [cx, cy, *z], a: [1.0, 0.0, 0.0], b: [0.0, 1.0, 0.0], n: up };
                let (a, op) = section(m, &pts, &plane);
                open += op;
                // Loch für eine Stange durch die Mitte
                let cuts = if rod > 0.0 && !a.is_empty() { vec![circle([0.0, 0.0], rod / 2.0 + play / 2.0)] } else { vec![] };
                plates.push(Plate { name: format!("B{}", j + 1), plane, area: a, cuts, cells: sectors(&dirs), ends: vec![] });
            }
            na = dirs.len();
            for (i, d) in dirs.iter().enumerate() {
                for (j, z) in zs.iter().enumerate() {
                    // Strahl von der Achse nach außen: in A waagerecht auf Höhe z, im Ring in Richtung d; t = Abstand
                    crosses.push(Cross { a: i, b: na + j, pa: [0.0, *z], da: [1.0, 0.0], pb: [0.0, 0.0], db: *d });
                }
            }
            if zs.len() > 1 {
                finger = finger.min(zs[1] - zs[0] - w);
            }
        }
    }
    for c in &crosses {
        let ra = line_runs(&plates[c.a].area, c.pa, c.da);
        let rb = line_runs(&plates[c.b].area, c.pb, c.db);
        for (t0, t1) in common(&ra, &rb) {
            let len = t1 - t0;
            if len < MIN_CROSS {
                continue;
            }
            // Gitter: A von oben, B von unten. Fächer: Scheibe (A) von innen, Ring (B) von außen
            let (a_up, cut_a) = match o.kind {
                Kind::Grid => (true, len * ratio),
                Kind::Radial => (false, len * ratio),
            };
            let mid = if a_up { t1 - cut_a } else { t0 + cut_a };
            let (ea, fa) = reach(&ra, mid, a_up, w);
            let (eb, fb) = reach(&rb, mid, !a_up, w);
            plates[c.a].cuts.extend(slot_cuts(c.pa, c.da, mid, ea, fa, &sh));
            plates[c.b].cuts.extend(slot_cuts(c.pb, c.db, mid, eb, fb, &sh));
            let at = |p: [f64; 2], d: [f64; 2]| [p[0] + d[0] * mid, p[1] + d[1] * mid];
            plates[c.a].ends.push(at(c.pa, c.da));
            plates[c.b].ends.push(at(c.pb, c.db));
            // was neben dem Schlitz stehen bleibt: dünner als das Material bricht leicht
            if len.min(cut_a).min(len - cut_a) < o.thickness {
                out.weak += 1;
            }
            if o.kind == Kind::Radial && na > 1 {
                // Stege des Rings zwischen zwei Schlitzen, an ihrem inneren Ende gemessen
                let step = std::f64::consts::TAU / na as f64;
                finger = finger.min(2.0 * mid * (step / 2.0).min(std::f64::consts::FRAC_PI_2).sin() - w);
            }
            out.slots += 1;
        }
    }
    out.finger = if finger.is_finite() && out.slots > 0 { Some(finger.max(0.0)) } else { None };
    let mut sheets: Vec<Sheet> = vec![];
    let mut fam_b: Vec<usize> = vec![];
    let mut fam_a: Vec<usize> = vec![];
    for (pi, p) in plates.into_iter().enumerate() {
        if p.area.is_empty() {
            continue;
        }
        if p.ends.is_empty() {
            out.loose += 1;
        }
        let area = if p.cuts.is_empty() {
            p.area
        } else {
            let mut list: Vec<Multi> = vec![p.area];
            list.extend(p.cuts.iter().map(|c| vec![c.clone()]));
            polyclip::run(Op::Difference, &list).map_err(|_| "clip".to_string())?
        };
        let mut pieces: Vec<Poly> = area.into_iter().filter(|q| q.first().is_some_and(|r| r.len() >= 3 && ring_area(r).abs() >= 1.0)).collect();
        // größtes Stück zuerst; mehrere Stücke einer Scheibe heißen A3a, A3b …
        pieces.sort_by(|a, b| ring_area(&b[0]).abs().total_cmp(&ring_area(&a[0]).abs()));
        let many = pieces.len() > 1;
        for (q, piece) in pieces.into_iter().enumerate() {
            let name = if many { format!("{}{}", p.name, (b'a' + (q % 26) as u8) as char) } else { p.name.clone() };
            let pl = &p.plane;
            let o3 = [0, 1, 2].map(|i| pl.c[i] - pl.n[i] * o.thickness / 2.0);
            let mut it = piece.clone().into_iter();
            let outer = it.next().unwrap_or_default();
            let mut s = Sheet { no: sheets.len() + 1, name: name.clone(), outers: vec![outer], holes: it.collect(), ..Default::default() };
            // hängt dieses Stück an einem Schlitz? (das geschlossene Ende liegt auf seinem Rand)
            if !p.ends.is_empty() && !p.ends.iter().any(|e| clearance(*e, &s).abs() < hw * 0.5) {
                out.loose_parts.push(name.clone());
            }
            if pi < na { &mut fam_a } else { &mut fam_b }.push(out.parts.len());
            out.parts.push(Part3 { name: name.clone(), rings: piece, at: Place { o: o3, u: pl.a, v: pl.b, n: pl.n }, cells: p.cells.clone() });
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
    // Zusammenbau: erst die B-Teile (Gitter: Schlitze nach oben aufstellen; Fächer: Ringe), dann die A-Teile
    out.order = fam_b.into_iter().chain(fam_a).collect();
    out.layers = Layers { sheets, open, ..Default::default() };
    let lay = Opts { thickness: o.thickness, scale: o.scale, bed_w: o.bed_w, gap: o.gap, margin: o.margin, numbers: o.numbers, outline: false, pins: false, pin_dia: 0.0, wall: 0.0, solid_ends: false, space: 0.0, bed_h: 0.0, split: false, hide_pins: false };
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
        WOpts { kind, thickness: 3.0, scale: 1.0, play: 0.0, count_a: a, count_b: b, turn: 0.0, grid_turn: 0.0, rod: 0.0, ratio: 0.5, flare: false, bone_dia: 0.0, numbers: false, bed_w: 600.0, gap: 4.0, margin: 10.0 }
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
        assert_eq!(reach(&r, 2.0, true, 3.0), (4.0, 5.0));
        assert_eq!(reach(&r, 8.0, true, 3.0), (10.0, 18.0));
        assert_eq!(reach(&r, 8.0, false, 3.0), (6.0, 5.0));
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

    fn join(mut m: Welded, n: Welded) -> Welded {
        let off = m.x.len() as u32;
        m.x.extend(n.x);
        m.y.extend(n.y);
        m.z.extend(n.z);
        m.tris.extend(n.tris.iter().map(|t| t + off));
        m
    }

    fn part<'a>(r: &'a Weave, name: &str) -> &'a Part3 {
        r.parts.iter().find(|p| p.name == name).unwrap()
    }

    #[test]
    fn slot_depth_flare_and_dogbones() {
        let m = cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]);
        let vc = view(&m);
        let inside = |r: &Weave, n: &str, u: f64, v: f64| point_in_poly(u, v, &part(r, n).rings[0]);
        // depth 30 %: A is cut from 21 to 30, B from 0 to 21
        let r = weave(&m, &vc, &WOpts { ratio: 0.3, ..opts(Kind::Grid, 1, 1) }).unwrap();
        assert!(inside(&r, "A1", 20.0, 20.0) && !inside(&r, "A1", 20.0, 22.0));
        assert!(!inside(&r, "B1", 30.0, 20.0) && inside(&r, "B1", 30.0, 22.0));
        // flare: the mouth is wider than the slot, deeper in it is not
        let r = weave(&m, &vc, &WOpts { flare: true, ..opts(Kind::Grid, 1, 1) }).unwrap();
        assert!(!inside(&r, "A1", 21.6, 29.95) && inside(&r, "A1", 21.6, 25.0));
        // dogbones: the corner at the closed end is cut round past the slot side
        let plain = weave(&m, &vc, &opts(Kind::Grid, 1, 1)).unwrap();
        let bone = weave(&m, &vc, &WOpts { bone_dia: 3.0, ..opts(Kind::Grid, 1, 1) }).unwrap();
        let area = |r: &Weave, n: &str| ring_area(&part(r, n).rings[0]).abs();
        assert!(area(&bone, "A1") < area(&plain, "A1") - 0.5);
        assert_eq!(part(&bone, "A1").rings.len(), 1, "the dogbones open into the slot, no loose holes");
        // in the wall just above the corner (21.5, 15): material without dogbone, cut with it
        assert!(inside(&plain, "A1", 21.8, 16.0) && !inside(&bone, "A1", 21.8, 16.0));
    }

    #[test]
    fn turned_grid_and_rod_hole() {
        let m = cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]);
        let vc = view(&m);
        let r = weave(&m, &vc, &WOpts { grid_turn: 90.0, ..opts(Kind::Grid, 1, 1) }).unwrap();
        // turned by 90°: the A plates now stand across Y
        assert!(part(&r, "A1").at.n[1].abs() > 0.99);
        assert_eq!(r.slots, 1);
        let b = ball(40.0, 24, 48);
        let r = weave(&b, &view(&b), &WOpts { rod: 10.0, ..opts(Kind::Radial, 8, 3) }).unwrap();
        let ring = part(&r, "B2");
        assert_eq!(ring.rings.len(), 2, "ring with a hole");
        assert!(!point_in_poly(0.0, 0.0, &ring.rings[0]) || point_in_poly(0.0, 0.0, &ring.rings[1]));
        for p in r.parts.iter().filter(|p| p.name.starts_with('A')) {
            let umin = p.rings[0].iter().fold(f64::INFINITY, |a, q| a.min(q[0]));
            assert!(umin >= 5.0, "{umin}");
        }
    }

    #[test]
    fn checks_find_lone_pieces_weak_crossings_and_thin_fingers() {
        // a block and a small box floating above it, inside plate A1 only
        let m = join(cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]), cuboid([15.0, 0.0, 50.0, 25.0, 10.0, 60.0]));
        let r = weave(&m, &view(&m), &opts(Kind::Grid, 2, 1)).unwrap();
        assert_eq!(r.loose_parts, vec!["A1b".to_string()]);
        // a flat plate 4 mm high: 2 mm stay beside each slot – weaker than 3 mm material
        let m = cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 4.0]);
        let r = weave(&m, &view(&m), &opts(Kind::Grid, 1, 1)).unwrap();
        assert_eq!(r.weak, 1);
        // 12 slices across 60 mm: 60/13 − 3 ≈ 1.6 mm between two slots
        let m = cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]);
        let r = weave(&m, &view(&m), &opts(Kind::Grid, 12, 1)).unwrap();
        let f = r.finger.unwrap();
        assert!((f - (60.0 / 13.0 - 3.0)).abs() < 1e-9, "{f}");
        assert!(r.loose_parts.is_empty() && r.weak == 0);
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
