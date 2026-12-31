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

use crate::flatkit::sure;
use crate::meshlayers::{arrange, clearance, label_spot, number_lines, Layers, Opts, Sheet};
use crate::polyclip::{Multi, Op, Poly};
use crate::polyoffset::{offset_polygon, point_in_poly};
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
    /// Rippen quer zu einer Kurve durch das Modell, ein oder mehrere Rückgrate halten sie
    Curve,
    /// Wandbild: Scheiben stehen hochkant auf einer Rückwand, Zähne unten stecken in Schlitzen der Rückwand
    Plaque,
    /// Band-Gitter: Ringe (nur ein Band am Rand) quer zu X, quer zu Y und waagerecht, überblattet wo sie sich kreuzen
    Bands,
    /// Faltnetz: Bastelbogen mit Klebelaschen (Rechnung in meshfold.rs)
    Fold,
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
    /// Rippen: die Kurve liegt flach (waagerechte Ebene, z. B. Schlange) statt aufrecht (seitliche Ebene, z. B. Tier)
    pub flat: bool,
    /// Wandbild: Rand der Rückwand um das Modell (mm)
    pub border: f64,
    /// Rippen: so viele Äste (z. B. Beine) bekommen eigene Rippen (0 = nur die Hauptkurve)
    pub branches: usize,
    /// Rippen: selbst gezeichnete Kurve in der Ebene der Kurve (mm ohne Maßstab, um die Mitte des Modells); mit
    /// mindestens zwei Punkten ersetzt sie die gerechnete Mittellinie (dann ohne Äste)
    pub hand: Vec<[f64; 2]>,
    /// Wandbild: Schlüssellöcher zum Aufhängen für Schraubenköpfe mit diesem Durchmesser (mm, 0 = keine)
    pub hang: f64,
    /// Band-Gitter: waagerechte Ringe (C) und Breite der Bänder (mm)
    pub count_c: usize,
    pub band: f64,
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
    /// Blöcke, die in sich zusammenstecken, aber nicht am größten Block hängen (je Block die Namen der Teile). Teile,
    /// die schon bei `loose` oder `loose_parts` zählen, stehen hier nicht
    pub apart: Vec<Vec<String>>,
    /// Kreuzungen, bei denen neben dem Schlitz weniger als die Materialdicke stehen bleibt
    pub weak: usize,
    /// schmalster Steg zwischen zwei Schlitzen (mm)
    pub finger: Option<f64>,
    /// Reihenfolge beim Zusammenbau (Nummern in `parts`)
    pub order: Vec<usize>,
    /// Rippen: Nachbarn, die sich im Modell treffen (Kurve zu eng für so viele Rippen)
    pub clash: usize,
    /// Rippen: die Kurve (Lage im Modell, für die 3D-Vorschau) und dieselbe in der Ebene der Kurve (mm ohne Maßstab,
    /// wie `WOpts::hand`, für die Zeichenfläche)
    pub curve: Vec<V3>,
    pub curve2: Vec<[f64; 2]>,
    /// Faltnetz: so viele Flächen nach dem Vereinfachen
    pub faces: usize,
    /// Wandbild: so viele Aufhängelöcher
    pub hangs: usize,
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
    /// geschlossene Enden der Schlitze (zum Prüfen, ob jedes Stück hängt) mit der Nummer der Steckstelle: dieselbe
    /// Nummer hat das Ende im Gegenstück
    ends: Vec<([f64; 2], usize)>,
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
    let area = if outers.len() > 1 { sure(Op::Union, &outers.iter().map(|p| vec![p.clone()]).collect::<Vec<Multi>>()).unwrap_or(outers) } else { outers };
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

fn cross3(p: V3, q: V3) -> V3 {
    [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]]
}

/// Kurve durch die Mitte der Fläche (Ebenen-Koordinaten), von einem Ende des größten Stücks zum anderen:
/// Raster mit dem Abstand jeder Zelle zum Rand, die zwei am weitesten (entlang des Materials) entfernten Zellen
/// sind die Enden, der Weg dazwischen bleibt möglichst weit vom Rand (Mittellinie). Danach geglättet, die
/// Ecken-Stücke an den Enden abgeschnitten und gerade bis zum Rand verlängert.
///
/// Dazu bis zu `branches` Äste (z. B. Beine): je ein Weg von der Hauptkurve zu der Stelle, die
/// am weitesten vom schon gefundenen Gerüst entfernt ist – aber nur, wenn sie deutlich aus dem Körper heraus ragt.
/// Antwort: Hauptkurve zuerst, dann die Äste (vom Ansatz zur Spitze), je mit dem Abstand zum Rand am Ansatz
pub fn centre_tree(area: &Multi, branches: usize) -> Vec<(Vec<[f64; 2]>, f64)> {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in area.iter().flatten().flatten() {
        lo = [lo[0].min(q[0]), lo[1].min(q[1])];
        hi = [hi[0].max(q[0]), hi[1].max(q[1])];
    }
    if !(hi[0] > lo[0] && hi[1] > lo[1]) {
        return vec![];
    }
    let cell = (hi[0] - lo[0]).max(hi[1] - lo[1]) / 160.0;
    let (nx, ny) = (((hi[0] - lo[0]) / cell).ceil() as usize + 2, ((hi[1] - lo[1]) / cell).ceil() as usize + 2);
    let at = |i: usize, j: usize| [lo[0] + (i as f64 - 0.5) * cell, lo[1] + (j as f64 - 0.5) * cell];
    // innen: Spalte für Spalte über die senkrechten Stücke
    let mut inside = vec![false; nx * ny];
    for i in 0..nx {
        let u = at(i, 0)[0];
        for (t0, t1) in line_runs(area, [u, 0.0], [0.0, 1.0]) {
            for j in 0..ny {
                let v = at(0, j)[1];
                if v >= t0 && v <= t1 {
                    inside[j * nx + i] = true;
                }
            }
        }
    }
    // Abstand zum Rand (Zellen, zwei Durchgänge mit 1 und √2)
    let big = f64::INFINITY;
    let mut d: Vec<f64> = inside.iter().map(|b| if *b { big } else { 0.0 }).collect();
    let r2 = std::f64::consts::SQRT_2;
    for j in 0..ny {
        for i in 0..nx {
            let k = j * nx + i;
            if d[k] == 0.0 {
                continue;
            }
            let mut m = d[k];
            if i > 0 {
                m = m.min(d[k - 1] + 1.0);
            }
            if j > 0 {
                m = m.min(d[k - nx] + 1.0);
                if i > 0 {
                    m = m.min(d[k - nx - 1] + r2);
                }
                if i + 1 < nx {
                    m = m.min(d[k - nx + 1] + r2);
                }
            }
            d[k] = m;
        }
    }
    for j in (0..ny).rev() {
        for i in (0..nx).rev() {
            let k = j * nx + i;
            if d[k] == 0.0 {
                continue;
            }
            let mut m = d[k];
            if i + 1 < nx {
                m = m.min(d[k + 1] + 1.0);
            }
            if j + 1 < ny {
                m = m.min(d[k + nx] + 1.0);
                if i + 1 < nx {
                    m = m.min(d[k + nx + 1] + r2);
                }
                if i > 0 {
                    m = m.min(d[k + nx - 1] + r2);
                }
            }
            d[k] = m;
        }
    }
    let Some(seed) = (0..d.len()).filter(|k| inside[*k]).max_by(|a, b| d[*a].total_cmp(&d[*b])) else { return vec![] };
    // kürzeste Wege im Material (von einer oder mehreren Zellen aus); mit Gewicht: nahe am Rand wird es teuer
    // Gewicht: 0 = Weglänge, 1 = nahe am Rand teuer (Mittellinie), 2 = wie 1, aber dicker als `cap` zählt nicht
    // mehr (die Linie läuft gerade an dicken Stellen vorbei, z. B. am Ansatz eines Beins)
    let walk_from = |from: &[usize], how: u8, cap: f64| -> (Vec<f64>, Vec<usize>) {
        let mut cost = vec![f64::INFINITY; d.len()];
        let mut prev = vec![usize::MAX; d.len()];
        let mut heap = std::collections::BinaryHeap::new();
        for &f in from {
            cost[f] = 0.0;
            heap.push((std::cmp::Reverse(0u64), f));
        }
        while let Some((std::cmp::Reverse(c), k)) = heap.pop() {
            let c = f64::from_bits(c);
            if c > cost[k] {
                continue;
            }
            let (i, j) = ((k % nx) as isize, (k / nx) as isize);
            for (di, dj) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let (a, b) = (i + di, j + dj);
                if a < 0 || b < 0 || a >= nx as isize || b >= ny as isize {
                    continue;
                }
                let q = b as usize * nx + a as usize;
                if !inside[q] {
                    continue;
                }
                let step = if di != 0 && dj != 0 { r2 } else { 1.0 };
                let nc = c + match how {
                    1 => step / (d[q] * d[q]),
                    2 => step / (d[q].min(cap) * d[q].min(cap)),
                    _ => step,
                };
                if nc < cost[q] {
                    cost[q] = nc;
                    prev[q] = k;
                    heap.push((std::cmp::Reverse(nc.to_bits()), q));
                }
            }
        }
        (cost, prev)
    };
    let walk = |from: usize, how: u8| walk_from(&[from], how, 0.0);
    let far = |cost: &[f64]| (0..cost.len()).filter(|k| cost[*k].is_finite()).max_by(|a, b| cost[*a].total_cmp(&cost[*b])).unwrap_or(seed);
    let a = far(&walk(seed, 0).0);
    let b = far(&walk(a, 0).0);
    // Mittellinien-Weg von a nach b (Zellen, b zuerst)
    let route = |prev: &[usize], a: usize, b: usize| -> Vec<usize> {
        let mut path: Vec<usize> = vec![b];
        while let Some(&k) = path.last() {
            if k == a || prev[k] == usize::MAX {
                break;
            }
            path.push(prev[k]);
        }
        path
    };
    // Äste am Gerüst: je der Weg zur Stelle, die am weitesten weg ist; nur wenn sie deutlich herausragt (mindestens
    // um den Halbmesser am Ansatz) und nicht winzig gegen den Hauptweg ist. Antwort: (Ansatz … Spitze, Ansatz-Zelle)
    let limbs = |path: &[usize], count: usize| -> Vec<(Vec<usize>, usize)> {
        let mut tree = path.to_vec();
        let mut out = vec![];
        for _ in 0..count {
            let (cost, _) = walk_from(&tree, 0, 0.0);
            let tip = far(&cost);
            if !cost[tip].is_finite() || cost[tip] <= 0.0 {
                break;
            }
            let (_, prev) = walk_from(&tree, 1, 0.0);
            let mut chain = route(&prev, usize::MAX, tip);
            let joint = chain[chain.len() - 1];
            if cost[tip] < 2.0 * d[joint] || cost[tip] < 0.1 * path.len() as f64 {
                break;
            }
            tree.extend(chain.iter().copied());
            chain.reverse();
            out.push((chain, joint));
        }
        out
    };
    let mut path = route(&walk(a, 1).1, a, b);
    if branches > 0 {
        // Hauptkurve = die Verbindung zweier Spitzen, die am längsten durch dickes Material läuft (der Körper, nicht
        // z. B. von Bein zu Bein)
        let mut tips = vec![a, b];
        tips.extend(limbs(&path, branches + 2).into_iter().filter_map(|(c, _)| c.last().copied()));
        let top = d.iter().cloned().fold(0.0, f64::max);
        let score = |p: &[usize]| (p.iter().filter(|k| d[**k] >= 0.7 * top).count(), p.len());
        let (mut ends, mut best) = ((a, b), score(&path));
        for i in 0..tips.len() {
            let prev = walk(tips[i], 1).1;
            for &t in &tips[i + 1..] {
                let sc = score(&route(&prev, tips[i], t));
                if sc > best {
                    (ends, best) = ((tips[i], t), sc);
                }
            }
        }
        // gerade durch den Körper: dicker als üblich zählt nicht mehr
        let p = route(&walk(ends.0, 1).1, ends.0, ends.1);
        let mut v: Vec<f64> = p.iter().map(|k| d[*k]).collect();
        v.sort_by(f64::total_cmp);
        let cap = v[v.len() / 2].max(1.0);
        path = route(&walk_from(&[ends.0], 2, cap).1, ends.0, ends.1);
    }
    // Weg aus Zellen → glatte Linie; `both`: auch den Anfang kürzen und verlängern (sonst bleibt er am Ansatz)
    let finish = |path: &[usize], both: bool| -> Vec<[f64; 2]> {
        let mut pts: Vec<[f64; 2]> = path.iter().map(|k| at(k % nx, k / nx)).collect();
        let dist: Vec<f64> = path.iter().map(|k| d[*k] * cell).collect();
        if pts.len() < 3 {
            return pts;
        }
        // Enden: das Stück, bevor der Weg die Mitte erreicht (zur Ecke hin), weg
        let n = pts.len();
        // mit Ästen: übliche Dicke (Mittelwert der Mitte), sonst zählt die dicke Stelle am Ansatz eines Beins
        let typical = {
            let mut v = dist.clone();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        let cut = |range: Vec<usize>| -> usize {
            let top = if branches > 0 { typical } else { range.iter().take(n / 4 + 1).map(|k| dist[*k]).fold(0.0, f64::max) };
            let mut walked = 0.0;
            let mut last = range[0];
            for &k in &range {
                walked += (pts[k][0] - pts[last][0]).hypot(pts[k][1] - pts[last][1]);
                last = k;
                if dist[k] >= 0.9 * top || walked >= top * 1.5 {
                    return k;
                }
            }
            range[0]
        };
        let s0 = if both { cut((0..n).collect()) } else { 0 };
        let s1 = cut((0..n).rev().collect());
        if s1 > s0 + 2 {
            pts = pts[s0..=s1].to_vec();
        }
        // glätten (Treppen des Rasters)
        for _ in 0..6 {
            let q = pts.clone();
            for i in 1..q.len() - 1 {
                let (l, h) = (i.saturating_sub(3), (i + 3).min(q.len() - 1));
                let m = (h - l + 1) as f64;
                pts[i] = [q[l..=h].iter().map(|p| p[0]).sum::<f64>() / m, q[l..=h].iter().map(|p| p[1]).sum::<f64>() / m];
            }
        }
        // jeden Punkt quer zur Kurve in die Mitte des Materials schieben (Raster-Treppen und schräge Enden weg);
        // je Durchgang nur ein kleines Stück, sonst springt die Kurve an dicken Stellen hin und her
        for _ in 0..3 {
            let q = pts.clone();
            for i in 0..q.len() {
                let (a, b) = (q[i.saturating_sub(2)], q[(i + 2).min(q.len() - 1)]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = dx.hypot(dy);
                if l < 1e-9 {
                    continue;
                }
                let nrm = [-dy / l, dx / l];
                if let Some(r) = line_runs(area, q[i], nrm).into_iter().find(|r| r.0 <= 1e-9 && r.1 >= -1e-9) {
                    // mit Ästen: wo das Material quer viel weiter reicht als bis zum nächsten Rand (Ansatz eines Beins),
                    // nicht zur Mitte schieben – die liegt dann im Bein
                    if branches > 0 {
                        let ci = ((q[i][0] - lo[0]) / cell + 0.5).round().clamp(0.0, (nx - 1) as f64) as usize;
                        let cj = ((q[i][1] - lo[1]) / cell + 0.5).round().clamp(0.0, (ny - 1) as f64) as usize;
                        if (r.1 - r.0) / 2.0 > 1.5 * d[cj * nx + ci] * cell + cell {
                            continue;
                        }
                    }
                    let m = ((r.0 + r.1) / 2.0).clamp(-1.5 * cell, 1.5 * cell);
                    pts[i] = [q[i][0] + nrm[0] * m, q[i][1] + nrm[1] * m];
                }
            }
            let q = pts.clone();
            for i in 1..q.len() - 1 {
                pts[i] = [(q[i - 1][0] + 2.0 * q[i][0] + q[i + 1][0]) / 4.0, (q[i - 1][1] + 2.0 * q[i][1] + q[i + 1][1]) / 4.0];
            }
        }
        // gerade bis zum Rand verlängern
        let grow = |p: [f64; 2], q: [f64; 2]| -> Option<[f64; 2]> {
            let (dx, dy) = (p[0] - q[0], p[1] - q[1]);
            let l = dx.hypot(dy);
            if l < 1e-9 {
                return None;
            }
            let dir = [dx / l, dy / l];
            let run = line_runs(area, p, dir).into_iter().find(|r| r.0 <= 1e-6 && r.1 > 1e-6)?;
            Some([p[0] + dir[0] * run.1, p[1] + dir[1] * run.1])
        };
        let k = pts.len();
        let back = (k / 10).max(1);
        if both {
            if let Some(e) = grow(pts[0], pts[back.min(k - 1)]) {
                pts.insert(0, e);
            }
        }
        let k = pts.len();
        if let Some(e) = grow(pts[k - 1], pts[k - 1 - back.min(k - 1)]) {
            pts.push(e);
        }
        pts
    };
    let mut main = finish(&path, true);
    // läuft die Kurve rückwärts (Ende links), umdrehen: A1 liegt am Anfang der längeren Richtung
    if main.len() >= 2 && main[0][0] > main[main.len() - 1][0] {
        main.reverse();
    }
    let mut out = vec![(main, 0.0)];
    for (chain, joint) in limbs(&path, branches) {
        let line = finish(&chain, false);
        if line.len() >= 2 {
            out.push((line, d[joint] * cell));
        }
    }
    out
}

/// Punkt und Richtung (Länge 1) auf der Linie nach der Länge s
fn along_curve(c: &[[f64; 2]], cum: &[f64], s: f64) -> ([f64; 2], [f64; 2]) {
    let i = cum.iter().position(|l| *l >= s).unwrap_or(cum.len() - 1).max(1);
    let (a, b) = (c[i - 1], c[i]);
    let seg = cum[i] - cum[i - 1];
    let f = if seg > 0.0 { ((s - cum[i - 1]) / seg).clamp(0.0, 1.0) } else { 0.0 };
    let p = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
    // Richtung über ein Stück davor und danach gemittelt (keine Knicke an den Punkten)
    let h = cum[cum.len() - 1] / 40.0;
    let at = |s: f64| {
        let s = s.clamp(0.0, cum[cum.len() - 1]);
        let i = cum.iter().position(|l| *l >= s).unwrap_or(cum.len() - 1).max(1);
        let seg = cum[i] - cum[i - 1];
        let f = if seg > 0.0 { ((s - cum[i - 1]) / seg).clamp(0.0, 1.0) } else { 0.0 };
        [c[i - 1][0] + (c[i][0] - c[i - 1][0]) * f, c[i - 1][1] + (c[i][1] - c[i - 1][1]) * f]
    };
    let (q0, q1) = (at(s - h), at(s + h));
    let (dx, dy) = (q1[0] - q0[0], q1[1] - q0[1]);
    let l = dx.hypot(dy);
    (p, if l > 1e-12 { [dx / l, dy / l] } else { [1.0, 0.0] })
}

/// das Stück der Fläche, in dem (oder am nächsten an dem) der Punkt liegt
fn piece_at(area: Multi, p: [f64; 2]) -> Multi {
    if area.len() <= 1 {
        return area;
    }
    let d = |poly: &Poly| -> f64 {
        if point_in_poly(p[0], p[1], &poly[0]) && !poly[1..].iter().any(|h| point_in_poly(p[0], p[1], h)) {
            return -1.0;
        }
        poly[0].iter().map(|q| (q[0] - p[0]).hypot(q[1] - p[1])).fold(f64::INFINITY, f64::min)
    };
    let best = area.iter().enumerate().min_by(|a, b| d(a.1).total_cmp(&d(b.1))).map(|(i, _)| i).unwrap_or(0);
    vec![area[best].clone()]
}

/// Felder zwischen zwei Reihen von Stellen (quer zu u bei `us`, quer zu v bei `vs`): Rechtecke
fn grid_cells(us: &[f64], vs: &[f64]) -> Vec<Poly> {
    let edges = |at: &[f64]| {
        let mut e = vec![-FAR];
        e.extend_from_slice(at);
        e.push(FAR);
        e
    };
    let (eu, ev) = (edges(us), edges(vs));
    let mut out = vec![];
    for a in eu.windows(2) {
        for b in ev.windows(2) {
            out.push(vec![vec![[a[0], b[0]], [a[1], b[0]], [a[1], b[1]], [a[0], b[1]]]]);
        }
    }
    out
}

/// nur ein Band der Breite bw am Rand der Fläche stehen lassen (innen hohl); zu schmale Stellen bleiben voll
fn band_of(area: Multi, bw: f64) -> Result<Multi, String> {
    if area.is_empty() || bw <= 0.0 {
        return Ok(area);
    }
    let mut inner: Vec<Multi> = vec![];
    let mut grown: Vec<Multi> = vec![];
    for poly in &area {
        for q in offset_polygon(&poly[0], -bw, 0.05) {
            if q.len() >= 3 {
                inner.push(vec![vec![q]]);
            }
        }
        for h in &poly[1..] {
            for q in offset_polygon(h, bw, 0.05) {
                if q.len() >= 3 {
                    grown.push(vec![vec![q]]);
                }
            }
        }
    }
    if inner.is_empty() {
        return Ok(area);
    }
    let inner = sure(Op::Union, &inner).map_err(|_| "clip".to_string())?;
    let inner = if grown.is_empty() {
        inner
    } else {
        let mut list = vec![inner];
        list.extend(grown);
        sure(Op::Difference, &list).map_err(|_| "clip".to_string())?
    };
    if inner.is_empty() {
        return Ok(area);
    }
    sure(Op::Difference, &[area, inner]).map_err(|_| "clip".to_string())
}

/// Band-Gitter anlegen: Ringe quer zu X (A), quer zu Y (B) und waagerecht (C). Antwort: Zahl der A-Ringe und
/// Nummer der ersten C-Platte
#[allow(clippy::too_many_arguments)]
fn band_plates(m: &Welded, pts: &[V3], o: &WOpts, lo: &[f64; 3], hi: &[f64; 3], plates: &mut Vec<Plate>, crosses: &mut Vec<Cross>, open: &mut usize) -> Result<(usize, usize), String> {
    let up = [0.0, 0.0, 1.0];
    let f = o.grid_turn.to_radians();
    let (ex, ey) = ([f.cos(), f.sin()], [-f.sin(), f.cos()]);
    let along = |e: [f64; 2]| pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
        let s = p[0] * e[0] + p[1] * e[1];
        (a.min(s), b.max(s))
    });
    let (rx, ry) = (along(ex), along(ey));
    let xs = spread(rx.0, rx.1, o.count_a);
    let ys = spread(ry.0, ry.1, o.count_b);
    let zs = spread(lo[2], hi[2], o.count_c);
    let bw = if o.band > 0.0 { o.band } else { 8.0 };
    let mut add = |name: String, plane: Plane, cells: Vec<Poly>, plates: &mut Vec<Plate>| -> Result<(), String> {
        let (a, op) = section(m, pts, &plane);
        *open += op;
        let area = band_of(a, bw)?;
        plates.push(Plate { name, plane, area, cuts: vec![], cells, ends: vec![] });
        Ok(())
    };
    for (i, s) in xs.iter().enumerate() {
        let plane = Plane { c: [ex[0] * s, ex[1] * s, 0.0], a: [ey[0], ey[1], 0.0], b: up, n: [ex[0], ex[1], 0.0] };
        add(format!("A{}", i + 1), plane, grid_cells(&ys, &zs), plates)?;
    }
    for (j, s) in ys.iter().enumerate() {
        let plane = Plane { c: [ey[0] * s, ey[1] * s, 0.0], a: [ex[0], ex[1], 0.0], b: up, n: [-ey[0], -ey[1], 0.0] };
        add(format!("B{}", j + 1), plane, grid_cells(&xs, &zs), plates)?;
    }
    let (na, nb) = (xs.len(), ys.len());
    for (k, z) in zs.iter().enumerate() {
        let plane = Plane { c: [0.0, 0.0, *z], a: [ex[0], ex[1], 0.0], b: [ey[0], ey[1], 0.0], n: up };
        add(format!("C{}", k + 1), plane, grid_cells(&xs, &ys), plates)?;
    }
    for i in 0..na {
        for j in 0..nb {
            // senkrecht: in A bei u = y_j, in B bei u = x_i; t = Höhe
            crosses.push(Cross { a: i, b: na + j, pa: [ys[j], 0.0], da: [0.0, 1.0], pb: [xs[i], 0.0], db: [0.0, 1.0] });
        }
    }
    for (k, z) in zs.iter().enumerate() {
        let c = na + nb + k;
        for (i, x) in xs.iter().enumerate() {
            // waagerecht entlang ey: in A auf Höhe z, im Ring C bei x; t = entlang ey
            crosses.push(Cross { a: i, b: c, pa: [0.0, *z], da: [1.0, 0.0], pb: [*x, 0.0], db: [0.0, 1.0] });
        }
        for (j, y) in ys.iter().enumerate() {
            // waagerecht entlang ex: in B auf Höhe z, im Ring C bei y; t = entlang ex
            crosses.push(Cross { a: na + j, b: c, pa: [0.0, *z], da: [1.0, 0.0], pb: [0.0, *y], db: [1.0, 0.0] });
        }
    }
    Ok((na, na + nb))
}

/// Wandbild anlegen: Scheiben quer zu e (A1 …) stehen auf der Rückwand (B1). Wo eine Scheibe unten auf dem Boden des
/// Modells steht, bekommt sie Zähne nach unten, so lang wie das Material dick ist; die Rückwand hat dort Schlitze.
/// Antwort: Zahl der Scheiben (sie stehen vorne in `plates`)
#[allow(clippy::too_many_arguments)]
fn plaque_plates(m: &Welded, pts: &[V3], o: &WOpts, lo: &[f64; 3], hi: &[f64; 3], plates: &mut Vec<Plate>, out: &mut Weave, open: &mut usize) -> Result<usize, String> {
    let up = [0.0, 0.0, 1.0];
    let t = o.thickness;
    let play = o.play.max(0.0);
    let f = o.turn.to_radians();
    let (ex, ey) = ([f.cos(), f.sin()], [-f.sin(), f.cos()]);
    let along = |e: [f64; 2]| pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
        let s = p[0] * e[0] + p[1] * e[1];
        (a.min(s), b.max(s))
    });
    let (rx, ry) = (along(ex), along(ey));
    let xs = spread(rx.0, rx.1, o.count_a);
    let base = lo[2];
    // so hoch über dem Boden wird geprüft, wo die Scheibe aufsteht
    let probe = ((hi[2] - lo[2]) * 0.05).clamp(0.2, 1.0);
    let tooth = (3.0 * t).max(6.0);
    let to_plate = |s: f64, q: f64| [ex[0] * s + ey[0] * q, ex[1] * s + ey[1] * q];
    let mut slots: Vec<Poly> = vec![];
    let mut plate_ends: Vec<([f64; 2], usize)> = vec![];
    for (i, s) in xs.iter().enumerate() {
        let plane = Plane { c: [ex[0] * s, ex[1] * s, 0.0], a: [ey[0], ey[1], 0.0], b: up, n: [ex[0], ex[1], 0.0] };
        let (area, op) = section(m, pts, &plane);
        *open += op;
        let mut teeth: Vec<Poly> = vec![];
        let mut ends = vec![];
        if !area.is_empty() {
            for (u0, u1) in line_runs(&area, [0.0, base + probe], [1.0, 0.0]) {
                let len = u1 - u0;
                if len < tooth + 2.0 {
                    continue;
                }
                // Zähne gleich verteilt, mit Abstand zum Rand
                let k = ((len / (tooth * 3.0)).floor() as usize).clamp(1, 6);
                for c in spread(u0, u1, k) {
                    let (a, b) = (c - tooth / 2.0, c + tooth / 2.0);
                    teeth.push(vec![vec![[a, base - t], [b, base - t], [b, base + probe], [a, base + probe]]]);
                    ends.push(([c, base - t], out.slots));
                    // Schlitz in der Rückwand: so lang wie der Zahn, so breit wie das Material, je mit Spiel
                    let (hl, hw) = (tooth / 2.0 + play / 2.0, t / 2.0 + play / 2.0);
                    slots.push(vec![vec![to_plate(s - hw, c - hl), to_plate(s + hw, c - hl), to_plate(s + hw, c + hl), to_plate(s - hw, c + hl)]]);
                    // Fräse: Dogbone-Kreise in die vier Ecken, sonst passt der eckige Zahn nicht hinein
                    if o.bone_dia > 0.0 {
                        let r = o.bone_dia / 2.0;
                        let k = r / std::f64::consts::SQRT_2;
                        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                            slots.push(circle(to_plate(s + sx * (hw - k), c + sy * (hl - k)), r * 1.02));
                        }
                    }
                    plate_ends.push((to_plate(s + hw, c), out.slots));
                    out.slots += 1;
                }
            }
        }
        let area = if teeth.is_empty() {
            area
        } else {
            let mut list = vec![area];
            list.extend(teeth.into_iter().map(|q| vec![q]));
            sure(Op::Union, &list).map_err(|_| "clip".to_string())?
        };
        plates.push(Plate { name: format!("A{}", i + 1), plane, area, cuts: vec![], cells: vec![], ends });
    }
    // Rückwand: Rechteck um das Modell mit Rand (je Seite: −s, +s, −q, +q)
    let bd = o.border.max(0.0);
    let mut b = [bd; 4];
    if o.hang > 0.0 {
        // Schlüsselloch: unten der Kreis für den Schraubenkopf, darüber die Rille, in die die Schraube rutscht
        let r = o.hang / 2.0;
        let (w, l) = (r, 1.2 * r);
        // oben an der Wand ist die Seite, die beim Blick von oben am weitesten nach hinten (+y) zeigt
        let sides: [([f64; 2], usize); 4] = [([-1.0, 0.0], 0), ([1.0, 0.0], 1), ([0.0, -1.0], 2), ([0.0, 1.0], 3)];
        let (d, side) = sides.into_iter().max_by(|a, c| (a.0[0] * ex[1] + a.0[1] * ey[1]).total_cmp(&(c.0[0] * ex[1] + c.0[1] * ey[1]))).unwrap_or(([0.0, 1.0], 3));
        // Platz: 3 mm Abstand zum Modell, Kreis, Rille, 4 mm bis zur Kante – sonst wird die Rückwand dort länger
        b[side] = b[side].max(3.0 + r + l + w / 2.0 + 4.0);
        let top = [-rx.0, rx.1, -ry.0, ry.1][side] + b[side];
        let at = top - 4.0 - w / 2.0 - l;
        // quer dazu: ein Loch bei schmalen Bildern, sonst zwei bei einem und drei Vierteln
        let (c0, c1) = if side < 2 { (ry.0 - b[2], ry.1 + b[3]) } else { (rx.0 - b[0], rx.1 + b[1]) };
        let across: Vec<f64> = if c1 - c0 < 60.0 { vec![(c0 + c1) / 2.0] } else { vec![c0 + (c1 - c0) * 0.25, c0 + (c1 - c0) * 0.75] };
        let p = [d[1].abs(), d[0].abs()];
        let pt = |a: f64, x: f64| {
            let (dd, pp) = ([d[0] * a, d[1] * a], [p[0] * x, p[1] * x]);
            to_plate(dd[0] + pp[0], dd[1] + pp[1])
        };
        for x in across {
            slots.push(circle(pt(at, x), r));
            slots.push(vec![vec![pt(at, x - w / 2.0), pt(at + l, x - w / 2.0), pt(at + l, x + w / 2.0), pt(at, x + w / 2.0)]]);
            slots.push(circle(pt(at + l, x), w / 2.0));
            out.hangs += 1;
        }
    }
    let back = vec![vec![to_plate(rx.0 - b[0], ry.0 - b[2]), to_plate(rx.1 + b[1], ry.0 - b[2]), to_plate(rx.1 + b[1], ry.1 + b[3]), to_plate(rx.0 - b[0], ry.1 + b[3])]];
    // Felder zwischen den Scheiben (für die 3D-Vorschau), gedreht wie die Scheiben
    let cells: Vec<Poly> = strips(&xs, true).into_iter().map(|c| c.into_iter().map(|r| r.into_iter().map(|q| to_plate(q[0], q[1])).collect()).collect()).collect();
    let plane = Plane { c: [0.0, 0.0, base - t / 2.0], a: [1.0, 0.0, 0.0], b: [0.0, 1.0, 0.0], n: up };
    plates.push(Plate { name: "B1".into(), plane, area: vec![back], cuts: slots, cells, ends: plate_ends });
    Ok(xs.len())
}

/// Punkte im Maßstab und ihr Umriss-Kasten
fn scaled(vc: &View, k: f64) -> (Vec<V3>, [f64; 3], [f64; 3]) {
    let pts: Vec<V3> = (0..vc.u.len()).map(|i| [vc.u[i] * k, vc.v[i] * k, vc.w[i] * k]).collect();
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &pts {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (pts, lo, hi)
}

/// Ebene der Kurve: e entlang, uu „oben“ in der Ebene, nn quer dazu (e × uu = nn), Mitte c
fn curve_frame(o: &WOpts, lo: &[f64; 3], hi: &[f64; 3]) -> (V3, V3, V3, V3) {
    let up = [0.0, 0.0, 1.0];
    // Richtung der Kurve: entlang der längeren Seite, dazu die Drehung
    let base = if hi[0] - lo[0] >= hi[1] - lo[1] { 0.0 } else { std::f64::consts::FRAC_PI_2 };
    let f = base + o.turn.to_radians();
    let e = [f.cos(), f.sin(), 0.0];
    let uu = if o.flat { [-f.sin(), f.cos(), 0.0] } else { up };
    let nn = cross3(e, uu);
    let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    (e, uu, nn, c)
}

/// Schnitt durch die Mitte in der Ebene der Kurve (mm ohne Maßstab), für die Zeichenfläche im Fenster
pub fn curve_area(m: &Welded, vc: &View, o: &WOpts) -> Multi {
    let k = if o.scale > 0.0 { o.scale } else { 1.0 };
    let (pts, lo, hi) = scaled(vc, k);
    if pts.is_empty() {
        return vec![];
    }
    let (e, uu, nn, c) = curve_frame(o, &lo, &hi);
    let (area, _) = section(m, &pts, &Plane { c, a: e, b: uu, n: nn });
    area.into_iter().map(|p| p.into_iter().map(|r| r.into_iter().map(|q| [q[0] / k, q[1] / k]).collect()).collect()).collect()
}

/// Rippen und Rückgrate anlegen (Bauart Curve). Antwort: Zahl der Rippen (sie stehen vorne in `plates`)
#[allow(clippy::too_many_arguments)]
fn curve_plates(m: &Welded, pts: &[V3], o: &WOpts, lo: &[f64; 3], hi: &[f64; 3], plates: &mut Vec<Plate>, crosses: &mut Vec<Cross>, out: &mut Weave, open: &mut usize) -> Result<usize, String> {
    let (e, uu, nn, c) = curve_frame(o, lo, hi);
    let mid = Plane { c, a: e, b: uu, n: nn };
    let (area, op) = section(m, pts, &mid);
    *open += op;
    // selbst gezeichnet: diese Kurve, ohne Äste (doppelte Punkte weg, sonst hat sie keine Richtung)
    let mut hand: Vec<[f64; 2]> = vec![];
    for q in &o.hand {
        let q = [q[0] * o.scale, q[1] * o.scale];
        if q[0].is_finite() && q[1].is_finite() && hand.last().is_none_or(|l: &[f64; 2]| (l[0] - q[0]).hypot(l[1] - q[1]) > 1e-6) {
            hand.push(q);
        }
    }
    let tree = if hand.len() >= 2 { vec![(hand, 0.0)] } else { centre_tree(&area, o.branches.min(8)) };
    let Some(curve) = tree.first().map(|b| b.0.clone()) else { return Err("empty".into()) };
    if curve.len() < 2 {
        return Err("empty".into());
    }
    let mut cum = vec![0.0];
    for w in curve.windows(2) {
        cum.push(cum[cum.len() - 1] + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]));
    }
    let len = cum[cum.len() - 1];
    let to3 = |p: [f64; 2]| -> V3 { [0, 1, 2].map(|k| c[k] + e[k] * p[0] + uu[k] * p[1]) };
    out.curve = curve.iter().map(|p| to3(*p)).collect();
    out.curve2 = curve.iter().map(|p| [p[0] / o.scale, p[1] / o.scale]).collect();
    // Rückgrate quer zur Ebene verteilt
    let (n0, n1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
        let s = dot([p[0] - c[0], p[1] - c[1], p[2] - c[2]], nn);
        (a.min(s), b.max(s))
    });
    let offs = if o.count_b == 1 { vec![0.0] } else { spread(n0, n1, o.count_b) };
    let n_main = o.count_a;
    // Stellen der Rippen: auf der Hauptkurve gleich verteilt, auf den Ästen im selben Abstand, erst ein Stück
    // außerhalb des Körpers (dort steckt sonst die Rippe des Körpers)
    let sp = len / n_main as f64;
    let mut spots: Vec<([f64; 2], [f64; 2], usize)> = (0..n_main).map(|i| {
        let (p, t) = along_curve(&curve, &cum, len * (i as f64 + 0.5) / n_main as f64);
        (p, t, 0)
    }).collect();
    // Äste als Streifen (Punkte mit halber Breite), damit die Körper-Rippen dort enden
    let mut legs: Vec<([f64; 2], f64, Vec<([f64; 2], f64)>)> = vec![];
    for (g, (line, root)) in tree.iter().enumerate().skip(1) {
        let mut cb = vec![0.0];
        for w in line.windows(2) {
            cb.push(cb[cb.len() - 1] + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]));
        }
        let lb = cb[cb.len() - 1];
        let first = root + o.thickness + sp * 0.5;
        let mut s = first;
        while s <= lb - sp * 0.3 {
            let (p, t) = along_curve(line, &cb, s);
            spots.push((p, t, g));
            s += sp;
        }
        // halbe Breite des Asts an jedem Punkt außerhalb des Körpers (die nähere Seite: am Körper läuft die andere
        // Seite quer durch den Körper weiter)
        let mut strip = vec![];
        for (k, q) in line.iter().enumerate() {
            if cb[k] < root + o.thickness {
                continue;
            }
            let (_, t) = along_curve(line, &cb, cb[k]);
            let nrm = [-t[1], t[0]];
            let hw = line_runs(&area, *q, nrm).into_iter().find(|r| r.0 <= 1e-6 && r.1 >= -1e-6).map_or(0.0, |r| r.0.abs().min(r.1.abs()));
            strip.push((*q, hw));
        }
        legs.push((line[0], *root, strip));
    }
    let n = spots.len();
    let mut ribs: Vec<([f64; 2], [f64; 2])> = vec![];
    for (i, &(p, t, g)) in spots.iter().enumerate() {
        ribs.push((p, t));
        let d = [-t[1], t[0]];
        let n3: V3 = [0, 1, 2].map(|k| e[k] * t[0] + uu[k] * t[1]);
        let b3: V3 = [0, 1, 2].map(|k| e[k] * d[0] + uu[k] * d[1]);
        let a3 = cross3(b3, n3);
        let plane = Plane { c: to3(p), a: a3, b: b3, n: n3 };
        let (a, op) = section(m, pts, &plane);
        *open += op;
        // nur das Stück an der Kurve (die Ebene schneidet sonst auch weit entfernte Teile, z. B. Beine)
        let mut area = piece_at(a, [0.0, 0.0]);
        // Körper-Rippe über einem Ast: dort steckt der Ast mit eigenen Rippen, also die Rippe am Körper enden lassen
        if g == 0 && !legs.is_empty() {
            let step = (sp / 20.0).max(0.2);
            let reach = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]);
            let mut cuts: Vec<Multi> = vec![];
            let mut run: Option<f64> = None;
            let mut v = -reach;
            while v <= reach + step {
                let q = [p[0] + d[0] * v, p[1] + d[1] * v];
                // im Ast: nahe an seiner Mittellinie und schon außerhalb des Körpers (weiter als dessen Halbmesser vom Ansatz)
                let inside = legs.iter().any(|(j, root, strip)| (q[0] - j[0]).hypot(q[1] - j[1]) >= *root && strip.iter().any(|(c, hw)| (q[0] - c[0]).hypot(q[1] - c[1]) <= hw + o.thickness));
                match (inside, run) {
                    (true, None) => run = Some(v),
                    (false, Some(v0)) => {
                        cuts.push(vec![vec![vec![[-FAR, v0 - step], [FAR, v0 - step], [FAR, v], [-FAR, v]]]]);
                        run = None;
                    }
                    _ => {}
                }
                v += step;
            }
            if !cuts.is_empty() && !area.is_empty() {
                let mut list = vec![area];
                list.extend(cuts);
                area = piece_at(sure(Op::Difference, &list).map_err(|_| "clip".to_string())?, [0.0, 0.0]);
            }
        }
        let sa = dot(a3, nn);
        let mut at: Vec<f64> = offs.iter().map(|q| q / sa).collect();
        at.sort_by(f64::total_cmp);
        plates.push(Plate { name: format!("A{}", i + 1), plane, area, cuts: vec![], cells: strips(&at, true), ends: vec![] });
    }
    let main_ribs: Vec<([f64; 2], [f64; 2])> = ribs[..n_main].to_vec();
    // Felder des Rückgrats: zwischen den Geraden der Rippen
    // so weit reichen die Felder quer zur Kurve (weiter nicht: dort schneiden sich die Geraden der Rippen)
    let big = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]) * 0.75 + 10.0;
    let mut cells: Vec<Poly> = vec![];
    let line = |r: &([f64; 2], [f64; 2]), k: f64| -> [f64; 2] { [r.0[0] - r.1[1] * k, r.0[1] + r.1[0] * k] };
    if let (Some(f0), Some(fl)) = (main_ribs.first(), main_ribs.last()) {
        let back = |r: &([f64; 2], [f64; 2]), k: f64| [r.0[0] - r.1[0] * k, r.0[1] - r.1[1] * k];
        cells.push(vec![vec![line(f0, -big), line(f0, big), back(&(line(f0, big), f0.1), big), back(&(line(f0, -big), f0.1), big)]]);
        for w in main_ribs.windows(2) {
            cells.push(vec![vec![line(&w[0], -big), line(&w[1], -big), line(&w[1], big), line(&w[0], big)]]);
        }
        let fwd = |r: &([f64; 2], [f64; 2]), k: f64| [r.0[0] + r.1[0] * k, r.0[1] + r.1[1] * k];
        cells.push(vec![vec![line(fl, -big), fwd(&(line(fl, -big), fl.1), big), fwd(&(line(fl, big), fl.1), big), line(fl, big)]]);
    }
    for (j, q) in offs.iter().enumerate() {
        let plane = Plane { c: [0, 1, 2].map(|k| c[k] + nn[k] * q), a: e, b: uu, n: nn };
        let (a, op) = section(m, pts, &plane);
        *open += op;
        plates.push(Plate { name: format!("B{}", j + 1), plane, area: a, cuts: vec![], cells: cells.clone(), ends: vec![] });
    }
    for (i, r) in ribs.iter().enumerate() {
        let sa = dot(plates[i].plane.a, nn);
        for (j, q) in offs.iter().enumerate() {
            crosses.push(Cross { a: i, b: n + j, pa: [q / sa, 0.0], da: [0.0, 1.0], pb: r.0, db: [-r.1[1], r.1[0]] });
        }
    }
    // Nachbar-Rippen dürfen sich im Modell nicht treffen: ihre Ebenen schneiden sich im Krümmungs-Mittelpunkt
    for k in 0..ribs.len().saturating_sub(1) {
        // nur Nachbarn auf derselben Linie
        if spots[k].2 != spots[k + 1].2 {
            continue;
        }
        let ((p0, t0), (p1, t1)) = (ribs[k], ribs[k + 1]);
        let turn = (t0[0] * t1[1] - t0[1] * t1[0]).atan2(t0[0] * t1[0] + t0[1] * t1[1]);
        if turn.abs() < 1e-6 {
            continue;
        }
        let gap = (p1[0] - p0[0]).hypot(p1[1] - p0[1]);
        let r = gap / turn.abs();
        // wie weit reichen die beiden Rippen zur Innenseite der Kurve (b > 0 = links)
        let reach = |pl: &Plate| -> f64 {
            pl.area.iter().flatten().flatten().map(|q| if turn > 0.0 { q[1] } else { -q[1] }).fold(0.0, f64::max)
        };
        // innen rücken die Rippen zusammen: im Abstand x von der Kurve bleibt gap·(r − x)/r, das muss für die Dicke reichen
        if reach(&plates[k]).max(reach(&plates[k + 1])) > r * (1.0 - o.thickness / gap) {
            out.clash += 1;
        }
    }
    Ok(n)
}

/// Fällt der Bausatz auseinander? Stücke mit derselben Steckstelle hängen zusammen (`joints`: je Stück die Nummern
/// seiner Steckstellen). Gerechnet wird mit Stücken, nicht mit Scheiben: eine Scheibe durch zwei getrennte Körper
/// besteht aus zwei Stücken, die nichts verbindet. Antwort: alle Blöcke außer dem mit den meisten Teilen (bei
/// Gleichstand dem mit der größeren Fläche), der größte zuerst. Stücke, die an keinem Schlitz sitzen (`firm` falsch),
/// sind anderswo gemeldet und werden hier nicht genannt
fn blocks_apart(joints: &[Vec<usize>], firm: &[bool], parts: &[Part3]) -> Vec<Vec<String>> {
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut up: Vec<usize> = (0..joints.len()).collect();
    let mut first = std::collections::HashMap::new();
    for (i, list) in joints.iter().enumerate() {
        for k in list {
            let j = *first.entry(*k).or_insert(i);
            let (a, b) = (root(&mut up, i), root(&mut up, j));
            // die kleinere Nummer führt, so bleibt die Reihenfolge der Teile erhalten
            up[a.max(b)] = a.min(b);
        }
    }
    let mut blocks: Vec<(usize, Vec<usize>)> = vec![];
    for i in (0..joints.len()).filter(|i| firm[*i]) {
        let r = root(&mut up, i);
        match blocks.iter_mut().find(|b| b.0 == r) {
            Some(b) => b.1.push(i),
            None => blocks.push((r, vec![i])),
        }
    }
    if blocks.len() < 2 {
        return vec![];
    }
    let size = |b: &[usize]| b.iter().filter_map(|i| parts[*i].rings.first()).map(|r| ring_area(r).abs()).sum::<f64>();
    blocks.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(size(&b.1).total_cmp(&size(&a.1))));
    blocks.into_iter().skip(1).map(|(_, b)| b.into_iter().map(|i| parts[i].name.clone()).collect()).collect()
}

pub fn weave(m: &Welded, vc: &View, o: &WOpts) -> Result<Weave, String> {
    if o.kind == Kind::Fold {
        return crate::meshfold::fold(m, vc, o);
    }
    if !(o.thickness > 0.0 && o.thickness.is_finite() && o.scale > 0.0) {
        return Err("thickness".into());
    }
    let min_a = if o.kind == Kind::Radial { 2 } else { 1 };
    // Rippen: zwei Bauteile-Familien wie beim Gitter, nur stehen die Rippen quer zur Kurve
    if o.count_a < min_a || o.count_b < 1 {
        return Err("count".into());
    }
    if o.count_a > MAX_PLATES || o.count_b > MAX_PLATES {
        return Err("manyPlates".into());
    }
    let (pts, lo, hi) = scaled(vc, o.scale);
    if pts.is_empty() {
        return Err("empty".into());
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
    // ab dieser Platte die dritte Familie (C, Band-Gitter): sie kommt beim Zusammenbau zuletzt
    let mut nc_from = usize::MAX;
    match o.kind {
        // oben schon an meshfold.rs gegeben
        Kind::Fold => return crate::meshfold::fold(m, vc, o),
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
                let area = if a.is_empty() { a } else { sure(Op::Intersection, &[a, half]).map_err(|_| "clip".to_string())? };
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
        Kind::Bands => {
            let (n, c) = band_plates(m, &pts, o, &lo, &hi, &mut plates, &mut crosses, &mut open)?;
            na = n;
            nc_from = c;
        }
        Kind::Plaque => {
            na = plaque_plates(m, &pts, o, &lo, &hi, &mut plates, &mut out, &mut open)?;
        }
        Kind::Curve => {
            na = curve_plates(m, &pts, o, &lo, &hi, &mut plates, &mut crosses, &mut out, &mut open)?;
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
            let (mut a_up, cut_a) = match o.kind {
                // Rippen von außen (Seite der Kurven-Normale), Rückgrat von innen
                Kind::Grid | Kind::Curve | Kind::Plaque | Kind::Bands | Kind::Fold => (true, len * ratio),
                Kind::Radial => (false, len * ratio),
            };
            // Rippen: geht das Material eines Teils über das gemeinsame Stück hinaus (z. B. Rückgrat unter einer
            // Körper-Rippe läuft ins Bein weiter), wäre sein Schlitz innen geschlossen – dann andersherum stecken
            if o.kind == Kind::Curve {
                let run = |r: &[(f64, f64)]| r.iter().copied().find(|x| x.0 <= t0 + 1e-6 && x.1 >= t1 - 1e-6).unwrap_or((t0, t1));
                let (a, b) = (run(&ra), run(&rb));
                let open = |up: bool| if up { a.1 <= t1 + 1e-6 && b.0 >= t0 - 1e-6 } else { a.0 >= t0 - 1e-6 && b.1 <= t1 + 1e-6 };
                if !open(a_up) && open(!a_up) {
                    a_up = !a_up;
                }
            }
            let mid = if a_up { t1 - cut_a } else { t0 + cut_a };
            let (ea, fa) = reach(&ra, mid, a_up, w);
            let (eb, fb) = reach(&rb, mid, !a_up, w);
            plates[c.a].cuts.extend(slot_cuts(c.pa, c.da, mid, ea, fa, &sh));
            plates[c.b].cuts.extend(slot_cuts(c.pb, c.db, mid, eb, fb, &sh));
            let at = |p: [f64; 2], d: [f64; 2]| [p[0] + d[0] * mid, p[1] + d[1] * mid];
            plates[c.a].ends.push((at(c.pa, c.da), out.slots));
            plates[c.b].ends.push((at(c.pb, c.db), out.slots));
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
    let mut fam_c: Vec<usize> = vec![];
    // je Stück die Steckstellen, an denen es hängt, und ob es an einem Schlitz sitzt (sonst steht es in loose_parts)
    let mut joints: Vec<Vec<usize>> = vec![];
    let mut firm: Vec<bool> = vec![];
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
            sure(Op::Difference, &list).map_err(|_| "clip".to_string())?
        };
        let mut pieces: Vec<Poly> = area.into_iter().filter(|q| q.first().is_some_and(|r| r.len() >= 3 && ring_area(r).abs() >= 1.0)).collect();
        // größtes Stück zuerst; mehrere Stücke einer Scheibe heißen A3a, A3b …
        pieces.sort_by(|a, b| ring_area(&b[0]).abs().total_cmp(&ring_area(&a[0]).abs()));
        let many = pieces.len() > 1;
        let from = sheets.len();
        for (q, piece) in pieces.into_iter().enumerate() {
            let name = if many { format!("{}{}", p.name, (b'a' + (q % 26) as u8) as char) } else { p.name.clone() };
            let pl = &p.plane;
            let o3 = [0, 1, 2].map(|i| pl.c[i] - pl.n[i] * o.thickness / 2.0);
            let mut it = piece.clone().into_iter();
            let outer = it.next().unwrap_or_default();
            let mut s = Sheet { no: sheets.len() + 1, name: name.clone(), outers: vec![outer], holes: it.collect(), ..Default::default() };
            // hängt dieses Stück an einem Schlitz? (das geschlossene Ende liegt auf seinem Rand)
            let holds: Vec<usize> = p.ends.iter().filter(|(e, _)| clearance(*e, &s).abs() < hw * 0.5).map(|(_, k)| *k).collect();
            if !p.ends.is_empty() && holds.is_empty() {
                out.loose_parts.push(name.clone());
            }
            firm.push(!holds.is_empty());
            joints.push(holds);
            if pi < na {
                &mut fam_a
            } else if pi >= nc_from {
                &mut fam_c
            } else {
                &mut fam_b
            }
            .push(out.parts.len());
            out.parts.push(Part3 { name: name.clone(), rings: piece, at: Place { o: o3, u: pl.a, v: pl.b, n: pl.n }, cells: p.cells.clone() });
            if o.numbers {
                if let Some((at, room)) = label_spot(&s) {
                    s.number = number_lines(&s.name, at, room);
                }
            }
            sheets.push(s);
        }
        // hat ein zweiter Schlitz oder eine zu große Dogbone-Ecke das geschlossene Ende weggeschnitten, sitzt das
        // Gegenstück noch zwischen den Wänden des Schlitzes: dann zählen die Stücke rundherum
        for (e, k) in &p.ends {
            if joints[from..].iter().any(|j| j.contains(k)) {
                continue;
            }
            for (s, j) in sheets[from..].iter().zip(&mut joints[from..]) {
                if clearance(*e, s).abs() <= w + sh.bone {
                    j.push(*k);
                }
            }
        }
    }
    if sheets.is_empty() {
        return Err("empty".into());
    }
    // beim Wandbild steckt jede Scheibe in der einen Rückwand, da kann kein Block für sich stehen
    if o.kind != Kind::Plaque {
        out.apart = blocks_apart(&joints, &firm, &out.parts);
    }
    // Zusammenbau: erst die B-Teile (Gitter: Schlitze nach oben aufstellen; Fächer: Ringe), dann die A-Teile
    out.order = fam_b.into_iter().chain(fam_a).chain(fam_c).collect();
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
        let mut w = Welded { x: vec![], y: vec![], z: vec![], tris: vec![], ..Default::default() };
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
        let mut w = Welded { x: vec![], y: vec![], z: vec![], tris: vec![], ..Default::default() };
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
        WOpts { kind, thickness: 3.0, scale: 1.0, play: 0.0, count_a: a, count_b: b, turn: 0.0, grid_turn: 0.0, rod: 0.0, ratio: 0.5, flare: false, bone_dia: 0.0, numbers: false, bed_w: 600.0, gap: 4.0, margin: 10.0, flat: false, border: 10.0, hang: 0.0, branches: 0, hand: vec![], count_c: 0, band: 8.0 }
    }

    fn pts_of(m: &Welded) -> Vec<V3> {
        (0..m.x.len()).map(|i| [m.x[i], m.y[i], m.z[i]]).collect()
    }

    fn area_of(s: &Sheet) -> f64 {
        s.outers.iter().map(|r| ring_area(r).abs()).sum::<f64>() - s.holes.iter().map(|r| ring_area(r).abs()).sum::<f64>()
    }

    /// Beulen-Kugel: Bei manchen Zahlen liegen zwei Kanten fast genau aufeinander, und die Flächen-Rechnung brach ab
    /// („Die Schlitze ließen sich nicht ausschneiden“). Jetzt gibt es für jede Zahl ein Ergebnis
    #[test]
    fn a_lumpy_ball_can_always_be_cut() {
        let (nu, nv) = (141usize, 70usize);
        let mut w = Welded { x: vec![], y: vec![], z: vec![], tris: vec![], ..Default::default() };
        for i in 0..nu {
            for j in 0..=nv {
                let (a, b) = (i as f64 / nu as f64 * std::f64::consts::TAU, j as f64 / nv as f64 * std::f64::consts::PI);
                let r = 85.0 + 9.0 * (5.0 * a).sin() * b.sin() + 6.0 * (7.0 * b).cos();
                w.x.push(r * b.sin() * a.cos());
                w.y.push(r * b.sin() * a.sin());
                w.z.push(-r * b.cos());
            }
        }
        let at = |i: usize, j: usize| (i % nu * (nv + 1) + j) as u32;
        for i in 0..nu {
            for j in 0..nv {
                w.tris.extend([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        let vc = view(&w);
        let mut bad = vec![];
        for (a, b) in [(24, 8), (12, 6), (16, 10), (32, 5), (7, 12)] {
            for kind in [Kind::Radial, Kind::Grid] {
                match weave(&w, &vc, &opts(kind, a, b)) {
                    Ok(r) => assert!(r.slots > a, "{kind:?} {a} {b}: {}", r.slots),
                    Err(e) => bad.push(format!("{kind:?} {a} {b}: {e}")),
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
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
    fn two_bodies_that_do_not_touch_are_two_blocks() {
        // 60 and 50 mm long, 10 mm apart: slices across X at 20, 40 (first body), 60 (just behind its end face,
        // cuts nothing), 80 and 100 (second body), two slices across Y through both bodies
        let two = || join(cuboid([0.0, 0.0, 0.0, 60.0, 60.0, 30.0]), cuboid([70.0, 0.0, 0.0, 120.0, 60.0, 30.0]));
        let m = two();
        let r = weave(&m, &view(&m), &opts(Kind::Grid, 5, 2)).unwrap();
        // nothing else is wrong: every slice crosses another one, every piece is on a slot
        assert_eq!((r.slots, r.loose), (8, 0));
        assert!(r.loose_parts.is_empty(), "{:?}", r.loose_parts);
        // same number of parts: the block with less material is the one that is named. B1 and B2 lie in both bodies,
        // so the pieces count, not the slices
        assert_eq!(r.apart, vec![["A4", "A5", "B1b", "B2b"].map(String::from).to_vec()]);
        // the same bodies joined at the bottom are one kit
        let whole = prism(&[[0.0, 0.0], [120.0, 0.0], [120.0, 30.0], [70.0, 30.0], [70.0, 10.0], [60.0, 10.0], [60.0, 30.0], [0.0, 30.0]], 60.0);
        let r = weave(&whole, &view(&whole), &opts(Kind::Grid, 5, 2)).unwrap();
        assert!(r.apart.is_empty() && r.loose_parts.is_empty(), "{:?} {:?}", r.apart, r.loose_parts);
        // three bodies: two blocks are named, the bigger one first
        let small = cuboid([130.0, 0.0, 0.0, 150.0, 60.0, 30.0]);
        let three = join(two(), small);
        let r = weave(&three, &view(&three), &opts(Kind::Grid, 9, 2)).unwrap();
        let sizes: Vec<usize> = r.apart.iter().map(Vec::len).collect();
        assert_eq!(sizes, [5, 3], "{:?}", r.apart);
    }

    #[test]
    fn a_block_apart_is_not_reported_twice_and_not_for_every_kind() {
        // a small box floating above the block, in plate A1 only: a lone piece, not a block
        let m = join(cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]), cuboid([15.0, 0.0, 50.0, 25.0, 10.0, 60.0]));
        let r = weave(&m, &view(&m), &opts(Kind::Grid, 2, 1)).unwrap();
        assert_eq!(r.loose_parts, vec!["A1b".to_string()]);
        assert!(r.apart.is_empty(), "{:?}", r.apart);
        // slices that cross nothing are counted as loose already
        let two = join(cuboid([0.0, 0.0, 0.0, 20.0, 20.0, 20.0]), cuboid([40.0, 0.0, 0.0, 60.0, 20.0, 20.0]));
        let r = weave(&two, &view(&two), &opts(Kind::Grid, 1, 1)).unwrap();
        assert_eq!(r.loose, 1);
        assert!(r.apart.is_empty(), "{:?}", r.apart);
        // two bodies above each other as a fan: each has its own rings, nothing joins them
        let m = join(cuboid([0.0, 0.0, 0.0, 60.0, 60.0, 30.0]), cuboid([0.0, 0.0, 40.0, 60.0, 60.0, 60.0]));
        let r = weave(&m, &view(&m), &opts(Kind::Radial, 6, 5)).unwrap();
        assert!(r.loose == 0 && r.loose_parts.is_empty(), "{:?}", r.loose_parts);
        assert_eq!(r.apart.len(), 1, "{:?}", r.apart);
        // on a wall picture the back plate holds both bodies, a folded net has no slots
        let m = join(cuboid([0.0, 0.0, 0.0, 60.0, 60.0, 30.0]), cuboid([70.0, 0.0, 0.0, 120.0, 60.0, 30.0]));
        for kind in [Kind::Plaque, Kind::Fold] {
            let r = weave(&m, &view(&m), &WOpts { count_a: if kind == Kind::Fold { 100 } else { 6 }, ..opts(kind, 6, 1) }).unwrap();
            assert!(r.apart.is_empty(), "{kind:?} {:?}", r.apart);
        }
        // the bands of two bodies hang apart as well
        let r = weave(&m, &view(&m), &WOpts { band: 5.0, count_c: 1, ..opts(Kind::Bands, 5, 2) }).unwrap();
        assert_eq!(r.apart.len(), 1, "{:?}", r.apart);
    }

    #[test]
    fn a_cut_away_slot_end_still_holds() {
        // a 6 mm bit in 3.1 mm slots cuts the closed ends away: the parts still sit between the slot walls, so the
        // window warns about the bit and not about a kit that falls apart
        let m = cuboid([0.0, 0.0, 0.0, 97.0, 61.0, 43.0]);
        for (kind, a) in [(Kind::Grid, 4), (Kind::Plaque, 13), (Kind::Bands, 4)] {
            let r = weave(&m, &view(&m), &WOpts { play: 0.1, bone_dia: 6.0, ..opts(kind, a, 2) }).unwrap();
            assert!(r.apart.is_empty(), "{kind:?} {:?}", r.apart);
        }
        // slices closer together than the material is thick: their slots run into each other
        let m = cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]);
        for (kind, a, b) in [(Kind::Plaque, 20, 1), (Kind::Grid, 20, 14), (Kind::Radial, 24, 8), (Kind::Curve, 20, 1), (Kind::Bands, 20, 14)] {
            let r = weave(&m, &view(&m), &WOpts { play: 0.1, ..opts(kind, a, b) }).unwrap();
            assert!(r.apart.is_empty(), "{kind:?} {:?}", r.apart);
        }
    }

    #[test]
    fn bodies_pushed_into_each_other_hold_together() {
        // the same block once in one piece and once from two boxes that overlap by 20 mm
        let one = cuboid([0.0, 0.0, 0.0, 120.0, 60.0, 30.0]);
        let two = join(cuboid([0.0, 0.0, 0.0, 70.0, 60.0, 30.0]), cuboid([50.0, 0.0, 0.0, 120.0, 60.0, 30.0]));
        for (kind, a, b) in [(Kind::Grid, 6, 3), (Kind::Radial, 8, 3)] {
            let o = opts(kind, a, b);
            let (r, s) = (weave(&one, &view(&one), &o).unwrap(), weave(&two, &view(&two), &o).unwrap());
            assert!(s.apart.is_empty(), "{kind:?}: {:?}", s.apart);
            assert_eq!((r.parts.len(), r.slots), (s.parts.len(), s.slots), "{kind:?}");
            for (p, q) in r.parts.iter().zip(&s.parts) {
                let area = |p: &Part3| p.rings.iter().enumerate().map(|(i, r)| if i == 0 { ring_area(r).abs() } else { -ring_area(r).abs() }).sum::<f64>();
                assert_eq!((&p.name, p.rings.len()), (&q.name, q.rings.len()), "{kind:?}");
                assert!((area(p) - area(q)).abs() < 1e-3, "{kind:?} {}: {} / {}", p.name, area(p), area(q));
            }
        }
    }

    #[test]
    fn one_body_stays_one_block() {
        // round, bent and legged models in every kind: no false alarm
        for (name, m) in [("ball", ball(40.0, 24, 48)), ("arch", arch(100.0, 30.0, 48)), ("animal", animal())] {
            for (kind, a, b) in [(Kind::Grid, 6, 4), (Kind::Grid, 9, 5), (Kind::Radial, 7, 4), (Kind::Curve, 10, 1), (Kind::Curve, 12, 2), (Kind::Bands, 6, 4)] {
                for (flare, bone_dia, ratio) in [(false, 0.0, 0.5), (true, 0.0, 0.3), (true, 2.0, 0.5)] {
                    let o = WOpts { flare, bone_dia, ratio, play: 0.1, branches: if kind == Kind::Curve { 2 } else { 0 }, count_c: 2, ..opts(kind, a, b) };
                    let r = weave(&m, &view(&m), &o).unwrap();
                    // ribs that meet inside the model cut the spine to pieces: that is a real gap, and `clash` says why
                    assert!(r.apart.is_empty() || r.clash > 0, "{name} {kind:?} {a} {b} {flare} {bone_dia}: {:?}", r.apart);
                }
            }
        }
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

    /// bar with a square cross-section (side a) bent along a half circle of radius r in the XZ plane (an arch)
    fn arch(r: f64, a: f64, steps: usize) -> Welded {
        let mut w = Welded { x: vec![], y: vec![], z: vec![], tris: vec![], ..Default::default() };
        let pi = std::f64::consts::PI;
        for i in 0..=steps {
            let f = pi * i as f64 / steps as f64;
            for (dr, dy) in [(-a / 2.0, 0.0), (a / 2.0, 0.0), (a / 2.0, a), (-a / 2.0, a)] {
                w.x.push((r + dr) * f.cos());
                w.y.push(dy);
                w.z.push((r + dr) * f.sin());
            }
        }
        let at = |i: usize, k: usize| (i * 4 + k % 4) as u32;
        for i in 0..steps {
            for k in 0..4 {
                w.tris.extend([at(i, k), at(i, k + 1), at(i + 1, k)]);
                w.tris.extend([at(i, k + 1), at(i + 1, k + 1), at(i + 1, k)]);
            }
        }
        w.tris.extend([at(0, 0), at(0, 2), at(0, 1), at(0, 0), at(0, 3), at(0, 2)]);
        w.tris.extend([at(steps, 0), at(steps, 1), at(steps, 2), at(steps, 0), at(steps, 2), at(steps, 3)]);
        w
    }

    /// prism: polygon in the XZ plane (counter-clockwise), from y = 0 to y = depth
    fn prism(poly: &[[f64; 2]], depth: f64) -> Welded {
        let n = poly.len();
        let mut w = Welded { x: vec![], y: vec![], z: vec![], tris: vec![], ..Default::default() };
        for y in [0.0, depth] {
            for p in poly {
                w.x.push(p[0]);
                w.y.push(y);
                w.z.push(p[1]);
            }
        }
        let flat: Vec<f64> = poly.iter().flat_map(|p| [p[0], p[1]]).collect();
        let caps = crate::earcut::earcut(&flat, &[], 2);
        for t in caps.chunks_exact(3) {
            // y = 0 looks to −y, y = depth to +y
            w.tris.extend([t[0] as u32, t[1] as u32, t[2] as u32]);
            w.tris.extend([(t[0] + n) as u32, (t[2] + n) as u32, (t[1] + n) as u32]);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            w.tris.extend([i as u32, (j + n) as u32, j as u32, i as u32, (i + n) as u32, (j + n) as u32]);
        }
        let p = |k: u32| [w.x[k as usize], w.y[k as usize], w.z[k as usize]];
        let vol: f64 = w.tris.chunks_exact(3).map(|t| dot(p(t[0]), cross3(p(t[1]), p(t[2])))).sum();
        if vol < 0.0 {
            for t in w.tris.chunks_exact_mut(3) {
                t.swap(1, 2);
            }
        }
        w
    }

    /// a table-like animal seen from the side: body 200 long and 40 high with round ends, on two legs 30 wide and
    /// 60 long (x 30–60 and 140–170), 40 deep
    fn animal() -> Welded {
        let mut p = vec![[20.0, 60.0], [30.0, 60.0], [30.0, 0.0], [60.0, 0.0], [60.0, 60.0], [140.0, 60.0], [140.0, 0.0], [170.0, 0.0], [170.0, 60.0], [180.0, 60.0]];
        let pi = std::f64::consts::PI;
        for k in 1..24 {
            let a = -pi / 2.0 + pi * k as f64 / 24.0;
            p.push([180.0 + 20.0 * a.cos(), 80.0 + 20.0 * a.sin()]);
        }
        p.push([180.0, 100.0]);
        p.push([20.0, 100.0]);
        for k in 1..24 {
            let a = pi / 2.0 + pi * k as f64 / 24.0;
            p.push([20.0 + 20.0 * a.cos(), 80.0 + 20.0 * a.sin()]);
        }
        prism(&p, 40.0)
    }

    #[test]
    fn the_centre_tree_finds_the_legs_and_nothing_else() {
        let m = animal();
        let up = [0.0, 0.0, 1.0];
        let pl = Plane { c: [100.0, 20.0, 50.0], a: [1.0, 0.0, 0.0], b: up, n: cross3([1.0, 0.0, 0.0], up) };
        let (area, _) = section(&m, &pts_of(&m), &pl);
        let tree = centre_tree(&area, 5);
        // the body and two legs; a third branch would only be a bump
        assert_eq!(tree.len(), 3, "{}", tree.len());
        // main curve along the body (z = 80 → v = 30)
        for q in &tree[0].0 {
            assert!((q[1] - 30.0).abs() < 4.0, "{q:?}");
        }
        for (line, root) in &tree[1..] {
            // a leg starts at the body's centre line and runs down to the floor (v = −50), straight below
            assert!((root - 20.0).abs() < 3.0, "{root}");
            let (a, b) = (line[0], line[line.len() - 1]);
            assert!((a[1] - 30.0).abs() < 6.0 && (b[1] + 50.0).abs() < 1.0, "{a:?} {b:?}");
            assert!((b[0] + 55.0).abs() < 2.0 || (b[0] - 55.0).abs() < 2.0, "{b:?}");
        }
        assert_eq!(centre_tree(&area, 0).len(), 1);
    }

    #[test]
    fn legs_get_their_own_ribs_and_the_body_ribs_end_above_them() {
        let m = animal();
        let o = WOpts { branches: 2, ..opts(Kind::Curve, 10, 1) };
        let r = weave(&m, &view(&m), &o).unwrap();
        // 10 body ribs (20 apart); a leg runs 80 from the body's centre line, its ribs start at 20 + 3 + 10 = 33:
        // 33, 53, 73 → 3 ribs each; one spine in one piece
        let names: Vec<&str> = r.layers.sheets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names.len(), 17, "{names:?}");
        assert_eq!(names[16], "B1");
        assert_eq!(r.loose, 0, "{:?}", r.loose_parts);
        assert_eq!(r.clash, 0);
        // leg ribs lie flat (normal up or down) below the body, body ribs stand across X
        for p in &r.parts[10..16] {
            assert!(p.at.n[2].abs() > 0.99, "{:?}", p.at);
            assert!(p.at.o[2] < 60.0, "{:?}", p.at);
        }
        for p in &r.parts[..10] {
            assert!(p.at.n[0].abs() > 0.99, "{:?}", p.at);
            // no body rib reaches into a leg: 40 deep and 40 high (a rib over a leg would be 100 high)
            let ext = |k: usize| {
                let v = p.rings.iter().flatten().map(|q| q[k]);
                v.clone().fold(f64::NEG_INFINITY, f64::max) - v.fold(f64::INFINITY, f64::min)
            };
            assert!(ext(0) < 44.0 && ext(1) < 44.0, "{} {}", ext(0), ext(1));
        }
        // without branches there are only the ten ribs along the curve
        let r0 = weave(&m, &view(&m), &opts(Kind::Curve, 10, 1)).unwrap();
        assert_eq!(r0.layers.sheets.iter().filter(|s| s.name.starts_with('A')).count(), 10);
    }

    #[test]
    fn a_hand_drawn_curve_replaces_the_centre_line() {
        // 200 × 40 × 40 bar; drawn curve only over the right half, at scale 2 (so the bar is 400 long)
        let m = cuboid([0.0, 0.0, 0.0, 200.0, 40.0, 40.0]);
        let o = WOpts { scale: 2.0, hand: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 0.0]], ..opts(Kind::Curve, 5, 1) };
        let r = weave(&m, &view(&m), &o).unwrap();
        // five ribs spread over the drawn piece (x 200 … 400 after scaling), square to it
        let xs: Vec<f64> = r.parts[..5].iter().map(|p| p.at.o[0] + p.at.n[0] * 1.5).collect();
        for (i, x) in xs.iter().enumerate() {
            assert!((x - (200.0 + 200.0 * (i as f64 + 0.5) / 5.0)).abs() < 2.0, "{xs:?}");
            assert!(r.parts[i].at.n[0].abs() > 0.99);
        }
        // the curve comes back unscaled for the drawing area
        assert_eq!(r.curve2, vec![[0.0, 0.0], [100.0, 0.0]]);
        // the section for drawing is unscaled too: 200 × 40 around the middle
        let a = curve_area(&m, &view(&m), &o);
        let b = a.iter().flatten().flatten().fold([f64::INFINITY, f64::NEG_INFINITY], |b, q| [b[0].min(q[0]), b[1].max(q[0])]);
        assert!((b[0] + 100.0).abs() < 1e-6 && (b[1] - 100.0).abs() < 1e-6, "{b:?}");
        // one point is not a curve: the centre line is used
        let r1 = weave(&m, &view(&m), &WOpts { hand: vec![[5.0, 5.0]], ..opts(Kind::Curve, 5, 1) }).unwrap();
        assert!(r1.curve2.len() > 10);
    }

    #[test]
    fn ribs_along_a_straight_bar_stand_square_on_one_spine() {
        // 200 × 40 × 40 bar: the curve runs along X through the middle, six ribs 40 × 40, one spine 200 × 40
        let m = cuboid([0.0, 0.0, 0.0, 200.0, 40.0, 40.0]);
        let r = weave(&m, &view(&m), &opts(Kind::Curve, 6, 1)).unwrap();
        assert_eq!(r.slots, 6);
        assert_eq!(r.loose, 0);
        assert_eq!(r.clash, 0);
        let names: Vec<&str> = r.layers.sheets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["A1", "A2", "A3", "A4", "A5", "A6", "B1"]);
        // each rib loses half its height (3 mm wide), the spine six times the other half
        for s in &r.layers.sheets[..6] {
            let a = area_of(s);
            assert!((a - (1600.0 - 60.0)).abs() < 1.0, "{a}");
        }
        let b = area_of(&r.layers.sheets[6]);
        assert!((b - (8000.0 - 6.0 * 60.0)).abs() < 1.0, "{b}");
        // the ribs stand across X, evenly spread over the length
        let xs: Vec<f64> = r.parts[..6].iter().map(|p| p.at.o[0] + p.at.n[0] * 1.5).collect();
        for (i, x) in xs.iter().enumerate() {
            assert!((x - (200.0 * (i as f64 + 0.5) / 6.0)).abs() < 3.0, "{xs:?}");
            assert!(r.parts[i].at.n[0].abs() > 0.99);
        }
        // the spine is put together first
        assert_eq!(r.order[0], 6);
        assert!(r.curve.len() > 10);
    }

    #[test]
    fn ribs_follow_a_bent_arch() {
        // half ring, radius 100, bar 30 × 30: the curve bends round, each rib stands square on it
        let m = arch(100.0, 30.0, 48);
        let r = weave(&m, &view(&m), &opts(Kind::Curve, 9, 1)).unwrap();
        assert_eq!(r.loose, 0, "{:?}", r.loose_parts);
        assert_eq!(r.slots, 9);
        assert_eq!(r.clash, 0);
        // every rib is a 30 × 30 square (less its slot), not a long slanted cut through the bar
        for s in &r.layers.sheets[..9] {
            let a = area_of(s);
            assert!((a - (900.0 - 45.0)).abs() < 25.0, "{a}");
        }
        // a rib's normal points along the arch: at the top it lies along X, near the feet almost upright
        let top = &r.parts[4].at;
        assert!(top.n[0].abs() > 0.95, "{:?}", top.n);
        let foot = &r.parts[0].at;
        assert!(foot.n[2].abs() > 0.8, "{:?}", foot.n);
    }

    #[test]
    fn too_many_ribs_on_a_tight_bend_are_reported() {
        // radius 30 with a 40 mm bar: the inner side is only 10 mm from the centre, 30 ribs meet there
        let m = arch(30.0, 40.0, 48);
        let r = weave(&m, &view(&m), &opts(Kind::Curve, 30, 1)).unwrap();
        assert!(r.clash > 0);
        let r = weave(&m, &view(&m), &opts(Kind::Curve, 3, 1)).unwrap();
        assert_eq!(r.clash, 0);
    }

    #[test]
    fn a_relief_as_a_plaque_stands_on_a_back_plate_with_teeth() {
        // 100 × 60 relief, 20 high: 4 slices across X stand on a back plate 120 × 80 (10 mm border)
        let m = cuboid([0.0, 0.0, 0.0, 100.0, 60.0, 20.0]);
        let r = weave(&m, &view(&m), &opts(Kind::Plaque, 4, 1)).unwrap();
        let names: Vec<&str> = r.layers.sheets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["A1", "A2", "A3", "A4", "B1"]);
        assert_eq!(r.loose, 0, "{:?}", r.loose_parts);
        assert!(r.loose_parts.is_empty(), "{:?}", r.loose_parts);
        // 60 mm wide slices: tooth 9 mm, 2 teeth each (60 / 27 → 2)
        assert_eq!(r.slots, 8);
        // each slice 60 × 20 plus two teeth 9 × 3 hanging below
        for s in &r.layers.sheets[..4] {
            let a = area_of(s);
            assert!((a - (1200.0 + 2.0 * 27.0)).abs() < 0.5, "{a}");
        }
        // back plate 120 × 80 less 8 slots 3 × 9
        let b = area_of(&r.layers.sheets[4]);
        assert!((b - (9600.0 - 8.0 * 27.0)).abs() < 0.5, "{b}");
        // the plate lies under the model, top face at the model's bottom
        let p = &r.parts[4].at;
        assert_eq!(p.n, [0.0, 0.0, 1.0]);
        assert!((p.o[2] + 3.0).abs() < 1e-9);
        // a slice's tooth reaches down through the plate
        let a1 = &r.parts[0];
        assert!(a1.rings[0].iter().any(|q| (q[1] + 3.0).abs() < 1e-9));
        // the back plate is laid first
        assert_eq!(r.order[0], 4);
    }

    #[test]
    fn a_plaque_gets_keyholes_at_its_top_and_grows_there_when_the_border_is_too_small() {
        // same relief, screw head 9: keyhole needs 3 + 4.5 + 5.4 + 2.25 + 4 = 19.15 mm above the model
        let m = cuboid([0.0, 0.0, 0.0, 100.0, 60.0, 20.0]);
        let r = weave(&m, &view(&m), &WOpts { hang: 9.0, ..opts(Kind::Plaque, 4, 1) }).unwrap();
        assert_eq!(r.hangs, 2);
        let s = &r.layers.sheets[4];
        assert_eq!(s.outers.len(), 1);
        // 8 slots and 2 keyholes
        assert_eq!(s.holes.len(), 10);
        let bb = |ring: &Vec<[f64; 2]>| ring.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
        let ob = bb(&s.outers[0]);
        assert!((ob[2] - ob[0] - 120.0).abs() < 1e-6 && (ob[3] - ob[1] - 89.15).abs() < 1e-6, "{ob:?}");
        // each keyhole: a 9 mm circle plus the groove, upright (taller than wide), and ends 4 mm below an edge
        let mut keys: Vec<[f64; 4]> = s.holes.iter().map(bb).filter(|b| b[2] - b[0] > 8.0).collect();
        assert_eq!(keys.len(), 2);
        keys.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for k in &keys {
            assert!((k[2] - k[0] - 9.0).abs() < 0.1, "{k:?}");
            assert!((k[3] - k[1] - (4.5 + 5.4 + 2.25)).abs() < 0.1, "{k:?}");
        }
        // the plate is 120 wide: holes at a quarter and three quarters
        assert!(((keys[1][0] + keys[1][2]) / 2.0 - (keys[0][0] + keys[0][2]) / 2.0 - 60.0).abs() < 0.1);
        // the groove points to the top edge: 4 mm from it, the circle 3 mm from the model
        let top = [ob[3], ob[1]];
        let gap = (top[0] - keys[0][3]).abs().min((top[1] - keys[0][1]).abs());
        assert!((gap - 4.0).abs() < 0.1, "{gap}");
        // without the option nothing changes
        assert_eq!(weave(&m, &view(&m), &opts(Kind::Plaque, 4, 1)).unwrap().hangs, 0);
    }

    #[test]
    fn a_plaque_slice_that_does_not_reach_the_floor_is_loose() {
        // a ball touches the floor in one point only: its slices get no teeth
        let m = ball(30.0, 16, 24);
        let r = weave(&m, &view(&m), &opts(Kind::Plaque, 3, 1)).unwrap();
        assert!(r.loose > 0);
    }

    #[test]
    fn a_block_as_bands_keeps_only_rings_with_half_laps() {
        // 60 × 40 × 30 block, band 5: two rings across X, one across Y, one level ring
        let m = cuboid([0.0, 0.0, 0.0, 60.0, 40.0, 30.0]);
        let o = WOpts { band: 5.0, count_c: 1, ..opts(Kind::Bands, 2, 1) };
        let r = weave(&m, &view(&m), &o).unwrap();
        let names: Vec<&str> = r.layers.sheets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["A1", "A2", "B1", "C1"]);
        assert_eq!(r.loose, 0);
        // every ring has a hole: 40 × 30 frame of 5 = 1200 − 30 × 20 = 600, less its slots
        let a1 = &r.layers.sheets[0];
        assert_eq!(a1.holes.len() + a1.outers.len().saturating_sub(1), 1, "{:?}", a1.outers.len());
        let a = area_of(a1);
        assert!(a < 600.0 && a > 500.0, "{a}");
        // A × B: the vertical line meets both rings top and bottom (2 runs), A × C and B × C front and back
        assert_eq!(r.slots, 2 * 2 + 2 * 2 + 2);
        // order: B, then A, then C
        let first: Vec<char> = r.order.iter().map(|i| r.parts[*i].name.chars().next().unwrap()).collect();
        assert_eq!(first, ['B', 'A', 'A', 'C']);
    }
}
