//! STECKTEILE – Zwillinge von `src/shelf.ts` (Steckregal: Seitenwände mit Kreuzschlitzen, Böden, Füße) und
//! `src/divider.ts` (Fachteiler: Längs- und Querstege halb/halb eingeschnitten, Rahmen, Boden, eigene Fachgrößen,
//! Schnittspalt). Dogbones an den Schlitz-Gründen kommen aus joints.rs, Flächen verknüpft polyclip.rs.
//!
//! Nur Vergleich beim Einfügen (shelfGen.ts, dividerGen.ts); eingefügt wird weiter, was das Fenster gerechnet hat.
//! Fälle: `tests/fixtures/slotparts-cases.json.gz`.

use crate::gcodesim::{js_space, mn, mx};
use crate::joints::add_bones;
use crate::jsmath::{self, js_round};
use crate::polyclip::{self, Multi, Op, Poly};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::f64::consts::PI;

fn clip(op: Op, geoms: &[Multi]) -> Result<Multi, String> {
    polyclip::run(op, geoms)
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Poly {
    vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]]
}

/// arr[i] wie in JavaScript: hinter dem Ende undefined, gerechnet als NaN
fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}

fn n_items(n: f64) -> usize {
    if n > 0.0 {
        n as usize
    } else {
        0
    }
}

// =====================================================================
// Steckregal
// =====================================================================

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShelfOptions {
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub shelves: f64,
    pub thickness: f64,
    pub bottom: f64,
    pub top: f64,
    pub overhang: f64,
    pub clearance: f64,
    pub tool: f64,
    pub relief: String,
    pub feet: bool,
}

pub fn shelf_levels(o: &ShelfOptions) -> Vec<f64> {
    let n = mx(2.0, js_round(o.shelves));
    let (a, b) = (o.bottom, o.height - o.top);
    (0..n_items(n)).map(|i| a + (b - a) * i as f64 / (n - 1.0)).collect()
}

pub fn shelf(o: &ShelfOptions) -> Result<Value, String> {
    let mut warnings: Vec<&str> = Vec::new();
    let (w, h, d, t) = (o.width, o.height, o.depth, o.thickness);
    let sw = t + o.clearance;
    let half = d / 2.0;
    let levels = shelf_levels(o);
    let r = o.tool / 2.0 + 0.02;
    let mut g: Vec<Multi> = vec![vec![rect(0.0, 0.0, d, h)]];
    g.extend(levels.iter().map(|&y| vec![rect(half, y - sw / 2.0, d + 1.0, y + sw / 2.0)]));
    let mut side = clip(Op::Difference, &g)?;
    if o.feet {
        let fh = mn(d * 0.25, at(&levels, 0) - sw / 2.0 - 10.0);
        if fh >= 3.0 {
            let mut pts: Vec<[f64; 2]> = Vec::new();
            for i in 0..=32 {
                let a = PI * i as f64 / 32.0;
                pts.push([d / 2.0 + d * 0.3 * jsmath::cos(a), fh * jsmath::sin(a)]);
            }
            let first = pts[0];
            pts.extend_from_slice(&[[d * 0.2, -1.0], [d * 0.8, -1.0], first]);
            side = clip(Op::Difference, &[side, vec![vec![pts]]])?;
        } else {
            warnings.push("shelf.warnFeet");
        }
    }
    let sx = [o.overhang + t / 2.0, w - o.overhang - t / 2.0];
    let mut g: Vec<Multi> = vec![vec![rect(0.0, 0.0, w, d)]];
    g.extend(sx.iter().map(|&x| vec![rect(x - sw / 2.0, -1.0, x + sw / 2.0, half)]));
    let mut board = clip(Op::Difference, &g)?;
    if o.tool > 0.0 {
        side = add_bones(side, r, &o.relief)?.0;
        board = add_bones(board, r, &o.relief)?.0;
    }
    let side_part = json!({ "kind": "side", "area": side, "w": d, "h": h });
    let board_part = json!({ "kind": "shelf", "area": board, "w": w, "h": d });
    let mut parts = vec![side_part.clone(), side_part];
    parts.extend(levels.iter().map(|_| board_part.clone()));
    let spacing = if levels.len() > 1 { levels[1] - levels[0] } else { 0.0 };
    if spacing < sw + 20.0 {
        warnings.push("shelf.warnSpacing");
    }
    let last = at(&levels, levels.len().wrapping_sub(1));
    if at(&levels, 0) - sw / 2.0 < 5.0 || h - last - sw / 2.0 < 5.0 {
        warnings.push("shelf.warnEdge");
    }
    if o.overhang < 0.0 || sx[1] - sx[0] < 2.0 * sw {
        warnings.push("shelf.warnOverhang");
    }
    if o.tool > 0.0 && o.tool > sw {
        warnings.push("shelf.warnTool");
    }
    if o.tool > 0.0 && o.relief == "none" {
        warnings.push("shelf.warnNoRelief");
    }
    Ok(json!({ "parts": parts, "levels": levels, "slotX": sx, "slotW": sw, "spacing": spacing, "warnings": warnings }))
}

// =====================================================================
// Fachteiler
// =====================================================================

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DividerOptions {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub outside: bool,
    pub wall: f64,
    pub thickness: f64,
    pub cols: f64,
    pub rows: f64,
    pub col_sizes: String,
    pub row_sizes: String,
    pub clearance: f64,
    pub gap: f64,
    pub kerf: f64,
    pub tool: f64,
    pub relief: String,
    pub divider_height: f64,
    pub outer: String,
}

/// passt auf /^\d*[.,]?\d+$/: nur Ziffern und höchstens ein Trennzeichen, am Ende eine Ziffer
fn num_like(p: &str) -> bool {
    let b = p.as_bytes();
    let seps = b.iter().filter(|&&c| c == b'.' || c == b',').count();
    !b.is_empty() && seps <= 1 && b.iter().all(|&c| c.is_ascii_digit() || c == b'.' || c == b',') && b[b.len() - 1].is_ascii_digit()
}

/// "40; 60; *" lesen; None bei Tippfehlern oder Werten ≤ 0
fn parse_sizes(s: &str) -> Option<Vec<Option<f64>>> {
    let mut out = Vec::new();
    for p in s.split(|c: char| c == ';' || js_space(c)).filter(|p| !p.is_empty()) {
        if p == "*" {
            out.push(None);
            continue;
        }
        if !num_like(p) {
            return None;
        }
        let v: f64 = p.replacen(',', ".", 1).parse().ok()?;
        if !(v > 0.0) {
            return None;
        }
        out.push(Some(v));
    }
    Some(out)
}

#[derive(serde::Serialize)]
pub struct Sizes {
    pub sizes: Vec<f64>,
    pub bad: bool,
    pub given: Option<f64>,
}

pub fn resolve_sizes(text: &str, count: f64, space: f64, t: f64) -> Sizes {
    let n = mx(1.0, js_round(count));
    let equal = |k: f64| {
        let c = (space - (k - 1.0) * t) / k;
        vec![c; n_items(k)]
    };
    let Some(parsed) = parse_sizes(text) else { return Sizes { sizes: equal(n), bad: true, given: None } };
    if parsed.is_empty() {
        return Sizes { sizes: equal(n), bad: false, given: None };
    }
    let k = parsed.len() as f64;
    let room = space - (k - 1.0) * t;
    let fixed = parsed.iter().fold(0.0, |a, v| a + v.unwrap_or(0.0));
    let stars = parsed.iter().filter(|v| v.is_none()).count() as f64;
    if stars > 0.0 {
        let rest = (room - fixed) / stars;
        return Sizes { sizes: parsed.iter().map(|v| v.unwrap_or(rest)).collect(), bad: false, given: None };
    }
    let vals: Vec<f64> = parsed.iter().map(|v| v.unwrap_or(f64::NAN)).collect();
    if (fixed - room).abs() < 0.01 {
        return Sizes { sizes: vals, bad: false, given: None };
    }
    Sizes { sizes: vals.iter().map(|v| v * room / fixed).collect(), bad: false, given: Some(fixed + (k - 1.0) * t) }
}

pub fn line_positions(sizes: &[f64], t: f64) -> Vec<f64> {
    let mut out = Vec::new();
    let mut p = 0.0;
    for &s in sizes.iter().take(sizes.len().saturating_sub(1)) {
        p += s;
        out.push(p + t / 2.0);
        p += t;
    }
    out
}

pub fn inner_size(o: &DividerOptions) -> (f64, f64, f64) {
    if !o.outside {
        return (o.width, o.depth, o.height);
    }
    let wall = if o.outer == "none" { o.wall } else { o.thickness };
    let floor = if o.outer == "frame" { 0.0 } else { wall };
    (o.width - 2.0 * wall, o.depth - 2.0 * wall, o.height - floor)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn make_part(kind: &str, len: f64, h: f64, slots: &[f64], from: &str, through_ends: bool, o: &DividerOptions) -> Result<Value, String> {
    let k = mx(0.0, o.kerf) / 2.0;
    let sw = o.thickness + o.clearance - 2.0 * k;
    let last = slots.len().wrapping_sub(1);
    let cuts: Vec<Multi> = slots
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            let lo = if through_ends && i == 0 { -k - 1.0 } else { x - sw / 2.0 };
            let hi = if through_ends && i == last { len + k + 1.0 } else { x + sw / 2.0 };
            vec![if from == "top" { rect(lo, h / 2.0 + k, hi, h + k + 1.0) } else { rect(lo, -k - 1.0, hi, h / 2.0 - k) }]
        })
        .collect();
    let body = rect(-k, -k, len + k, h + k);
    let cut_out = if cuts.is_empty() {
        vec![body]
    } else {
        let mut g = vec![vec![body]];
        g.extend(cuts);
        clip(Op::Difference, &g)?
    };
    let moved: Multi = cut_out.iter().map(|poly| poly.iter().map(|ring| ring.iter().map(|&[x, y]| [x + k, y + k]).collect()).collect()).collect();
    let area = if o.tool > 0.0 { add_bones(moved, o.tool / 2.0 + 0.02, &o.relief)?.0 } else { moved };
    let slots: Vec<f64> = slots.iter().map(|x| x + k).collect();
    Ok(json!({ "kind": kind, "area": area, "w": len + 2.0 * k, "h": h + 2.0 * k, "slots": slots, "from": from }))
}

pub(crate) fn round1(v: f64) -> f64 {
    jsmath::to_fixed(v, 1).parse().unwrap_or(f64::NAN)
}

pub(crate) fn msg(key: &str, vars: &[(&str, f64)]) -> Value {
    let mut m = Map::new();
    m.insert("key".into(), json!(key));
    if !vars.is_empty() {
        let mut v = Map::new();
        for (k, x) in vars {
            v.insert((*k).into(), json!(x));
        }
        m.insert("vars".into(), Value::Object(v));
    }
    Value::Object(m)
}

pub fn divider(o: &DividerOptions) -> Result<Value, String> {
    let mut errors: Vec<Value> = Vec::new();
    let mut warnings: Vec<Value> = Vec::new();
    let t = o.thickness;
    let framed = o.outer != "none";
    let (iw, id, ih) = inner_size(o);
    let part_h = if o.divider_height > 0.0 { o.divider_height } else { ih };
    let inner = json!({ "w": iw, "d": id, "h": ih });
    let empty = |errors: Vec<Value>, warnings: Vec<Value>| {
        json!({ "parts": [], "inner": inner, "outerSize": { "w": 0, "d": 0, "h": 0 }, "colSizes": [], "rowSizes": [], "xLines": [], "yLines": [],
            "slotW": t + o.clearance, "slotDepth": part_h / 2.0, "partH": part_h, "errors": errors, "warnings": warnings })
    };
    if !(t > 0.0) || !(iw > 0.0) || !(id > 0.0) || !(part_h > 0.0) {
        errors.push(msg("div.errSize", &[]));
        return Ok(empty(errors, warnings));
    }
    let col = resolve_sizes(&o.col_sizes, o.cols, iw, t);
    let row = resolve_sizes(&o.row_sizes, o.rows, id, t);
    if col.bad || row.bad {
        errors.push(msg("div.errSizes", &[]));
        return Ok(empty(errors, warnings));
    }
    if col.sizes.len() == 1 && row.sizes.len() == 1 && !framed {
        errors.push(msg("div.errNoParts", &[]));
        return Ok(empty(errors, warnings));
    }
    let smallest = col.sizes.iter().chain(&row.sizes).fold(f64::INFINITY, |a, &b| mn(a, b));
    if !(smallest > 0.0) {
        errors.push(msg("div.errTooMany", &[]));
        return Ok(empty(errors, warnings));
    }
    let x_lines = line_positions(&col.sizes, t);
    let y_lines = line_positions(&row.sizes, t);
    let sw = t + o.clearance;
    let len_x = if framed { iw + 2.0 * t } else { iw - 2.0 * o.gap };
    let len_y = if framed { id + 2.0 * t } else { id - 2.0 * o.gap };
    if !(len_x > sw) || !(len_y > sw) {
        errors.push(msg("div.errSlotWide", &[]));
        return Ok(empty(errors, warnings));
    }
    let slots_of = |lines: &[f64], len: f64| -> Vec<f64> {
        if framed {
            let mut v = vec![t / 2.0];
            v.extend(lines.iter().map(|x| x + t));
            v.push(len - t / 2.0);
            v
        } else {
            lines.iter().map(|x| x - o.gap).collect()
        }
    };
    let slots_x = slots_of(&x_lines, len_x);
    let slots_y = slots_of(&y_lines, len_y);
    let long = || make_part("long", len_x, part_h, &slots_x, "top", framed, o);
    let cross = || make_part("cross", len_y, part_h, &slots_y, "bottom", framed, o);
    let mut parts: Vec<Value> = Vec::new();
    if framed {
        for _ in 0..2 {
            let mut p = long()?;
            p["kind"] = json!("wallLong");
            parts.push(p);
        }
        for _ in 0..2 {
            let mut p = cross()?;
            p["kind"] = json!("wallCross");
            parts.push(p);
        }
    }
    for _ in &y_lines {
        parts.push(long()?);
    }
    for _ in &x_lines {
        parts.push(cross()?);
    }
    if o.outer == "tray" {
        let k = mx(0.0, o.kerf) / 2.0;
        let (w, h) = (len_x + 2.0 * k, len_y + 2.0 * k);
        parts.push(json!({ "kind": "base", "area": [rect(0.0, 0.0, w, h)], "w": w, "h": h, "slots": [], "from": null }));
    }
    if let Some(g) = col.given {
        warnings.push(msg("div.warnStretchW", &[("a", round1(g)), ("b", round1(iw))]));
    }
    if let Some(g) = row.given {
        warnings.push(msg("div.warnStretchD", &[("a", round1(g)), ("b", round1(id))]));
    }
    if part_h > ih + 1e-6 {
        warnings.push(msg("div.warnTall", &[("a", round1(part_h)), ("b", round1(ih))]));
    }
    if part_h < 2.0 * t {
        warnings.push(msg("div.warnLow", &[]));
    }
    if !framed && (x_lines.is_empty() || y_lines.is_empty()) {
        warnings.push(msg("div.warnOneWay", &[]));
    }
    if smallest - o.clearance < mx(3.0, o.tool) {
        warnings.push(msg("div.warnThin", &[("a", round1(smallest))]));
    }
    if o.tool > 0.0 && o.tool > sw {
        warnings.push(msg("div.warnTool", &[("a", round1(o.tool)), ("b", round1(sw))]));
    }
    if o.tool > 0.0 && o.relief == "none" {
        warnings.push(msg("div.warnNoRelief", &[]));
    }
    if o.tool <= 0.0 && o.kerf > t / 2.0 {
        warnings.push(msg("div.warnKerf", &[]));
    }
    if o.outer == "tray" {
        warnings.push(msg("div.warnBase", &[]));
    }
    let outer_h = part_h + if o.outer == "tray" { t } else { 0.0 };
    Ok(json!({ "parts": parts, "inner": inner, "outerSize": { "w": len_x, "d": len_y, "h": outer_h }, "colSizes": col.sizes, "rowSizes": row.sizes,
        "xLines": x_lines, "yLines": y_lines, "slotW": sw, "slotDepth": part_h / 2.0, "partH": part_h, "errors": errors, "warnings": warnings }))
}

/// Teile in Reihen auf eine Fläche legen (links nach rechts, dann nächste Reihe) – linke untere Ecke je Teil, Breite, Höhe
/// (Steckregal und Fachteiler beim Ablegen aufs Bett; früher layoutParts in shelf.ts)
#[allow(dead_code)] // die App braucht es nicht (WebAssembly, Tests)
pub fn layout_parts(sizes: &[(f64, f64)], max_w: f64, gap: f64) -> (Vec<[f64; 2]>, f64, f64) {
    let (mut at, mut x, mut y, mut row_h, mut w) = (Vec::with_capacity(sizes.len()), 0.0, 0.0, 0.0, 0.0);
    for &(sw, sh) in sizes {
        if x > 0.0 && x + sw > max_w {
            x = 0.0;
            y += row_h + gap;
            row_h = 0.0;
        }
        at.push([x, y]);
        x += sw + gap;
        row_h = mx(row_h, sh);
        w = mx(w, x - gap);
    }
    (at, w, y + row_h)
}

/// Wahrheitswert wie in JavaScript (`if (v)`)
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Maße aus dem Box-Generator übernehmen (immer als Innenmaße); None = diese Box passt nicht. b sind die gespeicherten
/// Einstellungen des Box-Generators (können aus einer alten Datei stammen: fehlende Zahlen = passt nicht). Früher fromBox in divider.ts.
#[allow(dead_code)] // die App braucht es nicht (WebAssembly, Tests)
pub fn from_box(b: &Value) -> Option<Value> {
    // Box-Arten mit rechteckigem, oben offenem oder ganz normalem Innenraum – die anderen haben Einbauten oder andere Formen
    const BOX_OK: [&str; 10] = ["closed", "open", "handle", "drawer", "lidbox", "planter", "scoop", "coin", "tissue", "lantern"];
    let ty = if truthy(&b["type"]) { b["type"].as_str()?.to_string() } else if truthy(&b["lid"]) { "closed".into() } else { "open".into() };
    let num = |k: &str| b[k].as_f64().unwrap_or(f64::NAN);
    let t = num("t");
    if !BOX_OK.contains(&ty.as_str()) || !(t > 0.0) {
        return None;
    }
    // Außenmaße wie outer_size in boxgen.rs (für diese Arten)
    let (w0, d0, h0) = (num("w"), num("d"), num("h"));
    let lidded = matches!(ty.as_str(), "closed" | "lantern" | "coin" | "tissue");
    let (ow, od, oh) = if truthy(&b["inner"]) {
        let tt = mx(0.1, t);
        (w0 + 2.0 * tt, d0 + 2.0 * tt, h0 + if lidded { 2.0 } else { 1.0 } * tt)
    } else {
        (w0, d0, h0)
    };
    let (w, d, h) = (ow - 2.0 * t, od - 2.0 * t, oh - if lidded { 2.0 } else { 1.0 } * t);
    if !(w > 0.0) || !(d > 0.0) || !(h > 0.0) {
        return None;
    }
    Some(json!({ "width": w, "depth": d, "height": h, "outside": false, "thickness": t }))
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
    fn same_shelves_and_dividers_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("slotparts-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        let (mut shelves, mut dividers) = (0, 0);
        for c in &cases {
            let got = if c["what"] == "shelf" {
                shelves += 1;
                shelf(&serde_json::from_value(c["o"].clone()).unwrap())
            } else {
                dividers += 1;
                divider(&serde_json::from_value(c["o"].clone()).unwrap())
            };
            same(&got.unwrap_or_else(|e| json!({ "err": e })), &c["want"], &format!("{}", c["name"]));
        }
        assert!(shelves >= 12 && dividers >= 25);
        println!("{shelves} shelves and {dividers} dividers the same as shelf.ts and divider.ts");
    }

    #[test]
    fn parts_in_rows() {
        let (at, w, h) = layout_parts(&[(100.0, 50.0), (100.0, 60.0), (100.0, 40.0)], 250.0, 10.0);
        assert_eq!(at, vec![[0.0, 0.0], [110.0, 0.0], [0.0, 70.0]]);
        assert_eq!((w, h), (210.0, 110.0));
        assert_eq!(layout_parts(&[], 100.0, 6.0), (vec![], 0.0, 0.0));
        // ein Teil breiter als die Fläche bleibt allein in seiner Reihe
        let (at, w, _) = layout_parts(&[(300.0, 10.0), (20.0, 10.0)], 250.0, 6.0);
        assert_eq!(at, vec![[0.0, 0.0], [0.0, 16.0]]);
        assert_eq!(w, 300.0);
    }

    #[test]
    fn sizes_from_the_box_generator() {
        let b = json!({ "w": 100, "d": 80, "h": 50, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0.1, "type": "open" });
        let with = |k: &str, v: Value| {
            let mut x = b.clone();
            x[k] = v;
            x
        };
        let dims = |w: f64, d: f64, h: f64| Some(json!({ "width": w, "depth": d, "height": h, "outside": false, "thickness": 3.0 }));
        assert_eq!(from_box(&b), dims(94.0, 74.0, 47.0));
        assert_eq!(from_box(&with("type", json!("closed"))), dims(94.0, 74.0, 44.0));
        let mut drawer = with("type", json!("drawer"));
        drawer["inner"] = json!(true);
        assert_eq!(from_box(&drawer), dims(100.0, 80.0, 50.0));
        assert_eq!(from_box(&with("type", json!("hex"))), None);
        assert_eq!(from_box(&with("type", json!("tray"))), None);
        // ohne Art: Deckel → geschlossen, sonst offen
        let mut lid = with("type", json!(""));
        lid["lid"] = json!(true);
        assert_eq!(from_box(&lid), dims(94.0, 74.0, 44.0));
        assert_eq!(from_box(&with("type", Value::Null)), dims(94.0, 74.0, 47.0));
        // kaputte oder alte Einstellungen
        assert_eq!(from_box(&with("t", json!(0))), None);
        assert_eq!(from_box(&with("w", Value::Null)), None);
        assert_eq!(from_box(&with("type", json!(5))), None);
        assert_eq!(from_box(&json!(null)), None);
        assert_eq!(from_box(&with("h", json!(3))), None);
        assert_eq!(from_box(&with("h", json!(5))), dims(94.0, 74.0, 2.0));
    }
}
