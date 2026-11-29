//! BEARBEITEN-RECHNUNGEN – Zwilling von
//!   `src/editor/bezierCore.ts`  Bézier-Knoten → Punkte (Kurve zeichnen, Punkte bearbeiten)
//!   `src/editor/distribute.ts`  gleichmäßig verteilen (gleiche Lücken)
//!
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: was in die Zeichnung kommt, bestimmt weiter das Fenster
//! (bezier.ts, commands.ts). Gemeinsame Fälle: `tests/fixtures/editmath-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::trim::Pt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::cmp::Ordering;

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
// AUFTRAG VOM FENSTER
// =====================================================================

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    #[serde(rename = "flatten")]
    Flatten { nodes: Vec<BezNode>, closed: bool },
    #[serde(rename = "distribute")]
    Distribute { items: Vec<Extent> },
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::Flatten { nodes, closed } => json!(flatten(nodes, *closed)),
        Job::Distribute { items } => match distribute_deltas(items) {
            Some((deltas, gap)) => json!({ "deltas": deltas, "gap": gap }),
            None => Value::Null,
        },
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
