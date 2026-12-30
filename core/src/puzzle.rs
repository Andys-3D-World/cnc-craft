//! PUZZLE-GENERATOR – Zwilling von `src/puzzle.ts`: Raster mit verrückten Punkten, je innere Kante eine Nase aus
//! Bézier-Stücken (Seite, Größe und Lage zufällig mit Startwert wie im Fenster), Umriss Rechteck, rund, Oval oder Herz;
//! bei runden Umrissen werden die Linien auf den um 0,4 mm gewachsenen Umriss beschnitten (nameconnect.rs).
//! Nur Vergleich beim Einfügen (puzzleGen.ts); eingefügt wird weiter, was das Fenster gerechnet hat.
//! Fälle: `tests/fixtures/puzzle-cases.json.gz`.

use crate::contours::{all_but, ALL};
use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::landscape::Rng;
use crate::nameconnect::{clip_lines, grow, ScoreLine, XY};
use crate::ornament::round_rect;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::f64::consts::PI;

/// Umrisse aus contours.rs; in den übrigen blieben am Rand winzige Teile
pub const MORE: [&str; ALL.len() - 3] = all_but(&["heart", "bell", "butterfly"]);

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PuzzleOptions {
    pub w: f64,
    pub h: f64,
    pub cols: f64,
    pub rows: f64,
    pub shape: String,
    pub tab: f64,
    pub jitter: f64,
    pub seed: f64,
    /// Splitter am Rand hängen am Nachbarteil (aus = wie im alten Programm)
    #[serde(default)]
    pub join: bool,
}

const TAB: [[XY; 3]; 6] = [
    [[0.18, 0.0], [0.34, -0.02], [0.38, 0.03]],
    [[0.42, 0.07], [0.4, 0.11], [0.36, 0.16]],
    [[0.3, 0.22], [0.4, 0.27], [0.5, 0.27]],
    [[0.6, 0.27], [0.7, 0.22], [0.64, 0.16]],
    [[0.6, 0.11], [0.58, 0.07], [0.62, 0.03]],
    [[0.66, -0.02], [0.82, 0.0], [1.0, 0.0]],
];

/// Punkte einer Kante von a nach b (ohne a), Nase nach links (side = 1) oder rechts (−1)
fn edge(a: XY, b: XY, side: f64, size: f64, shift: f64) -> Vec<XY> {
    let n = 10;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let map = |[u, v]: XY| -> XY {
        let t = u + shift * jsmath::sin(PI * u);
        let s = v * size * side;
        [a[0] + dx * t - dy * s, a[1] + dy * t + dx * s]
    };
    let mut out = Vec::new();
    let mut p0: XY = [0.0, 0.0];
    for [c1, c2, p3] in TAB {
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let m = 1.0 - t;
            let q = [
                m * m * m * p0[0] + 3.0 * m * m * t * c1[0] + 3.0 * m * t * t * c2[0] + t * t * t * p3[0],
                m * m * m * p0[1] + 3.0 * m * m * t * c1[1] + 3.0 * m * t * t * c2[1] + t * t * t * p3[1],
            ];
            out.push(map(q));
        }
        p0 = p3;
    }
    out
}

fn outline_of(o: &PuzzleOptions) -> Vec<XY> {
    let (w, h) = (o.w, o.h);
    match o.shape.as_str() {
        "rounded" => {
            let r = round_rect(0.0, 0.0, w, h, mn(w, h) * 0.08);
            let ring = &r[0][0];
            ring[..ring.len() - 1].to_vec()
        }
        "oval" => (0..144).map(|i| [w / 2.0 + (w / 2.0) * jsmath::cos((i as f64 / 144.0) * PI * 2.0), h / 2.0 + (h / 2.0) * jsmath::sin((i as f64 / 144.0) * PI * 2.0)]).collect(),
        "heart" => {
            let pts: Vec<XY> = (0..180)
                .map(|i| {
                    let a = (i as f64 / 180.0) * PI * 2.0;
                    let s = jsmath::sin(a);
                    [16.0 * s * s * s, 13.0 * jsmath::cos(a) - 5.0 * jsmath::cos(2.0 * a) - 2.0 * jsmath::cos(3.0 * a) - jsmath::cos(4.0 * a)]
                })
                .collect();
            let y0 = pts.iter().fold(f64::INFINITY, |a, p| mn(a, p[1]));
            let y1 = pts.iter().fold(f64::NEG_INFINITY, |a, p| mx(a, p[1]));
            pts.iter().map(|&[x, y]| [w / 2.0 + (x / 32.0) * w, ((y - y0) / (y1 - y0)) * h]).collect()
        }
        id => crate::contours::sized(id, w, h).unwrap_or_else(|| vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]),
    }
}

pub fn puzzle(o: &PuzzleOptions) -> Value {
    let cols = mx(1.0, js_round(o.cols));
    let rows = mx(1.0, js_round(o.rows));
    let (cw, ch) = (o.w / cols, o.h / rows);
    let cell = mn(cw, ch);
    let mut r = Rng::new(o.seed);
    let jit = mx(0.0, mn(1.0, o.jitter / 100.0));
    let tab = mx(0.6, mn(1.4, o.tab / 100.0));
    let (nc, nr) = (cols as usize, rows as usize);
    let mut p: Vec<Vec<XY>> = Vec::new();
    for i in 0..=nc {
        let mut col = Vec::new();
        for j in 0..=nr {
            let jx = if i > 0 && i < nc { (r.next() - 0.5) * 0.16 * jit * cw } else { 0.0 };
            let jy = if j > 0 && j < nr { (r.next() - 0.5) * 0.16 * jit * ch } else { 0.0 };
            col.push([i as f64 * cw + jx, j as f64 * ch + jy]);
        }
        p.push(col);
    }
    let mut knob = |a: XY, b: XY| -> Vec<XY> {
        let len = hypot2(b[0] - a[0], b[1] - a[1]);
        let size = mn(tab * (1.0 + (r.next() - 0.5) * 0.3 * jit), (0.3 * cell) / (0.27 * len));
        let side = if r.next() < 0.5 { 1.0 } else { -1.0 };
        let shift = (r.next() - 0.5) * 0.16 * jit;
        edge(a, b, side, size, shift)
    };
    let mut lines: Vec<ScoreLine> = Vec::new();
    // jede Kante auch einzeln, falls Splitter an ihren Nachbarn sollen
    let (mut across, mut up) = (vec![vec![vec![]; nc]; nr + 1], vec![vec![vec![]; nr]; nc + 1]);
    for j in 1..nr {
        let mut pts = vec![p[0][j]];
        for i in 0..nc {
            let e = knob(p[i][j], p[i + 1][j]);
            across[j][i] = [&[p[i][j]], &e[..]].concat();
            pts.extend(e);
        }
        lines.push(ScoreLine { pts, closed: false });
    }
    for i in 1..nc {
        let mut pts = vec![p[i][0]];
        for j in 0..nr {
            let e = knob(p[i][j], p[i][j + 1]);
            up[i][j] = [&[p[i][j]], &e[..]].concat();
            pts.extend(e);
        }
        lines.push(ScoreLine { pts, closed: false });
    }
    let outline = outline_of(o);
    if o.join && o.shape != "rect" {
        // kleiner als ein Drittel eines Teils geht leicht verloren
        if let Some((lines, n)) = crate::puzzlejoin::join(&crate::puzzlejoin::Grid { w: o.w, h: o.h, p, across, up }, &outline, 0.3) {
            return json!({ "outline": outline, "lines": lines, "pieceW": cw, "pieceH": ch, "pieces": n });
        }
    }
    let mut out = lines;
    if o.shape != "rect" {
        let mut ring = outline.clone();
        ring.push(outline[0]);
        let region = grow(&vec![vec![ring]], 0.4, false);
        out = clip_lines(&out, &region, 0.0);
    }
    json!({ "outline": outline, "lines": out, "pieceW": cw, "pieceH": ch })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn same(a: &Value, b: &Value, at: &str) {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{at}: {x} vs {y}");
            }
            (Value::Array(x), Value::Array(y)) => {
                assert_eq!(x.len(), y.len(), "{at}: length");
                for (k, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{k}]"));
                }
            }
            (Value::Object(x), Value::Object(y)) => {
                let (mut kx, mut ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
                kx.sort();
                ky.sort();
                assert_eq!(kx, ky, "{at}: keys");
                for (k, p) in x {
                    same(p, &y[k], &format!("{at}.{k}"));
                }
            }
            _ => assert_eq!(a, b, "{at}"),
        }
    }

    #[test]
    fn same_puzzles_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("puzzle-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 15);
        for c in &cases {
            let o: PuzzleOptions = serde_json::from_value(c["o"].clone()).unwrap();
            same(&puzzle(&o), &c["want"], &format!("{}", c["name"]));
        }
        println!("{} puzzles the same as puzzle.ts", cases.len());
    }
    /// the pieces at the edge of a heart or a cat are never tiny, and a rectangle stays as it was
    #[test]
    fn shaped_puzzles_have_no_slivers() {
        let o = |shape: &str, w: f64, cols: f64, rows: f64, seed: f64, join: bool| PuzzleOptions { w, h: 180.0, cols, rows, shape: shape.into(), tab: 100.0, jitter: 50.0, seed, join };
        assert_eq!(puzzle(&o("rect", 200.0, 7.0, 6.0, 3.0, true)), puzzle(&o("rect", 200.0, 7.0, 6.0, 3.0, false)));
        for shape in ["rounded", "oval", "heart"].into_iter().chain(MORE) {
            for (w, cols, rows) in [(200.0, 7.0, 6.0), (100.0, 4.0, 5.0), (300.0, 12.0, 9.0)] {
                for seed in 1..5 {
                    let r = puzzle(&o(shape, w, cols, rows, seed as f64, true));
                    // no number of pieces: some cell was lost on the way
                    let n = r["pieces"].as_u64().unwrap_or_else(|| panic!("{shape} {cols} {seed}")) as f64;
                    assert!(n >= 0.35 * cols * rows && n <= cols * rows, "{shape} {cols}: {n}");
                    // the lines together are no longer than before, and most of them stay
                    let long = |v: &Value| v["lines"].as_array().unwrap().iter().map(|l| serde_json::from_value::<ScoreLine>(l.clone()).unwrap()).map(|l| l.pts.windows(2).map(|e| hypot2(e[1][0] - e[0][0], e[1][1] - e[0][1])).sum::<f64>()).sum::<f64>();
                    let (a, b) = (long(&r), long(&puzzle(&o(shape, w, cols, rows, seed as f64, false))));
                    assert!(a <= b * 1.001 && a > 0.72 * b, "{shape} {cols} {seed}: {a} {b}");
                }
            }
        }
    }
}
