//! FUGEN AUSLEGEN – Zwilling des Fugen-Teils von `src/seamSplit.ts`: minCurveRadius, seamProfile (Maße von Noppe und
//! Finger, Fehler zu Fräser und Spiel), seamPath (Trennlinie aus Geraden und Bögen, auch parallel versetzt),
//! materialSpans und layoutSeam (wo Verbindungen Platz haben) und der Teil von splitDrawing, der die Fugen prüft und
//! auslegt (außerhalb, zu dicht, Löcher). Das Zerschneiden der Formen in Stücke bleibt im Fenster.
//!
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: beim Erzeugen der Stücke (splitJob.ts) rechnet Rust die Fugen
//! derselben Aufteilung nach; übernommen wird weiter das Ergebnis des Fensters.
//! Gemeinsame Fälle: `tests/fixtures/seamsplit-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::polyclip::{self, Multi, Op};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::f64::consts::PI;

type XY = [f64; 2];
const TOL: f64 = 0.004;
const NECK: f64 = 0.56;

#[derive(Deserialize, Clone, Debug)]
pub struct Seam {
    pub axis: String,
    pub pos: f64,
    pub joint: String,
    pub size: f64,
    pub depth: f64,
    pub count: f64,
    pub spacing: f64,
    pub clearance: f64,
    pub alternate: bool,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub part: Multi,
    /// die Fugen wie im Fenster (werden unverändert zurückgegeben)
    pub seams: Vec<Value>,
    pub tool_dia: f64,
    pub kind: String,
    pub shift: f64,
}

pub(crate) fn issue(code: &str, level: &str, seam: Option<usize>, fields: &[(&str, f64)]) -> Value {
    let mut m = Map::new();
    m.insert("code".into(), json!(code));
    m.insert("level".into(), json!(level));
    if let Some(s) = seam {
        m.insert("seam".into(), json!(s));
    }
    for (k, v) in fields {
        m.insert((*k).into(), json!(v));
    }
    Value::Object(m)
}

/// Kleinster Bogen-Radius der Trennlinie für diesen Fräser-Ø bzw. Schnittspalt
pub fn min_curve_radius(tool_dia: f64, kind: &str) -> f64 {
    if kind == "plasma" {
        return mx(2.0, 1.5 * mx(0.0, tool_dia));
    }
    if tool_dia > 0.0 {
        tool_dia * 0.55 + 0.2
    } else {
        0.2
    }
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub(crate) joint: String,
    pub(crate) c: f64,
    pub(crate) rho: f64,
    pub(crate) r: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
    pub(crate) half_w: f64,
    pub(crate) f: f64,
    pub(crate) d: f64,
    pub(crate) reach: f64,
    pub(crate) min_pitch: f64,
    pub(crate) errors: Vec<Value>,
}
fn profile_json(p: &Profile) -> Value {
    json!({ "joint": p.joint, "c": p.c, "rho": p.rho, "R": p.r, "w": p.w, "h": p.h, "halfW": p.half_w, "F": p.f, "D": p.d, "reach": p.reach,
        "minPitch": p.min_pitch, "errors": p.errors })
}

/// Einzelteile einer Fuge (für die Tests und die WebAssembly-Datei): op "radius" (kleinster Bogen), "profile" (Maße der
/// Verbindung), "path" (Trennlinie zu den Verbindungen feats, um d versetzt, von u0 bis u1)
#[allow(dead_code)] // die App braucht es nicht (Tests, WebAssembly)
pub fn geom(a: &Value) -> Result<Value, String> {
    let f = |k: &str| a.get(k).and_then(|v| v.as_f64());
    let kind = a.get("kind").and_then(|v| v.as_str()).unwrap_or("mill");
    let tool = f("toolDia").ok_or("toolDia")?;
    match a.get("op").and_then(|v| v.as_str()) {
        Some("radius") => Ok(json!(min_curve_radius(tool, kind))),
        Some(op @ ("profile" | "path")) => {
            let seam: Seam = serde_json::from_value(a.get("seam").cloned().unwrap_or(Value::Null)).map_err(|e| e.to_string())?;
            let p = seam_profile(&seam, tool, f("index").unwrap_or(0.0) as usize, kind);
            if op == "profile" {
                return Ok(profile_json(&p));
            }
            let feats: Vec<Feature> = a
                .get("feats")
                .and_then(|v| v.as_array())
                .ok_or("feats")?
                .iter()
                .map(|x| {
                    let g = |k: &str| x.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
                    if x.get("kind").and_then(|v| v.as_str()) == Some("run") { Feature::Run { s: g("s"), n: g("n") } } else { Feature::Knob { m: g("m"), dir: g("dir") } }
                })
                .collect();
            let pts = seam_path(&p, &feats, f("d").ok_or("d")?, f("u0").ok_or("u0")?, f("u1").ok_or("u1")?);
            Ok(json!(pts))
        }
        _ => Err("op".into()),
    }
}

pub fn seam_profile(seam: &Seam, tool_dia: f64, index: usize, kind: &str) -> Profile {
    let rho_min = min_curve_radius(tool_dia, kind);
    let mut p = Profile { joint: seam.joint.clone(), c: if seam.joint == "butt" { 0.0 } else { mx(0.0, seam.clearance) }, rho: rho_min, r: 0.0, w: 0.0, h: 0.0, half_w: 0.0, f: 0.0, d: 0.0, reach: 0.0, min_pitch: 0.0, errors: vec![] };
    let err = |p: &mut Profile, code: &str, v: f64| p.errors.push(issue(code, "error", Some(index), &[("v", (v * 10.0 - 1e-9).ceil() / 10.0)]));
    if seam.joint == "puzzle" {
        let s = seam.size;
        p.r = s / 2.0;
        p.rho = mx(rho_min, 0.16 * s);
        p.w = (NECK * s) / 2.0 + p.rho;
        p.h = p.rho + mx(0.0, jsmath::pow(p.r + p.rho, 2.0) - jsmath::pow(p.w, 2.0)).sqrt();
        p.half_w = mx(p.w, p.r);
        p.reach = p.h + p.r;
        p.min_pitch = 2.0 * p.half_w + if seam.alternate { 1.0 } else { tool_dia + 2.0 * p.c + 0.5 };
        // der Fräser muss durch die Öffnung in die Mulde des Gegenstücks kommen
        if tool_dia > 0.0 && NECK * s + 2.0 * p.c < tool_dia + 0.2 {
            let v = (tool_dia + 0.2 - 2.0 * p.c) / NECK;
            err(&mut p, "knobSmall", v);
        }
        let c_max = mn(mn(((1.0 - NECK) * s) / 4.0, p.rho), p.r) - 0.05;
        if p.c > c_max {
            p.errors.push(issue("clearBig", "error", Some(index), &[("v", mx(0.0, (c_max * 100.0).floor() / 100.0))]));
        }
    } else if seam.joint == "finger" {
        p.rho = mx(rho_min, 0.5);
        p.f = seam.size;
        p.d = seam.depth;
        p.reach = p.d / 2.0;
        if p.f < 2.0 * p.rho {
            let v = 2.0 * p.rho;
            err(&mut p, "fingerSmall", v);
        }
        if p.d < 2.0 * p.rho {
            let v = 2.0 * p.rho;
            err(&mut p, "fingerShallow", v);
        }
        if p.c > p.rho - 0.05 {
            let v = mx(0.0, ((p.rho - 0.05) * 100.0).floor() / 100.0);
            p.errors.push(issue("clearBig", "error", Some(index), &[("v", v)]));
        }
    }
    p
}

/// Eine Verbindung auf der Fuge: Noppe (Mitte m, dir +1 = ragt zur Seite B) oder Finger-Reihe (ab s, n Finger)
#[derive(Clone, Copy, Debug)]
pub enum Feature {
    Knob { m: f64, dir: f64 },
    Run { s: f64, n: f64 },
}
fn feat_json(f: &Feature) -> Value {
    match f {
        Feature::Knob { m, dir } => json!({ "kind": "knob", "m": m, "dir": dir }),
        Feature::Run { s, n } => json!({ "kind": "run", "s": s, "n": n }),
    }
}
fn feat_key(f: &Feature) -> f64 {
    match f {
        Feature::Knob { m, .. } => *m,
        Feature::Run { s, .. } => *s,
    }
}

/// Trennlinie in den eigenen Koordinaten der Fuge: u entlang, v quer (v > 0 = Seite B); d = Parallel-Abstand
pub fn seam_path(p: &Profile, feats: &[Feature], d: f64, u0: f64, u1: f64) -> Vec<XY> {
    let mut pts: Vec<XY> = vec![];
    fn add(pts: &mut Vec<XY>, u: f64, v: f64) {
        if pts.last().is_none_or(|l| hypot2(l[0] - u, l[1] - v) > 1e-9) {
            pts.push([u, v]);
        }
    }
    // Bogen um (cu, cv): sweep > 0 dreht nach links → Radius − d, sonst Radius + d
    let arc = |pts: &mut Vec<XY>, cu: f64, cv: f64, r: f64, a0: f64, sweep: f64| {
        let rr = if sweep > 0.0 { r - d } else { r + d };
        if rr <= 1e-9 {
            add(pts, cu, cv);
            return;
        }
        let n = mx(2.0, (sweep.abs() / (2.0 * jsmath::acos(mx(-1.0, 1.0 - TOL / rr)))).ceil());
        let mut i = 0.0;
        while i <= n {
            let a = a0 + (sweep * i) / n;
            add(pts, cu + rr * jsmath::cos(a), cv + rr * jsmath::sin(a));
            i += 1.0;
        }
    };
    // Stufe bei u = at von Höhe a nach b
    let step = |pts: &mut Vec<XY>, at: f64, a: f64, b: f64| {
        let hgt = (b - a).abs();
        let up = if b > a { 1.0 } else { -1.0 };
        let rho = p.rho;
        if hgt < 1e-9 {
            return;
        }
        if hgt >= 2.0 * rho {
            arc(pts, at - rho, a + up * rho, rho, -up * PI / 2.0, up * PI / 2.0);
            add(pts, at + up * d * -1.0, b - up * rho);
            arc(pts, at + rho, b - up * rho, rho, PI, -up * PI / 2.0);
        } else {
            let th = jsmath::acos(1.0 - hgt / (2.0 * rho));
            let hl = rho * jsmath::sin(th);
            arc(pts, at - hl, a + up * rho, rho, -up * PI / 2.0, up * th);
            arc(pts, at + hl, b - up * rho, rho, up * (PI / 2.0 + th), -up * th);
        }
    };
    add(&mut pts, u0, d);
    let mut order: Vec<usize> = (0..feats.len()).collect();
    order.sort_by(|&x, &y| (feat_key(&feats[x]) - feat_key(&feats[y])).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    for &fi in &order {
        match feats[fi] {
            Feature::Knob { m, dir: s } => {
                let a1 = jsmath::atan2(p.h - p.rho, p.w);
                add(&mut pts, m - p.w, d);
                arc(&mut pts, m - p.w, s * p.rho, p.rho, -s * PI / 2.0, s * (a1 + PI / 2.0));
                arc(&mut pts, m, s * p.h, p.r, s * (a1 + PI), -s * (PI + 2.0 * a1));
                arc(&mut pts, m + p.w, s * p.rho, p.rho, s * (PI - a1), s * (PI / 2.0 + a1));
                add(&mut pts, m + p.w, d);
            }
            Feature::Run { s, n } => {
                // Finger: abwechselnd +D/2 (Finger von A) und −D/2 (Finger von B), am Anfang und Ende eine halbe Stufe
                let mut level = 0.0;
                let mut k = 0.0;
                while k <= n {
                    let next = if k == n { 0.0 } else { (if k % 2.0 == 0.0 { 1.0 } else { -1.0 }) * p.d / 2.0 };
                    step(&mut pts, s + k * p.f, level, next);
                    level = next;
                    k += 1.0;
                }
            }
        }
    }
    add(&mut pts, u1, d);
    pts
}

pub(crate) fn to_world(seam: &Seam, u: f64, v: f64) -> XY {
    if seam.axis == "x" {
        [seam.pos + v, u]
    } else {
        [u, seam.pos + v]
    }
}

pub(crate) fn ring_area(r: &[XY]) -> f64 {
    let n = r.len();
    let mut a = 0.0;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        a += r[j][0] * r[i][1] - r[i][0] * r[j][1];
        j = i;
    }
    a / 2.0
}
pub(crate) fn area_of(m: &Multi) -> f64 {
    m.iter().fold(0.0, |s, poly| s + poly.iter().enumerate().fold(0.0, |t, (i, r)| t + (if i > 0 { -1.0 } else { 1.0 }) * ring_area(r).abs()))
}

#[derive(Clone, Copy)]
pub(crate) struct Bx {
    pub(crate) min_x: f64,
    pub(crate) min_y: f64,
    pub(crate) max_x: f64,
    pub(crate) max_y: f64,
}
pub(crate) fn box_of_ring(r: &[XY]) -> Bx {
    let mut b = Bx { min_x: f64::INFINITY, min_y: f64::INFINITY, max_x: f64::NEG_INFINITY, max_y: f64::NEG_INFINITY };
    for &[x, y] in r {
        if x < b.min_x {
            b.min_x = x;
        }
        if x > b.max_x {
            b.max_x = x;
        }
        if y < b.min_y {
            b.min_y = y;
        }
        if y > b.max_y {
            b.max_y = y;
        }
    }
    b
}
pub(crate) fn box_of(m: &Multi) -> Option<Bx> {
    let mut b: Option<Bx> = None;
    for poly in m {
        let o = box_of_ring(&poly[0]);
        b = Some(match b {
            None => o,
            Some(b) => Bx { min_x: mn(b.min_x, o.min_x), min_y: mn(b.min_y, o.min_y), max_x: mx(b.max_x, o.max_x), max_y: mx(b.max_y, o.max_y) },
        });
    }
    b
}

pub(crate) fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    vec![vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]]]
}

/// Strecken der Fugenlinie, die durch Material laufen (u-Werte, aufsteigend)
fn material_spans(m: &Multi, seam: &Seam) -> Vec<[f64; 2]> {
    let mut us: Vec<f64> = vec![];
    let x = seam.axis == "x";
    for poly in m {
        for r in poly {
            let n = r.len();
            let mut j = n.wrapping_sub(1);
            for i in 0..n {
                let (a, b) = (r[j], r[i]);
                j = i;
                let va = (if x { a[0] } else { a[1] }) - seam.pos;
                let vb = (if x { b[0] } else { b[1] }) - seam.pos;
                if (va > 0.0) == (vb > 0.0) {
                    continue;
                }
                let t = va / (va - vb);
                let (ua, ub) = if x { (a[1], b[1]) } else { (a[0], b[0]) };
                us.push(ua + t * (ub - ua));
            }
        }
    }
    us.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = vec![];
    let mut i = 0;
    while i + 1 < us.len() {
        if us[i + 1] - us[i] > 1e-6 {
            out.push([us[i], us[i + 1]]);
        }
        i += 2;
    }
    out
}

pub(crate) fn layout_seam(seam: &Seam, index: usize, prof: &Profile, m: &Multi, crossing: &[(f64, f64)], tool_dia: f64, issues: &mut Vec<Value>) -> Vec<Feature> {
    if prof.joint == "butt" || !prof.errors.is_empty() {
        return vec![];
    }
    let edge = mx(3.0, tool_dia);
    // Material-Strecken, an Kreuzungen mit Quer-Fugen unterbrochen
    let mut spans = material_spans(m, seam);
    for &(at, reach) in crossing {
        let (lo, hi) = (at - reach - edge, at + reach + edge);
        spans = spans
            .into_iter()
            .flat_map(|[a, b]| if b <= lo || a >= hi { vec![[a, b]] } else { vec![[a, mn(b, lo)], [mx(a, hi), b]] })
            .filter(|[a, b]| b - a > 1e-6)
            .collect();
    }
    // Platz einer Verbindung als Rechteck: muss ganz im Material liegen
    let free = |ua: f64, ub: f64, va: f64, vb: f64| -> bool {
        let (p0, p1) = (to_world(seam, ua, va), to_world(seam, ub, vb));
        let bx = rect(mn(p0[0], p1[0]), mn(p0[1], p1[1]), mx(p0[0], p1[0]), mx(p0[1], p1[1]));
        let d = polyclip::run(Op::Difference, &[bx, m.clone()]).unwrap_or_default();
        area_of(&d) < 1e-6
    };
    let mut feats: Vec<Feature> = vec![];
    let (mut short, mut shortest, mut dropped, mut turn) = (0, f64::INFINITY, 0, 0);
    for &[a, b] in &spans {
        let (l, lo, hi) = (b - a, a + edge, b - edge);
        if prof.joint == "puzzle" {
            let reach = prof.reach + prof.c + edge;
            let mut n = if seam.count > 0.0 { seam.count } else { mx(1.0, js_round(l / mx(1.0, seam.spacing))) };
            while n > 0.0 && (hi - lo) / n < (if n > 1.0 { prof.min_pitch } else { 2.0 * prof.half_w }) {
                n -= 1.0;
            }
            if n < 1.0 {
                short += 1;
                shortest = mn(shortest, l);
                continue;
            }
            let slot = (hi - lo) / n;
            let mut k = 0.0;
            while k < n {
                let dir = if seam.alternate && turn % 2 == 1 { -1.0 } else { 1.0 };
                let s0 = lo + k * slot;
                let mid = s0 + slot / 2.0;
                k += 1.0;
                let fits = |mm: f64| free(mm - prof.half_w - edge, mm + prof.half_w + edge, if dir > 0.0 { -edge } else { -reach }, if dir > 0.0 { reach } else { edge });
                // erst die Mitte des Platzes, dann in kleinen Schritten nach beiden Seiten
                let mut at: Option<f64> = None;
                let room = slot / 2.0 - prof.half_w - if n > 1.0 { (prof.min_pitch - 2.0 * prof.half_w) / 2.0 } else { 0.0 };
                let mut o = 0.0;
                while o <= room + 1e-9 && at.is_none() {
                    let sgs: &[f64] = if o != 0.0 { &[1.0, -1.0] } else { &[1.0] };
                    for &sg in sgs {
                        if fits(mid + sg * o) {
                            at = Some(mid + sg * o);
                            break;
                        }
                    }
                    o += 2.0;
                }
                let Some(at) = at else {
                    dropped += 1;
                    continue;
                };
                feats.push(Feature::Knob { m: at, dir });
                turn += 1;
            }
        } else {
            let rd = prof.d / 2.0 + prof.c + edge;
            let max_fit = ((hi - lo - 2.0 * prof.rho) / prof.f).floor();
            let n = if seam.count > 0.0 { mn(seam.count, max_fit) } else { max_fit };
            if n < 1.0 {
                short += 1;
                shortest = mn(shortest, l);
                continue;
            }
            let s = (a + b) / 2.0 - (n * prof.f) / 2.0;
            // jeder Finger braucht Material unter sich; zusammenhängende gute Finger bilden eine Reihe
            let mut from = -1.0;
            let mut k = 0.0;
            while k <= n {
                let ok = k < n && free(s + k * prof.f - prof.rho - edge, s + (k + 1.0) * prof.f + prof.rho + edge, -rd, rd);
                if ok && from < 0.0 {
                    from = k;
                }
                if !ok && from >= 0.0 {
                    feats.push(Feature::Run { s: s + from * prof.f, n: k - from });
                    from = -1.0;
                }
                if !ok && k < n {
                    dropped += 1;
                }
                k += 1.0;
            }
        }
    }
    if short > 0 {
        issues.push(issue("shortSpan", "warn", Some(index), &[("n", short as f64), ("v", js_round(shortest * 10.0) / 10.0)]));
    }
    if dropped > 0 {
        issues.push(issue("noRoom", "warn", Some(index), &[("n", dropped as f64)]));
    }
    if feats.is_empty() && !spans.is_empty() {
        issues.push(issue("plain", "warn", Some(index), &[]));
    }
    feats
}

/// Die Fugen einer Aufteilung prüfen und auslegen (wie splitDrawing, ohne die Formen zu teilen)
pub fn seam_layouts(job: &Job) -> Result<Value, String> {
    let mut issues: Vec<Value> = vec![];
    let m = &job.part;
    let Some(bounds) = box_of(m) else { return Ok(json!({ "seams": [], "issues": [] })) };
    let (tool_dia, kind, shift) = (job.tool_dia, job.kind.as_str(), job.shift);
    if kind == "laser" && !(tool_dia > 0.0) {
        issues.push(issue("kerf0", "warn", None, &[]));
    }
    let seams: Vec<Seam> = job.seams.iter().map(|v| serde_json::from_value(v.clone()).map_err(|e| e.to_string())).collect::<Result<_, _>>()?;
    let all: Vec<(usize, Profile)> = seams.iter().enumerate().map(|(i, s)| (i, seam_profile(s, tool_dia, i, kind))).collect();
    let mut inside: Vec<usize> = vec![];
    for (i, _) in &all {
        let s = &seams[*i];
        let (lo, hi) = if s.axis == "x" { (bounds.min_x, bounds.max_x) } else { (bounds.min_y, bounds.max_y) };
        if s.pos > lo + 0.5 && s.pos < hi - 0.5 {
            inside.push(*i);
        } else {
            issues.push(issue("outside", "warn", Some(*i), &[]));
        }
    }
    for &i in &inside {
        issues.extend(all[i].1.errors.iter().cloned());
    }
    let edge = mx(3.0, tool_dia);
    let along = |ax: &str| -> Vec<usize> {
        let mut v: Vec<usize> = inside.iter().copied().filter(|&i| seams[i].axis == ax).collect();
        v.sort_by(|&p, &q| (seams[p].pos - seams[q].pos).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        v
    };
    let (xs, ys) = (along("x"), along("y"));
    let band = |i: usize| (if all[i].1.errors.is_empty() { all[i].1.reach } else { 0.0 }) + mx(all[i].1.c, shift);
    for set in [&xs, &ys] {
        for k in 1..set.len() {
            let need = band(set[k - 1]) + band(set[k]) + edge;
            if seams[set[k]].pos - seams[set[k - 1]].pos < need {
                issues.push(issue("close", "error", Some(set[k]), &[("v", need.ceil())]));
            }
        }
    }
    let mut layouts: Vec<Value> = vec![];
    for &i in &inside {
        let s = &seams[i];
        let prof = &all[i].1;
        let cross: Vec<(f64, f64)> = (if s.axis == "x" { &ys } else { &xs }).iter().map(|&c| (seams[c].pos, band(c))).collect();
        let feats = layout_seam(s, i, prof, m, &cross, tool_dia, &mut issues);
        let knobs_a = feats.iter().any(|f| matches!(f, Feature::Knob { dir, .. } if *dir < 0.0));
        let knobs_b = feats.iter().any(|f| matches!(f, Feature::Knob { dir, .. } if *dir > 0.0));
        let runs = feats.iter().any(|f| matches!(f, Feature::Run { .. }));
        let (u0, u1) = if s.axis == "x" { (bounds.min_y - 5.0, bounds.max_y + 5.0) } else { (bounds.min_x - 5.0, bounds.max_x + 5.0) };
        let line: Vec<XY> = seam_path(prof, &feats, 0.0, u0, u1).iter().map(|&[u, v]| to_world(s, u, v)).collect();
        layouts.push(json!({ "seam": job.seams[i].clone(), "index": i, "profile": profile_json(prof), "feats": feats.iter().map(feat_json).collect::<Vec<_>>(),
            "reachA": if runs || knobs_a { prof.reach } else { 0.0 }, "reachB": if runs || knobs_b { prof.reach } else { 0.0 }, "line": line }));
    }
    // Ausschnitte, durch die eine Fuge läuft
    for &i in &inside {
        let s = &seams[i];
        let mut n = 0;
        for poly in m {
            for h in &poly[1..] {
                let b = box_of_ring(h);
                if if s.axis == "x" { b.min_x < s.pos && b.max_x > s.pos } else { b.min_y < s.pos && b.max_y > s.pos } {
                    n += 1;
                }
            }
        }
        if n > 0 {
            issues.push(issue("hole", "warn", Some(i), &[("n", n as f64)]));
        }
    }
    Ok(json!({ "seams": layouts, "issues": issues }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use std::io::Read;

    #[test]
    fn geom_gives_radius_profile_and_path() {
        assert_eq!(geom(&json!({ "op": "radius", "toolDia": 6.0 })).unwrap(), json!(min_curve_radius(6.0, "mill")));
        let seam = json!({ "axis": "x", "pos": 0, "joint": "puzzle", "size": 24, "depth": 12, "count": 0, "spacing": 120, "clearance": 0.1, "alternate": true });
        let p = geom(&json!({ "op": "profile", "seam": seam, "toolDia": 6.0 })).unwrap();
        assert_eq!(p["R"], json!(12.0));
        let pts = geom(&json!({ "op": "path", "seam": seam, "toolDia": 6.0, "feats": [{ "kind": "knob", "m": 100, "dir": 1 }], "d": 0, "u0": 0, "u1": 200 })).unwrap();
        assert!(pts.as_array().unwrap().len() > 10);
        assert!(geom(&json!({ "op": "x", "toolDia": 1.0 })).is_err());
    }
    #[test]
    fn same_seams_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("seamsplit-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        for c in all["radii"].as_array().unwrap() {
            let got = min_curve_radius(c["d"].as_f64().unwrap(), c["kind"].as_str().unwrap());
            assert_eq!(exact_diff(&json!(got), &c["want"], ""), None, "radius {} {}", c["d"], c["kind"]);
        }
        let cases = all["splits"].as_array().unwrap();
        assert!(cases.len() >= 25);
        for c in cases {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            let got = seam_layouts(&job).unwrap_or_else(|e| json!({ "err": e }));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "{}", c["name"]);
        }
        println!("{} seam layouts the same as seamSplit.ts", cases.len());
    }
}
