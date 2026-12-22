//! PLATZIEREN – Zwilling der Rechnung in
//!   `src/editor/textOnPath.ts`  Text auf Pfad (Pfad ausrichten, Buchstaben auf die Kurve setzen und drehen)
//!   `src/editor/arrayGeom.ts`   Anordnen im Raster und im Kreis
//!
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: was in die Zeichnung kommt, bestimmt weiter das Fenster
//! (textOnPathTool.ts, editTools.ts). Gemeinsame Fälle: `tests/fixtures/layoutops-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath;
use crate::trim::Pt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::PI;

fn p(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

// =====================================================================
// TEXT AUF PFAD (textOnPath.ts)
// =====================================================================

#[derive(Deserialize)]
pub struct Glyph {
    loops: Vec<Vec<Pt>>,
    #[serde(default)]
    closed: Option<Vec<Option<bool>>>,
}

#[derive(Deserialize)]
pub struct OnPathOptions {
    offset: f64,
    side: String,
    anchor: String,
    spacing: f64,
    distance: f64,
    #[serde(rename = "capHeight")]
    cap_height: f64,
    baseline: f64,
}

fn signed_area(pts: &[Pt]) -> f64 {
    let n = pts.len();
    if n == 0 {
        return 0.0;
    }
    let mut a = 0.0;
    let mut j = n - 1;
    for i in 0..n {
        a += pts[j].x * pts[i].y - pts[i].x * pts[j].y;
        j = i;
    }
    a / 2.0
}

/// Pfad so ausrichten, dass der Text ohne Zutun lesbar ist. Geschlossen: im Uhrzeigersinn, Start ganz oben.
/// Offen: von links nach rechts. flip dreht die Laufrichtung um.
pub fn orient_path(input: &[Pt], closed: bool, flip: bool) -> Vec<Pt> {
    let mut pts = input.to_vec();
    if closed {
        if signed_area(&pts) > 0.0 {
            pts.reverse();
        }
        if flip {
            pts.reverse();
        }
        let top = pts.iter().fold(f64::NEG_INFINITY, |m, q| mx(m, q.y));
        let eps = 1e-6;
        let n = pts.len();
        let at = (0..n).find(|&i| pts[i].y >= top - eps && pts[(i + n - 1) % n].y < top - eps).unwrap_or(0);
        pts = pts[at..].iter().chain(pts[..at].iter()).copied().collect();
        // Flache Oberkante (Rechteck): Start in die Mitte der Kante legen
        if pts.len() > 1 && pts[1].y >= top - eps {
            let mut out = vec![p((pts[0].x + pts[1].x) / 2.0, top)];
            out.extend_from_slice(&pts[1..]);
            out.push(pts[0]);
            pts = out;
        }
        return pts;
    }
    if pts.is_empty() {
        return pts;
    }
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let rtl = b.x < a.x - 1e-9;
    if rtl != flip {
        pts.reverse();
    }
    pts
}

struct Walker {
    list: Vec<Pt>,
    cum: Vec<f64>,
    length: f64,
    closed: bool,
}

impl Walker {
    fn new(pts: &[Pt], closed: bool) -> Self {
        let mut list = pts.to_vec();
        if closed && !pts.is_empty() {
            list.push(pts[0]);
        }
        let mut cum = vec![0.0];
        for i in 1..list.len() {
            let c = cum[i - 1] + hypot2(list[i].x - list[i - 1].x, list[i].y - list[i - 1].y);
            cum.push(c);
        }
        let length = cum[cum.len() - 1];
        Walker { list, cum, length, closed }
    }
    /// Punkt bei Strecke s; offener Pfad: darüber hinaus geht es gerade weiter, geschlossen: im Kreis
    fn at(&self, s_in: f64) -> Pt {
        let (list, cum, length) = (&self.list, &self.cum, self.length);
        // `if (!length)`: 0 und NaN; ohne Punkte gibt das TypeScript {} zurück, damit wird alles NaN
        if list.is_empty() {
            return p(f64::NAN, f64::NAN);
        }
        if length == 0.0 || length.is_nan() {
            return list[0];
        }
        let mut s = s_in;
        if self.closed {
            s = ((s % length) + length) % length;
        }
        let last = list.len() as isize - 2;
        let mut i: isize = if s <= 0.0 {
            0
        } else if s >= length {
            last.max(0)
        } else {
            let (mut lo, mut hi) = (0usize, cum.len() - 1);
            while hi - lo > 1 {
                let m = (lo + hi) >> 1;
                if cum[m] <= s {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            lo as isize
        };
        while i < last && cum[i as usize + 1] - cum[i as usize] < 1e-12 {
            i += 1;
        }
        while i > 0 && cum[i as usize + 1] - cum[i as usize] < 1e-12 {
            i -= 1;
        }
        let i = i as usize;
        let d = cum[i + 1] - cum[i];
        let seg = if d == 0.0 || d.is_nan() { 1.0 } else { d };
        let u = (s - cum[i]) / seg;
        p(list[i].x + (list[i + 1].x - list[i].x) * u, list[i].y + (list[i + 1].y - list[i].y) * u)
    }
}

fn x_range(g: &Glyph) -> Option<(f64, f64)> {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for l in &g.loops {
        for q in l {
            if q.x < lo {
                lo = q.x;
            }
            if q.x > hi {
                hi = q.x;
            }
        }
    }
    if lo == f64::INFINITY {
        None
    } else {
        Some((lo, hi))
    }
}

/// Buchstaben setzen; Ergebnis wie `OnPathResult` (loops, textLength, pathLength, overflow)
pub fn layout_on_path(glyphs: &[Glyph], path: &[Pt], closed: bool, o: &OnPathOptions) -> Value {
    let w = Walker::new(path, closed);
    let ranges: Vec<Option<(f64, f64)>> = glyphs.iter().map(x_range).collect();
    let used: Vec<(f64, f64)> = ranges.iter().flatten().copied().collect();
    let mut loops: Vec<Value> = Vec::new();
    if used.is_empty() || w.length <= 0.0 {
        return json!({ "loops": loops, "textLength": 0, "pathLength": w.length, "overflow": false });
    }
    let first = used.iter().fold(f64::INFINITY, |m, r| mn(m, r.0));
    let last = used.iter().fold(f64::NEG_INFINITY, |m, r| mx(m, r.1));
    let last_index = ranges.iter().enumerate().fold(0usize, |n, (i, r)| if r.is_some() { i } else { n });
    let first_index = ranges.iter().position(|r| r.is_some()).unwrap_or(0);
    let text_length = last - first + o.spacing * (last_index as f64 - first_index as f64);
    let start_at = o.offset
        - if o.anchor == "center" {
            text_length / 2.0
        } else if o.anchor == "end" {
            text_length
        } else {
            0.0
        };
    let lift = if o.side == "above" { o.distance - o.baseline } else { -o.distance - o.cap_height - o.baseline };

    for (i, g) in glyphs.iter().enumerate() {
        let Some(r) = ranges[i] else { continue };
        let mid = (r.0 + r.1) / 2.0;
        let s = start_at + (mid - first) + o.spacing * (i as f64 - first_index as f64);
        let half = mx((r.1 - r.0) / 2.0, 1e-6);
        let (c, a, b) = (w.at(s), w.at(s - half), w.at(s + half));
        let (mut tx, mut ty) = (b.x - a.x, b.y - a.y);
        let n = hypot2(tx, ty);
        if n < 1e-9 {
            tx = 1.0;
            ty = 0.0;
        } else {
            tx /= n;
            ty /= n;
        }
        for (k, lp) in g.loops.iter().enumerate() {
            let cl = g.closed.as_ref().and_then(|v| v.get(k).copied().flatten()).unwrap_or(true);
            let pts: Vec<Pt> = lp
                .iter()
                .map(|q| {
                    let (dx, dy) = (q.x - mid, q.y + lift);
                    p(c.x + tx * dx - ty * dy, c.y + ty * dx + tx * dy)
                })
                .collect();
            loops.push(json!({ "closed": cl, "pts": pts }));
        }
    }
    let overflow = if closed { text_length > w.length } else { start_at < -1e-6 || start_at + text_length > w.length + 1e-6 };
    json!({ "loops": loops, "textLength": text_length, "pathLength": w.length, "overflow": overflow })
}

// =====================================================================
// ANORDNEN (arrayGeom.ts)
// =====================================================================

/// Abstand von Kopie zu Kopie: "gap" = freier Raum zwischen den Teilen, "pitch" = Mitte zu Mitte
fn grid_step(mode: &str, size: f64, value: f64) -> f64 {
    if mode == "gap" {
        size + value
    } else {
        value
    }
}

/// Alle Kopien eines Rasters (ohne das Original an 0, 0)
pub fn grid_offsets(cols: f64, rows: f64, step_x: f64, step_y: f64) -> Vec<Value> {
    let mut out = Vec::new();
    let mut row = 0.0;
    while row < rows {
        let mut col = 0.0;
        while col < cols {
            if !(col == 0.0 && row == 0.0) {
                out.push(json!({ "col": col, "row": row, "dx": col * step_x, "dy": row * step_y }));
            }
            col += 1.0;
        }
        row += 1.0;
    }
    out
}

/// Versetzt: jede zweite Reihe um einen halben Schritt nach rechts (Ziegel, Waben)
pub fn staggered_offsets(cols: f64, rows: f64, step_x: f64, step_y: f64) -> Vec<Value> {
    let mut out = grid_offsets(cols, rows, step_x, step_y);
    for q in &mut out {
        if q["row"].as_f64().unwrap_or(0.0) % 2.0 == 1.0 {
            q["dx"] = json!(q["dx"].as_f64().unwrap_or(0.0) + step_x / 2.0);
        }
    }
    out
}

/// Waben: Reihen so dicht, dass sich runde Teile in den Lücken der Reihe davor berühren würden (bei Abstand 0).
/// Höhere Teile (Sechseck mit Spitze nach oben) brauchen drei Viertel ihrer Höhe.
fn honey_steps(spacing: &str, size_x: f64, size_y: f64, gap: f64) -> (f64, f64) {
    let k = 3f64.sqrt() / 2.0;
    let step = grid_step(spacing, size_x, gap);
    let row = step * k;
    (step, if spacing == "gap" { row.max(size_y * 0.75 + gap * k) } else { row })
}

/// Winkelschritt: voller Kreis = gleichmäßig verteilt ohne Doppel am Ende, Teilkreis = von Anfang bis Ende
fn polar_step(count: f64, total_rad: f64) -> f64 {
    if count < 2.0 {
        return 0.0;
    }
    if total_rad.abs() >= PI * 2.0 - 1e-9 {
        total_rad / count
    } else {
        total_rad / (count - 1.0)
    }
}

/// Alle Kopien um einen Mittelpunkt (count zählt das Original mit)
pub fn polar_placements(count: f64, cx: f64, cy: f64, from: Pt, total_rad: f64) -> Vec<Value> {
    let step = polar_step(count, total_rad);
    let mut out = Vec::new();
    let mut i = 1.0;
    while i < count {
        let a = step * i;
        let (c, s) = (jsmath::cos(a), jsmath::sin(a));
        let (rx, ry) = (from.x - cx, from.y - cy);
        out.push(json!({ "index": i, "angle": a, "dx": cx + rx * c - ry * s - from.x, "dy": cy + rx * s + ry * c - from.y }));
        i += 1.0;
    }
    out
}

// =====================================================================
// AUFTRAG VOM FENSTER
// =====================================================================

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    /// Pfad wie gezeichnet; ausgerichtet wird hier (orientPath), dann gesetzt (layoutOnPath)
    #[serde(rename = "textOnPath")]
    TextOnPath { glyphs: Vec<Glyph>, path: Vec<Pt>, closed: bool, flip: bool, o: OnPathOptions },
    #[serde(rename = "grid")]
    Grid {
        spacing: String,
        #[serde(rename = "sizeX")]
        size_x: f64,
        #[serde(rename = "sizeY")]
        size_y: f64,
        #[serde(rename = "gapX")]
        gap_x: f64,
        #[serde(rename = "gapY")]
        gap_y: f64,
        cols: f64,
        rows: f64,
    },
    /// jede zweite Reihe versetzt, Abstand in X und Y wie beim Raster
    #[serde(rename = "brick")]
    Brick {
        spacing: String,
        #[serde(rename = "sizeX")]
        size_x: f64,
        #[serde(rename = "sizeY")]
        size_y: f64,
        #[serde(rename = "gapX")]
        gap_x: f64,
        #[serde(rename = "gapY")]
        gap_y: f64,
        cols: f64,
        rows: f64,
    },
    /// jede zweite Reihe versetzt, der Abstand der Reihen ergibt sich aus gapX
    #[serde(rename = "honey")]
    Honey {
        spacing: String,
        #[serde(rename = "sizeX")]
        size_x: f64,
        #[serde(rename = "sizeY")]
        size_y: f64,
        #[serde(rename = "gapX")]
        gap_x: f64,
        cols: f64,
        rows: f64,
    },
    #[serde(rename = "polar")]
    Polar {
        count: f64,
        cx: f64,
        cy: f64,
        from: Pt,
        #[serde(rename = "totalRad")]
        total_rad: f64,
    },
}

/// Einzelschritte für das Fenster (WebAssembly) und die Tests: op "orient" (Pfad ausrichten), "layout" (Buchstaben auf
/// einen schon ausgerichteten Pfad setzen)
#[allow(dead_code)] // die App braucht es nicht
pub fn parts(a: &Value) -> Result<Value, String> {
    fn get<T: serde::de::DeserializeOwned>(a: &Value, k: &str) -> Result<T, String> {
        serde_json::from_value(a.get(k).cloned().unwrap_or(Value::Null)).map_err(|e| format!("{k}: {e}"))
    }
    match a.get("op").and_then(|v| v.as_str()) {
        Some("orient") => Ok(json!(orient_path(&get::<Vec<Pt>>(a, "path")?, get(a, "closed")?, get(a, "flip")?))),
        Some("layout") => Ok(layout_on_path(&get::<Vec<Glyph>>(a, "glyphs")?, &get::<Vec<Pt>>(a, "path")?, get(a, "closed")?, &get(a, "o")?)),
        _ => Err("op".into()),
    }
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::TextOnPath { glyphs, path, closed, flip, o } => layout_on_path(glyphs, &orient_path(path, *closed, *flip), *closed, o),
        Job::Grid { spacing, size_x, size_y, gap_x, gap_y, cols, rows } => {
            json!(grid_offsets(*cols, *rows, grid_step(spacing, *size_x, *gap_x), grid_step(spacing, *size_y, *gap_y)))
        }
        Job::Brick { spacing, size_x, size_y, gap_x, gap_y, cols, rows } => {
            json!(staggered_offsets(*cols, *rows, grid_step(spacing, *size_x, *gap_x), grid_step(spacing, *size_y, *gap_y)))
        }
        Job::Honey { spacing, size_x, size_y, gap_x, cols, rows } => {
            let (sx, sy) = honey_steps(spacing, *size_x, *size_y, *gap_x);
            json!(staggered_offsets(*cols, *rows, sx, sy))
        }
        Job::Polar { count, cx, cy, from, total_rad } => json!(polar_placements(*count, *cx, *cy, *from, *total_rad)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    fn spots(job: Value) -> Vec<(f64, f64)> {
        let r = run(&serde_json::from_value::<Job>(job).unwrap());
        r.as_array().unwrap().iter().map(|q| (q["dx"].as_f64().unwrap(), q["dy"].as_f64().unwrap())).collect()
    }

    /// von Hand: Teile 10 × 4 mit 2 mm Luft, 2 Spalten, 3 Reihen → Schritt 12 und 6, die mittlere Reihe um 6 versetzt
    #[test]
    fn bricks_shift_every_second_row() {
        let j = json!({ "op": "brick", "spacing": "gap", "sizeX": 10, "sizeY": 4, "gapX": 2, "gapY": 2, "cols": 2, "rows": 3 });
        assert_eq!(spots(j), vec![(12.0, 0.0), (6.0, 6.0), (18.0, 6.0), (0.0, 12.0), (12.0, 12.0)]);
    }

    /// von Hand: Kreise Ø 10 mit 2 mm Luft → alle Nachbarn sind 12 mm auseinander, auch schräg
    #[test]
    fn honeycomb_neighbours_have_the_same_distance() {
        let j = json!({ "op": "honey", "spacing": "gap", "sizeX": 10, "sizeY": 10, "gapX": 2, "cols": 2, "rows": 2 });
        let s = spots(j);
        assert_eq!(s[0], (12.0, 0.0));
        for (x, y) in [(s[1].0, s[1].1), (s[1].0 - 12.0, s[1].1)] {
            assert!((x.hypot(y) - 12.0).abs() < 1e-9, "{x} {y}");
        }
        // Sechseck mit Spitze nach oben: 10 breit, 11,547 hoch – die Reihen greifen ineinander, ohne sich zu berühren
        let j = json!({ "op": "honey", "spacing": "gap", "sizeX": 10, "sizeY": 10.0 * 2.0 / 3f64.sqrt(), "gapX": 0, "cols": 1, "rows": 2 });
        assert!((spots(j)[0].1 - 8.660254).abs() < 1e-5);
    }

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Value,
        want: Value,
    }

    #[test]
    fn parts_orient_and_layout() {
        let rtl = json!({ "op": "orient", "path": [{ "x": 100, "y": 0 }, { "x": 0, "y": 0 }], "closed": false, "flip": false });
        assert_eq!(parts(&rtl).unwrap()[0]["x"], json!(0.0));
        assert!(parts(&json!({ "op": "x" })).is_err());
    }
    #[test]
    fn same_layout_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/layoutops-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 20, "too few cases: {}", cases.len());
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
