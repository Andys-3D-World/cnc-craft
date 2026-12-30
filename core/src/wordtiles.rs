//! WORTPLÄTTCHEN-ANHÄNGER – Zwilling von `src/wordTiles.ts`: Wörter lesen, wie ein Kreuzworträtsel anordnen (längstes
//! Wort zuerst, dann die kompakteste Stelle, Zufall mit Startwert wie im Fenster, bei seed 0 der beste von 40 Versuchen)
//! und die Platten: Grundplatte mit Öse, Rahmen mit welligem Fußteil, Textfeld, die Plättchen so groß wie möglich.
//! Nur Vergleich beim Einfügen (wordTilesGen.ts); eingefügt wird weiter, was das Fenster gerechnet hat.
//! Fälle: `tests/fixtures/wordtiles-cases.json.gz`.

use crate::gcodesim::{mn, mx};
use crate::jsmath;
use crate::landscape::Rng;
use crate::nameconnect::{bounds, grow, in_region, union, XY};
use crate::ornament::{exact_diff, round_rect};
use crate::polyclip::{self, v8_sort, Multi, Op};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::f64::consts::PI;

const HEART: char = '♥';
const TILE_GAP: f64 = 0.1;

/// Eingabe → Wörter (je Zeile, Komma oder Semikolon), Großbuchstaben (auch É, Ł, Ž, İ …), Ziffern, ♥
fn parse_words(text: &str) -> Vec<String> {
    let t = text.replace("<3", "♥").to_uppercase().replace('ß', "SS");
    t.split(['\n', ',', ';'])
        .map(|w| w.chars().filter(|&c| c.is_alphabetic() || c.is_ascii_digit() || c == HEART).collect::<String>())
        .filter(|w| w.chars().map(|c| c.len_utf16()).sum::<usize>() >= 2)
        .take(12)
        .collect()
}

/// Zellen in der Reihenfolge des Einfügens (wie eine Map in JavaScript)
#[derive(Default, Clone)]
struct Cells {
    order: Vec<(i64, i64)>,
    ch: HashMap<(i64, i64), char>,
    dirs: HashMap<(i64, i64), (bool, bool)>, // (h, v)
}

impl Cells {
    fn has(&self, x: i64, y: i64) -> bool {
        self.ch.contains_key(&(x, y))
    }
    fn len(&self) -> usize {
        self.order.len()
    }
}

fn fits(c: &Cells, w: &[char], x: i64, y: i64, h: bool) -> i64 {
    let (dx, dy) = if h { (1, 0) } else { (0, 1) };
    let n = w.len() as i64;
    if c.has(x - dx, y - dy) || c.has(x + dx * n, y + dy * n) {
        return -1;
    }
    let mut cross = 0;
    for (i, &wc) in w.iter().enumerate() {
        let (cx, cy) = (x + dx * i as i64, y + dy * i as i64);
        if let Some(&have) = c.ch.get(&(cx, cy)) {
            let d = c.dirs.get(&(cx, cy)).copied().unwrap_or((false, false));
            if have != wc || (if h { d.0 } else { d.1 }) {
                return -1;
            }
            cross += 1;
        } else if c.has(cx + dy, cy + dx) || c.has(cx - dy, cy - dx) {
            return -1;
        }
    }
    cross
}

fn put(c: &mut Cells, w: &[char], x: i64, y: i64, h: bool) {
    for (i, &wc) in w.iter().enumerate() {
        let k = (x + if h { i as i64 } else { 0 }, y + if h { 0 } else { i as i64 });
        if !c.ch.contains_key(&k) {
            c.order.push(k);
        }
        c.ch.insert(k, wc);
        let d = c.dirs.entry(k).or_insert((false, false));
        if h {
            d.0 = true;
        } else {
            d.1 = true;
        }
    }
}

fn bbox(c: &Cells) -> (f64, f64, f64, f64) {
    if c.len() == 0 {
        return (0.0, 0.0, -1.0, -1.0);
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for &(x, y) in &c.order {
        x0 = mn(x0, x as f64);
        x1 = mx(x1, x as f64);
        y0 = mn(y0, y as f64);
        y1 = mx(y1, y as f64);
    }
    (x0, y0, x1, y1)
}

#[derive(Clone)]
struct Layout {
    cells: Cells,
    placed: Vec<(String, i64, i64, bool)>,
    unplaced: Vec<String>,
    b: (f64, f64, f64, f64),
}

fn layout_words(words: &[String], seed: f64, aspect: f64) -> Layout {
    let mut cells = Cells::default();
    let mut placed = Vec::new();
    let mut rest: Vec<String> = words.to_vec();
    let mut r = Rng::new(seed);
    let seeded = seed != 0.0 && !seed.is_nan();
    let ulen = |w: &String| w.chars().map(|c| c.len_utf16()).sum::<usize>() as f64;
    if !rest.is_empty() {
        let mut idx: Vec<usize> = (0..rest.len()).collect();
        v8_sort(&mut idx, |a, b| {
            let d = ulen(&rest[b]) - ulen(&rest[a]);
            if d < 0.0 {
                -1
            } else if d > 0.0 {
                1
            } else {
                0
            }
        });
        rest = idx.iter().map(|&i| rest[i].clone()).collect();
        let first = rest.remove(0);
        let h = !(seeded && r.next() < 0.5);
        let fc: Vec<char> = first.chars().collect();
        put(&mut cells, &fc, 0, 0, h);
        placed.push((first, 0, 0, h));
    }
    let mut progress = true;
    while !rest.is_empty() && progress {
        progress = false;
        let mut best: Option<(usize, i64, i64, bool, f64)> = None;
        let b = bbox(&cells);
        for (i, w) in rest.iter().enumerate() {
            let wc: Vec<char> = w.chars().collect();
            let order = cells.order.clone();
            for k in order {
                let ch = cells.ch[&k];
                let (cx, cy) = k;
                for (j, &c) in wc.iter().enumerate() {
                    if c != ch {
                        continue;
                    }
                    for h in [true, false] {
                        let x = if h { cx - j as i64 } else { cx };
                        let y = if h { cy } else { cy - j as i64 };
                        let cr = fits(&cells, &wc, x, y, h);
                        if cr < 1 {
                            continue;
                        }
                        let nx0 = mn(b.0, x as f64);
                        let ny0 = mn(b.1, y as f64);
                        let nx1 = mx(b.2, (x + if h { wc.len() as i64 - 1 } else { 0 }) as f64);
                        let ny1 = mx(b.3, (y + if h { 0 } else { wc.len() as i64 - 1 }) as f64);
                        let (ww, hh) = (nx1 - nx0 + 1.0, ny1 - ny0 + 1.0);
                        let score = mx(ww / aspect, hh) * 10.0 + libm::log(ww / hh / aspect).abs() * 3.0 - cr as f64 * 2.0 + if seeded { r.next() * 4.0 } else { 0.0 };
                        if best.is_none_or(|bb| score < bb.4) {
                            best = Some((i, x, y, h, score));
                        }
                    }
                }
            }
        }
        if let Some((i, x, y, h, _)) = best {
            let wc: Vec<char> = rest[i].chars().collect();
            put(&mut cells, &wc, x, y, h);
            placed.push((rest[i].clone(), x, y, h));
            rest.remove(i);
            progress = true;
        }
    }
    let b = bbox(&cells);
    Layout { cells, placed, unplaced: rest, b }
}

fn best_layout(words: &[String], aspect: f64) -> Layout {
    let (mut best, mut best_score): (Option<Layout>, f64) = (None, f64::INFINITY);
    for seed in 0..40 {
        let l = layout_words(words, seed as f64, aspect);
        let (w, h) = (l.b.2 - l.b.0 + 1.0, l.b.3 - l.b.1 + 1.0);
        let score = l.unplaced.len() as f64 * 1000.0 + mx(w / aspect, h);
        if score < best_score - 1e-9 {
            best = Some(l);
            best_score = score;
        }
    }
    best.unwrap_or_else(|| layout_words(words, 0.0, aspect))
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct WordTileOptions {
    pub shape: String,
    pub d: f64,
    pub frame: f64,
    pub footer: f64,
    #[serde(rename = "holeD")]
    pub hole_d: f64,
    pub words: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub o: WordTileOptions,
    pub seed: f64,
}

/// weitere Umrisse aus contours.rs, unten breit genug für die Schrift
pub const MORE: [&str; 14] = ["house", "hexagon", "octagon", "egg", "bear", "cat", "arch", "mushroom", "butterfly", "pig", "frog", "owl", "penguin", "shell"];
/// Umriss, dessen größeres Maß `d` ist, und sein Rand innen; die Mitte des Rechtecks darum ist (0, 0)
fn own_frame(o: &WordTileOptions, d: f64, fw: f64) -> Option<[Vec<XY>; 2]> {
    if !MORE.contains(&o.shape.as_str()) {
        return None;
    }
    let r = crate::contours::contour(&o.shape, d)?;
    let b = crate::motifs::bounds(&r);
    let outer: Vec<XY> = r.iter().map(|q| [q[0] - (b[0] + b[2]) / 2.0, q[1] - (b[1] + b[3]) / 2.0]).collect();
    let area = |r: &Vec<XY>| crate::polyoffset::polygon_area(r).abs();
    let inner = crate::polyoffset::offset_polygon(&outer, -fw, 0.02).into_iter().max_by(|a, b| area(a).total_cmp(&area(b)))?;
    Some([outer, inner])
}
/// so weit ist es auf der Höhe `y` von der Mitte bis zum näheren Rand
fn free_at(ring: &[XY], y: f64) -> f64 {
    let mut m = [f64::MAX; 2];
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        if (a[1] > y) != (b[1] > y) {
            let x = a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]);
            let k = usize::from(x > 0.0);
            m[k] = m[k].min(x.abs());
        }
    }
    if m[0].max(m[1]) == f64::MAX { 0.0 } else { m[0].min(m[1]) }
}

fn room_aspect(o: &WordTileOptions) -> f64 {
    let r = mx(30.0, o.d) / 2.0;
    let fw = mx(1.5, mn(o.frame, r / 4.0));
    if let Some([_, inner]) = own_frame(o, 2.0 * r, fw) {
        let b = crate::motifs::bounds(&inner);
        let low = b[1] + (b[3] - b[1]) * mx(0.12, mn(0.45, o.footer / 100.0)) * 1.12;
        return mx(0.5, mn(3.0, 2.0 * free_at(&inner, (low + b[3]) / 2.0) / mx(1.0, b[3] - low)));
    }
    let ri = r - fw;
    let h_f = 2.0 * ri * mx(0.12, mn(0.45, o.footer / 100.0));
    let y_min = -ri + h_f * 1.12;
    let ym = (y_min + ri) / 2.0;
    let w = if o.shape == "rect" { 2.0 * ri } else { 2.0 * mx(0.0, ri * ri - ym * ym).sqrt() };
    mx(0.5, mn(3.0, w / mx(1.0, ri - y_min)))
}

fn poly(r: &[XY]) -> Multi {
    let mut v = r.to_vec();
    if let Some(&f) = r.first() {
        v.push(f);
    }
    vec![vec![v]]
}

fn circle(cx: f64, cy: f64, r: f64, n: usize) -> Vec<XY> {
    (0..n).map(|i| [cx + r * jsmath::cos((i as f64 / n as f64) * PI * 2.0), cy + r * jsmath::sin((i as f64 / n as f64) * PI * 2.0)]).collect()
}

fn diff(a: Multi, b: &Multi) -> Result<Multi, String> {
    if !a.is_empty() && !b.is_empty() {
        polyclip::run(Op::Difference, &[a, b.clone()])
    } else {
        Ok(a)
    }
}

fn ornament_of(o: &WordTileOptions, lay: &Layout) -> Result<Value, String> {
    let d = mx(30.0, o.d);
    let r = d / 2.0;
    let fw = mx(1.5, mn(o.frame, d / 8.0));
    let rect = o.shape == "rect";
    let own = own_frame(o, d, fw);
    let outer = if let Some([r, _]) = &own { poly(r) } else if rect { round_rect(-r, -r, r, r, d * 0.08) } else { poly(&circle(0.0, 0.0, r, 120)) };
    let inner = if let Some([_, r]) = &own { poly(r) } else if rect { round_rect(-r + fw, -r + fw, r - fw, r - fw, mx(0.5, d * 0.08 - fw)) } else { poly(&circle(0.0, 0.0, r - fw, 120)) };
    let ri = r - fw;
    // Unterkante und Höhe des freien Felds
    let (low, tall) = own.as_ref().map(|q| crate::motifs::bounds(&q[1])).map_or((-ri, 2.0 * ri), |b| (b[1], b[3] - b[1]));
    let hole_r = mx(0.75, o.hole_d / 2.0);
    let r_out = hole_r + mx(1.8, hole_r * 0.9);
    let ear = [0.0, own.as_ref().map_or(r, |q| crate::contours::top(&q[0])) + r_out * 0.35];
    let ear_a = poly(&circle(ear[0], ear[1], r_out, 48));
    let hole = poly(&circle(ear[0], ear[1], hole_r, 32));
    let h_f = tall * mx(0.12, mn(0.45, o.footer / 100.0));
    let y_f = low + h_f;
    let amp = h_f * 0.12;
    let mut wave: Vec<XY> = Vec::new();
    for i in 0..=48 {
        let x = -r - 1.0 + ((2.0 * r + 2.0) * i as f64) / 48.0;
        wave.push([x, y_f + amp * jsmath::sin((x / r) * PI * 0.9 + 0.5)]);
    }
    wave.push([r + 1.0, -r - 1.0]);
    wave.push([-r - 1.0, -r - 1.0]);
    let footer = polyclip::run(Op::Intersection, &[poly(&wave), outer.clone()])?;
    let ring = diff(outer.clone(), &inner)?;
    let back = diff(union(&[outer.clone(), ear_a.clone()])?, &hole)?;
    let front = diff(union(&[ring, footer, ear_a])?, &hole)?;
    let ty1 = y_f - amp - h_f * 0.08;
    let ty0 = low + h_f * 0.14;
    let half = |y: f64| if let Some(q) = &own { free_at(&q[1], y) } else if rect { ri } else { mx(0.0, ri * ri - y * y).sqrt() };
    let tw = mx(1.0, mn(half(ty0), half(ty1)) * 0.9);
    let text_box = json!({ "x0": -tw, "y0": ty0, "x1": tw, "y1": mx(ty0 + 1.0, ty1) });
    let mut tiles: Vec<Value> = Vec::new();
    let (lx0, ly0, lx1, ly1) = lay.b;
    let (cols, rows) = (lx1 - lx0 + 1.0, ly1 - ly0 + 1.0);
    if lay.cells.len() > 0 {
        let m = mx(1.5, fw * 0.6);
        let y_min = y_f + amp + m;
        let free = grow(&diff(poly(&[[-r - 5.0, -r - 5.0], [r + 5.0, -r - 5.0], [r + 5.0, r + 5.0], [-r - 5.0, r + 5.0]]), &inner)?, m, true);
        let room = diff(inner.clone(), &free)?;
        let y_top = bounds(&room).y1;
        let ok = |s: f64, xc: f64, yc: f64| {
            let step = s * (1.0 + TILE_GAP);
            let w = cols * step - s * TILE_GAP;
            let h = rows * step - s * TILE_GAP;
            if yc - h / 2.0 < y_min - 1e-9 || yc + h / 2.0 > y_top + 1e-9 {
                return false;
            }
            for &(gx, gy) in &lay.cells.order {
                let x = xc - w / 2.0 + (gx as f64 - lx0) * step;
                let y = yc + h / 2.0 - (gy as f64 - ly0) * step;
                for [px, py] in [[x, y], [x + s, y], [x, y - s], [x + s, y - s]] {
                    if !in_region(&room, px, py) {
                        return false;
                    }
                }
            }
            true
        };
        let (mut best_s, mut best_x, mut best_y) = (0.0, 0.0, (y_min + y_top) / 2.0);
        // rund und eckig bleiben in der Mitte, unter einem Dach darf die Anordnung auch zur Seite rücken
        let aside: &[f64] = if own.is_some() { &[0.0, -0.05, 0.05, -0.1, 0.1, -0.15, 0.15, -0.2, 0.2] } else { &[0.0] };
        for (k, xc) in aside.iter().flat_map(|q| (0..=10).map(move |k| (k, q * d))) {
            let yc = y_min + ((y_top - y_min) * k as f64) / 10.0;
            let (mut lo, mut hi) = (0.0, d);
            for _ in 0..30 {
                let mid = (lo + hi) / 2.0;
                if ok(mid, xc, yc) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            if lo > best_s + 1e-6 {
                best_s = lo;
                (best_x, best_y) = (xc, yc);
            }
        }
        let s = best_s * 0.995;
        let step = s * (1.0 + TILE_GAP);
        let w = cols * step - s * TILE_GAP;
        let h = rows * step - s * TILE_GAP;
        for &(gx, gy) in &lay.cells.order {
            let ch = lay.cells.ch[&(gx, gy)];
            tiles.push(json!({ "ch": ch.to_string(), "s": s, "cx": best_x - w / 2.0 + (gx as f64 - lx0) * step + s / 2.0, "cy": best_y + h / 2.0 - (gy as f64 - ly0) * step - s / 2.0 }));
        }
    }
    Ok(json!({ "back": back, "front": front, "textBox": text_box, "tiles": tiles, "holeAt": ear, "holeR": hole_r }))
}

fn layout_json(l: &Layout) -> Value {
    json!({
        "cells": l.cells.order.iter().map(|&(x, y)| json!([x, y, l.cells.ch[&(x, y)].to_string()])).collect::<Vec<_>>(),
        "placed": l.placed.iter().map(|(w, x, y, h)| json!({ "word": w, "x": x, "y": y, "dir": if *h { "h" } else { "v" } })).collect::<Vec<_>>(),
        "unplaced": l.unplaced, "x0": l.b.0, "y0": l.b.1, "x1": l.b.2, "y1": l.b.3,
    })
}

/// build() im Fenster ohne die Schrift: Anordnung und Platten
pub fn run(job: &Job) -> Result<Value, String> {
    let words = parse_words(&job.o.words);
    let aspect = room_aspect(&job.o);
    let lay = if job.seed != 0.0 && !job.seed.is_nan() { layout_words(&words, job.seed, aspect) } else { best_layout(&words, aspect) };
    let r = ornament_of(&job.o, &lay)?;
    Ok(json!({ "r": r, "lay": layout_json(&lay) }))
}

/// Einzelteile für die Tests und die WebAssembly-Datei: op "words" (Eingabe → Wörter), "layout" (Wörter → Anordnung,
/// seed 0 = ein Versuch mit seed 0, best = die beste von vielen)
#[allow(dead_code)] // die App braucht es nicht
pub fn parts(a: &Value) -> Result<Value, String> {
    match a.get("op").and_then(|v| v.as_str()) {
        Some("words") => Ok(json!(parse_words(a.get("text").and_then(|v| v.as_str()).ok_or("text")?))),
        Some("layout") => {
            let words: Vec<String> = serde_json::from_value(a.get("words").cloned().unwrap_or(Value::Null)).map_err(|e| e.to_string())?;
            let aspect = a.get("aspect").and_then(|v| v.as_f64()).unwrap_or(1.0);
            let lay = if a.get("best").and_then(|v| v.as_bool()) == Some(true) {
                best_layout(&words, aspect)
            } else {
                layout_words(&words, a.get("seed").and_then(|v| v.as_f64()).unwrap_or(0.0), aspect)
            };
            Ok(layout_json(&lay))
        }
        _ => Err("op".into()),
    }
}

/// Für das Fenster: selbst rechnen und vergleichen (null = gleich)
pub fn check(job: &Job, want: &Value) -> Value {
    let got = run(job).unwrap_or_else(|e| json!({ "err": e }));
    match exact_diff(&got, want, "") {
        None => Value::Null,
        Some(d) => json!(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Haus, Ei und Co.: alles in einem Stück, die Wörter liegen im freien Feld, und unter ihnen ist Platz für die Schrift
    #[test]
    fn the_other_outlines_hold_the_words() {
        for shape in MORE {
            for d in [90.0, 160.0] {
                let o = WordTileOptions { shape: shape.into(), d, frame: 4.0, footer: 30.0, hole_d: 4.0, words: "OMA\nOPA\nANNA\nBEN\nLISA".into() };
                let v = run(&Job { o: o.clone(), seed: 0.0 }).unwrap();
                let area = |k: &str| -> Multi { serde_json::from_value(v["r"][k].clone()).unwrap() };
                let (front, back) = (area("front"), area("back"));
                assert_eq!((front.len(), back.len()), (1, 1), "{shape}");
                // im Rahmen: ein großes Fenster und das Loch in der Öse
                assert_eq!(front[0].len(), 3, "{shape}");
                let b = &v["r"]["textBox"];
                let f = |k: &str| b[k].as_f64().unwrap();
                assert!(f("x1") - f("x0") > 0.28 * d && f("y1") - f("y0") > 0.1 * d, "{shape} {d}: {b}");
                let tiles = v["r"]["tiles"].as_array().unwrap();
                assert!(tiles.len() > 10 && tiles[0]["s"].as_f64().unwrap() > 0.055 * d, "{shape} {d}: {}", tiles[0]);
                for t in tiles {
                    let (x, y, s) = (t["cx"].as_f64().unwrap(), t["cy"].as_f64().unwrap(), t["s"].as_f64().unwrap() / 2.0);
                    for q in [[x - s, y - s], [x + s, y - s], [x + s, y + s], [x - s, y + s]] {
                        assert!(in_region(&back, q[0], q[1]) && !in_region(&front, q[0], q[1]), "{shape} {d}: {t}");
                    }
                }
            }
        }
    }

    /// Buchstaben anderer Sprachen fielen früher einfach weg (aus „José“ wurde JOS)
    #[test]
    fn letters_of_other_languages_stay() {
        assert_eq!(parse_words("José, Žofie; Michał\nÇiğdem İpek, Zoë"), ["JOSÉ", "ŽOFIE", "MICHAŁ", "ÇIĞDEMİPEK", "ZOË"]);
    }

    #[test]
    fn parts_give_words_and_layout() {
        assert_eq!(parts(&json!({ "op": "words", "text": "<3 don, Riley" })).unwrap(), json!(["♥DON", "RILEY"]));
        let one = parts(&json!({ "op": "layout", "words": ["ANNA", "BOB"], "seed": 0 })).unwrap();
        assert_eq!(one["unplaced"], json!(["BOB"]));
        let best = parts(&json!({ "op": "layout", "words": ["ANNA", "LENA"], "best": true, "aspect": 1.5 })).unwrap();
        assert_eq!(best["unplaced"], json!([]));
    }
    #[test]
    fn same_word_tiles_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("wordtiles-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 20);
        for c in &cases {
            if let Some(w) = c.get("words") {
                let got = json!(parse_words(c["text"].as_str().unwrap()));
                assert_eq!(&got, w, "{}", c["name"]);
                continue;
            }
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            let got = run(&job).unwrap_or_else(|e| json!({ "err": e }));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "{}", c["name"]);
        }
        println!("{} word tile cases the same as wordTiles.ts", cases.len());
    }
}
