//! GEBURTSBUCHSTABE – Zwilling von `src/birthLetter.ts` (layoutBirth mit Raster und Summentabelle, placeBox,
//! widestBand; die gezeichneten Symbole und Motive iconLines, dividerLines, fitLines).
//!
//! Aufteilung im Buchstaben: Name im breitesten waagerechten Streifen, Datum darunter, darunter ein Trenner, eigene
//! Bilder so groß wie möglich, Geburtsdaten dorthin, wo am meisten Abstand ist, kleine Motive füllen den Rest.
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: was eingefügt wird, bestimmt weiter das Fenster
//! (editor/birthLetterGen.ts). Gemeinsame Fälle: `tests/fixtures/birthletter-cases.json.gz`.
//! Die Symbole zeichnet das Fenster noch selbst; hier sind sie nur im Test geprüft (für den Umzug später).
#![cfg_attr(not(test), allow(dead_code))]

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath;
use crate::polyclip::Multi;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::f64::consts::PI;

type XY = [f64; 2];

fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Bx {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Line {
    pub pts: Vec<XY>,
    pub closed: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Size {
    #[serde(deserialize_with = "nan_num")]
    pub w: f64,
    #[serde(deserialize_with = "nan_num")]
    pub h: f64,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LayoutInput {
    pub letter: Multi,
    #[serde(deserialize_with = "nan_num")]
    pub height: f64,
    #[serde(deserialize_with = "nan_num")]
    pub margin: f64,
    #[serde(deserialize_with = "nan_num")]
    pub name_ratio: f64,
    #[serde(deserialize_with = "nan_num")]
    pub name_size: f64,
    #[serde(deserialize_with = "nan_num")]
    pub date_ratio: f64,
    #[serde(deserialize_with = "nan_num")]
    pub date_size: f64,
    pub infos: Vec<Size>,
    pub images: Vec<Option<f64>>,
    #[serde(deserialize_with = "nan_num")]
    pub image_max: f64,
    #[serde(deserialize_with = "nan_num")]
    pub motifs: f64,
    #[serde(deserialize_with = "nan_num")]
    pub motif_size: f64,
}

// ---------- Raster der Fläche ----------

struct Grid {
    x0: f64,
    y0: f64,
    cell: f64,
    nx: f64,
    ny: f64,
    sat: Vec<i32>, // Anzahl Zellen AUSSERHALB
}
impl Grid {
    /// Eintrag der Summentabelle; außerhalb (in JS undefined → NaN) = None
    fn at(&self, idx: f64) -> Option<i32> {
        if idx >= 0.0 && idx.fract() == 0.0 && idx < self.sat.len() as f64 {
            Some(self.sat[idx as usize])
        } else {
            None
        }
    }
    /// s[a] - s[b] - s[c] + s[d] === 0
    fn zero(&self, a: f64, b: f64, c: f64, d: f64) -> bool {
        match (self.at(a), self.at(b), self.at(c), self.at(d)) {
            (Some(a), Some(b), Some(c), Some(d)) => a - b - c + d == 0,
            _ => false,
        }
    }
}

fn inside(m: &Multi, x: f64, y: f64) -> bool {
    let mut c = false;
    for poly in m {
        for r in poly {
            let n = r.len();
            let mut j = n.wrapping_sub(1);
            for i in 0..n {
                let ([xi, yi], [xj, yj]) = (r[i], r[j]);
                if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                    c = !c;
                }
                j = i;
            }
        }
    }
    c
}

fn make_grid(m: &Multi, cell: f64) -> Grid {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for poly in m {
        for &[x, y] in poly.first().map(|r| r.as_slice()).unwrap_or(&[]) {
            x0 = mn(x0, x);
            x1 = mx(x1, x);
            y0 = mn(y0, y);
            y1 = mx(y1, y);
        }
    }
    let nx = mx(1.0, ((x1 - x0) / cell).ceil());
    let ny = mx(1.0, ((y1 - y0) / cell).ceil());
    let len = (nx + 1.0) * (ny + 1.0);
    let mut sat = vec![0i32; if len.is_finite() && len > 0.0 { len as usize } else { 0 }];
    let w = nx + 1.0;
    let mut j = 0.0;
    while j < ny {
        let mut row = 0;
        let mut i = 0.0;
        while i < nx {
            // Zelle zählt als innen, wenn Mitte und alle vier Ecken innen liegen (sicher, auch an schrägen Kanten)
            let (cx, cy) = (x0 + i * cell, y0 + j * cell);
            let ok = inside(m, cx + cell / 2.0, cy + cell / 2.0)
                && inside(m, cx, cy)
                && inside(m, cx + cell, cy)
                && inside(m, cx, cy + cell)
                && inside(m, cx + cell, cy + cell);
            row += if ok { 0 } else { 1 };
            let above = sat[(j * w + i + 1.0) as usize];
            sat[((j + 1.0) * w + i + 1.0) as usize] = above + row;
            i += 1.0;
        }
        j += 1.0;
    }
    Grid { x0, y0, cell, nx, ny, sat }
}

/// liegt das Rechteck (plus Rand) ganz in der Fläche?
fn box_fits(g: &Grid, b: &Bx, margin: f64) -> bool {
    let i0 = ((b.x - margin - g.x0) / g.cell).floor();
    let j0 = ((b.y - margin - g.y0) / g.cell).floor();
    let i1 = ((b.x + b.w + margin - g.x0) / g.cell).ceil();
    let j1 = ((b.y + b.h + margin - g.y0) / g.cell).ceil();
    if i0 < 0.0 || j0 < 0.0 || i1 > g.nx || j1 > g.ny {
        return false;
    }
    let w = g.nx + 1.0;
    g.zero(j1 * w + i1, j0 * w + i1, j1 * w + i0, j0 * w + i0)
}

fn box_dist(a: &Bx, b: &Bx) -> f64 {
    let dx = mx(0.0, mx(a.x, b.x) - mn(a.x + a.w, b.x + b.w));
    let dy = mx(0.0, mx(a.y, b.y) - mn(a.y + a.h, b.y + b.h));
    hypot2(dx, dy)
}

/// Rechteck w × h dorthin setzen, wo es ganz in die Fläche passt und am weitesten von allem Belegten entfernt ist
/// (mindestens `gap`). None = passt nirgends.
fn place_box(g: &Grid, occupied: &[Bx], w: f64, h: f64, margin: f64, gap: f64) -> Option<Bx> {
    let (mut best, mut best_d): (Option<Bx>, f64) = (None, -1.0);
    let (cx, cy) = (g.x0 + g.nx * g.cell / 2.0, g.y0 + g.ny * g.cell / 2.0);
    let mut j = 0.0;
    while j * g.cell + h <= g.ny * g.cell {
        let mut i = 0.0;
        while i * g.cell + w <= g.nx * g.cell {
            let b = Bx { x: g.x0 + i * g.cell, y: g.y0 + j * g.cell, w, h };
            i += 1.0;
            if !box_fits(g, &b, margin) {
                continue;
            }
            let mut d = f64::INFINITY;
            for o in occupied {
                d = mn(d, box_dist(&b, o));
            }
            if d < gap {
                continue;
            }
            // gleich weit weg: lieber näher an der Mitte (ruhigeres Bild)
            let score = mn(d, 1e6) - 1e-3 * hypot2(b.x + w / 2.0 - cx, b.y + h / 2.0 - cy);
            if score > best_d {
                best_d = score;
                best = Some(b);
            }
        }
        j += 1.0;
    }
    best
}

/// Breitester waagerechter Streifen für einen Text mit Seitenverhältnis ratio (Breite/Höhe): größtmögliche Texthöhe
/// bis hMax. Bei gleicher Größe gewinnt der Streifen näher an `preferY`.
fn widest_band(g: &Grid, ratio: f64, h_max: f64, margin: f64, prefer_y: f64) -> Option<Bx> {
    let (mut best, mut best_score): (Option<Bx>, f64) = (None, f64::NEG_INFINITY);
    let w = g.nx + 1.0;
    for k in 0..8 {
        let h = h_max * (1.0 - k as f64 * 0.08);
        let rows = ((h + 2.0 * margin) / g.cell).ceil();
        let mut j = 0.0;
        while j + rows <= g.ny {
            // Spalten, die über die ganze Streifenhöhe innen sind → längster Lauf
            let (mut run, mut best_run, mut best_end) = (0.0, 0.0, 0.0);
            let mut i = 0.0;
            while i < g.nx {
                let out0 = g.zero((j + rows) * w + i + 1.0, j * w + i + 1.0, (j + rows) * w + i, j * w + i);
                run = if out0 { run + 1.0 } else { 0.0 };
                if run > best_run {
                    best_run = run;
                    best_end = i + 1.0;
                }
                i += 1.0;
            }
            let run_w = best_run * g.cell - 2.0 * margin;
            if run_w <= 0.0 {
                j += 1.0;
                continue;
            }
            let th = mn(h, run_w / ratio);
            let tw = th * ratio;
            let y = g.y0 + j * g.cell + margin + (h - th) / 2.0;
            let score = th - 1e-3 * (y + th / 2.0 - prefer_y).abs();
            if score > best_score {
                best_score = score;
                let xr0 = g.x0 + (best_end - best_run) * g.cell + margin;
                best = Some(Bx { x: xr0 + (run_w - tw) / 2.0, y, w: tw, h: th });
            }
            j += 1.0;
        }
    }
    best
}

// ---------- Aufteilung ----------

pub fn layout_birth(inp: &LayoutInput) -> Value {
    let big_h = inp.height;
    let mut warnings: Vec<&str> = Vec::new();
    let g = make_grid(&inp.letter, mx(0.4, big_h / 160.0));
    let mut occ: Vec<Bx> = Vec::new();
    let gap = big_h * 0.015;
    let (mut name, mut date, mut divider): (Option<Bx>, Option<Bx>, Option<Bx>) = (None, None, None);
    if inp.name_ratio > 0.0 {
        // Platz für Datum + Trenner unter dem Namen gleich mit reservieren: Streifen etwas höher suchen
        name = widest_band(&g, inp.name_ratio, big_h * inp.name_size / 100.0, inp.margin, g.y0 + g.ny * g.cell * 0.55);
        if let Some(n) = name {
            occ.push(n);
        }
        if !name.is_some_and(|n| !(n.h < 5.0)) {
            warnings.push("birth.warnName");
        }
    }
    if inp.date_ratio > 0.0 {
        let dh = big_h * inp.date_size / 100.0;
        let dw = dh * inp.date_ratio;
        if let Some(nm) = name {
            // unter dem Namen: erst mittig, dann seitlich verschoben, dann etwas kleiner (bis 70 %)
            let mut k = 1.0;
            'search: while k >= 0.69 {
                let (w, h) = (dw * k, dh * k);
                for step in 0..=12 {
                    let sgns: &[f64] = if step != 0 { &[1.0, -1.0] } else { &[1.0] };
                    for &sgn in sgns {
                        let b = Bx { x: nm.x + nm.w / 2.0 - w / 2.0 + sgn * step as f64 * w / 24.0, y: nm.y - gap - h, w, h };
                        if box_fits(&g, &b, inp.margin * 0.5) {
                            date = Some(b);
                            break 'search;
                        }
                    }
                }
                k -= 0.1;
            }
        }
        if date.is_none() {
            date = place_box(&g, &occ, dw, dh, inp.margin, gap);
        }
        if let Some(d) = date {
            occ.push(d);
            let di = occ.len() - 1;
            let (vh, vw) = (dh * 0.9, mn(dw * 1.2, dh * 7.0));
            let v = Bx { x: d.x + d.w / 2.0 - vw / 2.0, y: d.y - gap * 0.6 - vh, w: vw, h: vh };
            if box_fits(&g, &v, inp.margin * 0.5) && !occ.iter().enumerate().any(|(k, o)| box_dist(o, &v) < 1e-9 && k != di) {
                divider = Some(v);
                occ.push(v);
            }
        } else {
            warnings.push("birth.warnDate");
        }
    }
    let mut images: Vec<Option<Bx>> = Vec::new();
    for &ratio in &inp.images {
        let ratio = ratio.unwrap_or(f64::NAN);
        let mut found = None;
        let mut s = big_h * inp.image_max / 100.0;
        while s >= mx(big_h * 0.1, 8.0) {
            // kleiner als 8 mm lohnt kein Bild
            let (w, h) = if ratio > 1.0 { (s / ratio, s) } else { (s, s * ratio) };
            if let Some(b) = place_box(&g, &occ, w, h, inp.margin, gap) {
                occ.push(b);
                found = Some(b);
                break;
            }
            s *= 0.9;
        }
        if found.is_none() {
            warnings.push("birth.warnImage");
        }
        images.push(found);
    }
    let mut infos: Vec<Option<Bx>> = Vec::new();
    for sz in &inp.infos {
        // passt es nicht, etwas kleiner versuchen (bis 60 %)
        let mut found = None;
        let mut k = 1.0;
        while k >= 0.6 {
            if let Some(b) = place_box(&g, &occ, sz.w * k, sz.h * k, inp.margin, gap) {
                occ.push(b);
                found = Some(b);
                break;
            }
            k -= 0.1;
        }
        if found.is_none() {
            warnings.push("birth.warnInfo");
        }
        infos.push(found);
    }
    let mut motifs: Vec<Bx> = Vec::new();
    let mut n = 0.0;
    while n < inp.motifs {
        let Some(b) = place_box(&g, &occ, inp.motif_size, inp.motif_size, inp.margin * 0.6, mx(gap, inp.motif_size * 0.6)) else { break };
        occ.push(b);
        motifs.push(b);
        n += 1.0;
    }
    json!({ "name": name, "date": date, "divider": divider, "infos": infos, "images": images, "motifs": motifs, "warnings": warnings })
}

// ---------- Symbole und Motive – im Feld 0 … 1 (Y nach oben), Linien zum Gravieren ----------

fn cos(x: f64) -> f64 {
    jsmath::cos(x)
}
fn sin(x: f64) -> f64 {
    jsmath::sin(x)
}

fn arc(cx: f64, cy: f64, rx: f64, ry: f64, a0: f64, a1: f64, n: usize) -> Vec<XY> {
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f64 / n as f64;
            [cx + rx * cos(a), cy + ry * sin(a)]
        })
        .collect()
}
fn ring(cx: f64, cy: f64, rx: f64, ry: f64, n: usize) -> Line {
    Line { pts: arc(cx, cy, rx, ry, 0.0, 2.0 * PI, n), closed: true }
}
fn rot(pts: &[XY], cx: f64, cy: f64, a: f64) -> Vec<XY> {
    pts.iter().map(|&[x, y]| [cx + (x - cx) * cos(a) - (y - cy) * sin(a), cy + (x - cx) * sin(a) + (y - cy) * cos(a)]).collect()
}
fn open(pts: Vec<XY>) -> Line {
    Line { pts, closed: false }
}
fn closed(pts: Vec<XY>) -> Line {
    Line { pts, closed: true }
}

fn heart() -> Vec<Line> {
    let mut pts: Vec<XY> = (0..48)
        .map(|i| {
            let t = 2.0 * PI * i as f64 / 48.0;
            [
                0.5 + 0.48 * jsmath::pow(sin(t), 3.0),
                0.47 + 0.4 * (13.0 * cos(t) - 5.0 * cos(2.0 * t) - 2.0 * cos(3.0 * t) - cos(4.0 * t)) / 16.0,
            ]
        })
        .collect();
    pts.push(pts[0]);
    vec![closed(pts)]
}

fn star() -> Vec<Line> {
    let mut pts: Vec<XY> = (0..10)
        .map(|i| {
            let a = PI / 2.0 + i as f64 * PI / 5.0;
            let r = if i % 2 == 1 { 0.2 } else { 0.5 };
            [0.5 + r * cos(a), 0.47 + r * sin(a)]
        })
        .collect();
    pts.push(pts[0]);
    vec![closed(pts)]
}

fn leaf() -> Vec<Line> {
    // Blatt schräg: zwei Bögen, Mittelrippe, drei Adern je Seite
    let a = arc(0.85, 0.5, 0.5, 0.5, PI * 0.75, PI * 1.25, 16);
    let b = arc(0.15, 0.5, 0.5, 0.5, -PI * 0.25, PI * 0.25, 16);
    let mut body = a.clone();
    body.extend_from_slice(&b[1..]);
    body.push(a[0]);
    let r = |p: &[XY]| rot(p, 0.5, 0.5, -PI / 4.0);
    let mut lines = vec![closed(r(&body)), open(r(&[[0.5, 0.15], [0.5, 0.92]]))];
    for y in [0.35, 0.5, 0.65] {
        lines.push(open(r(&[[0.5, y], [0.38, y + 0.1]])));
        lines.push(open(r(&[[0.5, y], [0.62, y + 0.1]])));
    }
    lines
}

fn flower() -> Vec<Line> {
    let mut lines = vec![ring(0.5, 0.5, 0.11, 0.11, 20)];
    for k in 0..5 {
        let a = PI / 2.0 + k as f64 * 2.0 * PI / 5.0;
        lines.push(closed(rot(&arc(0.5, 0.75, 0.13, 0.2, 0.0, 2.0 * PI, 24), 0.5, 0.5, a - PI / 2.0)));
    }
    lines
}

fn butterfly() -> Vec<Line> {
    let w = |cx: f64, cy: f64, rx: f64, ry: f64, a: f64| closed(rot(&arc(cx, cy, rx, ry, 0.0, 2.0 * PI, 28), cx, cy, a));
    vec![
        w(0.3, 0.62, 0.2, 0.15, 0.5),
        w(0.7, 0.62, 0.2, 0.15, -0.5),
        w(0.34, 0.33, 0.13, 0.1, -0.5),
        w(0.66, 0.33, 0.13, 0.1, 0.5),
        open(vec![[0.5, 0.2], [0.5, 0.75]]),
        open(vec![[0.5, 0.75], [0.42, 0.92]]),
        open(vec![[0.5, 0.75], [0.58, 0.92]]),
    ]
}

fn clock() -> Vec<Line> {
    let mut l1 = arc(0.24, 0.8, 0.13, 0.1, 0.0, PI, 12);
    l1.push([0.11, 0.8]);
    let mut l2 = arc(0.76, 0.8, 0.13, 0.1, 0.0, PI, 12);
    l2.push([0.63, 0.8]);
    vec![
        ring(0.5, 0.45, 0.33, 0.33, 40),
        open(vec![[0.5, 0.45], [0.5, 0.65]]),
        open(vec![[0.5, 0.45], [0.64, 0.38]]),
        closed(l1),
        closed(l2),
        open(vec![[0.3, 0.17], [0.2, 0.04]]),
        open(vec![[0.7, 0.17], [0.8, 0.04]]),
    ]
}

fn ruler() -> Vec<Line> {
    let r = |p: &[XY]| rot(p, 0.5, 0.5, PI / 9.0);
    let mut lines = vec![closed(r(&[[0.02, 0.36], [0.98, 0.36], [0.98, 0.64], [0.02, 0.64], [0.02, 0.36]]))];
    for i in 1..10 {
        let x = 0.02 + i as f64 * 0.096;
        lines.push(open(r(&[[x, 0.64], [x, if i % 5 == 0 { 0.46 } else { 0.54 }]])));
    }
    lines
}

fn scale() -> Vec<Line> {
    // Gewicht (wie ein Kilo-Gewicht): Trapez mit Griff, kleines Herz in der Mitte
    let body = closed(vec![[0.1, 0.06], [0.9, 0.06], [0.74, 0.62], [0.26, 0.62], [0.1, 0.06]]);
    let handle = open(arc(0.5, 0.75, 0.15, 0.15, -0.3, PI + 0.3, 20));
    let h: Vec<XY> = heart()[0].pts.iter().map(|&[x, y]| [0.38 + x * 0.24, 0.22 + y * 0.24]).collect();
    vec![body, handle, closed(h)]
}

fn feet() -> Vec<Line> {
    let foot = |dx: f64, flip: f64| -> Vec<Line> {
        let mut out = vec![closed(rot(&arc(dx, 0.32, 0.13, 0.27, 0.0, 2.0 * PI, 28), dx, 0.32, flip * 0.12))];
        for (tx, ty, r) in [(-0.09, 0.66, 0.045), (-0.03, 0.71, 0.04), (0.03, 0.72, 0.037), (0.08, 0.7, 0.033), (0.12, 0.65, 0.03)] {
            out.push(ring(dx + flip * tx, ty, r, r, 14));
        }
        out
    };
    let mut l = foot(0.28, -1.0);
    l.extend(foot(0.72, 1.0));
    l
}

/// Umriss aus contours.rs, mittig im Feld
fn contour(kind: &str) -> Vec<Line> {
    let r = crate::contours::contour(kind, 0.94).unwrap_or_default();
    let b = crate::motifs::bounds(&r);
    vec![closed(r.iter().chain(r.first()).map(|q| [q[0] + 0.5 - (b[0] + b[2]) / 2.0, q[1] + 0.5 - (b[1] + b[3]) / 2.0]).collect())]
}
pub fn icon_lines(kind: &str) -> Vec<Line> {
    match kind {
        "clock" => clock(),
        "ruler" => ruler(),
        "scale" => scale(),
        "feet" => feet(),
        "heart" => heart(),
        "star" => star(),
        "leaf" => leaf(),
        "flower" => flower(),
        "butterfly" => butterfly(),
        _ if crate::contours::ALL.contains(&kind) => contour(kind),
        _ => butterfly(),
    }
}

/// Trenner unter dem Datum: Linie – Herz – Linie, im Feld w × h
pub fn divider_lines(w: f64, h: f64) -> Vec<Line> {
    let (hs, hx) = (h, w / 2.0 - h / 2.0);
    let hrt: Vec<XY> = heart()[0].pts.iter().map(|&[x, y]| [hx + x * hs, y * hs]).collect();
    vec![open(vec![[0.0, h / 2.0], [hx - h * 0.4, h / 2.0]]), closed(hrt), open(vec![[hx + hs + h * 0.4, h / 2.0], [w, h / 2.0]])]
}

/// Linien ins Rechteck b setzen (Feld 0 … 1 → b)
pub fn fit_lines(lines: &[Line], b: &Bx) -> Vec<Line> {
    let s = mn(b.w, b.h);
    let (ox, oy) = (b.x + (b.w - s) / 2.0, b.y + (b.h - s) / 2.0);
    lines.iter().map(|l| Line { closed: l.closed, pts: l.pts.iter().map(|&[x, y]| [ox + x * s, oy + y * s]).collect() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use std::io::Read;

    #[test]
    fn same_birth_letters_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("birthletter-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        for c in all["icons"].as_array().unwrap() {
            let got = json!(icon_lines(c["kind"].as_str().unwrap()));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "icon {}", c["kind"]);
        }
        for c in all["dividers"].as_array().unwrap() {
            let got = json!(divider_lines(c["w"].as_f64().unwrap(), c["h"].as_f64().unwrap()));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "divider {} {}", c["w"], c["h"]);
        }
        for c in all["fits"].as_array().unwrap() {
            let b: Bx = serde_json::from_value(c["b"].clone()).unwrap();
            let got = json!(fit_lines(&icon_lines(c["kind"].as_str().unwrap()), &b));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "fit {}", c["kind"]);
        }
        let layouts = all["layouts"].as_array().unwrap();
        assert!(layouts.len() >= 20);
        for c in layouts {
            let inp: LayoutInput = serde_json::from_value(c["inp"].clone()).unwrap();
            assert_eq!(exact_diff(&layout_birth(&inp), &c["want"], ""), None, "{}", c["name"]);
        }
        println!("{} birth letter layouts and all symbols the same as birthLetter.ts", layouts.len());
    }
}

/// Für die Tests im Fenster (WebAssembly birth_grid_parts): Raster aus Fläche m und Zellgröße cell, darauf op "boxFits"
/// { b, margin }, "widestBand" { ratio, hMax, margin, preferY } oder "placeBox" { occupied, w, h, margin, gap }
#[allow(dead_code)]
pub fn grid_parts(a: &Value) -> Result<Value, String> {
    let m: Multi = serde_json::from_value(a["m"].clone()).map_err(|e| e.to_string())?;
    let n = |k: &str| a[k].as_f64().unwrap_or(f64::NAN);
    let g = make_grid(&m, n("cell"));
    match a["op"].as_str().unwrap_or("") {
        "boxFits" => {
            let b: Bx = serde_json::from_value(a["b"].clone()).map_err(|e| e.to_string())?;
            Ok(json!(box_fits(&g, &b, a["margin"].as_f64().unwrap_or(0.0))))
        }
        "widestBand" => Ok(json!({ "b": widest_band(&g, n("ratio"), n("hMax"), n("margin"), n("preferY")) })),
        "placeBox" => {
            let occ: Vec<Bx> = serde_json::from_value(a["occupied"].clone()).map_err(|e| e.to_string())?;
            Ok(json!({ "b": place_box(&g, &occ, n("w"), n("h"), n("margin"), n("gap")) }))
        }
        _ => Err("op".into()),
    }
}
