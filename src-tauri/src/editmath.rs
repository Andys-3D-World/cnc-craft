//! BEARBEITEN-RECHNUNGEN – Zwilling von
//!   `src/editor/bezierCore.ts`  Bézier-Knoten → Punkte (Kurve zeichnen, Punkte bearbeiten)
//!   `src/editor/distribute.ts`  gleichmäßig verteilen (gleiche Lücken)
//!   `src/editor/printCut.ts`    Print & Cut und schiefe Platte: Drehung und Verschiebung aus zwei gemessenen Punkten
//!
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: was in die Zeichnung kommt, bestimmt weiter das Fenster
//! (bezier.ts, commands.ts, editTools.ts). Gemeinsame Fälle: `tests/fixtures/editmath-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath;
use crate::trim::Pt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::f64::consts::PI;

const MM_TO_PIXEL: f64 = 2.0;

// =====================================================================
// BÉZIER (bezierCore.ts)
// =====================================================================

#[derive(Deserialize, Clone, Copy)]
pub struct BezNode {
    x: f64,
    y: f64,
    #[serde(default)]
    hi: Option<Pt>,
    #[serde(default)]
    ho: Option<Pt>,
}

fn cubic(a: Pt, b: Pt, c: Pt, d: Pt, t: f64) -> Pt {
    let u = 1.0 - t;
    Pt {
        x: u * u * u * a.x + 3.0 * u * u * t * b.x + 3.0 * u * t * t * c.x + t * t * t * d.x,
        y: u * u * u * a.y + 3.0 * u * u * t * b.y + 3.0 * u * t * t * c.y + t * t * t * d.y,
    }
}

/// Kontrollpunkte des Abschnitts i → i+1
fn segment(n: &[BezNode], i: usize) -> [Pt; 4] {
    let (a, b) = (n[i], n[(i + 1) % n.len()]);
    let (pa, pb) = (Pt { x: a.x, y: a.y }, Pt { x: b.x, y: b.y });
    [pa, a.ho.unwrap_or(pa), b.hi.unwrap_or(pb), pb]
}

fn is_straight(n: &[BezNode], i: usize) -> bool {
    n[i].ho.is_none() && n[(i + 1) % n.len()].hi.is_none()
}

/// Knoten → Punkte (gerade Abschnitte = 1 Strecke, Kurven fein genug für ~0,02 mm)
pub fn flatten(n: &[BezNode], closed: bool) -> Vec<Pt> {
    // ohne Knoten bricht das TypeScript ab (n[0] fehlt): hier einfach nichts
    if n.is_empty() {
        return Vec::new();
    }
    let mut out = vec![Pt { x: n[0].x, y: n[0].y }];
    let tol = 0.02 * MM_TO_PIXEL;
    let count = if closed { n.len() } else { n.len() - 1 };
    for i in 0..count {
        let [a, b, c, d] = segment(n, i);
        let mut steps = 1.0;
        if !is_straight(n, i) {
            let len = hypot2(b.x - a.x, b.y - a.y) + hypot2(c.x - b.x, c.y - b.y) + hypot2(d.x - c.x, d.y - c.y);
            steps = mx(6.0, mn(400.0, ((len / tol).sqrt() * 1.5).ceil()));
        }
        let mut k = 1.0;
        while k <= steps {
            out.push(cubic(a, b, c, d, k / steps));
            k += 1.0;
        }
    }
    if closed {
        out.pop(); // letzter = erster Punkt
    }
    out
}

// =====================================================================
// GLEICHMÄSSIG VERTEILEN (distribute.ts)
// =====================================================================

#[derive(Deserialize, Clone, Copy)]
pub struct Extent {
    min: f64,
    max: f64,
}

/// Verschiebung je Teil und die Lücke; None = weniger als 3 Teile
pub fn distribute_deltas(items: &[Extent]) -> Option<(Vec<f64>, f64)> {
    if items.len() < 3 {
        return None;
    }
    let mut order: Vec<(Extent, usize)> = items.iter().copied().zip(0..).collect();
    // (a, b) => a.min - b.min || a.max - b.max: 0 und NaN gehen an den zweiten Vergleich
    order.sort_by(|(a, _), (b, _)| {
        let c = a.min - b.min;
        let v = if c != 0.0 && !c.is_nan() { c } else { a.max - b.max };
        v.partial_cmp(&0.0).unwrap_or(Ordering::Equal)
    });
    let first = order[0].0;
    // Rechter Rand: das am weitesten reichende Teil bleibt am Ende
    let mut last_at = order.len() - 1;
    for k in 0..order.len() {
        if order[k].0.max > order[last_at].0.max {
            last_at = k;
        }
    }
    let last = order[last_at].0;
    let used = order.iter().fold(0.0, |n, (e, _)| n + (e.max - e.min));
    let gap = (last.max - first.min - used) / (order.len() as f64 - 1.0);
    let mut deltas = vec![0.0; items.len()];
    let mut x = first.max + gap;
    for (k, (e, i)) in order.iter().enumerate() {
        if k == 0 || k == last_at {
            continue;
        }
        deltas[*i] = x - e.min;
        x += e.max - e.min + gap;
    }
    Some((deltas, gap))
}

// =====================================================================
// PRINT & CUT, SCHIEFE PLATTE (printCut.ts)
// =====================================================================

/// mm – so weit müssen die Marken auseinander liegen
const MIN_MARK_DISTANCE_MM: f64 = 10.0;
/// weicht der Abstand mehr ab, wurde vermutlich die falsche Marke angefahren
const MAX_LENGTH_ERROR_RATIO: f64 = 0.05;

#[derive(Clone, Copy)]
pub struct Fit {
    angle: f64,
    center: Pt,
    dx: f64,
    dy: f64,
    length_a: f64,
    length_b: f64,
    length_error: f64,
}

pub fn two_point_fit(a1: Pt, a2: Pt, b1: Pt, b2: Pt) -> Fit {
    let (ax, ay, bx, by) = (a2.x - a1.x, a2.y - a1.y, b2.x - b1.x, b2.y - b1.y);
    let center = Pt { x: (a1.x + a2.x) / 2.0, y: (a1.y + a2.y) / 2.0 };
    let (length_a, length_b) = (hypot2(ax, ay), hypot2(bx, by));
    let mut angle = jsmath::atan2(by, bx) - jsmath::atan2(ay, ax);
    while angle > PI {
        angle -= 2.0 * PI;
    }
    while angle < -PI {
        angle += 2.0 * PI;
    }
    Fit {
        angle,
        center,
        length_a,
        length_b,
        length_error: length_b - length_a,
        dx: (b1.x + b2.x) / 2.0 - center.x,
        dy: (b1.y + b2.y) / 2.0 - center.y,
    }
}

/// Punkt der Zeichnung → Lage nach dem Ausrichten
pub fn apply_fit(f: &Fit, p: Pt) -> Pt {
    let (c, s) = (jsmath::cos(f.angle), jsmath::sin(f.angle));
    let (x, y) = (p.x - f.center.x, p.y - f.center.y);
    Pt { x: f.center.x + x * c - y * s + f.dx, y: f.center.y + x * s + y * c + f.dy }
}

pub fn plate_fit(c: Pt, e: Pt) -> Fit {
    two_point_fit(Pt { x: 0.0, y: 0.0 }, Pt { x: hypot2(e.x - c.x, e.y - c.y), y: 0.0 }, c, e)
}

fn plate_problem(f: &Fit, units_per_mm: f64) -> &'static str {
    if f.length_b < MIN_MARK_DISTANCE_MM * units_per_mm {
        return "tooClose";
    }
    if f.angle.abs() > (20.0 * PI) / 180.0 {
        "angle"
    } else {
        ""
    }
}

fn fit_problem(f: &Fit, units_per_mm: f64) -> &'static str {
    let min = MIN_MARK_DISTANCE_MM * units_per_mm;
    if f.length_a < min || f.length_b < min {
        return "tooClose";
    }
    if f.length_error.abs() > f.length_a * MAX_LENGTH_ERROR_RATIO {
        return "lengthOff";
    }
    ""
}

/// Reihenfolge der Marken: links vor rechts, bei gleicher Spalte unten vor oben (Stellen 0 und 1)
fn order_marks(a: Pt, b: Pt) -> [usize; 2] {
    if (a.x - b.x).abs() > 1e-6 {
        return if a.x < b.x { [0, 1] } else { [1, 0] };
    }
    if a.y <= b.y {
        [0, 1]
    } else {
        [1, 0]
    }
}

fn fit_json(f: &Fit) -> Value {
    json!({ "angle": f.angle, "center": f.center, "dx": f.dx, "dy": f.dy, "lengthA": f.length_a, "lengthB": f.length_b, "lengthError": f.length_error })
}

// =====================================================================
// AUFTRAG VOM FENSTER
// =====================================================================

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    #[serde(rename = "flatten")]
    Flatten { nodes: Vec<BezNode>, closed: bool },
    #[serde(rename = "distribute")]
    Distribute { items: Vec<Extent> },
    /// Print & Cut: die zwei Marken (Mitte, in der Reihenfolge der Auswahl), ihre gemessene Lage, Punkte zum Umrechnen
    #[serde(rename = "printCut")]
    PrintCut {
        marks: [Pt; 2],
        b1: Pt,
        b2: Pt,
        #[serde(rename = "unitsPerMm")]
        units_per_mm: f64,
        probe: Vec<Pt>,
    },
    /// Schiefe Platte: Ecke und Punkt auf der Kante
    #[serde(rename = "plate")]
    Plate {
        c: Pt,
        e: Pt,
        #[serde(rename = "unitsPerMm")]
        units_per_mm: f64,
        probe: Vec<Pt>,
    },
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::Flatten { nodes, closed } => json!(flatten(nodes, *closed)),
        Job::Distribute { items } => match distribute_deltas(items) {
            Some((deltas, gap)) => json!({ "deltas": deltas, "gap": gap }),
            None => Value::Null,
        },
        Job::PrintCut { marks, b1, b2, units_per_mm, probe } => {
            let order = order_marks(marks[0], marks[1]);
            let f = two_point_fit(marks[order[0]], marks[order[1]], *b1, *b2);
            json!({ "order": order, "fit": fit_json(&f), "problem": fit_problem(&f, *units_per_mm), "moved": probe.iter().map(|&q| apply_fit(&f, q)).collect::<Vec<_>>() })
        }
        Job::Plate { c, e, units_per_mm, probe } => {
            let f = plate_fit(*c, *e);
            json!({ "fit": fit_json(&f), "problem": plate_problem(&f, *units_per_mm), "moved": probe.iter().map(|&q| apply_fit(&f, q)).collect::<Vec<_>>() })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Value,
        want: Value,
    }

    #[test]
    fn same_edit_math_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/editmath-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 15, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&run(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
