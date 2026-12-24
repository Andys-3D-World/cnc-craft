//! SCHATTENBOX / LICHTBOGEN – Zwilling von `src/shadowBox.ts`: mehrere Rahmen-Schichten mit Landschaft (vorn groß und
//! tief, hinten klein und höher), zu nahe Ausschnitte gefüllt (thinnestWeb aus genCheck.ts), Grundplatte mit Himmel
//! (Mond, Sonne, Motive nach Thema), Schleife, Kabelloch, Text vorn auf Stegen oder hinten graviert, Standfuß mit
//! Schlitzen. Zufall mit Startwert wie im Fenster. Die Schrift kommt fertig gelesen aus dem Fenster.
//!
//! Nur Vergleich beim Einfügen (shadowBoxGen.ts). Die Umrisse sind rund und werden nach innen versetzt und vereinfacht
//! – dort kann ein Sinus in der letzten Stelle andere Punkte behalten (siehe ornament::compare); verglichen wird deshalb
//! nach Teilen, Ringen, Größe und Fläche (`compare`). Fälle: `tests/fixtures/shadowbox-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::landscape::{scene, Rng, SceneOptions};
use crate::nameconnect::{bounds, grow, in_region, union, union_many, ScoreLine, XY};
use crate::ornament::{area_of, exact_diff, fit_text, line_baselines, motif, ornament_body, OrnamentOptions, OrnamentText};
use crate::polyclip::{self, v8_sort, Multi, Op, Ring};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::f64::consts::PI;

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ShadowBoxOptions {
    pub shape: String,
    pub h: f64,
    pub layers: f64,
    pub frame: f64,
    pub scene: String,
    pub seed: f64,
    pub sky: String,
    pub bow: bool,
    pub stand: bool,
    pub t: f64,
    pub gap: f64,
    pub cable: bool,
    pub text_pos: Option<String>,
    pub text_lines: Option<f64>,
    pub theme: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub o: ShadowBoxOptions,
    pub text: OrnamentText,
}

/// Himmel je Thema: Motive und Mond/Sonne (themeSky in themes.ts)
pub(crate) fn theme_sky(theme: &str) -> (Vec<&'static str>, &'static str) {
    match theme {
        "easter" | "spring" => (vec!["butterflies", "flowers"], "sun"),
        "halloween" => (vec!["bats", "stars"], "full"),
        "summer" => (vec!["suns", "butterflies"], "sun"),
        "autumn" => (vec!["leaves"], "crescent"),
        "love" => (vec!["hearts", "stars"], "crescent"),
        _ => (vec!["stars", "flakes"], "crescent"),
    }
}

fn poly(r: &[XY]) -> Multi {
    let mut v = r.to_vec();
    if let Some(&f) = r.first() {
        v.push(f);
    }
    vec![vec![v]]
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    poly(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

fn diff(a: Multi, b: &Multi) -> Result<Multi, String> {
    if !a.is_empty() && !b.is_empty() {
        polyclip::run(Op::Difference, &[a, b.clone()])
    } else {
        Ok(a)
    }
}

fn inter(a: Multi, b: Multi) -> Result<Multi, String> {
    polyclip::run(Op::Intersection, &[a, b])
}

fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64, rot: f64, n: usize) -> Vec<XY> {
    (0..n)
        .map(|i| {
            let a = (i as f64 / n as f64) * PI * 2.0;
            let (x, y, c, s) = (rx * jsmath::cos(a), ry * jsmath::sin(a), jsmath::cos(rot), jsmath::sin(rot));
            [cx + x * c - y * s, cy + x * s + y * c]
        })
        .collect()
}

fn inset(m: &Multi, d: f64) -> Result<Multi, String> {
    let b = bounds(m);
    diff(m.clone(), &grow(&diff(rect(b.x0 - 5.0, b.y0 - 5.0, b.x1 + 5.0, b.y1 + 5.0), m)?, d, true))
}

// ---------- thinnestWeb (genCheck.ts) ----------

fn seg_dist(p: XY, a: XY, b: XY) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l != 0.0 && !l.is_nan() { mx(0.0, mn(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l)) } else { 0.0 };
    hypot2(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)
}

/// kleinster Abstand zwischen verschiedenen geschlossenen Pfaden bis `limit`; None = nichts Näheres
fn thinnest_web(paths: &[Vec<XY>], limit: f64) -> Option<f64> {
    let cell = mx(limit, 0.5);
    let mut grid: HashMap<(i64, i64), Vec<(usize, XY, XY)>> = HashMap::new();
    for (pi, path) in paths.iter().enumerate() {
        let n = path.len();
        for i in 0..n {
            let (a, b) = (path[i], path[(i + 1) % n]);
            let x0 = ((mn(a[0], b[0]) - limit) / cell).floor() as i64;
            let x1 = ((mx(a[0], b[0]) + limit) / cell).floor() as i64;
            let y0 = ((mn(a[1], b[1]) - limit) / cell).floor() as i64;
            let y1 = ((mx(a[1], b[1]) + limit) / cell).floor() as i64;
            for x in x0..=x1 {
                for y in y0..=y1 {
                    grid.entry((x, y)).or_default().push((pi, a, b));
                }
            }
        }
    }
    let mut min = f64::INFINITY;
    for (pi, path) in paths.iter().enumerate() {
        for &q in path {
            if let Some(list) = grid.get(&((q[0] / cell).floor() as i64, (q[1] / cell).floor() as i64)) {
                for &(pj, a, b) in list {
                    if pj != pi {
                        min = mn(min, seg_dist(q, a, b));
                    }
                }
            }
        }
    }
    if min <= limit {
        Some(min)
    } else {
        None
    }
}

const MIN_WEB: f64 = 1.0;
const MIN_HOLE: f64 = 2.0;
const SLOT_CLEAR: f64 = 0.15;

fn hole_size(r: &[XY]) -> f64 {
    let mut a = 0.0;
    for i in 0..r.len().saturating_sub(1) {
        a += r[i][0] * r[i + 1][1] - r[i + 1][0] * r[i][1];
    }
    a.abs() / 2.0
}

/// kleine Ausschnitte zu nah an einem anderen füllen
pub fn fill_close_holes(layer: Multi) -> Multi {
    let as_path = |r: &Ring| -> Vec<XY> { r[..r.len().saturating_sub(1)].to_vec() };
    layer
        .into_iter()
        .map(|poly| {
            let Some(outer) = poly.first().cloned() else { return poly };
            let holes: Vec<Ring> = poly[1..].to_vec();
            let mut idx: Vec<usize> = (0..holes.len()).collect();
            v8_sort(&mut idx, |a, b| {
                let d = hole_size(&holes[a]) - hole_size(&holes[b]);
                if d < 0.0 {
                    -1
                } else if d > 0.0 {
                    1
                } else {
                    0
                }
            });
            let mut kept: Vec<usize> = idx.clone();
            for &h in &idx {
                let others: Vec<usize> = kept.iter().copied().filter(|&o| o != h).collect();
                let hp = as_path(&holes[h]);
                let near = std::iter::once(&outer).chain(others.iter().map(|&o| &holes[o])).any(|o| thinnest_web(&[hp.clone(), as_path(o)], MIN_WEB).is_some());
                if !others.is_empty() && (hole_size(&holes[h]) < MIN_HOLE || near) {
                    kept = others;
                }
            }
            let mut out = vec![outer];
            out.extend(kept.iter().map(|&i| holes[i].clone()));
            out
        })
        .collect()
}

fn height_of(p: &[Ring]) -> f64 {
    let b = bounds(&vec![p.to_vec()]);
    b.y1 - b.y0
}

pub fn shadow_box(o: &ShadowBoxOptions, text: &OrnamentText) -> Result<Value, String> {
    let h = mx(60.0, o.h);
    let n = js_round(mx(1.0, mn(6.0, o.layers)));
    let fw = mx(3.0, mn(o.frame, h / 8.0));
    let t = mx(1.0, o.t);
    let base_o = OrnamentOptions {
        shape: o.shape.clone(),
        size: h,
        points: 5.0,
        hanger: "none".into(),
        hole_d: 4.0,
        inner: "engrave".into(),
        text_size: 100.0,
        border: false,
        deco: "none".into(),
        ..Default::default()
    };
    let outline = ornament_body(&base_o)?.body;
    let ob = bounds(&outline);
    let w = ob.x1 - ob.x0;
    let w_b = mn(w * 0.62, mx(30.0, w * 0.5));
    let sockel = rect(-w_b / 2.0, 0.0, w_b / 2.0, fw * 1.4);
    let shape = union_many(&[outline.clone(), inter(sockel, rect(ob.x0, 0.0, ob.x1, h))?]);
    let win = diff(inset(&outline, fw)?, &rect(-w_b / 2.0 - 1.0, -1.0, w_b / 2.0 + 1.0, fw * 1.4 + fw))?;
    let ring = diff(shape.clone(), &win)?;
    let wb = bounds(&win);
    let wh = wb.y1 - wb.y0;
    let tw = mx(6.0, w_b * 0.18);
    let tabs: Vec<(f64, f64)> = if o.stand { vec![(-w_b * 0.3, tw), (w_b * 0.3, tw)] } else { Vec::new() };
    let tab_area = union_many(&tabs.iter().map(|&(x, tw)| rect(x - tw / 2.0, -t, x + tw / 2.0, 0.5)).collect::<Vec<_>>());
    let (motifs, body) = theme_sky(o.theme.as_deref().unwrap_or("christmas"));
    let moon_r = wh * if body == "crescent" { 0.07 } else { 0.085 };
    let (mut mxx, my) = (wb.x1 - (wb.x1 - wb.x0) * 0.24, wb.y1 - wh * 0.16);
    // spitze Umrisse (Glocke, Baum, Stern): der Mond rückt zur Mitte, bis er ganz auf der Grundplatte liegt –
    // sonst würde neben dem Holz graviert oder der Rand angeschnitten
    let moon = |x: f64| -> Result<Multi, String> {
        let full = poly(&ellipse(x, my, moon_r, moon_r, 0.0, 48));
        if body == "crescent" {
            diff(full, &poly(&ellipse(x + moon_r * 0.45, my + moon_r * 0.25, moon_r * 0.9, moon_r * 0.9, 0.0, 48)))
        } else if body == "sun" {
            union(&[full, motif("suns", x, my, moon_r * 2.6)])
        } else {
            Ok(full)
        }
    };
    let on_plate = |m: &Multi| m.iter().flatten().flatten().all(|q| in_region(&outline, q[0], q[1]));
    while mxx > 0.0 && !on_plate(&moon(mxx)?) {
        mxx = mx(0.0, mxx - wh * 0.01);
    }
    let pos = o.text_pos.clone().unwrap_or_else(|| "none".into());
    let pos = if pos.is_empty() { "none".to_string() } else { pos };
    let mut tx = OrnamentText::default();
    let mut text_box: Option<[f64; 4]> = None;
    if pos != "none" && (!text.area.is_empty() || !text.lines.is_empty()) {
        let y0 = wb.y0 + wh * 0.5;
        let y_top = if o.sky == "none" { wb.y1 - wh * 0.08 } else { my - moon_r - wh * 0.03 };
        let mut y1 = mn(y_top, y0 + wh * 0.3);
        let half = |y: f64| {
            let mut w = 0.0;
            while w < wb.x1 && in_region(&win, w + 0.5, y) && in_region(&win, -w - 0.5, y) {
                w += 0.5;
            }
            w
        };
        while y1 > y0 + wh * 0.12 && half(y1) < half(y0) * 0.6 {
            y1 -= wh * 0.02;
        }
        let hw = mn(mn(half(y0), half((y0 + y1) / 2.0)), half(y1)) * 0.86;
        if y1 - y0 > wh * 0.05 && hw > 3.0 {
            text_box = Some([-hw, y0, hw, y1]);
            tx = fit_text(text, crate::nameconnect::Bounds { x0: -hw, y0, x1: hw, y1 }, 100.0);
        }
    }
    let seed = if o.seed == 0.0 || o.seed.is_nan() { 1.0 } else { o.seed };
    let mut r = Rng::new(seed);
    let mut layers: Vec<Multi> = Vec::new();
    let mut i = 0.0;
    while i < n {
        let k = if n > 1.0 { i / (n - 1.0) } else { 0.0 };
        let land = scene(&SceneOptions {
            x0: wb.x0 - 2.0,
            x1: wb.x1 + 2.0,
            bottom: wb.y0 - fw,
            base: wb.y0 + wh * (0.1 + 0.2 * k),
            hill: wh * (0.03 + 0.03 * k),
            item: wh * (0.26 - 0.1 * k),
            kind: o.scene.clone(),
            seed: (r.next() * 1e6).floor() + 1.0,
            houses: Some(if i == 0.0 { 0.25 } else { 0.45 }),
        })?
        .0;
        let land_in = if land.is_empty() { Vec::new() } else { inter(land, win.clone())? };
        let mut layer = union_many(&[ring.clone(), land_in, tab_area.clone()]);
        if layer.len() > 1 {
            let mut a = layer[0].clone();
            for p in &layer[1..] {
                if height_of(p) > height_of(&a) {
                    a = p.clone();
                }
            }
            layer = vec![a];
        }
        layers.push(fill_close_holes(layer));
        i += 1.0;
    }
    let mut dropped = 0usize;
    let mut back_lines: Vec<ScoreLine> = Vec::new();
    let text_lines = match o.text_lines {
        Some(v) if !v.is_nan() => v,
        _ => 0.0,
    };
    if pos == "front" && !tx.area.is_empty() {
        let tb = bounds(&tx.area);
        let lines_for_bar = if text_lines == 0.0 { 1.0 } else { text_lines };
        let bar = mx(1.5, ((tb.y1 - tb.y0) / mx(1.0, lines_for_bar)) * 0.09);
        let reach = inset(&outline, fw / 2.0)?;
        let bars: Vec<Multi> = line_baselines(&tx.area, text_lines).iter().map(|&base| rect(wb.x0 - 1.0, base - bar * 0.6, wb.x1 + 1.0, base + bar * 0.4)).collect();
        let stege = union(&bars)?;
        let mut front = union_many(&[layers[0].clone(), inter(tx.area.clone(), win.clone())?, inter(stege, reach)?]);
        if front.len() > 1 {
            let area = |p: &[Ring]| {
                let q = &p[0];
                let mut a = 0.0;
                let n = q.len();
                let mut j = n.wrapping_sub(1);
                for i in 0..n {
                    a += q[j][0] * q[i][1] - q[i][0] * q[j][1];
                    j = i;
                }
                a.abs()
            };
            dropped = front.len() - 1;
            let mut best = front[0].clone();
            for p in &front[1..] {
                if area(p) > area(&best) {
                    best = p.clone();
                }
            }
            front = vec![best];
        }
        layers[0] = front;
    }
    let mut back = union_many(&[shape.clone(), tab_area.clone()]);
    if o.bow {
        let top = ob.y1;
        let (lw, lh) = (w * 0.2, h * 0.075);
        let mut parts = vec![back];
        for sd in [-1.0, 1.0] {
            let outer = poly(&ellipse(sd * lw * 0.95, top + lh * 0.55, lw, lh, sd * 0.35, 48));
            let inner = poly(&ellipse(sd * lw * 0.95, top + lh * 0.55, lw * 0.6, lh * 0.45, sd * 0.35, 48));
            parts.push(diff(outer, &inner)?);
        }
        parts.push(poly(&ellipse(0.0, top + lh * 0.45, lw * 0.28, lh * 0.55, 0.0, 32)));
        parts.push(rect(-lw * 0.2, top - lh * 0.6, lw * 0.2, top + lh * 0.3));
        back = union(&parts)?;
    }
    if o.cable {
        back = diff(back, &poly(&ellipse(0.0, fw * 1.4 + 6.0, 3.5, 3.5, 0.0, 32)))?;
    }
    let mut back_engrave: Multi = Vec::new();
    if o.sky != "none" {
        let mut parts: Vec<Multi> = Vec::new();
        let mut sky = Rng::new(seed * 7.0 + 3.0);
        let y0 = wb.y0 + wh * 0.5;
        parts.push(moon(mxx)?);
        let win_in = inset(&win, 2.0)?;
        let mut i = 0;
        while i < 40 && parts.len() < 14 {
            i += 1;
            let x = wb.x0 + (wb.x1 - wb.x0) * (0.08 + sky.next() * 0.84);
            let y = y0 + (wb.y1 - y0) * sky.next();
            let s = wh * (0.035 + sky.next() * 0.035);
            let mi = ((sky.next() * motifs.len() as f64).floor() as usize) % motifs.len();
            let star = motif(motifs[mi], x, y, s * if motifs[0] == "stars" { 1.0 } else { 1.4 });
            if !polyclip::run(Op::Difference, &[star.clone(), win_in.clone()])?.is_empty() {
                continue;
            }
            if hypot2(x - mxx, y - my) < moon_r * (if body == "sun" { 1.4 } else { 1.0 }) + s {
                continue;
            }
            let tb2 = if !tx.area.is_empty() || !tx.lines.is_empty() { text_box } else { None };
            if let Some(b) = tb2 {
                if x + s > b[0] && x - s < b[2] && y + s > b[1] && y - s < b[3] {
                    continue;
                }
            }
            if parts[1..].iter().any(|p| {
                let b = bounds(p);
                hypot2((b.x0 + b.x1) / 2.0 - x, (b.y0 + b.y1) / 2.0 - y) < s * 1.3
            }) {
                continue;
            }
            parts.push(star);
        }
        if o.sky == "cut" {
            back = diff(back, &union(&parts)?)?;
        } else {
            back_engrave = union(&parts)?;
        }
    }
    if pos == "back" && !tx.area.is_empty() {
        back_engrave = union(&[back_engrave, tx.area.clone()])?;
    }
    if pos != "none" && !tx.lines.is_empty() {
        back_lines = tx.lines.clone();
    }
    let mut foot: Multi = Vec::new();
    let mut slots: Vec<Value> = Vec::new();
    if o.stand {
        let m = mx(8.0, t * 3.0);
        let depth = 2.0 * m + (n + 1.0) * t + n * mx(0.0, o.gap);
        foot = rect(-w_b / 2.0 - m, 0.0, w_b / 2.0 + m, depth);
        let mut cuts: Vec<Multi> = Vec::new();
        let mut i = 0.0;
        while i <= n {
            let y = m + i * (t + mx(0.0, o.gap));
            slots.push(json!({ "y": y }));
            for &(x, tw) in &tabs {
                cuts.push(rect(x - tw / 2.0 - SLOT_CLEAR, y - SLOT_CLEAR, x + tw / 2.0 + SLOT_CLEAR, y + t + SLOT_CLEAR));
            }
            i += 1.0;
        }
        foot = diff(foot, &union(&cuts)?)?;
    }
    Ok(json!({ "layers": layers, "back": back, "backEngrave": back_engrave, "foot": foot,
        "tabs": tabs.iter().map(|&(x, w)| json!({ "x": x, "w": w })).collect::<Vec<_>>(), "slots": slots,
        "w": w, "h": h, "backLines": back_lines, "dropped": dropped }))
}

/// Vergleich mit dem Fenster: Zahlen, Zapfen und Schlitze genau; Flächen nach Teilen, Ringen und Fläche (1 %, min. 1 mm²)
pub fn compare(got: &Value, want: &Value) -> Option<String> {
    if got.get("err").is_some() || want.get("err").is_some() {
        return exact_diff(got, want, "");
    }
    for k in ["tabs", "slots", "w", "h", "dropped"] {
        if let Some(d) = exact_diff(&got[k], &want[k], k) {
            return Some(d);
        }
    }
    let lens = |v: &Value| v.as_array().map_or(0, |a| a.len());
    let area_check = |k: String, a: &Value, b: &Value| -> Option<String> {
        if lens(a) != lens(b) {
            return Some(format!("{k}: {} vs {} parts", lens(a), lens(b)));
        }
        for (i, (p, q)) in a.as_array().into_iter().flatten().zip(b.as_array().into_iter().flatten()).enumerate() {
            if lens(p) != lens(q) {
                return Some(format!("{k}[{i}]: {} vs {} rings", lens(p), lens(q)));
            }
        }
        let (x, y) = (area_of(a), area_of(b));
        if !((x - y).abs() <= mx(1.0, 0.01 * y.abs())) {
            return Some(format!("{k}: area {x} vs {y}"));
        }
        None
    };
    if lens(&got["layers"]) != lens(&want["layers"]) {
        return Some("layers: count".into());
    }
    for (i, (a, b)) in got["layers"].as_array().into_iter().flatten().zip(want["layers"].as_array().into_iter().flatten()).enumerate() {
        if let Some(d) = area_check(format!("layers[{i}]"), a, b) {
            return Some(d);
        }
    }
    for k in ["back", "backEngrave", "foot"] {
        if let Some(d) = area_check(k.to_string(), &got[k], &want[k]) {
            return Some(d);
        }
    }
    if lens(&got["backLines"]) != lens(&want["backLines"]) {
        return Some("backLines: count".into());
    }
    None
}

pub fn check(job: &Job, want: &Value) -> Value {
    let got = shadow_box(&job.o, &job.text).unwrap_or_else(|e| json!({ "err": e }));
    match compare(&got, want) {
        None => Value::Null,
        Some(d) => json!(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn same_shadow_boxes_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("shadowbox-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 20);
        let mut moved = vec![];
        for c in &cases {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            let mut got = shadow_box(&job.o, &job.text).unwrap_or_else(|e| json!({ "err": e }));
            let mut c = c.clone();
            let name = format!("{}", c["name"]);
            // Fehler der Vorlage: der Mond ragte neben die Grundplatte. Nur dann darf der Himmel anders sein
            let out = |v: &Value| -> f64 {
                let m = |k: &str| -> Multi { serde_json::from_value(v[k].clone()).unwrap_or_default() };
                if m("backEngrave").is_empty() { return 0.0; }
                diff(m("backEngrave"), &m("back")).unwrap().iter().flatten().map(|r| crate::polyoffset::polygon_area(r).abs()).sum()
            };
            assert!(out(&got) < 1e-6, "{name}: engraving beside the plate");
            if out(&c["want"]) > 1.0 {
                moved.push(name.clone());
                (got["backEngrave"], c["want"]["backEngrave"]) = (json!([]), json!([]));
            }
            // im Test alle Punkt für Punkt (der lockere Vergleich ist für das Fenster, dessen Sinus anders rechnen kann)
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "{name}");
            assert_eq!(compare(&got, &c["want"]), None, "{name}");
            // das Fenster übernimmt das Ergebnis aus Rust: dieselben Felder wie im Fenster
            assert_eq!(crate::ornament::same_keys(&got, &c["want"], ""), None, "{name}: fields");
        }
        println!("{} shadow boxes the same as shadowBox.ts, moon moved onto the plate: {moved:?}", cases.len());
        assert!(moved.len() <= 4, "{moved:?}");
    }
}
