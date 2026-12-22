//! ZEICHNUNG NEU EINLESEN – Zwilling von `src/reimportMatch.ts`: Herkunfts-Notiz (cleanImp, stampImport), Geometrie einer
//! Form (geoOf, sameForm, sameCurve), Abbildungen (fitSimilar, applySimilar), wo jedes Teil liegt (Notizen oder Auflegen),
//! und der Plan: gleich, geändert, neu, weg, bearbeitet, unklar (planReimport).
//!
//! Formen sind die Objekte des Fensters (JSON, Felder in derselben Reihenfolge). Alte Formen werden über ihre Nummer
//! angesprochen (im Fenster: das Objekt selbst als Schlüssel von Map/Set), Reihenfolgen wie in JavaScript (Map in
//! Einfüge-Reihenfolge, stabile Sortierung). Nur Vergleich: den Plan nimmt weiter das Fenster.
//! Fälle: `tests/fixtures/reimport-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_num, js_round};
use crate::linkedcopies::{apply_pt, apply_rigid, compose, control_points, fit_rigid, invert, is_linked, js_str, map_key, Mat, IDENT};
use crate::shapes::{is_closed_shape, scale_shape, shape_to_paths, truthy, Pt};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

const MM_TO_PIXEL: f64 = 2.0;
pub const CURVE_TOL: f64 = 0.04;
const REF_TOL: f64 = 0.02;
const MAX_KEYS: usize = 12;
const UNIT_FACTORS: [f64; 8] = [25.4, 1.0 / 25.4, 10.0, 0.1, 1000.0, 0.001, 304.8, 1.0 / 304.8];

fn p(x: f64, y: f64) -> Pt {
    Pt { x, y }
}
/// Math.round(v * 1e4) / 1e4, −0 → 0
fn r4(v: f64) -> f64 {
    let n = js_round(v * 1e4) / 1e4;
    if n == 0.0 {
        0.0
    } else {
        n
    }
}
/// typeof s === "string" ? s.slice(0, n) : "" (n in UTF-16-Einheiten)
fn cut_text(s: Option<&Value>, n: usize) -> String {
    match s {
        Some(Value::String(t)) => {
            let u: Vec<u16> = t.encode_utf16().take(n).collect();
            String::from_utf16_lossy(&u)
        }
        _ => String::new(),
    }
}
/// Number(v)
fn js_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().ok().filter(|_| !t.contains(|c: char| c.is_alphabetic() && c != 'e' && c != 'E')).unwrap_or(f64::NAN)
            }
        }
        _ => f64::NAN,
    }
}
fn finite_num(v: Option<&Value>) -> Option<f64> {
    v.and_then(|x| x.as_f64()).filter(|f| f.is_finite())
}
fn sort_utf16(v: &mut [String]) {
    v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
}

// =====================================================================
// HERKUNFTS-NOTIZ ("imp")
// =====================================================================

#[derive(Clone, Debug)]
pub struct Imp {
    pub f: String,
    pub k: Option<Vec<String>>,
    pub l: Option<String>,
    pub r: Vec<f64>,
    pub i: Vec<usize>,
    pub n: f64,
    pub len: f64,
    pub area: f64,
    pub d: Option<f64>,
    pub m: Option<Value>,
}

/// Schlüssel/Ebene aus einer fremden Datei: nur kurze Texte
pub fn clean_keys(k: Option<&Value>) -> Option<Vec<String>> {
    let a = k?.as_array()?;
    let mut out: Vec<String> = vec![];
    for x in a {
        let t = cut_text(Some(x), 60);
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    sort_utf16(&mut out);
    out.truncate(MAX_KEYS);
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}
fn clean_mesh(m: Option<&Value>) -> Option<Value> {
    let m = m?;
    if !m.is_object() {
        return None;
    }
    let v = m.get("v").and_then(|v| v.as_str())?;
    if !["top", "front", "left", "bottom", "back", "right"].contains(&v) {
        return None;
    }
    let (h, pp) = (js_number(m.get("h")), js_number(m.get("p")));
    if !h.is_finite() || !pp.is_finite() || pp <= 0.0 {
        return None;
    }
    Some(json!({ "v": v, "h": h, "p": pp, "holes": m.get("holes") != Some(&Value::Bool(false)), "feat": m.get("feat") == Some(&Value::Bool(true)) }))
}
/// Herkunfts-Notiz aus einer Projektdatei (nicht vertrauenswürdig): vollständig und vernünftig, sonst None
pub fn clean_imp(v: Option<&Value>) -> Option<Imp> {
    let v = v?;
    if !truthy(Some(v)) || !v.is_object() {
        return None;
    }
    let f = v.get("f").and_then(|x| x.as_str())?;
    if f.is_empty() || f.encode_utf16().count() > 40 {
        return None;
    }
    let r = v.get("r").and_then(|x| x.as_array())?;
    let i = v.get("i").and_then(|x| x.as_array())?;
    if r.len() != i.len() * 2 || i.is_empty() || i.len() > 3 {
        return None;
    }
    let r: Vec<f64> = r.iter().map(|x| finite_num(Some(x))).collect::<Option<_>>()?;
    let i: Vec<usize> = i.iter().map(|x| x.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0 && f.is_finite()).map(|f| f as usize)).collect::<Option<_>>()?;
    let n = v.get("n").and_then(|x| x.as_f64()).filter(|f| f.fract() == 0.0 && *f >= 0.0 && f.is_finite())?;
    let len = finite_num(v.get("len"))?;
    let area = finite_num(v.get("area"))?;
    let k = clean_keys(v.get("k"));
    let l = cut_text(v.get("l"), 120);
    Some(Imp { f: f.to_string(), k, l: if l.is_empty() { None } else { Some(l) }, r, i, n, len, area, d: finite_num(v.get("d")), m: clean_mesh(v.get("m")) })
}
fn imp_json(m: &Imp) -> Value {
    let mut o = Map::new();
    o.insert("f".into(), json!(m.f));
    o.insert("r".into(), json!(m.r));
    o.insert("i".into(), json!(m.i));
    o.insert("n".into(), json!(m.n));
    o.insert("len".into(), json!(m.len));
    o.insert("area".into(), json!(m.area));
    if let Some(k) = &m.k {
        o.insert("k".into(), json!(k));
    }
    if let Some(l) = &m.l {
        o.insert("l".into(), json!(l));
    }
    if let Some(d) = m.d {
        o.insert("d".into(), json!(d));
    }
    if let Some(mm) = &m.m {
        o.insert("m".into(), mm.clone());
    }
    Value::Object(o)
}

/// Für das Fenster (WebAssembly, reimport_imp): Notiz einer Form schreiben ({op: "stamp", shape, toFile, meta} → {imp}) oder
/// eine gespeicherte prüfen ({op: "clean", v} → Notiz oder null)
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn imp_call(a: &Value) -> Value {
    match a.get("op").and_then(|o| o.as_str()) {
        Some("stamp") => {
            let mut s = a.get("shape").cloned().unwrap_or(Value::Null);
            let m: Option<Mat> = a.get("toFile").and_then(|v| serde_json::from_value(v.clone()).ok());
            stamp_import(&mut s, m.as_ref(), a.get("meta").unwrap_or(&Value::Null));
            json!({ "imp": s.get("imp").cloned().unwrap_or(Value::Null) })
        }
        Some("clean") => clean_imp(a.get("v")).map_or(Value::Null, |m| imp_json(&m)),
        // Form der Datei an ihren Platz auf dem Bett (placedShape im Fenster): m = Abbildung des Teils, grow = größere Einheit
        Some("place") => {
            let (Some(mut s), Some(m)) = (a.get("shape").cloned(), a.get("m").and_then(|v| serde_json::from_value::<Mat>(v.clone()).ok())) else { return Value::Null };
            let Some(grow) = a.get("grow").and_then(|v| v.as_f64()) else { return Value::Null };
            apply_similar(&mut s, &grown_mat(&m, grow));
            s
        }
        // Einträge des Plans je Art zählen (Zahlen im Fenster)
        Some("counts") => count_kinds(a.get("kinds")),
        _ => Value::Null,
    }
}

/// Abbildung eines Teils, wenn die größere Einheit der Datei übernommen wird (grow = 1: unverändert)
pub fn grown_mat(m: &Mat, grow: f64) -> Mat {
    if grow == 1.0 {
        *m
    } else {
        compose(m, &[grow, 0.0, 0.0, grow, 0.0, 0.0])
    }
}

fn count_kinds(kinds: Option<&Value>) -> Value {
    let mut n = [0u32; 6];
    const KINDS: [&str; 6] = ["same", "changed", "new", "gone", "edited", "unclear"];
    for k in kinds.and_then(|v| v.as_array()).into_iter().flatten() {
        if let Some(i) = KINDS.iter().position(|x| Some(*x) == k.as_str()) {
            n[i] += 1;
        }
    }
    Value::Object(KINDS.iter().zip(n).map(|(k, v)| (k.to_string(), json!(v))).collect())
}

/// Herkunfts-Notiz einer Form schreiben. to_file = Abbildung Bett → Datei (None: die Form liegt schon im Datei-Rahmen)
pub fn stamp_import(shape: &mut Value, to_file: Option<&Mat>, meta: &Value) {
    let Some(g) = geo_of(shape, to_file) else {
        shape.as_object_mut().map(|o| o.shift_remove("imp"));
        return;
    };
    let pts: Vec<Pt> = match g.circle {
        Some((x, y, _)) => vec![p(x, y)],
        None => control_points(shape).into_iter().map(|q| if let Some(m) = to_file { apply_pt(m, q) } else { q }).collect(),
    };
    if pts.is_empty() {
        shape.as_object_mut().map(|o| o.shift_remove("imp"));
        return;
    }
    let mut idx = vec![0usize];
    let (mut best, mut at) = (1e-6, -1i64);
    for (i, q) in pts.iter().enumerate() {
        let d = hypot2(q.x - pts[0].x, q.y - pts[0].y);
        if d > best {
            best = d;
            at = i as i64;
        }
    }
    if at > 0 {
        idx.push(at as usize);
        let (a, b, len) = (pts[0], pts[at as usize], best);
        let (mut b2, mut at2) = (1e-3, -1i64);
        for (i, q) in pts.iter().enumerate() {
            let d = ((b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x)).abs() / len;
            if d > b2 {
                b2 = d;
                at2 = i as i64;
            }
        }
        if at2 > 0 {
            idx.push(at2 as usize);
        }
    }
    let k = clean_keys(meta.get("k"));
    let l = cut_text(meta.get("l"), 120);
    let mut o = Map::new();
    o.insert("f".into(), meta.get("f").cloned().unwrap_or(Value::Null));
    if let Some(k) = k {
        o.insert("k".into(), json!(k));
    }
    if !l.is_empty() {
        o.insert("l".into(), json!(l));
    }
    o.insert("r".into(), json!(idx.iter().flat_map(|&i| [r4(pts[i].x), r4(pts[i].y)]).collect::<Vec<_>>()));
    o.insert("i".into(), json!(idx));
    o.insert("n".into(), json!(if g.circle.is_some() { 0 } else { pts.len() }));
    o.insert("len".into(), json!(r4(g.len)));
    o.insert("area".into(), json!(r4(g.area)));
    if let Some(d) = meta.get("d") {
        o.insert("d".into(), d.clone());
    }
    if truthy(meta.get("m")) {
        o.insert("m".into(), meta["m"].clone());
    }
    if meta.get("f").is_none() {
        o.shift_remove("f");
    }
    if let Some(s) = shape.as_object_mut() {
        s.insert("imp".into(), Value::Object(o));
    }
}

// =====================================================================
// GEOMETRIE EINER FORM
// =====================================================================

#[derive(Clone, Debug)]
pub struct Geo {
    pub circle: Option<(f64, f64, f64)>,
    pub pts: Vec<Pt>,
    pub closed: bool,
    pub len: f64,
    pub area: f64,
    pub cx: f64,
    pub cy: f64,
    pub size: f64,
    pub bx: [f64; 4],
}

fn scale_of(m: &Mat) -> f64 {
    (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
}

/// Geometrie einer Form, durch m gesehen (None = wie sie ist)
pub fn geo_of(s: &Value, m: Option<&Mat>) -> Option<Geo> {
    let paths = shape_to_paths(s);
    let path = paths.first()?;
    if path.pts.len() < 2 {
        return None;
    }
    let pts: Vec<Pt> = match m {
        Some(m) => path.pts.iter().map(|q| apply_pt(m, *q)).collect(),
        None => path.pts.clone(),
    };
    let (mut len, mut area) = (0.0, 0.0);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let n = pts.len();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if a.x < x0 {
            x0 = a.x;
        }
        if a.x > x1 {
            x1 = a.x;
        }
        if a.y < y0 {
            y0 = a.y;
        }
        if a.y > y1 {
            y1 = a.y;
        }
        if i < n - 1 || path.closed {
            len += hypot2(b.x - a.x, b.y - a.y);
        }
        area += a.x * b.y - b.x * a.y;
    }
    if !(x0 + x1 + y0 + y1).is_finite() {
        return None;
    }
    let mut g = Geo {
        circle: None,
        pts,
        closed: path.closed,
        len,
        area: if path.closed { (area / 2.0).abs() } else { 0.0 },
        cx: (x0 + x1) / 2.0,
        cy: (y0 + y1) / 2.0,
        size: hypot2(x1 - x0, y1 - y0),
        bx: [x0, y0, x1, y1],
    };
    if s.get("type").and_then(|t| t.as_str()) == Some("circle") {
        let c0 = p(crate::shapes::num(s, "x"), crate::shapes::num(s, "y"));
        let c = match m {
            Some(m) => apply_pt(m, c0),
            None => c0,
        };
        let r = crate::shapes::num(s, "w").abs() * m.map_or(1.0, scale_of);
        g.circle = Some((c.x, c.y, r));
        g.cx = c.x;
        g.cy = c.y;
        g.len = 2.0 * PI * r;
        g.area = PI * r * r;
        g.size = 2.0 * r * std::f64::consts::SQRT_2;
        g.bx = [c.x - r, c.y - r, c.x + r, c.y + r];
    }
    Some(g)
}

fn dist_to_curve(q: Pt, g: &Geo) -> f64 {
    if let Some((x, y, r)) = g.circle {
        return (hypot2(q.x - x, q.y - y) - r).abs();
    }
    let mut best = f64::INFINITY;
    let n = g.pts.len();
    let last = if g.closed { n } else { n - 1 };
    for i in 0..last {
        let (a, b) = (g.pts[i], g.pts[(i + 1) % n]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let u = if l2 > 0.0 { mx(0.0, mn(1.0, ((q.x - a.x) * dx + (q.y - a.y) * dy) / l2)) } else { 0.0 };
        let (ex, ey) = (a.x + dx * u - q.x, a.y + dy * u - q.y);
        let d = ex * ex + ey * ey;
        if d < best {
            best = d;
        }
    }
    best.sqrt()
}

/// Kann das dieselbe Kurve sein (Art, Länge, Fläche), egal wo?
pub fn same_form(a: &Geo, b: &Geo, tol: f64) -> bool {
    if a.closed != b.closed {
        return false;
    }
    let lt = mx(6.0 * tol, 0.004 * mx(a.len, b.len));
    if (a.len - b.len).abs() > lt {
        return false;
    }
    (a.area - b.area).abs() <= mx(4.0 * tol * tol, tol * mx(a.len, b.len))
}

pub fn same_curve(a: &Geo, b: &Geo, tol: f64) -> bool {
    if a.closed != b.closed {
        return false;
    }
    for i in 0..4 {
        if (a.bx[i] - b.bx[i]).abs() > tol * 1.5 {
            return false;
        }
    }
    if let (Some(ca), Some(cb)) = (a.circle, b.circle) {
        return hypot2(ca.0 - cb.0, ca.1 - cb.1) <= tol && (ca.2 - cb.2).abs() <= tol;
    }
    if !same_form(a, b, tol) {
        return false;
    }
    if a.pts.len() == b.pts.len() && a.pts.iter().zip(&b.pts).all(|(q, r)| (q.x - r.x).abs() <= tol && (q.y - r.y).abs() <= tol) {
        return true;
    }
    let near = |x: &Geo, y: &Geo| {
        let step = mx(1.0, (x.pts.len() as f64 / 160.0).floor()) as usize;
        let mut i = 0;
        while i < x.pts.len() {
            if dist_to_curve(x.pts[i], y) > tol {
                return false;
            }
            i += step;
        }
        true
    };
    near(a, b) && near(b, a)
}

fn like_imported(imp: &Imp, g: &Geo, tol: f64) -> bool {
    if (imp.len - g.len).abs() > mx(6.0 * tol, 0.004 * g.len) || (imp.area - g.area).abs() > mx(1.0, tol * g.len) {
        return false;
    }
    if imp.n == 0.0 {
        return g.circle.is_some_and(|c| hypot2(imp.r[0] - c.0, imp.r[1] - c.1) <= tol);
    }
    for i in 0..imp.i.len() {
        if dist_to_curve(p(imp.r[2 * i], imp.r[2 * i + 1]), g) > tol {
            return false;
        }
    }
    true
}

// =====================================================================
// ABBILDUNGEN
// =====================================================================

/// Drehen + verschieben + spiegeln + gleichmäßig skalieren, Punkt für Punkt (None = keine)
pub fn fit_similar(from: &[Pt], to: &[Pt], tol: f64) -> Option<Mat> {
    let n = from.len();
    if n == 0 || n != to.len() {
        return None;
    }
    let (mut fx, mut fy, mut tx, mut ty) = (0.0, 0.0, 0.0, 0.0);
    for i in 0..n {
        fx += from[i].x;
        fy += from[i].y;
        tx += to[i].x;
        ty += to[i].y;
    }
    let nf = n as f64;
    fx /= nf;
    fy /= nf;
    tx /= nf;
    ty /= nf;
    let go = |sg: f64| -> Option<Mat> {
        let (mut sxx, mut sxy, mut suu) = (0.0, 0.0, 0.0);
        for i in 0..n {
            let (ux, uy, vx, vy) = (sg * (from[i].x - fx), from[i].y - fy, to[i].x - tx, to[i].y - ty);
            sxx += ux * vx + uy * vy;
            sxy += ux * vy - uy * vx;
            suu += ux * ux + uy * uy;
        }
        let mut k = if suu > 1e-9 { hypot2(sxx, sxy) / suu } else { 1.0 };
        if !(k > 1e-6) {
            return None;
        }
        if (k - 1.0).abs() < 1e-5 {
            k = 1.0;
        }
        let mut ang = if suu > 1e-9 { jsmath::atan2(sxy, sxx) } else { 0.0 };
        let q = js_round(ang / (PI / 2.0)) * (PI / 2.0);
        if (ang - q).abs() < 1e-6 {
            ang = q;
        }
        let clean = |v: f64| {
            if v.abs() < 1e-12 {
                0.0
            } else if (v - 1.0).abs() < 1e-12 {
                1.0
            } else if (v + 1.0).abs() < 1e-12 {
                -1.0
            } else {
                v
            }
        };
        let c = clean(jsmath::cos(ang)) * k;
        let s = clean(jsmath::sin(ang)) * k;
        let mut m: Mat = [sg * c, sg * s, -s, c, 0.0, 0.0];
        m[4] = tx - (m[0] * fx + m[2] * fy);
        m[5] = ty - (m[1] * fx + m[3] * fy);
        for i in 0..n {
            let q = apply_pt(&m, from[i]);
            if hypot2(q.x - to[i].x, q.y - to[i].y) > tol {
                return None;
            }
        }
        Some(m)
    };
    go(1.0).or_else(|| go(-1.0))
}

/// Form der Datei mit M legen (mit den Schritten des Fensters)
pub fn apply_similar(s: &mut Value, m: &Mat) {
    let k = scale_of(m);
    if (k - 1.0).abs() > 1e-9 {
        scale_shape(s, 0.0, 0.0, k, k);
    }
    apply_rigid(s, &[m[0] / k, m[1] / k, m[2] / k, m[3] / k, m[4], m[5]]);
}

fn mat_key(m: &Mat) -> String {
    format!(
        "{}|{}",
        (0..4).map(|i| js_num(js_round(m[i] * 2000.0))).collect::<Vec<_>>().join(","),
        (4..6).map(|i| js_num(js_round(m[i] * 10.0))).collect::<Vec<_>>().join(",")
    )
}
fn same_mat(a: &Mat, b: &Mat) -> bool {
    a.iter().zip(b.iter()).enumerate().all(|(i, (x, y))| (x - y).abs() < if i < 4 { 1e-3 } else { 0.2 })
}

// =====================================================================
// EINGABE
// =====================================================================

/// Formen, die mitmachen: aus dieser Datei, keine verknüpfte Kopie, kein Bild, kein Generator, ein Punktezug
fn candidates<'a>(list: &'a [Value], source: &str) -> Vec<&'a Value> {
    list.iter()
        .filter(|s| truthy(Some(s)) && s.get("source").and_then(|v| v.as_str()) == Some(source) && !is_linked(s) && s.get("type").and_then(|t| t.as_str()) != Some("image") && !truthy(s.get("gen")) && shape_to_paths(s).len() == 1)
        .collect()
}

#[derive(Clone)]
struct Old {
    s: Value,
    list: usize,
    imp: Option<Imp>,
    edited: bool,
}
#[derive(Clone)]
struct Clu {
    list: usize,
    m: Mat,
    olds: Vec<usize>,
    exact: bool,
    ambiguous: bool,
    moved_in_file: bool,
}
struct Fresh {
    s: Value,
    g: Geo,
    imp: Option<Imp>,
    part: String,
}

/// Map in Einfüge-Reihenfolge (wie in JavaScript)
#[derive(Clone)]
struct OMap<V> {
    v: Vec<(usize, V)>,
}
impl<V> Default for OMap<V> {
    fn default() -> Self {
        OMap { v: vec![] }
    }
}
impl<V: Clone> OMap<V> {
    fn get(&self, k: usize) -> Option<&V> {
        self.v.iter().find(|x| x.0 == k).map(|x| &x.1)
    }
    fn has(&self, k: usize) -> bool {
        self.v.iter().any(|x| x.0 == k)
    }
    fn set(&mut self, k: usize, val: V) {
        match self.v.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1 = val,
            None => self.v.push((k, val)),
        }
    }
    fn size(&self) -> usize {
        self.v.len()
    }
    fn values(&self) -> impl Iterator<Item = &V> {
        self.v.iter().map(|x| &x.1)
    }
}
/// Set in Einfüge-Reihenfolge
fn push_unique<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if !v.contains(&x) {
        v.push(x);
    }
}
fn group_of<K: PartialEq, V>(groups: &mut Vec<(K, Vec<V>)>, k: K, v: V) {
    match groups.iter_mut().find(|g| g.0 == k) {
        Some(g) => g.1.push(v),
        None => groups.push((k, vec![v])),
    }
}

// =====================================================================
// 1. WO LIEGEN DIE TEILE?
// =====================================================================

fn refs_of(o: &Old) -> Vec<Pt> {
    let imp = o.imp.as_ref().unwrap();
    (0..imp.i.len()).map(|j| p(imp.r[2 * j], imp.r[2 * j + 1])).collect()
}
fn kind(s: &Value) -> &str {
    s.get("type").and_then(|t| t.as_str()).unwrap_or("")
}
fn refs_now(o: &Old) -> Option<Vec<Pt>> {
    let imp = o.imp.as_ref().unwrap();
    if imp.n == 0.0 {
        return if kind(&o.s) == "circle" { Some(vec![p(crate::shapes::num(&o.s, "x"), crate::shapes::num(&o.s, "y"))]) } else { None };
    }
    let pts = control_points(&o.s);
    if kind(&o.s) == "circle" || pts.len() as f64 != imp.n || imp.i.iter().any(|&i| i >= pts.len()) {
        return None;
    }
    Some(imp.i.iter().map(|&i| pts[i]).collect())
}
fn fits(o: &Old, m: &Mat) -> bool {
    let Some(now) = refs_now(o) else { return false };
    let k = scale_of(m);
    let refs = refs_of(o);
    if !refs.iter().enumerate().all(|(i, q)| {
        let a = apply_pt(m, *q);
        hypot2(a.x - now[i].x, a.y - now[i].y) <= REF_TOL * mx(1.0, k)
    }) {
        return false;
    }
    let imp = o.imp.as_ref().unwrap();
    geo_of(&o.s, None).is_some_and(|g| (g.len - imp.len * k).abs() <= 0.02 + 1e-4 * g.len && (g.area - imp.area * k * k).abs() <= 0.05 + 1e-4 * g.area)
}
fn own_fit(o: &Old) -> Option<Mat> {
    let now = refs_now(o)?;
    if now.len() < 2 {
        return None;
    }
    let m = fit_similar(&refs_of(o), &now, REF_TOL)?;
    if fits(o, &m) {
        Some(m)
    } else {
        None
    }
}

/// Beste gemeinsame Abbildung; given = schon gefundene Abbildungen in der Nähe
fn common_fit(olds: &[Old], list: &[usize], given: &[Mat]) -> Option<(Mat, Vec<usize>)> {
    let mut best: Option<(Mat, Vec<usize>)> = None;
    let take = |m: Option<Mat>, best: &mut Option<(Mat, Vec<usize>)>| {
        let Some(m) = m else { return };
        let hit: Vec<usize> = list.iter().copied().filter(|&o| fits(&olds[o], &m)).collect();
        if hit.len() > best.as_ref().map_or(0, |b| b.1.len()) {
            *best = Some((m, hit));
        }
    };
    let sound: Vec<usize> = list.iter().copied().filter(|&o| refs_now(&olds[o]).is_some()).collect();
    if !sound.is_empty() {
        let from: Vec<Pt> = sound.iter().flat_map(|&o| refs_of(&olds[o])).collect();
        let to: Vec<Pt> = sound.iter().flat_map(|&o| refs_now(&olds[o]).unwrap()).collect();
        take(fit_similar(&from, &to, REF_TOL), &mut best);
    }
    if best.as_ref().is_some_and(|b| b.1.len() == list.len()) {
        return best;
    }
    for m in given {
        take(Some(*m), &mut best);
    }
    for &o in sound.iter().filter(|&&x| olds[x].imp.as_ref().unwrap().i.len() > 2).take(24) {
        take(own_fit(&olds[o]), &mut best);
    }
    if best.as_ref().is_none_or(|b| b.1.len() < list.len().min(3)) {
        let few: Vec<usize> = sound.iter().copied().take(10).collect();
        for i in 0..few.len() {
            for j in i + 1..few.len() {
                let f: Vec<Pt> = refs_of(&olds[few[i]]).into_iter().chain(refs_of(&olds[few[j]])).collect();
                let n: Vec<Pt> = refs_now(&olds[few[i]]).unwrap().into_iter().chain(refs_now(&olds[few[j]]).unwrap()).collect();
                let Some(m) = fit_similar(&f, &n, REF_TOL) else { continue };
                take(Some(m), &mut best);
                if f.len() == 2 {
                    let mf: Vec<Pt> = f.iter().map(|q| p(-q.x, q.y)).collect();
                    if let Some(mir) = fit_similar(&mf, &n, REF_TOL) {
                        take(Some(compose(&mir, &[-1.0, 0.0, 0.0, 1.0, 0.0, 0.0])), &mut best);
                    }
                }
            }
        }
    }
    best
}

/// Gruppen aus Formen mit Herkunfts-Notiz
fn clusters_from_records(olds: &mut [Old], ids: &[usize]) -> Vec<Clu> {
    let mut out = vec![];
    let mut by_run: Vec<(String, Vec<usize>)> = vec![];
    for &o in ids {
        group_of(&mut by_run, format!("{}|{}", olds[o].list, olds[o].imp.as_ref().unwrap().f), o);
    }
    for (_, run) in by_run {
        let mut given: Vec<Mat> = vec![];
        let mut placed: Vec<(usize, Mat)> = vec![];
        let mut units: Vec<(String, Vec<usize>)> = vec![];
        for &o in &run {
            let s = &olds[o].s;
            let key = if truthy(s.get("groupId")) { format!("g{}", js_str(s.get("groupId"))) } else { format!("s{}", js_str(s.get("id"))) };
            group_of(&mut units, key, o);
        }
        let mut loose: Vec<usize> = vec![];
        for (_, unit) in &units {
            if unit.len() == 1 && olds[unit[0]].imp.as_ref().unwrap().i.len() < 3 {
                loose.push(unit[0]);
                continue;
            }
            let Some((cm, chit)) = common_fit(olds, unit, &given) else {
                loose.extend(unit.iter().copied());
                continue;
            };
            if !given.iter().any(|m| same_mat(m, &cm)) {
                given.push(cm);
            }
            for &o in unit {
                if chit.contains(&o) {
                    placed.push((o, cm));
                    continue;
                }
                let own = own_fit(&olds[o]);
                if let Some(own) = own {
                    if olds[o].imp.as_ref().unwrap().i.len() > 2 {
                        placed.push((o, own));
                        continue;
                    }
                }
                if let Some(now) = refs_now(&olds[o]) {
                    let q = apply_pt(&cm, refs_of(&olds[o])[0]);
                    let m: Mat = [cm[0], cm[1], cm[2], cm[3], cm[4] + now[0].x - q.x, cm[5] + now[0].y - q.y];
                    if fits(&olds[o], &m) {
                        placed.push((o, m));
                        continue;
                    }
                }
                olds[o].edited = true;
                placed.push((o, cm));
            }
        }
        let mut rest = loose;
        while !rest.is_empty() {
            let c = common_fit(olds, &rest, &given);
            let ok = c.as_ref().is_some_and(|c| c.1.len() > 1 || given.iter().any(|m| same_mat(m, &c.0)));
            if !ok {
                break;
            }
            let (cm, chit) = c.unwrap();
            if !given.iter().any(|m| same_mat(m, &cm)) {
                given.push(cm);
            }
            for &o in &rest {
                if chit.contains(&o) {
                    placed.push((o, cm));
                }
            }
            rest.retain(|o| !chit.contains(o));
        }
        for &o in &rest {
            let now = refs_now(&olds[o]);
            let m: Mat = match &now {
                Some(now) => {
                    let r0 = refs_of(&olds[o])[0];
                    [1.0, 0.0, 0.0, 1.0, now[0].x - r0.x, now[0].y - r0.y]
                }
                None => given.first().copied().unwrap_or(IDENT),
            };
            match own_fit(&olds[o]) {
                Some(own) => placed.push((o, own)),
                None => {
                    olds[o].edited = !fits(&olds[o], &m);
                    placed.push((o, m));
                }
            }
        }
        // gleiche Abbildung → gleiche Gruppe; dieselbe Notiz an derselben Stelle ein zweites Mal = Kopie darauf
        let mut map: Vec<(String, Clu)> = vec![];
        let mut seen: HashMap<String, usize> = HashMap::new();
        for (o, m) in placed {
            let mut base = mat_key(&m);
            for (_, c) in &map {
                if same_mat(&c.m, &m) {
                    base = mat_key(&c.m);
                    break;
                }
            }
            let imp = olds[o].imp.as_ref().unwrap();
            let sig = format!(
                "{}§{}|{}|{}",
                base,
                imp.r.iter().map(|v| js_num(*v)).collect::<Vec<_>>().join(","),
                imp.k.clone().unwrap_or_default().join(","),
                js_num(imp.len)
            );
            let nth = *seen.get(&sig).unwrap_or(&0);
            seen.insert(sig, nth + 1);
            let key = format!("{base}#{nth}");
            if !map.iter().any(|x| x.0 == key) {
                map.push((key.clone(), Clu { list: olds[o].list, m, olds: vec![], exact: true, ambiguous: false, moved_in_file: false }));
            }
            map.iter_mut().find(|x| x.0 == key).unwrap().1.olds.push(o);
        }
        out.extend(map.into_iter().map(|x| x.1));
    }
    out
}

/// Raster über die Mitten der Datei-Formen
struct Finder {
    cells: HashMap<String, Vec<usize>>,
    step: f64,
}
impl Finder {
    fn new(list: &[Fresh]) -> Self {
        let mut f = Finder { cells: HashMap::new(), step: 8.0 };
        for (i, x) in list.iter().enumerate() {
            let k = f.key(js_round(x.g.cx / f.step), js_round(x.g.cy / f.step));
            f.cells.entry(k).or_default().push(i);
        }
        f
    }
    fn key(&self, a: f64, b: f64) -> String {
        format!("{},{}", js_num(a), js_num(b))
    }
    fn near(&self, list: &[Fresh], x: f64, y: f64, tol: f64) -> Vec<usize> {
        let (a, b) = (js_round(x / self.step), js_round(y / self.step));
        let mut out = vec![];
        for i in -1..=1 {
            for j in -1..=1 {
                if let Some(c) = self.cells.get(&self.key(a + i as f64, b + j as f64)) {
                    for &k in c {
                        let g = &list[k].g;
                        if (g.cx - x).abs() <= tol && (g.cy - y).abs() <= tol {
                            out.push(k);
                        }
                    }
                }
            }
        }
        out.sort();
        out
    }
}

struct Score {
    n: usize,
    order: usize,
    hit: OMap<usize>,
}
fn score(olds: &[Old], sel: &[usize], geos: &[Geo], m: &Mat, fresh: &[Fresh], find: &Finder, tol: f64) -> Score {
    let inv = invert(m);
    let mut used: HashSet<usize> = HashSet::new();
    let mut hit = OMap::default();
    let (mut order, mut last) = (0usize, -1i64);
    for (i, &o) in sel.iter().enumerate() {
        let g = &geos[i];
        let c = apply_pt(&inv, p(g.cx, g.cy));
        let square = (m[0] * m[1]).abs() < 1e-9;
        let exact = geo_of(&olds[o].s, Some(&inv));
        let (gcx, gcy) = if square { (c.x, c.y) } else { exact.as_ref().map_or((f64::NAN, f64::NAN), |e| (e.cx, e.cy)) };
        let k = find.near(fresh, gcx, gcy, 3.0 * tol).into_iter().find(|&j| {
            !used.contains(&j) && same_form(g, &fresh[j].g, tol) && (scale_of(m) - 1.0).abs() < 1e-6 && exact.as_ref().is_some_and(|e| same_curve(e, &fresh[j].g, tol))
        });
        let Some(k) = k else { continue };
        used.insert(k);
        hit.set(o, k);
        if k as i64 > last {
            order += 1;
        }
        last = k as i64;
    }
    Score { n: hit.size(), order, hit }
}

/// Abbildungen (Datei → hier), die passen könnten
fn guesses(olds: &[Old], sel: &[usize], geos: &[Geo], fresh: &[Fresh], tol: f64) -> Vec<Mat> {
    let mut out: Vec<Mat> = vec![];
    let mut keys: HashSet<String> = HashSet::new();
    let max = if sel.len() > 800 { 80 } else { 400 };
    let mut add = |m: Option<Mat>, out: &mut Vec<Mat>| {
        let Some(m) = m else { return };
        if out.len() >= max {
            return;
        }
        let k = mat_key(&m);
        if keys.insert(k) {
            out.push(m);
        }
    };
    let partners: Vec<Vec<usize>> = geos.iter().map(|g| (0..fresh.len()).filter(|&j| same_form(g, &fresh[j].g, tol)).collect()).collect();
    let mut rank: Vec<usize> = (0..sel.len()).filter(|&i| !partners[i].is_empty()).collect();
    rank.sort_by(|&a, &b| {
        let d = partners[a].len() as f64 - partners[b].len() as f64;
        let d = if d != 0.0 { d } else { geos[b].size - geos[a].size };
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    for &i in rank.iter().take(40) {
        if geos[i].circle.is_some() {
            continue;
        }
        for &j in partners[i].iter().take(12) {
            if fresh[j].g.circle.is_some() {
                continue;
            }
            let (a, b) = (control_points(&fresh[j].s), control_points(&olds[sel[i]].s));
            if a.len() == b.len() && a.len() > 2 {
                add(fit_rigid(&a, &b, tol), &mut out);
            }
        }
    }
    let top: Vec<usize> = rank.iter().copied().take(14).collect();
    let mut pairs: Vec<(usize, usize)> = vec![];
    for a in 0..top.len() {
        for b in a + 1..top.len() {
            pairs.push((top[a], top[b]));
        }
    }
    pairs.sort_by_key(|&(a, b)| partners[a].len() * partners[b].len());
    for &(a, b) in pairs.iter().take(30) {
        let d = hypot2(geos[a].cx - geos[b].cx, geos[a].cy - geos[b].cy);
        if d < 1.0 {
            continue;
        }
        for &pp in partners[a].iter().take(16) {
            for &q in partners[b].iter().take(16) {
                if pp == q {
                    continue;
                }
                let (fp, fq) = (&fresh[pp].g, &fresh[q].g);
                if (hypot2(fp.cx - fq.cx, fp.cy - fq.cy) - d).abs() > 2.0 * tol {
                    continue;
                }
                let from = [p(fp.cx, fp.cy), p(fq.cx, fq.cy)];
                let to = [p(geos[a].cx, geos[a].cy), p(geos[b].cx, geos[b].cy)];
                add(fit_rigid(&from, &to, 2.0 * tol), &mut out);
                let mf = [p(-from[0].x, from[0].y), p(-from[1].x, from[1].y)];
                if let Some(mir) = fit_rigid(&mf, &to, 2.0 * tol) {
                    add(Some(compose(&mir, &[-1.0, 0.0, 0.0, 1.0, 0.0, 0.0])), &mut out);
                }
            }
        }
    }
    for &i in &top {
        for &j in partners[i].iter().take(12) {
            add(Some([1.0, 0.0, 0.0, 1.0, geos[i].cx - fresh[j].g.cx, geos[i].cy - fresh[j].g.cy]), &mut out);
        }
    }
    out
}

fn corners(fresh: &[Fresh]) -> [Pt; 3] {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for f in fresh {
        x0 = mn(x0, f.g.bx[0]);
        y0 = mn(y0, f.g.bx[1]);
        x1 = mx(x1, f.g.bx[2]);
        y1 = mx(y1, f.g.bx[3]);
    }
    [p(x0, y0), p(x1, y0), p(x0, y1)]
}
fn rivals(am: &Mat, ah: &OMap<usize>, bm: &Mat, bh: &OMap<usize>, frame: &[Pt; 3]) -> bool {
    if !ah.v.iter().any(|(o, _)| bh.has(*o)) {
        return false;
    }
    frame.iter().any(|q| {
        let (u, v) = (apply_pt(am, *q), apply_pt(bm, *q));
        hypot2(u.x - v.x, u.y - v.y) > 1.0
    })
}

struct Placed {
    m: Mat,
    n: usize,
    order: usize,
    hit: OMap<usize>,
    tie: bool,
    free: usize,
    known: usize,
}

#[allow(clippy::too_many_arguments)]
fn best_placement(olds: &[Old], sel: &[usize], geos: &[Geo], known: &[Mat], tries: &[Mat], fresh: &[Fresh], find: &Finder, tol: f64, claimed: &HashSet<usize>) -> Option<Placed> {
    let mut best: Option<Placed> = None;
    let frame = corners(fresh);
    let all: Vec<(Mat, usize)> = known.iter().map(|m| (*m, 1)).chain(tries.iter().map(|m| (*m, 0))).collect();
    for (m, kn) in all {
        let r = score(olds, sel, geos, &m, fresh, find, tol);
        if r.n == 0 {
            continue;
        }
        let free = r.hit.values().filter(|j| !claimed.contains(j)).count();
        let d: i64 = match &best {
            None => 1,
            Some(b) => {
                let parts = [r.n as i64 - b.n as i64, kn as i64 - b.known as i64, r.order as i64 - b.order as i64, free as i64 - b.free as i64];
                parts.into_iter().find(|x| *x != 0).unwrap_or(0)
            }
        };
        if d > 0 {
            best = Some(Placed { m, n: r.n, order: r.order, hit: r.hit, tie: false, free, known: kn });
        } else if d == 0 {
            let b = best.as_mut().unwrap();
            if !b.tie && rivals(&m, &r.hit, &b.m, &b.hit, &frame) {
                b.tie = true;
            }
        }
        if let Some(b) = &best {
            if b.n == sel.len() && b.order == sel.len() && b.free == sel.len() {
                break;
            }
        }
    }
    if let Some(b) = best.as_mut() {
        if !b.tie && b.known == 0 {
            let cs: Vec<Geo> = b.hit.v.iter().map(|(o, _)| geo_of(&olds[*o].s, None).unwrap()).collect();
            if cs.iter().all(|g| g.circle.is_some() && hypot2(g.cx - cs[0].cx, g.cy - cs[0].cy) < 1e-3) {
                b.tie = true;
            }
        }
    }
    best
}

/// Gruppen aus Formen ohne Herkunfts-Notiz: die Zeichnung darüber legen
fn align_pool(olds: &[Old], ids: &[usize], fresh: &[Fresh], find: &Finder, tol: f64) -> (Vec<Clu>, Vec<usize>) {
    let mut clusters: Vec<Clu> = vec![];
    let mut rest: Vec<usize> = ids.to_vec();
    let mut claimed: HashSet<usize> = HashSet::new();
    let group_key = |o: usize| {
        let s = &olds[o].s;
        if truthy(s.get("groupId")) {
            map_key(s.get("groupId"))
        } else {
            map_key(s.get("id"))
        }
    };
    while !rest.is_empty() {
        let geos: Vec<Geo> = rest.iter().map(|&o| geo_of(&olds[o].s, None).unwrap()).collect();
        let known: Vec<Mat> = clusters.iter().map(|c| c.m).collect();
        let tries = guesses(olds, &rest, &geos, fresh, tol);
        let Some(best) = best_placement(olds, &rest, &geos, &known, &tries, fresh, find, tol, &claimed) else { break };
        let mut in_group: Vec<String> = vec![];
        for (o, _) in &best.hit.v {
            push_unique(&mut in_group, group_key(*o));
        }
        let members: Vec<usize> = rest.iter().copied().filter(|&o| in_group.contains(&group_key(o))).collect();
        if best.n == 1 && members.len() == 1 {
            let g = geo_of(&olds[members[0]].s, None).unwrap();
            let one = fresh.iter().filter(|f| same_form(&g, &f.g, tol)).count() == 1 && rest.iter().filter(|&&o| same_form(&g, &geo_of(&olds[o].s, None).unwrap(), tol)).count() == 1;
            if !one || (!clusters.is_empty() && (g.circle.is_some() || claimed.contains(best.hit.values().next().unwrap()))) {
                break;
            }
        }
        for j in best.hit.values() {
            claimed.insert(*j);
        }
        clusters.push(Clu { list: olds[rest[0]].list, m: best.m, olds: members, exact: false, ambiguous: best.tie, moved_in_file: false });
        rest.retain(|&o| !in_group.contains(&group_key(o)));
    }
    if !rest.is_empty() && clusters.len() == 1 && !clusters[0].ambiguous {
        clusters[0].olds.extend(rest.drain(..));
    }
    (clusters, rest)
}

// =====================================================================
// 2. DER PLAN
// =====================================================================

fn layer_of(f: Option<&Imp>) -> String {
    f.and_then(|x| x.l.clone()).unwrap_or_default()
}
fn shared_keys(a: Option<&Vec<String>>, b: Option<&Vec<String>>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return false };
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let n = a.iter().filter(|k| b.contains(k)).count();
    n * 2 >= 1usize.max(a.len().min(b.len())) && n > 0
}

fn build_fresh(shapes: &[Value], k: f64) -> Vec<Fresh> {
    let scaled: Vec<Value> = if k == 1.0 {
        shapes.to_vec()
    } else {
        shapes
            .iter()
            .map(|s| {
                let mut c = s.clone();
                scale_shape(&mut c, 0.0, 0.0, k, k);
                if truthy(c.get("imp")) {
                    let imp = c["imp"].clone();
                    let mut meta = Map::new();
                    for key in ["f", "k", "l", "d", "m"] {
                        if let Some(v) = imp.get(key) {
                            meta.insert(key.into(), v.clone());
                        }
                    }
                    stamp_import(&mut c, None, &Value::Object(meta));
                }
                c
            })
            .collect()
    };
    scaled
        .into_iter()
        .filter_map(|s| {
            let g = geo_of(&s, None)?;
            let imp = clean_imp(s.get("imp"));
            let part = if truthy(s.get("groupId")) { js_str(s.get("groupId")) } else { format!("s:{}", js_str(s.get("id"))) };
            Some(Fresh { s, g, imp, part })
        })
        .collect()
}

struct Item {
    kind: &'static str,
    cluster: i64,
    list: usize,
    old_id: Option<Value>,
    nu: Option<usize>,
    cands: Option<Vec<usize>>,
    conflict: bool,
    extra: Map<String, Value>,
}

struct Plan {
    clusters: Vec<Value>,
    items: Vec<Item>,
    open_new: Vec<Value>,
    different: bool,
    unit_factor: f64,
    grow: f64,
    fresh: Vec<Value>,
    keys_used: bool,
}

struct Work {
    c: Clu,
    geo: OMap<Geo>,
    pair: OMap<usize>,
    used: HashSet<usize>,
    kept: Vec<usize>,
}

fn plan_with(lists: &[Vec<Value>], fresh: Vec<Fresh>, tol: f64, source: &str) -> Plan {
    let find = Finder::new(&fresh);
    let mut plan = Plan { clusters: vec![], items: vec![], open_new: vec![], different: false, unit_factor: 0.0, grow: 1.0, fresh: vec![], keys_used: false };
    let mut olds: Vec<Old> = vec![];
    let mut clus: Vec<Clu> = vec![];
    let mut lost: Vec<usize> = vec![];
    for (li, l) in lists.iter().enumerate() {
        let start = olds.len();
        for s in candidates(l, source) {
            if geo_of(s, None).is_some() {
                olds.push(Old { s: s.clone(), list: li, imp: clean_imp(s.get("imp")), edited: false });
            }
        }
        let with: Vec<usize> = (start..olds.len()).filter(|&o| olds[o].imp.is_some()).collect();
        let without: Vec<usize> = (start..olds.len()).filter(|&o| olds[o].imp.is_none()).collect();
        clus.extend(clusters_from_records(&mut olds, &with));
        let (pc, left) = align_pool(&olds, &without, &fresh, &find, tol);
        clus.extend(pc);
        lost.extend(left);
    }

    // ---- genaue Paare, und: wurde die Zeichnung in der Datei verschoben? ----
    let exact_pairs = |c: &Clu, m: &Mat, olds: &[Old]| -> (OMap<usize>, Vec<usize>, OMap<Geo>) {
        let (mut pair, mut kept, mut used, mut geo) = (OMap::default(), vec![], HashSet::new(), OMap::default());
        let pick = |o: usize, list: Vec<usize>, used: &mut HashSet<usize>, pair: &mut OMap<usize>| -> bool {
            let free: Vec<usize> = list.into_iter().filter(|j| !used.contains(j)).collect();
            let oi = olds[o].imp.as_ref();
            let j = free
                .iter()
                .copied()
                .find(|&x| shared_keys(oi.and_then(|i| i.k.as_ref()), fresh[x].imp.as_ref().and_then(|i| i.k.as_ref())))
                .or_else(|| free.iter().copied().find(|&x| layer_of(oi) == layer_of(fresh[x].imp.as_ref())))
                .or_else(|| free.first().copied());
            let Some(j) = j else { return false };
            used.insert(j);
            pair.set(o, j);
            true
        };
        for &o in &c.olds {
            let Some(g) = geo_of(&olds[o].s, Some(&invert(m))) else { continue };
            let list: Vec<usize> = find.near(&fresh, g.cx, g.cy, 3.0 * tol).into_iter().filter(|&j| same_curve(&g, &fresh[j].g, tol)).collect();
            geo.set(o, g);
            pick(o, list, &mut used, &mut pair);
        }
        for &o in &c.olds {
            if olds[o].edited && !pair.has(o) && !c.moved_in_file {
                let imp = olds[o].imp.as_ref().unwrap();
                let list: Vec<usize> = (0..fresh.len()).filter(|j| !used.contains(j) && like_imported(imp, &fresh[*j].g, tol)).collect();
                if pick(o, list, &mut used, &mut pair) {
                    kept.push(o);
                }
            }
        }
        (pair, kept, geo)
    };

    let mut work: Vec<Work> = vec![];
    for c in clus.iter_mut() {
        let mut ex = exact_pairs(c, &c.m, &olds);
        if c.exact && (ex.0.size() as f64) < 0.5 * c.olds.len() as f64 {
            let inv = invert(&c.m);
            let back: Vec<Old> = c
                .olds
                .iter()
                .filter(|&&o| !olds[o].edited)
                .map(|&o| {
                    let mut s = olds[o].s.clone();
                    apply_similar(&mut s, &inv);
                    Old { s, ..olds[o].clone() }
                })
                .collect();
            let sel: Vec<usize> = (0..back.len()).collect();
            let geos: Vec<Geo> = back.iter().map(|o| geo_of(&o.s, None).unwrap()).collect();
            let best = if back.is_empty() { None } else { best_placement(&back, &sel, &geos, &[], &guesses(&back, &sel, &geos, &fresh, tol), &fresh, &find, tol, &HashSet::new()) };
            if let Some(b) = best {
                if !b.tie && b.n > ex.0.size() && b.n as f64 >= 0.5 * c.olds.len() as f64 {
                    c.m = compose(&c.m, &b.m);
                    c.moved_in_file = !same_mat(&b.m, &IDENT);
                    ex = exact_pairs(c, &c.m, &olds);
                }
            }
        }
        let used: HashSet<usize> = ex.0.values().copied().collect();
        work.push(Work { c: c.clone(), geo: ex.2, pair: ex.0, used, kept: ex.1 });
    }
    plan.clusters = clus
        .iter()
        .map(|c| json!({ "list": c.list, "m": c.m.to_vec(), "ids": c.olds.iter().map(|&o| olds[o].s.get("id").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>(), "exact": c.exact, "ambiguous": c.ambiguous, "movedInFile": c.moved_in_file }))
        .collect();

    // ---- Kennungen stabil? ----
    let (mut both, mut equal) = (0usize, 0usize);
    for w in &work {
        for &(o, j) in &w.pair.v {
            if let (Some(a), Some(b)) = (olds[o].imp.as_ref().and_then(|i| i.k.as_ref()), fresh[j].imp.as_ref().and_then(|i| i.k.as_ref())) {
                both += 1;
                if shared_keys(Some(a), Some(b)) {
                    equal += 1;
                }
            }
        }
    }
    plan.keys_used = both >= 2 && equal as f64 >= 0.9 * both as f64;
    let mut key_index: HashMap<String, Vec<usize>> = HashMap::new();
    for (j, f) in fresh.iter().enumerate() {
        for k in f.imp.as_ref().and_then(|i| i.k.clone()).unwrap_or_default() {
            key_index.entry(k).or_default().push(j);
        }
    }
    let mut moved: Vec<OMap<usize>> = (0..work.len()).map(|_| OMap::default()).collect();
    for (wi, w) in work.iter_mut().enumerate() {
        if !plan.keys_used || w.c.ambiguous {
            continue;
        }
        for &o in &w.c.olds {
            let Some(ok) = olds[o].imp.as_ref().and_then(|i| i.k.as_ref()) else { continue };
            if w.pair.has(o) {
                continue;
            }
            let mut list: Vec<usize> = vec![];
            for k in ok {
                for &j in key_index.get(k).map(|v| v.as_slice()).unwrap_or(&[]) {
                    push_unique(&mut list, j);
                }
            }
            list.retain(|&j| !w.used.contains(&j) && shared_keys(Some(ok), fresh[j].imp.as_ref().and_then(|i| i.k.as_ref())) && fresh[j].g.closed == is_closed_shape(&olds[o].s));
            if list.len() != 1 {
                continue;
            }
            let n = &fresh[list[0]].g;
            if let Some(g) = w.geo.get(o) {
                if layer_of(olds[o].imp.as_ref()) != layer_of(fresh[list[0]].imp.as_ref()) && hypot2(g.cx - n.cx, g.cy - n.cy) > 0.35 * mx(g.size, n.size) {
                    continue;
                }
            }
            w.used.insert(list[0]);
            moved[wi].set(o, list[0]);
        }
    }

    // ---- der Rest nach Ebene, Größe und Lage ----
    let parts_of = |w: &Work, mv: &OMap<usize>| {
        let mut s: Vec<String> = vec![];
        for j in w.pair.values().chain(mv.values()) {
            push_unique(&mut s, fresh[*j].part.clone());
        }
        s
    };
    let shown_parts: Vec<Vec<String>> = work.iter().zip(&moved).map(|(w, mv)| parts_of(w, mv)).collect();
    let mut anywhere: Vec<String> = vec![];
    for s in &shown_parts {
        for x in s {
            push_unique(&mut anywhere, x.clone());
        }
    }
    let layers_now: HashSet<String> = fresh.iter().map(|f| layer_of(f.imp.as_ref())).collect();
    let mut unclear_new: Vec<Vec<usize>> = vec![vec![]; work.len()];
    let siblings: Vec<Vec<usize>> = (0..work.len())
        .map(|wi| {
            let groups: Vec<String> = work[wi].c.olds.iter().filter(|&&o| truthy(olds[o].s.get("groupId"))).map(|&o| map_key(olds[o].s.get("groupId"))).collect();
            (0..work.len())
                .filter(|&xi| xi != wi && work[xi].c.list == work[wi].c.list && work[xi].c.olds.iter().any(|&o| truthy(olds[o].s.get("groupId")) && groups.contains(&map_key(olds[o].s.get("groupId")))))
                .collect()
        })
        .collect();
    let used_near = |work: &[Work], wi: usize, j: usize| work[wi].used.contains(&j) || siblings[wi].iter().any(|&x| work[x].used.contains(&j));

    let mut items: Vec<Item> = vec![];
    for wi in 0..work.len() {
        let ambiguous = work[wi].c.ambiguous;
        let o_list: Vec<usize> = work[wi].c.olds.iter().copied().filter(|&o| !work[wi].pair.has(o) && !moved[wi].has(o)).collect();
        let n_list: Vec<usize> = (0..fresh.len()).filter(|&j| !used_near(&work, wi, j) && (shown_parts[wi].contains(&fresh[j].part) || !anywhere.contains(&fresh[j].part))).collect();
        let (mut diag, mut x0, mut y0, mut x1, mut y1) = (1.0, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for g in work[wi].geo.values() {
            x0 = mn(x0, g.bx[0]);
            y0 = mn(y0, g.bx[1]);
            x1 = mx(x1, g.bx[2]);
            y1 = mx(y1, g.bx[3]);
        }
        if x1 > x0 || y1 > y0 {
            diag = hypot2(x1 - x0, y1 - y0);
        }
        let reach = |n: &Geo| n.cx >= x0 - 0.2 * diag && n.cx <= x1 + 0.2 * diag && n.cy >= y0 - 0.2 * diag && n.cy <= y1 + 0.2 * diag;
        let cost = |o: usize, j: usize| -> f64 {
            let n = &fresh[j].g;
            let Some(g) = work[wi].geo.get(o) else { return f64::INFINITY };
            if g.closed != n.closed || (!shown_parts[wi].contains(&fresh[j].part) && !reach(n)) {
                return f64::INFINITY;
            }
            let (lo, ln) = (layer_of(olds[o].imp.as_ref()), layer_of(fresh[j].imp.as_ref()));
            if olds[o].imp.is_some() && lo != ln && layers_now.contains(&lo) {
                return f64::INFINITY;
            }
            let dist = hypot2(g.cx - n.cx, g.cy - n.cy) / diag;
            if olds[o].imp.is_some() && lo != ln && dist > 0.12 {
                return f64::INFINITY;
            }
            if same_form(g, n, tol) {
                return dist;
            }
            let size_rel = (mx(n.size, 1e-6) / mx(g.size, 1e-6)).ln().abs();
            let len_rel = (mx(n.len, 1e-6) / mx(g.len, 1e-6)).ln().abs();
            if size_rel > 3f64.ln() || len_rel > 4f64.ln() {
                return f64::INFINITY;
            }
            let far = hypot2(g.cx - n.cx, g.cy - n.cy) > 0.35 * mx(g.size, n.size);
            if far && (dist > 0.12 || size_rel > 1.6f64.ln()) {
                return f64::INFINITY;
            }
            dist + 0.15 * (size_rel + len_rel) + if far { 0.05 } else { 0.0 }
        };
        let by_cost = |a: &(usize, f64), b: &(usize, f64)| (a.1 - b.1).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal);
        let mut o2 = o_list.clone();
        let mut n2: Vec<usize> = n_list.clone();
        let mut table: Vec<(usize, Vec<(usize, f64)>)> = vec![];
        for &o in &o_list {
            let mut row: Vec<(usize, f64)> = vec![];
            for &j in &n_list {
                let v = cost(o, j);
                if v < f64::INFINITY {
                    row.push((j, v));
                }
            }
            if row.len() > 24 {
                row.sort_by(by_cost);
                row.truncate(24);
            }
            table.push((o, row));
        }
        let row_of = |o: usize| table.iter().find(|t| t.0 == o).map(|t| &t.1).unwrap();
        if !ambiguous {
            let mut changed = true;
            while changed {
                changed = false;
                let snapshot = o2.clone();
                for &o in &snapshot {
                    let mut row: Vec<(usize, f64)> = row_of(o).iter().copied().filter(|(j, _)| n2.contains(j)).collect();
                    row.sort_by(by_cost);
                    let Some(&(j, v)) = row.first() else { continue };
                    let clear = |second: Option<f64>| second.is_none_or(|s| s >= 1.6 * v + 0.004);
                    if !clear(row.get(1).map(|x| x.1)) {
                        continue;
                    }
                    let col: Vec<f64> = o2.iter().filter(|&&x| x != o).map(|&x| row_of(x).iter().find(|(jj, _)| *jj == j).map_or(f64::INFINITY, |t| t.1)).collect();
                    if !clear(if col.is_empty() { None } else { Some(col.iter().copied().fold(f64::INFINITY, mn)) }) {
                        continue;
                    }
                    moved[wi].set(o, j);
                    work[wi].used.insert(j);
                    o2.retain(|&x| x != o);
                    n2.retain(|&x| x != j);
                    changed = true;
                }
            }
        }
        for &o in &o2 {
            let mut row: Vec<(usize, f64)> = row_of(o).iter().copied().filter(|(j, _)| n2.contains(j)).collect();
            row.sort_by(by_cost);
            let row: Vec<usize> = row.into_iter().take(8).map(|x| x.0).collect();
            let base = |kind: &'static str| Item { kind, cluster: wi as i64, list: work[wi].c.list, old_id: olds[o].s.get("id").cloned(), nu: None, cands: None, conflict: false, extra: Map::new() };
            if !row.is_empty() || (ambiguous && !n2.is_empty()) {
                for &j in &row {
                    push_unique(&mut unclear_new[wi], j);
                }
                items.push(Item { cands: Some(row), ..base("unclear") });
            } else if olds[o].edited {
                items.push(base("edited"));
            } else if ambiguous {
                items.push(Item { cands: Some(vec![]), ..base("unclear") });
            } else {
                items.push(base("gone"));
            }
        }
    }

    // ---- Ergebnisse ----
    let depth_of = |o: usize, j: usize| -> Option<(f64, f64)> {
        let was = olds[o].imp.as_ref().and_then(|i| i.d)?;
        let now = fresh[j].imp.as_ref().and_then(|i| i.d)?;
        if (was - now).abs() < 1e-6 || (js_number(olds[o].s.get("millingDepth")) - was).abs() > 1e-6 {
            return None;
        }
        Some((was, now))
    };
    let describe = |o: usize, g: Option<&Geo>, j: usize, k: f64| -> Map<String, Value> {
        let mut out = Map::new();
        let n = &fresh[j].g;
        let Some(g) = g else { return out };
        let d = (hypot2(g.cx - n.cx, g.cy - n.cy) * k) / MM_TO_PIXEL;
        let (a, b) = match (g.circle, n.circle) {
            (Some(c1), Some(c2)) => (2.0 * c1.2, 2.0 * c2.2),
            _ => (g.size, n.size),
        };
        if d > 0.01 {
            out.insert("moved".into(), json!(d));
        }
        if (a - b).abs() * k > 0.02 {
            out.insert("size".into(), json!([(a * k) / MM_TO_PIXEL, (b * k) / MM_TO_PIXEL]));
        }
        if let Some((w, nn)) = depth_of(o, j) {
            out.insert("depth".into(), json!([w, nn]));
        }
        out.insert("box".into(), json!([g.bx[2] - g.bx[0], g.bx[3] - g.bx[1], n.bx[2] - n.bx[0], n.bx[3] - n.bx[1]].iter().map(|v| (v * k) / MM_TO_PIXEL).collect::<Vec<_>>()));
        out
    };
    for (wi, w) in work.iter().enumerate() {
        let k = scale_of(&w.c.m);
        let mk = |kind: &'static str, o: usize, nu: Option<usize>| Item { kind, cluster: wi as i64, list: w.c.list, old_id: olds[o].s.get("id").cloned(), nu, cands: None, conflict: false, extra: Map::new() };
        for &(o, j) in &w.pair.v {
            if w.kept.contains(&o) {
                items.push(mk("edited", o, Some(j)));
                continue;
            }
            let dep = depth_of(o, j);
            let mut it = mk(if dep.is_some() { "changed" } else { "same" }, o, Some(j));
            if let Some((a, b)) = dep {
                it.extra.insert("depth".into(), json!([a, b]));
                it.extra.insert("depthOnly".into(), json!(true));
            }
            items.push(it);
        }
        for &(o, j) in &moved[wi].v {
            if olds[o].edited {
                push_unique(&mut unclear_new[wi], j);
                items.push(Item { cands: Some(vec![j]), conflict: true, ..mk("unclear", o, None) });
                continue;
            }
            items.push(Item { extra: describe(o, w.geo.get(o), j, k), ..mk("changed", o, Some(j)) });
        }
    }
    for &o in &lost {
        items.push(Item { kind: "unclear", cluster: -1, list: olds[o].list, old_id: olds[o].s.get("id").cloned(), nu: None, cands: Some(vec![]), conflict: false, extra: Map::new() });
    }

    // neue Formen
    let final_parts: Vec<Vec<String>> = work.iter().zip(&moved).map(|(w, mv)| parts_of(w, mv)).collect();
    let count = |wi: usize, part: &str| work[wi].pair.values().chain(moved[wi].values()).filter(|&&j| fresh[j].part == part).count();
    let mut part_list: Vec<String> = vec![];
    for s in &final_parts {
        for x in s {
            push_unique(&mut part_list, x.clone());
        }
    }
    let mut owners: HashMap<String, Vec<usize>> = HashMap::new();
    for part in &part_list {
        let n: Vec<usize> = (0..work.len()).map(|wi| count(wi, part)).collect();
        let top = n.iter().copied().max().unwrap_or(0);
        let own: Vec<usize> = (0..work.len())
            .filter(|&wi| {
                if n[wi] == 0 || 2 * n[wi] < top {
                    return false;
                }
                !siblings[wi].iter().any(|&k| n[k] > n[wi] || (n[k] == n[wi] && k < wi))
            })
            .collect();
        owners.insert(part.clone(), own);
    }
    let shown: HashSet<String> = part_list.iter().cloned().collect();
    let mut all_parts: Vec<String> = vec![];
    for f in &fresh {
        push_unique(&mut all_parts, f.part.clone());
    }
    let old_parts: Vec<String> = all_parts.into_iter().filter(|p| shown.contains(p)).collect();
    let matched_anywhere: HashSet<usize> = work.iter().zip(&moved).flat_map(|(w, mv)| w.pair.values().chain(mv.values()).copied().collect::<Vec<_>>()).collect();
    let mut mains: Vec<(usize, usize, usize)> = work.iter().enumerate().filter(|(_, w)| !w.c.ambiguous).map(|(i, w)| (i, w.pair.size() + moved[i].size(), w.c.list)).collect();
    mains.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
    let main: i64 = mains.first().map_or(-1, |x| x.0 as i64);
    for (j, f) in fresh.iter().enumerate() {
        if shown.contains(&f.part) {
            for wi in 0..work.len() {
                if !owners[&f.part].contains(&wi) || used_near(&work, wi, j) {
                    continue;
                }
                if unclear_new[wi].contains(&j) || work[wi].c.ambiguous {
                    plan.open_new.push(json!({ "cluster": wi, "list": work[wi].c.list, "nu": j }));
                    continue;
                }
                items.push(Item { kind: "new", cluster: wi as i64, list: work[wi].c.list, old_id: None, nu: Some(j), cands: None, conflict: false, extra: Map::new() });
            }
            continue;
        }
        if let Some(open) = (0..work.len()).find(|&wi| unclear_new[wi].contains(&j)) {
            plan.open_new.push(json!({ "cluster": open, "list": work[open].c.list, "nu": j }));
            continue;
        }
        if matched_anywhere.contains(&j) || main < 0 {
            continue;
        }
        let full: Vec<usize> = if old_parts.len() > 1 { (0..work.len()).filter(|&i| !work[i].c.ambiguous && final_parts[i].len() as f64 > 0.5 * old_parts.len() as f64).collect() } else { vec![] };
        let targets = if full.is_empty() { vec![main as usize] } else { full };
        for i in targets {
            let mut extra = Map::new();
            extra.insert("part".into(), json!(true));
            items.push(Item { kind: "new", cluster: i as i64, list: work[i].c.list, old_id: None, nu: Some(j), cands: None, conflict: false, extra });
        }
    }
    let old_n = items.iter().filter(|i| truthy(i.old_id.as_ref())).count();
    let same = items.iter().filter(|i| i.kind == "same" || (i.kind == "edited" && i.nu.is_some())).count();
    let chg = items.iter().filter(|i| i.kind == "changed").count();
    plan.different = old_n > 0 && same == 0 && ((chg as f64) < 0.5 * old_n as f64 || (chg as f64) < 0.4 * fresh.len() as f64);
    plan.items = items;
    plan.fresh = fresh.into_iter().map(|f| f.s).collect();
    plan
}

fn item_json(id: usize, i: &Item) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), json!(id));
    o.insert("kind".into(), json!(i.kind));
    o.insert("cluster".into(), json!(i.cluster));
    o.insert("list".into(), json!(i.list));
    if let Some(v) = &i.old_id {
        o.insert("oldId".into(), v.clone());
    }
    if let Some(n) = i.nu {
        o.insert("nu".into(), json!(n));
    }
    if let Some(c) = &i.cands {
        o.insert("cands".into(), json!(c));
    }
    if i.conflict {
        o.insert("conflict".into(), json!(true));
    }
    for (k, v) in &i.extra {
        o.insert(k.clone(), v.clone());
    }
    Value::Object(o)
}

/// Projekt gegen die neu gelesene Datei (planReimport)
pub fn plan_reimport(lists: &[Vec<Value>], file: &[Value], source: &str, tol: f64, unit_file: bool) -> Value {
    let same_of = |p: &Plan| p.items.iter().filter(|i| i.kind == "same" || i.kind == "edited").count();
    let base = plan_with(lists, build_fresh(file, 1.0), tol, source);
    let mut ids: Vec<String> = vec![];
    for i in &base.items {
        if truthy(i.old_id.as_ref()) {
            push_unique(&mut ids, js_str(i.old_id.as_ref()));
        }
    }
    let total = ids.len();
    let mut out = base;
    if total > 0 && (same_of(&out) as f64) < 0.2 * total as f64 {
        for k in UNIT_FACTORS {
            let mut p = plan_with(lists, build_fresh(file, 1.0 / k), tol, source);
            if p.different || (same_of(&p) as f64) < mx(1.0, 0.5 * total as f64) {
                continue;
            }
            if total < 2 && file.len() < 2 {
                continue;
            }
            p.unit_factor = k;
            if unit_file {
                p.grow = k;
                for it in p.items.iter_mut() {
                    if it.kind != "same" {
                        continue;
                    }
                    let o = it.old_id.as_ref().and_then(|id| lists[it.list].iter().find(|s| s.get("id") == Some(id)));
                    let g = o.and_then(|o| geo_of(o, None));
                    it.kind = "changed";
                    it.extra.shift_remove("depthOnly");
                    it.extra.shift_remove("box");
                    if let Some(g) = g {
                        let d = (match g.circle {
                            Some(c) => 2.0 * c.2,
                            None => g.size,
                        }) / MM_TO_PIXEL;
                        if d != 0.0 && !d.is_nan() {
                            it.extra.insert("size".into(), json!([d, d * k]));
                        }
                    }
                }
            }
            out = p;
            break;
        }
    }
    json!({
        "clusters": out.clusters,
        "items": out.items.iter().enumerate().map(|(i, it)| item_json(i, it)).collect::<Vec<_>>(),
        "openNew": out.open_new,
        "different": out.different,
        "unitFactor": out.unit_factor,
        "grow": out.grow,
        "fresh": out.fresh,
        "keysUsed": out.keys_used,
    })
}

/// Auftrag des Fensters: {kind: "plan", lists, file, source, tol?, unit?} oder {kind: "stamp", shapes, toFile?, meta}
pub fn run(job: &Value) -> Result<Value, String> {
    let arr = |k: &str| job.get(k).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    match job.get("kind").and_then(|v| v.as_str()) {
        Some("plan") => {
            let lists: Vec<Vec<Value>> = arr("lists").into_iter().map(|l| l.get("shapes").and_then(|s| s.as_array()).cloned().unwrap_or_default()).collect();
            let source = job.get("source").and_then(|v| v.as_str()).unwrap_or("");
            let tol = job.get("tol").and_then(|v| v.as_f64()).unwrap_or(CURVE_TOL);
            Ok(plan_reimport(&lists, &arr("file"), source, tol, job.get("unit").and_then(|v| v.as_str()) == Some("file")))
        }
        Some("stamp") => {
            let to_file = job.get("toFile").and_then(|v| v.as_array()).map(|a| {
                let mut m = [0.0; 6];
                for (i, x) in a.iter().take(6).enumerate() {
                    m[i] = x.as_f64().unwrap_or(f64::NAN);
                }
                m
            });
            let meta = job.get("meta").cloned().unwrap_or(json!({}));
            let mut shapes = arr("shapes");
            for s in shapes.iter_mut() {
                stamp_import(s, to_file.as_ref(), &meta);
            }
            Ok(json!(shapes))
        }
        Some("clean") => Ok(json!(arr("imps").iter().map(|v| clean_imp(Some(v)).map_or(Value::Null, |i| imp_json(&i))).collect::<Vec<_>>())),
        k => Err(format!("unknown job {k:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Zahlen auf 1e-9, der Rest genau (Reihenfolge der Felder egal)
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
    fn same_plan_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("reimport-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        let plans = all["plans"].as_array().unwrap();
        assert!(plans.len() >= 50);
        for (i, c) in plans.iter().enumerate() {
            same(&run(&c["job"]).unwrap(), &c["want"], &format!("plan {i}"));
        }
        for (i, c) in all["stamps"].as_array().unwrap().iter().enumerate() {
            let m: Vec<f64> = c["m"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            let got = run(&json!({ "kind": "stamp", "shapes": [c["s"]], "toFile": m, "meta": { "f": "run", "k": ["b", "a", "b", "x".repeat(70)], "l": "Ebene äö", "d": -2, "m": { "v": "top", "h": 1, "p": 2 } } })).unwrap();
            same(&got[0], &c["a"], &format!("stamp {i} through a transform"));
            let got = run(&json!({ "kind": "stamp", "shapes": [c["s"]], "meta": { "f": "run2" } })).unwrap();
            same(&got[0], &c["b"], &format!("stamp {i}"));
        }
        let imps: Vec<Value> = all["imps"].as_array().unwrap().iter().map(|c| c["v"].clone()).collect();
        let got = run(&json!({ "kind": "clean", "imps": imps })).unwrap();
        for (i, c) in all["imps"].as_array().unwrap().iter().enumerate() {
            same(&got[i], &c["want"], &format!("cleanImp {i}"));
        }
        // die Pläne aus tests/reimport.test.ts (dort gibt es zu jedem Fall auch eine Prüfung, was herauskommen soll)
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("reimport-tests.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let more: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(more.len() >= 30);
        for (i, c) in more.iter().enumerate() {
            same(&run(&c["job"]).unwrap(), &c["want"], &format!("reimport.test.ts plan {i}"));
        }
        println!("{} + {} re-import plans the same as reimportMatch.ts", plans.len(), more.len());
    }
}
