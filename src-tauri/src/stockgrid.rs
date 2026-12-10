//! MATERIAL-PLATTE – Zwilling von `src/stockCore.ts`: Raster als Lauflängen-Text (encode/decode), verbrauchte Fläche aus
//! G-Code (Schnitte stempeln, ganz umschlossene Zellen dazu), Fußabdruck einer Form und die nächste freie Stelle für eine
//! Auswahl. Den G-Code liest gcodesim.rs (wie parseGcodeProgram im Fenster).
//!
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: was auf der Platte markiert oder wohin verschoben wird, bestimmt
//! weiter das Fenster (stock.ts). Gemeinsame Fälle: `tests/fixtures/stockgrid-cases.json.gz`.

use crate::gcodesim::{self, hypot2, mn, mx, MOVE_CUT};
use crate::jsmath::js_round;
use crate::shapes::shape_to_paths;
use crate::twosided::js_to_number;
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::collections::HashSet;

const MM_TO_PIXEL: f64 = 2.0;
const BIG: i64 = 1 << 20;

fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Grid {
    pub cols: usize,
    pub rows: usize,
    #[serde(deserialize_with = "nan_num")]
    pub cell: f64,
    #[serde(deserialize_with = "nan_num")]
    pub x: f64,
    #[serde(deserialize_with = "nan_num")]
    pub y: f64,
}

pub fn encode(a: &[u8]) -> String {
    let mut runs: Vec<usize> = vec![];
    let (mut cur, mut n) = (0u8, 0usize);
    for &v in a {
        if v == cur {
            n += 1;
        } else {
            runs.push(n);
            cur = v;
            n = 1;
        }
    }
    runs.push(n);
    runs.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(",")
}

/// Raster einer Platte: 0,5 mm je Zelle, bei großen gröber (höchstens etwa 1200 Zellen je Seite). None = keine Maße
fn plate_grid(w: f64, h: f64) -> Option<(f64, u64, u64)> {
    let cell = mx(0.5, (mx(w, h) / 1200.0 * 10.0).ceil() / 10.0);
    let (cols, rows) = (mx(1.0, (w / cell).ceil()), mx(1.0, (h / cell).ceil()));
    (cell.is_finite() && cols.is_finite() && rows.is_finite()).then_some((cell, cols as u64, rows as u64))
}
/// Neue Platte, alles frei: Maße, Raster, Lage 0/0. null = keine Maße
#[allow(dead_code)] // nur im Fenster (WebAssembly)
pub fn plate_new(w: f64, h: f64) -> Value {
    match plate_grid(w, h) {
        Some((cell, cols, rows)) => json!({ "w": w, "h": h, "x": 0, "y": 0, "thick": 0, "own": false, "cell": cell, "cols": cols, "rows": rows, "jobs": [], "undo": null, "undos": [] }),
        None => Value::Null,
    }
}
const MAX_POS: f64 = 20000.0;
const MAX_THICK: f64 = 1000.0;
/// Gespeicherte Platte lesen und prüfen (used bleibt Text). null = nicht zu gebrauchen, dann gibt es eine neue
#[allow(dead_code)] // nur im Fenster (WebAssembly)
pub fn plate_read(text: &str, undo_steps: usize) -> Value {
    let Ok(d) = serde_json::from_str::<Value>(text) else { return Value::Null };
    let n = |k: &str| js_to_number(d.get(k));
    let mut p = plate_new(n("w"), n("h"));
    if p.is_null() || p["cell"].as_f64() != Some(n("cell")) {
        return Value::Null;
    }
    let last = |k: &str, keep: usize, ok: fn(&Value) -> bool| -> Vec<Value> {
        let all: Vec<Value> = d.get(k).and_then(Value::as_array).map(|a| a.iter().filter(|x| ok(x)).cloned().collect()).unwrap_or_default();
        all[all.len().saturating_sub(keep)..].to_vec()
    };
    p["used"] = json!(d.get("used").and_then(Value::as_str).unwrap_or(""));
    p["jobs"] = json!(last("jobs", 50, |_| true));
    p["undo"] = d.get("undo").filter(|u| u.is_string()).cloned().unwrap_or(Value::Null);
    p["undos"] = json!(last("undos", undo_steps, Value::is_string));
    for k in ["x", "y"] {
        if n(k).abs() <= MAX_POS {
            p[k] = json!(n(k));
        }
    }
    if n("thick") > 0.0 && n("thick") <= MAX_THICK {
        p["thick"] = json!(n("thick"));
    }
    p["own"] = json!(d.get("own") == Some(&Value::Bool(true)));
    p
}
/// Lage und Dicke vom Nutzer: nur, was in den Grenzen liegt
#[allow(dead_code)] // nur im Fenster (WebAssembly)
pub fn plate_pose(p: &Value) -> Value {
    let mut out = json!({});
    for k in ["x", "y", "thick"] {
        if let Some(v) = p.get(k).and_then(Value::as_f64).filter(|v| if k == "thick" { (0.0..=MAX_THICK).contains(v) } else { v.abs() <= MAX_POS }) {
            out[k] = json!(v);
        }
    }
    out
}

/// parseInt(part, 10) || 0
fn parse_int(s: &str) -> usize {
    let t = s.trim_start();
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

pub fn decode(s: &str, len: usize) -> Vec<u8> {
    let mut a = vec![0u8; len];
    let (mut i, mut v) = (0usize, 0u8);
    for part in s.split(',') {
        let n = parse_int(part);
        if v == 1 {
            for k in i..i.saturating_add(n).min(len) {
                a[k] = 1;
            }
        }
        i = i.saturating_add(n);
        v = 1 - v;
    }
    a
}

fn disk_offsets(rc: i64) -> Vec<[i64; 2]> {
    let mut out = vec![];
    for dy in -rc..=rc {
        for dx in -rc..=rc {
            if dx * dx + dy * dy <= rc * rc + rc {
                out.push([dx, dy]);
            }
        }
    }
    out
}

fn stamp_segment(s: &Grid, grid: &mut [u8], x0: f64, y0: f64, x1: f64, y1: f64, disk: &[[i64; 2]]) {
    let len = hypot2(x1 - x0, y1 - y0);
    let steps = mx(1.0, (len / (s.cell * 0.5)).ceil());
    // wie im TypeScript: -1 (eine erste Zelle bei (-1, -1) wird also übersprungen)
    let (mut last_c, mut last_r) = (-1.0, -1.0);
    let mut k = 0.0;
    while k <= steps {
        let x = x0 + ((x1 - x0) * k) / steps;
        let y = y0 + ((y1 - y0) * k) / steps;
        let c = (x / s.cell).floor();
        let r = (y / s.cell).floor();
        k += 1.0;
        if c == last_c && r == last_r {
            continue;
        }
        last_c = c;
        last_r = r;
        for &[dx, dy] in disk {
            let (cc, rr) = (c + dx as f64, r + dy as f64);
            if cc >= 0.0 && rr >= 0.0 && cc < s.cols as f64 && rr < s.rows as f64 {
                grid[rr as usize * s.cols + cc as usize] = 1;
            }
        }
    }
}

/// Zellen, die von außen (Plattenrand) nicht erreichbar sind
fn enclosed_cells(s: &Grid, walls: &[u8]) -> Vec<u8> {
    let (cols, rows) = (s.cols, s.rows);
    let mut seen = vec![0u8; cols * rows];
    let mut queue: Vec<usize> = Vec::with_capacity(cols * rows);
    let push = |i: usize, seen: &mut Vec<u8>, queue: &mut Vec<usize>| {
        if walls[i] == 0 && seen[i] == 0 {
            seen[i] = 1;
            queue.push(i);
        }
    };
    if cols > 0 && rows > 0 {
        for c in 0..cols {
            push(c, &mut seen, &mut queue);
            push((rows - 1) * cols + c, &mut seen, &mut queue);
        }
        for r in 0..rows {
            push(r * cols, &mut seen, &mut queue);
            push(r * cols + cols - 1, &mut seen, &mut queue);
        }
    }
    let mut head = 0;
    while head < queue.len() {
        let i = queue[head];
        head += 1;
        let c = i % cols;
        let r = (i - c) / cols;
        if c > 0 {
            push(i - 1, &mut seen, &mut queue);
        }
        if c + 1 < cols {
            push(i + 1, &mut seen, &mut queue);
        }
        if r > 0 {
            push(i - cols, &mut seen, &mut queue);
        }
        if r + 1 < rows {
            push(i + cols, &mut seen, &mut queue);
        }
    }
    (0..cols * rows).map(|i| u8::from(walls[i] == 0 && seen[i] == 0)).collect()
}

/// Verbrauchte Fläche nach einem Job (markUsed in stockCore.ts)
pub fn mark_used(s: &Grid, used: &[u8], text: &str, width: f64, up_to_line: f64, mode: &str) -> Vec<u8> {
    let prog = gcodesim::parse(text, &gcodesim::Options::default());
    let mut cut = vec![0u8; s.cols * s.rows];
    let r = mx(width / 2.0, s.cell * 0.5);
    let disk = disk_offsets(mx(0.0, js_round(r / s.cell)) as i64);
    for i in 0..prog.kind.len() {
        if prog.line[i] as f64 >= up_to_line {
            break;
        }
        if prog.kind[i] != MOVE_CUT {
            continue;
        }
        // Fräse: nur was unter der Oberfläche (Z < 0) passiert, ist ein Schnitt
        if mode == "mill" && mn(prog.z0[i] as f64, prog.z1[i] as f64) >= -0.001 {
            continue;
        }
        stamp_segment(s, &mut cut, prog.x0[i] as f64 - s.x, prog.y0[i] as f64 - s.y, prog.x1[i] as f64 - s.x, prog.y1[i] as f64 - s.y, &disk);
    }
    let walls: Vec<u8> = (0..used.len()).map(|i| used[i] | cut.get(i).copied().unwrap_or(0)).collect();
    let enclosed = enclosed_cells(s, &walls);
    let mut out = used.to_vec();
    for i in 0..walls.len() {
        if walls[i] != 0 || enclosed.get(i).copied().unwrap_or(0) != 0 {
            out[i] = 1;
        }
    }
    out
}

pub struct Footprint {
    cells: Vec<[i64; 2]>,
    min_c: f64,
    min_r: f64,
    max_c: f64,
    max_r: f64,
}

/// Zellen, die eine Form beim Schneiden belegt: Konturen samt Innenfläche, plus ein Rand von R mm
pub fn footprint_cells(shape: &Value, s: &Grid, big_r: f64) -> Footprint {
    let mut seen: HashSet<i64> = HashSet::new();
    let mut order: Vec<i64> = vec![];
    let cell = s.cell;
    let mut add = |cc: f64, rr: f64| {
        let k = (rr as i64 + BIG / 2) * BIG + (cc as i64 + BIG / 2);
        if seen.insert(k) {
            order.push(k);
        }
    };
    let disk = disk_offsets(mx(0.0, (big_r / cell).ceil()) as i64);
    for path in shape_to_paths(shape) {
        let pts: Vec<[f64; 2]> = path.pts.iter().map(|q| [q.x / MM_TO_PIXEL - s.x, q.y / MM_TO_PIXEL - s.y]).collect();
        if pts.len() < 2 {
            continue;
        }
        // Rand
        let segs = if path.closed { pts.len() } else { pts.len() - 1 };
        for i in 0..segs {
            let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
            let len = hypot2(q[0] - p[0], q[1] - p[1]);
            let steps = mx(1.0, (len / (cell * 0.5)).ceil());
            let (mut lc, mut lr) = (f64::NAN, f64::NAN);
            let mut k = 0.0;
            while k <= steps {
                let cc = ((p[0] + ((q[0] - p[0]) * k) / steps) / cell).floor();
                let rr = ((p[1] + ((q[1] - p[1]) * k) / steps) / cell).floor();
                k += 1.0;
                if cc == lc && rr == lr {
                    continue;
                }
                lc = cc;
                lr = rr;
                for &[dx, dy] in &disk {
                    add(cc + dx as f64, rr + dy as f64);
                }
            }
        }
        // Innenfläche (gerade/ungerade je Kontur)
        if path.closed && pts.len() > 2 {
            let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
            for q in &pts {
                min_y = mn(min_y, q[1]);
                max_y = mx(max_y, q[1]);
            }
            let mut rr = (min_y / cell).floor();
            while rr <= (max_y / cell).floor() {
                let y = (rr + 0.5) * cell;
                let mut xs: Vec<f64> = vec![];
                for i in 0..pts.len() {
                    let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                    if (a[1] > y) != (b[1] > y) {
                        xs.push(a[0] + ((y - a[1]) * (b[0] - a[0])) / (b[1] - a[1]));
                    }
                }
                xs.sort_by(|u, v| u.partial_cmp(v).unwrap_or(std::cmp::Ordering::Equal));
                let mut i = 0;
                while i + 1 < xs.len() {
                    let mut cc = (xs[i] / cell).floor();
                    while cc <= (xs[i + 1] / cell).floor() {
                        add(cc, rr);
                        cc += 1.0;
                    }
                    i += 2;
                }
                rr += 1.0;
            }
        }
    }
    let (mut min_c, mut min_r, mut max_c, mut max_r) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut cells = vec![];
    for k in order {
        let rr = k.div_euclid(BIG) - BIG / 2;
        let cc = k.rem_euclid(BIG) - BIG / 2;
        cells.push([cc, rr]);
        let (fc, fr) = (cc as f64, rr as f64);
        if fc < min_c {
            min_c = fc;
        }
        if fc > max_c {
            max_c = fc;
        }
        if fr < min_r {
            min_r = fr;
        }
        if fr > max_r {
            max_r = fr;
        }
    }
    Footprint { cells, min_c, min_r, max_c, max_r }
}

/// Fußabdruck für das Fenster (Warnung „liegt auf verbrauchter Fläche“, stockCore.ts): Zellen als c, r nacheinander,
/// in derselben Reihenfolge wie früher footprintCells dort (festgehalten in tests/fixtures/stockfootprint-pinned.json)
#[allow(dead_code)] // nur im Fenster (WebAssembly) gebraucht
pub fn footprint_flat(shape: &Value, s: &Grid, big_r: f64) -> Vec<i32> {
    footprint_cells(shape, s, big_r).cells.iter().flat_map(|&[c, r]| [c as i32, r as i32]).collect()
}

/// Nächste freie Stelle für die Auswahl; Verschiebung in Welt-Pixeln oder None
pub fn free_spot(s: &Grid, used: &[u8], selected: &[Footprint], others: &[Footprint]) -> Option<(f64, f64)> {
    let (cols, rows) = (s.cols, s.rows);
    let mut obst = used.to_vec();
    for fp in others {
        for &[cc, rr] in &fp.cells {
            if cc >= 0 && rr >= 0 && (cc as usize) < cols && (rr as usize) < rows {
                obst[rr as usize * cols + cc as usize] = 1;
            }
        }
    }
    let (mut min_c, mut min_r, mut max_c, mut max_r) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for fp in selected {
        min_c = mn(min_c, fp.min_c);
        min_r = mn(min_r, fp.min_r);
        max_c = mx(max_c, fp.max_c);
        max_r = mx(max_r, fp.max_r);
    }
    if !min_c.is_finite() {
        return None;
    }
    let (mw, mh) = (max_c - min_c + 1.0, max_r - min_r + 1.0);
    if mw > cols as f64 || mh > rows as f64 {
        return None;
    }
    let (mw, mh) = (mw as i64, mh as i64);
    let (min_ci, min_ri) = (min_c as i64, min_r as i64);
    let mut mask_seen: HashSet<i64> = HashSet::new();
    let mut mask_keys: Vec<i64> = vec![];
    for fp in selected {
        for &[cc, rr] in &fp.cells {
            let k = (rr - min_ri) * mw + (cc - min_ci);
            if mask_seen.insert(k) {
                mask_keys.push(k);
            }
        }
    }
    let mask: Vec<[i64; 2]> = mask_keys.iter().map(|&k| [k % mw, k.div_euclid(mw)]).collect();
    // Summen-Tabelle für den schnellen "Rechteck ist ganz frei"-Test
    let w = cols + 1;
    let mut sum = vec![0i32; (cols + 1) * (rows + 1)];
    for r in 0..rows {
        let mut row_sum = 0i32;
        for c in 0..cols {
            row_sum += obst[r * cols + c] as i32;
            sum[(r + 1) * w + c + 1] = sum[r * w + c + 1] + row_sum;
        }
    }
    let (mwu, mhu) = (mw as usize, mh as usize);
    let rect_free = |c0: usize, r0: usize| sum[(r0 + mhu) * w + c0 + mwu] - sum[r0 * w + c0 + mwu] - sum[(r0 + mhu) * w + c0] + sum[r0 * w + c0] == 0;
    let shift = |c0: usize, r0: usize| ((c0 as f64 - min_c) * s.cell * MM_TO_PIXEL, (r0 as f64 - min_r) * s.cell * MM_TO_PIXEL);
    let mut budget: f64 = 3e7;
    let mut r0 = 0;
    while r0 + mhu <= rows {
        let mut c0 = 0;
        while c0 + mwu <= cols {
            if rect_free(c0, r0) {
                return Some(shift(c0, r0));
            }
            if budget > 0.0 {
                let mut ok = true;
                for (i, m) in mask.iter().enumerate() {
                    if obst[(r0 + m[1] as usize) * cols + c0 + m[0] as usize] != 0 {
                        ok = false;
                        budget -= (i + 1) as f64;
                        break;
                    }
                }
                if ok {
                    return Some(shift(c0, r0));
                }
            }
            c0 += 1;
        }
        r0 += 1;
    }
    None
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MarkJob {
    pub grid: Grid,
    pub before: String,
    pub text: String,
    #[serde(deserialize_with = "nan_num")]
    pub width: f64,
    /// fehlt/null = bis zum Ende
    #[serde(default)]
    pub up_to_line: Option<f64>,
    pub mode: String,
}

pub fn mark(job: &MarkJob) -> Value {
    let g = &job.grid;
    let used = decode(&job.before, g.cols * g.rows);
    let out = mark_used(g, &used, &job.text, job.width, job.up_to_line.unwrap_or(f64::INFINITY), &job.mode);
    json!({ "used": encode(&out) })
}

#[derive(Deserialize, Clone, Debug)]
pub struct ShapeR {
    pub shape: Value,
    #[serde(rename = "R", deserialize_with = "nan_num")]
    pub r: f64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct SpotJob {
    pub grid: Grid,
    pub used: String,
    pub selected: Vec<ShapeR>,
    pub others: Vec<ShapeR>,
}

pub fn spot(job: &SpotJob) -> Value {
    let g = &job.grid;
    let used = decode(&job.used, g.cols * g.rows);
    let sel: Vec<Footprint> = job.selected.iter().map(|x| footprint_cells(&x.shape, g, x.r)).collect();
    let oth: Vec<Footprint> = job.others.iter().map(|x| footprint_cells(&x.shape, g, x.r)).collect();
    match free_spot(g, &used, &sel, &oth) {
        Some((dx, dy)) => json!({ "dx": dx, "dy": dy }),
        None => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use std::io::Read;

    #[test]
    fn same_plate_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("stockgrid-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        let marks = all["marks"].as_array().unwrap();
        for c in marks {
            let job: MarkJob = serde_json::from_value(c["job"].clone()).unwrap();
            assert_eq!(exact_diff(&mark(&job), &c["want"], ""), None, "{}", c["name"]);
        }
        let spots = all["spots"].as_array().unwrap();
        for c in spots {
            let job: SpotJob = serde_json::from_value(c["job"].clone()).unwrap();
            assert_eq!(exact_diff(&spot(&job), &c["want"], ""), None, "{}", c["name"]);
        }
        for c in all["codes"].as_array().unwrap() {
            let len = c["len"].as_u64().unwrap() as usize;
            let a = decode(c["text"].as_str().unwrap(), len);
            assert_eq!(encode(&a), c["back"].as_str().unwrap(), "code {}", c["text"]);
        }
        assert!(marks.len() >= 10 && spots.len() >= 8);
        println!("{} plate marks and {} free spots the same as stockCore.ts", marks.len(), spots.len());
    }
}
