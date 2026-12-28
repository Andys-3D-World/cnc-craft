//! HOLZVERBINDUNGEN – Zwilling von `src/joints.ts`: Fingerzinken (mit Dogbones oder T-Bones an den Innenecken) und
//! Schwalbenschwanz in der Fläche (Außenecken gerundet), beide mit Spiel. Dazu `offset_area` (Fläche versetzen, über
//! polyoffset.rs) und `add_bones` (Dogbones/T-Bones), die auch Regal und Trennwände brauchen.
//! Flächen verknüpft `polyclip.rs` (Zwilling von polygon-clipping).
//!
//! Nur Vergleich beim Einfügen (jointGen.ts); eingefügt wird weiter, was das Fenster gerechnet hat. Sinus und Kosinus
//! können in der letzten Stelle abweichen (jsmath.rs), deshalb mit kleiner Toleranz. Fälle: `tests/fixtures/joint-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::polyclip::{self, Multi, Op, Ring};
use crate::polyoffset::offset_polygon;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::f64::consts::PI;

type XY = [f64; 2];
const TYPE_ERROR: &str = "TypeError";

fn clip(op: Op, geoms: &[Multi]) -> Result<Multi, String> {
    polyclip::run(op, geoms)
}

fn circle(cx: f64, cy: f64, r: f64) -> Result<Ring, String> {
    let n = mx(24.0, mn(120.0, (2.0 * PI * r / 0.2).ceil()));
    let mut out: Ring = Vec::new();
    let mut i = 0.0;
    while i < n {
        out.push([cx + r * jsmath::cos(2.0 * PI * i / n), cy + r * jsmath::sin(2.0 * PI * i / n)]);
        i += 1.0;
    }
    let first = *out.first().ok_or(TYPE_ERROR)?;
    out.push(first);
    Ok(out)
}

fn close(pts: &[XY]) -> Result<Ring, String> {
    let first = *pts.first().ok_or(TYPE_ERROR)?;
    let mut out = pts.to_vec();
    out.push(first);
    Ok(out)
}

fn ring_area(r: &[XY]) -> f64 {
    let mut a = 0.0;
    let n = r.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        a += r[j][0] * r[i][1] - r[i][0] * r[j][1];
        j = i;
    }
    a / 2.0
}

/// Ring ohne den doppelten Endpunkt (slice(0, -1))
fn open(r: &[XY]) -> &[XY] {
    &r[..r.len().saturating_sub(1)]
}

/// Fläche um d versetzen (> 0 größer, < 0 kleiner) – Außenring und Löcher
pub(crate) fn offset_area(m: &Multi, d: f64) -> Result<Multi, String> {
    if d.abs() < 1e-9 {
        return Ok(m.clone());
    }
    let mut parts: Vec<Multi> = Vec::new();
    for poly in m {
        let Some(ring0) = poly.first() else { return Err(TYPE_ERROR.into()) };
        let mut outer: Vec<Ring> = Vec::new();
        for l in offset_polygon(open(ring0), d, 0.01) {
            outer.push(close(&l)?);
        }
        if outer.is_empty() {
            continue;
        }
        let polys: Vec<Multi> = outer.into_iter().map(|r| vec![vec![r]]).collect();
        let mut res = clip(Op::Union, &polys)?;
        for hole in &poly[1..] {
            let mut h: Vec<Multi> = Vec::new();
            for l in offset_polygon(open(hole), -d, 0.01) {
                h.push(vec![vec![close(&l)?]]);
            }
            if !h.is_empty() {
                let mut geoms = vec![res];
                geoms.extend(h);
                res = clip(Op::Difference, &geoms)?;
            }
        }
        parts.push(res);
    }
    if parts.is_empty() {
        Ok(Vec::new())
    } else {
        clip(Op::Union, &parts)
    }
}

/// Innenecken (Material-Seite über 180°) eines Rings; `hole`: Material liegt außen; `min_turn`: kleinster Knick (°)
fn concave_corners(ring: &[XY], hole: bool, min_turn: f64) -> Vec<(XY, XY, XY)> {
    let pts = open(ring);
    let ccw = (if ring_area(ring) > 0.0 { 1.0 } else { -1.0 }) * (if hole { -1.0 } else { 1.0 });
    let lim = jsmath::sin(min_turn * PI / 180.0);
    let len = pts.len();
    let mut out = Vec::new();
    for i in 0..len {
        let (a, p, b) = (pts[(i + len - 1) % len], pts[i], pts[(i + 1) % len]);
        let n1 = hypot2(a[0] - p[0], a[1] - p[1]);
        let n2 = hypot2(b[0] - p[0], b[1] - p[1]);
        if n1 < 1e-9 || n2 < 1e-9 {
            continue;
        }
        let cr = ((p[0] - a[0]) * (b[1] - p[1]) - (p[1] - a[1]) * (b[0] - p[0])) / (n1 * n2);
        let dot = ((p[0] - a[0]) * (b[0] - p[0]) + (p[1] - a[1]) * (b[1] - p[1])) / (n1 * n2);
        let sharp = dot < 0.0 || cr.abs() >= lim;
        if cr * ccw < -1e-9 && sharp {
            out.push((p, [(a[0] - p[0]) / n1, (a[1] - p[1]) / n1], [(b[0] - p[0]) / n2, (b[1] - p[1]) / n2]));
        }
    }
    out
}

/// Dogbones/T-Bones an allen scharfen Innenecken (Knick ab 30°) abziehen
pub(crate) fn add_bones(m: Multi, r: f64, kind: &str) -> Result<(Multi, usize), String> {
    if kind == "none" || r <= 0.0 {
        return Ok((m, 0));
    }
    let mut cuts: Vec<Multi> = Vec::new();
    for poly in &m {
        for (ri, ring) in poly.iter().enumerate() {
            for (p, e1, e2) in concave_corners(ring, ri > 0, 30.0) {
                let dir = if kind == "dogbone" {
                    let (bx, by) = (e1[0] + e2[0], e1[1] + e2[1]);
                    let n = hypot2(bx, by);
                    [bx / n, by / n]
                } else if e1[0].abs() > e2[0].abs() {
                    e1
                } else {
                    e2
                };
                cuts.push(vec![vec![circle(p[0] + dir[0] * r, p[1] + dir[1] * r, r)?]]);
            }
        }
    }
    if cuts.is_empty() {
        return Ok((m, 0));
    }
    let n = cuts.len();
    let mut geoms = vec![m.clone()];
    geoms.extend(cuts.iter().cloned());
    // geht es in einem Stück nicht (fast gleiche Punkte), dann mit den Umwegen von `flatkit::cut`
    Ok((clip(Op::Difference, &geoms).or_else(|_| crate::flatkit::cut(m, &cuts))?, n))
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JointOptions {
    pub kind: String,
    pub width: f64,
    pub thickness: f64,
    pub count: f64,
    pub length_a: f64,
    pub length_b: f64,
    pub tool: f64,
    pub clearance: f64,
    pub relief: String,
    pub angle: f64,
    pub depth: f64,
}

fn fingers(o: &JointOptions) -> Result<Value, String> {
    let mut warnings: Vec<&str> = Vec::new();
    let (w, t) = (o.width, o.thickness);
    let mut n = mx(3.0, js_round(o.count));
    if n % 2.0 == 0.0 {
        n += 1.0;
    }
    let s = w / n;
    let xa = -mx(o.length_a, 2.0 * t);
    let mut a: Vec<XY> = vec![[xa, 0.0]];
    let mut i = 0.0;
    while i < n {
        let x = if i % 2.0 == 0.0 { 0.0 } else { -t };
        a.push([x, i * s]);
        a.push([x, (i + 1.0) * s]);
        i += 1.0;
    }
    a.push([xa, w]);
    let xb = mx(o.length_b, t);
    let mut b: Vec<XY> = vec![[xb, w]];
    let mut i = n - 1.0;
    while i >= 0.0 {
        let x = if i % 2.0 == 1.0 { -t } else { 0.0 };
        b.push([x, (i + 1.0) * s]);
        b.push([x, i * s]);
        i -= 1.0;
    }
    b.push([xb, 0.0]);
    let r = o.tool / 2.0;
    let (ba, na) = add_bones(vec![vec![close(&a)?]], r + 0.02, &o.relief)?;
    let (bb, nb) = add_bones(vec![vec![close(&b)?]], r + 0.02, &o.relief)?;
    let ba = offset_area(&ba, -o.clearance / 2.0)?;
    let bb = offset_area(&bb, -o.clearance / 2.0)?;
    if o.tool > 0.0 && s - o.clearance < o.tool {
        warnings.push("joint.warnTool");
    }
    if o.tool > 0.0 && o.relief == "none" {
        warnings.push("joint.warnNoRelief");
    }
    Ok(json!({ "a": ba, "b": bb, "segments": n, "bones": na + nb, "warnings": warnings }))
}

fn dovetail(o: &JointOptions) -> Result<Value, String> {
    let mut warnings: Vec<&str> = Vec::new();
    let w = o.width;
    let d = mx(1.0, o.depth);
    let n = mx(1.0, js_round(o.count));
    let p = w / n;
    let ta = jsmath::tan(o.angle * PI / 180.0);
    let tip = p * 0.58;
    let base = tip - 2.0 * d * ta;
    if base < mx(1.0, o.tool) {
        warnings.push("joint.warnNarrow");
    }
    let mut tails: Vec<Ring> = Vec::new();
    let mut i = 0.0;
    while i < n {
        let c = (i + 0.5) * p;
        let hb = mx(0.5, base / 2.0);
        let ht = tip / 2.0;
        tails.push(vec![[-0.01, c - hb], [d, c - ht], [d, c + ht], [-0.01, c + hb], [-0.01, c - hb]]);
        i += 1.0;
    }
    let la = o.length_a;
    let rect_a = vec![vec![[-la, 0.0], [0.0, 0.0], [0.0, w], [-la, w], [-la, 0.0]]];
    let lb = mx(o.length_b, d + 2.0);
    let rect_b = vec![vec![[0.0, 0.0], [lb, 0.0], [lb, w], [0.0, w], [0.0, 0.0]]];
    let mut ga: Vec<Multi> = vec![vec![rect_a]];
    ga.extend(tails.iter().map(|tl| vec![vec![tl.clone()]]));
    let mut aa = clip(Op::Union, &ga)?;
    let mut gb: Vec<Multi> = vec![vec![rect_b]];
    gb.extend(tails.iter().map(|tl| vec![vec![tl.iter().map(|&[x, y]| [mx(0.0, x), y]).collect::<Ring>()]]));
    let mut bb = clip(Op::Difference, &gb)?;
    let r = if o.tool > 0.0 { o.tool / 2.0 + mx(0.1, o.clearance) } else { 0.0 };
    if r > 0.0 {
        aa = offset_area(&offset_area(&aa, -r)?, r)?;
        bb = offset_area(&offset_area(&bb, -r)?, r)?;
    }
    aa = offset_area(&aa, -o.clearance / 2.0)?;
    bb = offset_area(&bb, -o.clearance / 2.0)?;
    if bb.len() > 1 || aa.len() > 1 {
        warnings.push("joint.warnNarrow");
    }
    Ok(json!({ "a": aa, "b": bb, "segments": n, "bones": 0, "warnings": warnings }))
}

/// joint(o) wie im Fenster
pub fn joint(o: &JointOptions) -> Result<Value, String> {
    if o.kind == "finger" {
        fingers(o)
    } else {
        dovetail(o)
    }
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
    fn same_joints_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("joint-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 30);
        let mut helpers = 0;
        for c in &cases {
            let j = &c["job"];
            let m = || -> Multi { serde_json::from_value(j["m"].clone()).unwrap() };
            let f = |k: &str| j[k].as_f64().unwrap();
            let got = match c["what"].as_str() {
                Some("offset") => offset_area(&m(), f("d")).map(|a| json!(a)),
                Some("bones") => add_bones(m(), f("r"), j["kind"].as_str().unwrap()).map(|(area, n)| json!({ "area": area, "n": n })),
                Some("corners") => {
                    let ring: Vec<XY> = serde_json::from_value(j["ring"].clone()).unwrap();
                    let list = concave_corners(&ring, j["hole"].as_bool().unwrap(), f("minTurn"));
                    Ok(json!(list.iter().map(|(p, e1, e2)| json!({ "p": p, "e1": e1, "e2": e2 })).collect::<Vec<_>>()))
                }
                _ => joint(&serde_json::from_value(c["o"].clone()).unwrap()),
            };
            helpers += usize::from(c["what"].is_string());
            same(&got.unwrap_or_else(|e| json!({ "err": e })), &c["want"], &format!("{}", c["name"]));
        }
        assert!(helpers >= 30);
        println!("{} joints the same as joints.ts", cases.len());
    }
}
