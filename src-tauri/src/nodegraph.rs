//! KNOTENGRAPH – Zwilling von `evaluate` in `src/nodes/graph.ts` und der Form- und Zahlen-Knoten aus `nodeDefs.ts` und
//! `moreNodes.ts`: Reihenfolge, Eingänge, Zahlen-Eingänge statt Einstellungen, und je Knoten dieselbe Rechnung.
//!
//! Knoten, die Rust noch nicht rechnet (Bilder, Text, Bibliothek, Verschachteln, Generatoren …), bringt der Auftrag als
//! fertiges Ergebnis des Fensters mit (`given`). Verglichen wird das Ergebnis jedes Knotens, den Rust selbst rechnet:
//! Bahnen der Formen, Art, Tiefe, Ebene, Werkzeug, Gruppen (nach erstem Auftreten), Hinweise. Nur Vergleich: aufs Bett kommt weiter
//! das Ergebnis des Fensters (nodeEditor.ts). Fälle: `tests/fixtures/nodegraph-cases.json.gz`.

use crate::gcodesim::{mn, mx};
use crate::jsmath::{self, js_round};
use crate::layoutops::polar_placements;
use crate::pathops::{perforate, simplify_path, spots_on_path};
use crate::polyoffset::offset_polygon;
use crate::shapeops::round_corners;
use crate::shapes::{self, group_bounds, make_ellipse_points, make_polygon_points, make_rect_points, path_area, point_in_path, rotate_shape, scale_shape, shape_to_paths, translate_shape, update_polyline_bounds, Pt};
use crate::trim;
use crate::twosided::js_to_number;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

const PX: f64 = 2.0;
const MAX_OUT: f64 = 20000.0;

/// Knoten, die hier gerechnet werden (die übrigen kommen fertig vom Fenster)
pub const RUST_NODES: [&str; 20] = [
    "rect", "circle", "polygon", "star", "number", "math", "transform", "place", "offset", "fillet", "array", "merge", "layer", "polar", "onPath", "perforate",
    "simplify", "frame", "filter", "measure",
];

#[derive(Deserialize)]
struct GNode {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    params: Map<String, Value>,
}
#[derive(Deserialize)]
struct GLink {
    from: String,
    out: String,
    to: String,
    inp: String,
}
#[derive(Deserialize)]
struct PortDef {
    name: String,
    #[serde(rename = "type")]
    kind: String,
}
#[derive(Deserialize)]
struct Def {
    inputs: Vec<PortDef>,
    ports: Vec<String>,
}
#[derive(Deserialize, Clone)]
struct Given {
    error: bool,
    out: Map<String, Value>,
}
#[derive(Deserialize)]
pub struct Job {
    nodes: Vec<GNode>,
    links: Vec<GLink>,
    defs: HashMap<String, Def>,
    given: HashMap<String, Option<Given>>,
    #[serde(default)]
    layers: Vec<String>,
}

// ---- JavaScript-Regeln ----

/// `num(v, d)`: Number.isFinite(+v) ? +v : d
fn num(v: Option<&Value>, d: f64) -> f64 {
    let x = js_to_number(v);
    if x.is_finite() {
        x
    } else {
        d
    }
}
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn clamp(v: f64, a: f64, b: f64) -> f64 {
    mn(b, mx(a, v))
}
fn s_eq(p: &Map<String, Value>, k: &str, v: &str) -> bool {
    p.get(k).and_then(|x| x.as_str()) == Some(v)
}

struct Ctx {
    calls: usize,
    warn: Option<String>,
}
impl Ctx {
    /// fresh(): Kopien, Gruppen bekommen je Aufruf neue Kennungen
    fn fresh(&mut self, list: &[Value]) -> Vec<Value> {
        self.calls += 1;
        let call = self.calls;
        list.iter()
            .map(|s| {
                let mut c = s.clone();
                if let Some(o) = c.as_object_mut() {
                    o.insert("id".into(), json!(format!("r{call}")));
                    o.remove("gen");
                    o.remove("link");
                    o.remove("linkFrame");
                    let g = o.get("groupId").cloned();
                    if truthy(g.as_ref()) {
                        o.insert("groupId".into(), json!(format!("f{call}:{}", g.unwrap())));
                    }
                }
                c
            })
            .collect()
    }
    fn token(&mut self, prefix: &str) -> String {
        self.calls += 1;
        format!("{prefix}{}", self.calls)
    }
}

fn create_polyline(pts: &[Pt], closed: bool, mode: &str, extra: Map<String, Value>) -> Value {
    let mut s = json!({
        "id": "new", "type": "polyline", "points": pts.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect::<Vec<_>>(), "closed": closed,
        "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "millingMode": mode, "millingDepth": -2.0,
    });
    for (k, v) in extra {
        s[k] = v;
    }
    update_polyline_bounds(&mut s);
    s
}
fn create_circle(cx: f64, cy: f64, r: f64) -> Value {
    json!({ "id": "new", "type": "circle", "x": cx, "y": cy, "w": r, "h": r, "rotation": 0, "millingMode": "outside", "millingDepth": -2.0 })
}
fn to_origin(list: &mut [Value]) {
    if let Some(b) = group_bounds(list) {
        for s in list.iter_mut() {
            translate_shape(s, -b.min_x, -b.min_y);
        }
    }
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}
fn tp(p: &Pt) -> trim::Pt {
    trim::Pt { x: p.x, y: p.y }
}

type Out = Map<String, Value>;
fn one(k: &str, v: Value) -> Out {
    let mut m = Map::new();
    m.insert(k.into(), v);
    m
}

/// Einen Knoten rechnen wie sein `run` im Fenster
fn run_node(kind: &str, i: &Map<String, Value>, p: &Map<String, Value>, layers: &[String], cx: &mut Ctx) -> Result<Out, String> {
    let shapes_in = |k: &str| arr(i.get(k).unwrap_or(&Value::Null));
    Ok(match kind {
        "rect" => {
            let w = mx(0.1, num(p.get("w"), 0.0)) * PX;
            let h = mx(0.1, num(p.get("h"), 0.0)) * PX;
            let r = mn(mn(mx(0.0, num(p.get("r"), 0.0)) * PX, w / 2.0), h / 2.0);
            one("shapes", json!([create_polyline(&make_rect_points(0.0, 0.0, w, h, r), true, "outside", Map::new())]))
        }
        "circle" => {
            let r = mx(0.05, num(p.get("d"), 0.0) / 2.0) * PX;
            one("shapes", json!([create_circle(r, r, r)]))
        }
        "polygon" => {
            let r = mx(0.05, num(p.get("d"), 0.0) / 2.0) * PX;
            let n = js_round(mn(64.0, mx(3.0, num(p.get("sides"), 6.0))));
            one("shapes", json!([create_polyline(&make_polygon_points(r, r, r, n, PI / 2.0), true, "outside", Map::new())]))
        }
        "star" => {
            let n = js_round(clamp(num(p.get("points"), 5.0), 3.0, 64.0));
            let big = mx(0.05, num(p.get("d"), 60.0) / 2.0) * PX;
            let r = big * clamp(num(p.get("inner"), 45.0), 5.0, 100.0) / 100.0;
            let mut pts = Vec::new();
            let mut k = 0.0;
            while k < n * 2.0 {
                let a = PI / 2.0 + (k * PI) / n;
                let q = if (k as i64) % 2 == 1 { r } else { big };
                pts.push(pt(big + q * jsmath::cos(a), big + q * jsmath::sin(a)));
                k += 1.0;
            }
            let mut list = vec![create_polyline(&pts, true, "outside", Map::new())];
            to_origin(&mut list);
            one("shapes", json!(list))
        }
        "number" => one("value", json!(num(p.get("value"), 0.0))),
        "math" => {
            let (a, b) = (num(p.get("a"), 0.0), num(p.get("b"), 0.0));
            if s_eq(p, "op", "div") && b == 0.0 {
                cx.warn = Some("ng.w.div0".into());
                return Ok(one("value", json!(0)));
            }
            let v = match p.get("op").and_then(|x| x.as_str()) {
                Some("sub") => a - b,
                Some("mul") => a * b,
                Some("div") => a / b,
                Some("min") => mn(a, b),
                Some("max") => mx(a, b),
                _ => a + b,
            };
            one("value", json!(v))
        }
        "transform" => {
            let mut list = cx.fresh(&shapes_in("shapes"));
            let Some(b) = group_bounds(&list) else { return Ok(one("shapes", json!([]))) };
            let (ccx, ccy) = ((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0);
            let k = mx(0.01, num(p.get("scale"), 100.0) / 100.0);
            let a = (num(p.get("angle"), 0.0) * PI) / 180.0;
            for s in list.iter_mut() {
                if s_eq(p, "mirror", "h") {
                    scale_shape(s, ccx, ccy, -1.0, 1.0);
                } else if s_eq(p, "mirror", "v") {
                    scale_shape(s, ccx, ccy, 1.0, -1.0);
                }
                if k != 1.0 {
                    scale_shape(s, ccx, ccy, k, k);
                }
                if a != 0.0 && !a.is_nan() {
                    rotate_shape(s, ccx, ccy, a);
                }
                translate_shape(s, num(p.get("dx"), 0.0) * PX, num(p.get("dy"), 0.0) * PX);
            }
            one("shapes", json!(list))
        }
        "place" => {
            let mut list = cx.fresh(&shapes_in("shapes"));
            let Some(b) = group_bounds(&list) else { return Ok(one("shapes", json!([]))) };
            let c = s_eq(p, "anchor", "c");
            let (ax, ay) = if c { ((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0) } else { (b.min_x, b.min_y) };
            for s in list.iter_mut() {
                translate_shape(s, num(p.get("x"), 0.0) * PX - ax, num(p.get("y"), 0.0) * PX - ay);
            }
            one("shapes", json!(list))
        }
        "offset" => {
            let src = shapes_in("shapes");
            let paths: Vec<Vec<Pt>> = src.iter().filter_map(|s| shape_to_paths(s).into_iter().next()).filter(|q| q.closed && q.pts.len() >= 3).map(|q| q.pts).collect();
            let areas: Vec<f64> = paths.iter().map(|q| path_area(q).abs()).collect();
            let d = mx(0.01, num(p.get("dist"), 0.0)) * PX;
            let mut out: Vec<Value> = if truthy(p.get("keep")) { cx.fresh(&src) } else { Vec::new() };
            let gid = cx.token("offs-");
            for (a, q) in paths.iter().enumerate() {
                let mut depth = 0;
                for (b, o) in paths.iter().enumerate() {
                    if b != a && areas[b] > areas[a] && point_in_path(q[0].x, q[0].y, o) {
                        depth += 1;
                    }
                }
                let sign = if depth % 2 == 1 { -1.0 } else { 1.0 };
                let dists: Vec<f64> = if s_eq(p, "dir", "both") { vec![d, -d] } else if s_eq(p, "dir", "in") { vec![-d] } else { vec![d] };
                let poly: Vec<[f64; 2]> = q.iter().map(|v| [v.x, v.y]).collect();
                for dd in dists {
                    for lp in offset_polygon(&poly, dd * sign, 0.02) {
                        let pts: Vec<Pt> = lp.iter().map(|v| pt(v[0], v[1])).collect();
                        let mut extra = Map::new();
                        extra.insert("groupId".into(), json!(gid));
                        out.push(create_polyline(&pts, true, if depth % 2 == 1 { "inside" } else { "outside" }, extra));
                    }
                }
            }
            if paths.is_empty() && !src.is_empty() {
                cx.warn = Some("ng.w.needClosed".into());
            }
            one("shapes", json!(out))
        }
        "fillet" => {
            let mut list = cx.fresh(&shapes_in("shapes"));
            let r = mx(0.01, num(p.get("r"), 0.0)) * PX;
            for s in list.iter_mut() {
                round_corners(s, r, truthy(p.get("chamfer")));
            }
            one("shapes", json!(list))
        }
        "array" => {
            let src = shapes_in("shapes");
            let Some(b) = group_bounds(&src) else { return Ok(one("shapes", json!([]))) };
            let cols = js_round(mn(100.0, mx(1.0, num(p.get("cols"), 1.0))));
            let rows = js_round(mn(100.0, mx(1.0, num(p.get("rows"), 1.0))));
            if cols * rows * src.len() as f64 > 20000.0 {
                cx.warn = Some("ng.w.tooMany".into());
                return Ok(one("shapes", json!(cx.fresh(&src))));
            }
            let sx = b.max_x - b.min_x + num(p.get("gapX"), 0.0) * PX;
            let sy = b.max_y - b.min_y + num(p.get("gapY"), 0.0) * PX;
            let mut out = Vec::new();
            let mut r = 0.0;
            while r < rows {
                let mut c = 0.0;
                while c < cols {
                    for mut s in cx.fresh(&src) {
                        translate_shape(&mut s, c * sx, r * sy);
                        out.push(s);
                    }
                    c += 1.0;
                }
                r += 1.0;
            }
            one("shapes", json!(out))
        }
        "merge" => {
            let mut out = cx.fresh(&shapes_in("a"));
            out.extend(cx.fresh(&shapes_in("b")));
            out.extend(cx.fresh(&shapes_in("c")));
            one("shapes", json!(out))
        }
        "layer" => {
            let mut list = cx.fresh(&shapes_in("shapes"));
            for s in list.iter_mut() {
                if let Some(l) = p.get("laser").and_then(|x| x.as_str()).filter(|l| !l.is_empty()) {
                    if layers.iter().any(|x| x == l) {
                        s["laserLayerId"] = json!(l);
                    }
                }
                if truthy(p.get("mode")) {
                    s["millingMode"] = p["mode"].clone();
                }
                if num(p.get("depth"), 0.0) > 0.0 {
                    s["millingDepth"] = json!(-num(p.get("depth"), 0.0).abs());
                }
            }
            one("shapes", json!(list))
        }
        "polar" => {
            let src = shapes_in("shapes");
            let Some(b) = group_bounds(&src) else { return Ok(one("shapes", json!([]))) };
            let count = js_round(clamp(num(p.get("count"), 8.0), 1.0, 360.0));
            if count * src.len() as f64 > MAX_OUT {
                cx.warn = Some("ng.w.tooMany".into());
                return Ok(one("shapes", json!(cx.fresh(&src))));
            }
            let from = trim::Pt { x: (b.min_x + b.max_x) / 2.0, y: (b.min_y + b.max_y) / 2.0 };
            let (ccx, ccy) = (from.x, from.y - mx(0.0, num(p.get("radius"), 40.0)) * PX);
            let total = (clamp(num(p.get("total"), 360.0), -360.0, 360.0) * PI) / 180.0;
            let mut out = cx.fresh(&src);
            for pl in polar_placements(count, ccx, ccy, from, total) {
                let f = |k: &str| pl[k].as_f64().unwrap_or(f64::NAN);
                for mut s in cx.fresh(&src) {
                    if truthy(p.get("turn")) {
                        rotate_shape(&mut s, ccx, ccy, f("angle"));
                    } else {
                        translate_shape(&mut s, f("dx"), f("dy"));
                    }
                    out.push(s);
                }
            }
            one("shapes", json!(out))
        }
        "onPath" => {
            let src = shapes_in("shapes");
            let path_in = shapes_in("path");
            let paths: Vec<crate::shapes::Path> = path_in.iter().flat_map(shape_to_paths).filter(|q| q.pts.len() >= 2).collect();
            let b = group_bounds(&src);
            if b.is_none() || paths.is_empty() {
                if !src.is_empty() || !path_in.is_empty() {
                    cx.warn = Some("pathcopy.selectFirst".into());
                }
                return Ok(one("shapes", json!(cx.fresh(&src))));
            }
            let b = b.unwrap();
            let count = js_round(clamp(num(p.get("count"), 8.0), 1.0, 1000.0));
            if count * src.len() as f64 * paths.len() as f64 > MAX_OUT {
                cx.warn = Some("ng.w.tooMany".into());
                return Ok(one("shapes", json!(cx.fresh(&src))));
            }
            let from = pt((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0);
            let mut out: Vec<Value> = if truthy(p.get("keepPath")) { cx.fresh(&path_in) } else { Vec::new() };
            for q in &paths {
                let qp: Vec<trim::Pt> = q.pts.iter().map(tp).collect();
                let spots = spots_on_path(&qp, q.closed, count);
                let a0 = spots.first().and_then(|s| s["angle"].as_f64()).unwrap_or(f64::NAN);
                for spot in &spots {
                    let f = |k: &str| spot[k].as_f64().unwrap_or(f64::NAN);
                    for mut s in cx.fresh(&src) {
                        translate_shape(&mut s, f("x") - from.x, f("y") - from.y);
                        if truthy(p.get("turn")) {
                            rotate_shape(&mut s, f("x"), f("y"), f("angle") - a0);
                        }
                        out.push(s);
                    }
                }
            }
            one("shapes", json!(out))
        }
        "perforate" => {
            let src = shapes_in("shapes");
            let cut = mx(0.1, num(p.get("cut"), 5.0)) * PX;
            let gap = mx(0.05, num(p.get("bridge"), 1.0)) * PX;
            let mut out: Vec<Value> = Vec::new();
            for s in &src {
                if s.get("type").and_then(|t| t.as_str()) == Some("image") {
                    continue;
                }
                let parts: Vec<Vec<trim::Pt>> = shape_to_paths(s).iter().flat_map(|q| perforate(&q.pts.iter().map(tp).collect::<Vec<_>>(), q.closed, cut, gap)).collect();
                if (out.len() + parts.len()) as f64 > MAX_OUT {
                    cx.warn = Some("ng.w.tooMany".into());
                    return Ok(one("shapes", json!(cx.fresh(&src))));
                }
                let mut keep = Map::new();
                if truthy(s.get("laserLayerId")) {
                    keep.insert("laserLayerId".into(), s["laserLayerId"].clone());
                }
                if let Some(d) = s.get("millingDepth") {
                    keep.insert("millingDepth".into(), d.clone());
                }
                if truthy(s.get("toolId")) {
                    keep.insert("toolId".into(), s["toolId"].clone());
                }
                keep.insert("groupId".into(), json!(cx.token("perf-")));
                for pts in parts {
                    let q: Vec<Pt> = pts.iter().map(|c| pt(c.x, c.y)).collect();
                    out.push(create_polyline(&q, false, "on-line", keep.clone()));
                }
            }
            one("shapes", json!(out))
        }
        "simplify" => {
            let tol = clamp(num(p.get("tolerance"), 0.1), 0.01, 5.0) * PX;
            let mut list = cx.fresh(&shapes_in("shapes"));
            for s in list.iter_mut() {
                let ok = s.get("type").and_then(|t| t.as_str()) == Some("polyline") && s.get("points").and_then(|v| v.as_array()).is_some_and(|a| a.len() > 2);
                if !ok {
                    continue;
                }
                let pts: Vec<trim::Pt> = s["points"].as_array().unwrap().iter().map(|q| trim::Pt { x: shapes::num(q, "x"), y: shapes::num(q, "y") }).collect();
                let closed = truthy(s.get("closed"));
                let r = simplify_path(&pts, closed, tol);
                s["points"] = json!(r.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect::<Vec<_>>());
                update_polyline_bounds(s);
            }
            one("shapes", json!(list))
        }
        "frame" => {
            let src = shapes_in("shapes");
            let Some(b) = group_bounds(&src) else { return Ok(one("shapes", json!([]))) };
            let m = num(p.get("margin"), 8.0) * PX;
            let (x0, y0, x1, y1) = (b.min_x - m, b.min_y - m, b.max_x + m, b.max_y + m);
            if x1 - x0 < 0.1 * PX || y1 - y0 < 0.1 * PX {
                return Ok(one("shapes", json!(cx.fresh(&src))));
            }
            let pts = if s_eq(p, "frameShape", "oval") {
                make_ellipse_points((x0 + x1) / 2.0, (y0 + y1) / 2.0, ((x1 - x0) / 2.0) * std::f64::consts::SQRT_2, ((y1 - y0) / 2.0) * std::f64::consts::SQRT_2)
            } else {
                make_rect_points(x0, y0, x1, y1, mn(mn(mx(0.0, num(p.get("r"), 4.0)) * PX, (x1 - x0) / 2.0), (y1 - y0) / 2.0))
            };
            let mut out = if truthy(p.get("keepIn")) { cx.fresh(&src) } else { Vec::new() };
            out.push(create_polyline(&pts, true, "outside", Map::new()));
            one("shapes", json!(out))
        }
        "filter" => {
            let src = shapes_in("shapes");
            let lo = mx(0.0, num(p.get("minSize"), 0.0)) * PX;
            let hi = mx(0.0, num(p.get("maxSize"), 0.0)) * PX;
            let pick = p.get("pick").and_then(|x| x.as_str()).unwrap_or("");
            let list: Vec<Value> = src
                .iter()
                .filter(|s| {
                    if pick != "all" {
                        let closed = shape_to_paths(s).iter().any(|q| q.closed);
                        if closed != (pick == "closed") {
                            return false;
                        }
                    }
                    let size = group_bounds(std::slice::from_ref(*s)).map(|b| mx(b.max_x - b.min_x, b.max_y - b.min_y)).unwrap_or(0.0);
                    size >= lo && (hi == 0.0 || hi.is_nan() || size <= hi)
                })
                .cloned()
                .collect();
            if list.is_empty() && !src.is_empty() {
                cx.warn = Some("ng.w.filterEmpty".into());
            }
            one("shapes", json!(cx.fresh(&list)))
        }
        "measure" => {
            let src = shapes_in("shapes");
            let b = group_bounds(&src);
            let mut m = Map::new();
            m.insert("width".into(), json!(b.map(|b| (b.max_x - b.min_x) / PX).unwrap_or(0.0)));
            m.insert("height".into(), json!(b.map(|b| (b.max_y - b.min_y) / PX).unwrap_or(0.0)));
            m
        }
        _ => return Err(format!("node {kind} is not done in Rust")),
    })
}

/// Formen zum Vergleichen: Bahnen, Art, Tiefe, Ebene, Gruppen nach erstem Auftreten
fn summarize(list: &[Value]) -> Value {
    let mut groups: Vec<String> = Vec::new();
    json!(list
        .iter()
        .map(|s| {
            let group = match s.get("groupId") {
                None | Some(Value::Null) => Value::Null,
                Some(g) => {
                    let t = g.to_string();
                    let k = groups.iter().position(|x| *x == t).unwrap_or_else(|| {
                        groups.push(t);
                        groups.len() - 1
                    });
                    json!(k)
                }
            };
            let paths: Vec<Value> = shape_to_paths(s).iter().map(|q| json!({ "pts": q.pts.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(), "closed": q.closed })).collect();
            let g = |k: &str| s.get(k).cloned().unwrap_or(Value::Null);
            json!({ "type": g("type"), "mode": g("millingMode"), "layer": g("laserLayerId"), "depth": g("millingDepth"), "tool": g("toolId"), "bed": g("ngBed"), "shift": g("ngShift"), "group": group, "paths": paths })
        })
        .collect::<Vec<_>>())
}
fn summarize_out(out: &Out) -> Value {
    let mut m = Map::new();
    for (k, v) in out {
        m.insert(
            k.clone(),
            match v {
                Value::Array(a) => summarize(a),
                Value::Number(_) => v.clone(),
                _ => Value::Null,
            },
        );
    }
    Value::Object(m)
}

/// Reihenfolge wie `order`: erst die Knoten, von denen ein anderer abhängt
fn order(job: &Job) -> Vec<usize> {
    let by_id: HashMap<&str, usize> = job.nodes.iter().enumerate().map(|(k, n)| (n.id.as_str(), k)).collect();
    let mut done: HashSet<String> = HashSet::new();
    let mut out: Vec<usize> = Vec::new();
    fn visit(job: &Job, by_id: &HashMap<&str, usize>, id: &str, path: &mut HashSet<String>, done: &mut HashSet<String>, out: &mut Vec<usize>) {
        if done.contains(id) || path.contains(id) {
            return;
        }
        path.insert(id.to_string());
        for l in &job.links {
            if l.to == id {
                visit(job, by_id, &l.from, path, done, out);
            }
        }
        path.remove(id);
        done.insert(id.to_string());
        if let Some(&k) = by_id.get(id) {
            out.push(k);
        }
    }
    for n in &job.nodes {
        visit(job, &by_id, &n.id, &mut HashSet::new(), &mut done, &mut out);
    }
    out
}

pub fn evaluate(job: &Job) -> Value {
    struct Res {
        out: Out,
        error: bool,
        warn: Option<String>,
        own: bool,
    }
    let mut res: HashMap<String, Res> = HashMap::new();
    let mut cx = Ctx { calls: 0, warn: None };
    for k in order(job) {
        let n = &job.nodes[k];
        let Some(d) = job.defs.get(&n.kind) else { continue };
        let mut inp: Map<String, Value> = Map::new();
        for p in &d.inputs {
            let l = job.links.iter().find(|x| x.to == n.id && x.inp == p.name);
            let empty = if p.kind == "shapes" { json!([]) } else { Value::Null };
            let v = match l.and_then(|l| res.get(&l.from).map(|r| (l, r))) {
                Some((l, r)) if !r.error => r.out.get(&l.out).cloned().filter(|v| !v.is_null()).unwrap_or(empty),
                _ => empty,
            };
            inp.insert(p.name.clone(), v);
        }
        let mut params = n.params.clone();
        for key in &d.ports {
            if let Some(Value::Number(x)) = inp.get(key) {
                if x.as_f64().is_some_and(|v| v.is_finite()) {
                    params.insert(key.clone(), Value::Number(x.clone()));
                }
            }
        }
        if RUST_NODES.contains(&n.kind.as_str()) {
            cx.warn = None;
            // eine Zahl an einem Formen-Eingang (Leitung aus einer fremden Datei): im Fenster bricht der Knoten ab
            // (`fresh(3)`, `for (const s of 3)` …)
            let r = if d.inputs.iter().any(|p| p.kind == "shapes" && !inp.get(&p.name).is_some_and(|v| v.is_array())) {
                Err("shapes input is not a list".to_string())
            } else {
                run_node(&n.kind, &inp, &params, &job.layers, &mut cx)
            };
            let warn = cx.warn.take();
            // im Fenster geht der Hinweis bei einem Fehler verloren
            res.insert(n.id.clone(), match r {
                Ok(out) => Res { out, error: false, warn, own: true },
                Err(_) => Res { out: Map::new(), error: true, warn: None, own: true },
            });
        } else if let Some(Some(g)) = job.given.get(&n.id) {
            res.insert(n.id.clone(), Res { out: g.out.clone(), error: g.error, warn: None, own: false });
        }
    }
    let mut out = Map::new();
    for n in &job.nodes {
        if let Some(r) = res.get(&n.id) {
            if r.own {
                out.insert(n.id.clone(), json!({ "error": r.error, "warn": r.warn, "out": summarize_out(&r.out) }));
            }
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Value,
        want: Value,
    }

    #[test]
    fn same_node_results_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/nodegraph-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 10, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&evaluate(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
