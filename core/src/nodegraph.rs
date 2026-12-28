//! KNOTENGRAPH – die Knoten des Knoten-Editors. Das Fenster (src/nodes/graph.ts) legt die Reihenfolge fest und merkt sich
//! Ergebnisse; jeden einzelnen Knoten rechnet `node` hier, „Aufs Bett“ macht `put`. Nur im Fenster bleiben: Text in
//! Umriss-Schriften und Verschachteln (beide brauchen die Zeichenfläche des Browsers).
//!
//! `evaluate` und `place` rechnen einen ganzen Graphen (für die Tests: `tests/fixtures/nodegraph-cases.json.gz` und
//! `nodegraph-place.json.gz`); Knoten, die hier nicht gerechnet werden, bringt der Auftrag fertig mit (`given`).

use crate::gcodesim::{mn, mx};
use crate::editops::{dogbones_for_node, BoneOptions};
use crate::geargen::{gear_with_warnings, no_undercut_shift, Opts as GearOpts};
use crate::importsvg::parse_path_data;
use crate::singleline::{self, SINGLE_LINE_FONT};
use crate::generators::{living_hinge, mandala, suggest_for_thickness, vent, HingeOptions, MandalaOptions, VentOptions};
use crate::jsmath::{self, js_round};
use crate::layoutops::polar_placements;
use crate::pathops::{perforate, simplify_path, spots_on_path};
use crate::polyclip::{self, Multi, Op};
use crate::polyoffset::offset_polygon;
use crate::puzzle::{puzzle, PuzzleOptions};
use crate::nameconnect::in_region;
use crate::shapeops::{clip_open, mp_area, region, round_corners, units};
use crate::shapes::{self, group_bounds, make_ellipse_points, make_polygon_points, make_rect_points, path_area, point_in_path, rotate_shape, scale_shape, shape_to_paths, translate_shape, update_polyline_bounds, Pt};
use crate::trim;
use crate::twosided::js_to_number;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering};

const PX: f64 = 2.0;
const MAX_OUT: f64 = 20000.0;

/// Knoten, die hier gerechnet werden (die übrigen kommen fertig vom Fenster)
pub const RUST_NODES: [&str; 39] = [
    "rect", "circle", "polygon", "star", "number", "math", "transform", "place", "offset", "fillet", "array", "merge", "layer", "polar", "onPath", "perforate",
    "simplify", "frame", "filter", "measure", "mandala", "puzzle", "vent", "hinge", "boolean", "tiles", "pattern", "output", "source", "bgRemove", "curve", "adjust", "engrave", "imgSize", "mask", "dogbone", "libShape", "gear", "text",
];
/// Gravurverfahren (RASTER_METHODS in raster/dither.ts)
pub const RASTER_METHODS: [&str; 14] =
    ["jarvis", "floyd", "stucki", "atkinson", "sierra", "bayer", "halftone", "lines", "threshold", "gray", "stipple", "spiral", "waves", "crosshatch"];
/// Auswahllisten der Generatoren (MANDALA_EDGES, MANDALA_CENTERS, MOTIFS, PUZZLE_SHAPES, VENT_PATTERNS, HINGE_PATTERNS)
pub const MANDALA_EDGES: [&str; 5] = ["round", "wavy", "petals", "zigzag", "lace"];
pub const MANDALA_CENTERS: [&str; 5] = ["hole", "flower", "none", "star", "dots"];
pub const MOTIFS: [&str; 10] = ["petal", "drop", "circle", "diamond", "arch", "spike", "onion", "hourglass", "capsule", "fan"];
pub const PUZZLE_SHAPES: [&str; 4] = ["rect", "rounded", "oval", "heart"];
pub const VENT_PATTERNS: [&str; 4] = ["hex", "round", "square", "slot"];
pub const HINGE_PATTERNS: [&str; 3] = ["lines", "wave", "slots"];
/// Eigenschaften, die neue Flächen von der Vorlage übernehmen (KEEP in shapeOps.ts)
const KEEP: [&str; 5] = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source"];

/// newId(): jede neue Form eine eigene Kennung (Teile werden über groupId oder id gebildet)
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
fn new_id(prefix: &str) -> String {
    format!("{prefix}{}", NEXT_ID.fetch_add(1, Ordering::Relaxed))
}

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
    /// Kennungen für „Aufs Bett“ (`place`), der Reihe nach vom Fenster vergeben
    #[serde(default)]
    ids: Vec<String>,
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
/// `LIST.includes(p[k]) ? p[k] : d`
fn pick(p: &Map<String, Value>, k: &str, list: &[&str], d: &str) -> String {
    match p.get(k).and_then(|x| x.as_str()) {
        Some(v) if list.contains(&v) => v.to_string(),
        _ => d.to_string(),
    }
}

struct Ctx {
    warn: Option<String>,
    /// Werte für den Hinweis-Text (`t(key, vars)`)
    vars: Option<Value>,
}
impl Ctx {
    /// fresh(): Kopien, Gruppen bekommen je Aufruf neue Kennungen
    fn fresh(&mut self, list: &[Value]) -> Vec<Value> {
        let mut groups: HashMap<String, String> = HashMap::new();
        list.iter()
            .map(|s| {
                let mut c = s.clone();
                if let Some(o) = c.as_object_mut() {
                    o.insert("id".into(), json!(new_id("r")));
                    o.remove("gen");
                    o.remove("link");
                    o.remove("linkFrame");
                    let g = o.get("groupId").cloned();
                    if truthy(g.as_ref()) {
                        let id = groups.entry(g.unwrap().to_string()).or_insert_with(|| new_id("grp-")).clone();
                        o.insert("groupId".into(), json!(id));
                    }
                }
                c
            })
            .collect()
    }
}

fn create_polyline(pts: &[Pt], closed: bool, mode: &str, extra: Map<String, Value>) -> Value {
    let mut s = json!({
        "id": new_id("p"), "type": "polyline", "points": pts.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect::<Vec<_>>(), "closed": closed,
        "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "millingMode": mode, "millingDepth": -2.0,
    });
    for (k, v) in extra {
        s[k] = v;
    }
    update_polyline_bounds(&mut s);
    s
}
fn create_circle(cx: f64, cy: f64, r: f64) -> Value {
    json!({ "id": new_id("c"), "type": "circle", "x": cx, "y": cy, "w": r, "h": r, "rotation": 0, "millingMode": "outside", "millingDepth": -2.0 })
}
fn to_origin(list: &mut [Value]) {
    if let Some(b) = group_bounds(list) {
        for s in list.iter_mut() {
            translate_shape(s, -b.min_x, -b.min_y);
        }
    }
}
fn group_extra(gid: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("groupId".into(), json!(gid));
    m
}
/// mmShape: Linienzug in mm als Form (geschlossen: doppelter Endpunkt fällt weg)
fn mm_shape(pts: &[[f64; 2]], closed: bool, mode: &str, extra: Map<String, Value>) -> Value {
    let n = pts.len();
    let cut = if closed && n > 1 && pts[0][0] == pts[n - 1][0] && pts[0][1] == pts[n - 1][1] { &pts[..n - 1] } else { pts };
    create_polyline(&cut.iter().map(|q| pt(q[0] * PX, q[1] * PX)).collect::<Vec<_>>(), closed, mode, extra)
}
/// Punkte [[x, y], …] aus einer JSON-Antwort
fn xy_list(v: &Value) -> Vec<[f64; 2]> {
    let f = |q: &Value, k: usize| q.get(k).and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
    v.as_array().map(|a| a.iter().map(|q| [f(q, 0), f(q, 1)]).collect()).unwrap_or_default()
}
/// toShapes: Flächen als Formen, Löcher innen, eine Fläche mit Löchern als Gruppe; Eigenschaften von `like`
fn to_shapes(m: &Multi, like: Option<&Value>) -> Vec<Value> {
    let mut extra = Map::new();
    if let Some(l) = like {
        for k in KEEP {
            if let Some(v) = l.get(k) {
                extra.insert(k.into(), v.clone());
            }
        }
    }
    let mut out = Vec::new();
    for poly in m {
        let gid = if poly.len() > 1 { Some(new_id("grp-")) } else { None };
        for (i, r) in poly.iter().enumerate() {
            let closed_twice = r.len() > 1 && r[0][0] == r[r.len() - 1][0] && r[0][1] == r[r.len() - 1][1];
            let pts = if closed_twice { &r[..r.len() - 1] } else { &r[..] };
            if pts.len() < 3 {
                continue;
            }
            let mut e = extra.clone();
            if let Some(g) = &gid {
                e.insert("groupId".into(), json!(g));
            }
            out.push(create_polyline(&pts.iter().map(|q| pt(q[0], q[1])).collect::<Vec<_>>(), true, if i == 0 { "outside" } else { "inside" }, e));
        }
    }
    out
}
/// tileShapes: Kacheln (Spalte, Zeile, Rahmen) mit ihren Formen – ganze Teile als Kopie (Kennung bleibt), sonst zerschnitten
#[allow(clippy::type_complexity)]
fn tile_shapes(sel: &[Value], w: f64, h: f64) -> Result<Result<Vec<(f64, f64, [f64; 4], Vec<Value>)>, &'static str>, String> {
    let vec: Vec<Value> = sel.iter().filter(|s| s["type"] != "image").cloned().collect();
    let Some(b) = group_bounds(sel) else { return Ok(Err("tile.select")) };
    if !(w > 0.0) || !(h > 0.0) {
        return Ok(Err("tile.select"));
    }
    let cols = mx(1.0, ((b.max_x - b.min_x) / w - 1e-6).ceil());
    let rows = mx(1.0, ((b.max_y - b.min_y) / h - 1e-6).ceil());
    if cols * rows > 400.0 {
        return Ok(Err("tile.tooMany"));
    }
    let mut tiles: Vec<(f64, f64, [f64; 4], Vec<Value>)> = Vec::new();
    let mut r = 0.0;
    while r < rows {
        let mut c = 0.0;
        while c < cols {
            tiles.push((c, r, [b.min_x + c * w, b.min_y + r * h, b.min_x + (c + 1.0) * w, b.min_y + (r + 1.0) * h], Vec::new()));
            c += 1.0;
        }
        r += 1.0;
    }
    for u in units(&vec) {
        let members: Vec<Value> = u.iter().map(|&i| vec[i].clone()).collect();
        let Some(ub) = group_bounds(&members) else { continue };
        if let Some(t) = tiles.iter_mut().find(|t| ub.min_x >= t.2[0] - 1e-6 && ub.max_x <= t.2[2] + 1e-6 && ub.min_y >= t.2[1] - 1e-6 && ub.max_y <= t.2[3] + 1e-6) {
            let gid = if members.len() > 1 { Some(new_id("t")) } else { None };
            for m in &members {
                let mut c = m.clone();
                if let Some(o) = c.as_object_mut() {
                    if let Some(g) = &gid {
                        o.insert("groupId".into(), json!(g));
                    }
                    o.remove("gen");
                }
                t.3.push(c);
            }
            continue;
        }
        let reg = region(&vec, &u)?;
        let like = &members[0];
        let mut extra = Map::new();
        for k in KEEP {
            if let Some(v) = like.get(k) {
                extra.insert(k.into(), v.clone());
            }
        }
        for t in tiles.iter_mut() {
            let [x0, y0, x1, y1] = t.2;
            if ub.max_x < x0 || ub.min_x > x1 || ub.max_y < y0 || ub.min_y > y1 {
                continue;
            }
            if let Some(rg) = &reg {
                if !rg.is_empty() {
                    let bx: Multi = vec![vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]]];
                    let part = polyclip::run(Op::Intersection, &[rg.clone(), bx])?;
                    if !part.is_empty() {
                        t.3.extend(to_shapes(&part, Some(like)));
                    }
                }
            }
            for s in &members {
                for q in shape_to_paths(s) {
                    if q.closed || q.pts.len() < 2 {
                        continue;
                    }
                    for seg in clip_open(&q.pts, x0, y0, x1, y1) {
                        let mut n = create_polyline(&seg, false, "on-line", extra.clone());
                        if truthy(s.get("millingMode")) {
                            n["millingMode"] = s["millingMode"].clone();
                        }
                        t.3.push(n);
                    }
                }
            }
        }
    }
    Ok(Ok(tiles))
}
/// patternFill: die größte geschlossene Fläche (mit ihrer Gruppe) ist die Fläche, der Rest das Motiv; Kopien im Raster.
/// Antwort: neue Formen oder der Hinweis
fn pattern_fill(sel: &[Value], gap_x: f64, gap_y: f64, brick: bool, clip: bool) -> Result<Result<Vec<Value>, &'static str>, String> {
    let mut us: Vec<(Vec<usize>, Option<Multi>)> = Vec::new();
    for u in units(sel) {
        let r = region(sel, &u)?;
        us.push((u, r));
    }
    let closed: Vec<usize> = (0..us.len()).filter(|&i| us[i].1.as_ref().is_some_and(|r| !r.is_empty())).collect();
    if us.len() < 2 || closed.is_empty() {
        return Ok(Err("pat.select"));
    }
    let mut area = closed[0];
    for &i in &closed[1..] {
        if mp_area(us[i].1.as_ref().unwrap()) > mp_area(us[area].1.as_ref().unwrap()) {
            area = i;
        }
    }
    let motif: Vec<usize> = (0..us.len()).filter(|&i| i != area).flat_map(|i| us[i].0.clone()).collect();
    let motif_shapes: Vec<Value> = motif.iter().map(|&i| sel[i].clone()).collect();
    let area_shapes: Vec<Value> = us[area].0.iter().map(|&i| sel[i].clone()).collect();
    let (Some(mb), Some(ab)) = (group_bounds(&motif_shapes), group_bounds(&area_shapes)) else { return Ok(Err("pat.select")) };
    let area_r = us[area].1.clone().unwrap();
    let (mw, mh) = (mb.max_x - mb.min_x, mb.max_y - mb.min_y);
    let sx = mw + mx(0.0, gap_x) * PX;
    let sy = mh + mx(0.0, gap_y) * PX;
    if sx < 0.5 || sy < 0.5 {
        return Ok(Err("pat.tooSmall"));
    }
    let (aw, ah) = (ab.max_x - ab.min_x, ab.max_y - ab.min_y);
    let cols = (aw / sx).ceil() + 2.0;
    let rows = (ah / sy).ceil() + 2.0;
    if cols * rows > 5000.0 {
        return Ok(Err("pat.tooMany"));
    }
    let x0 = (ab.min_x + ab.max_x) / 2.0 - (cols * sx) / 2.0 + (sx - mw) / 2.0;
    let y0 = (ab.min_y + ab.max_y) / 2.0 - (rows * sy) / 2.0 + (sy - mh) / 2.0;
    let motif_region = region(sel, &motif)?;
    let motif_pts: Vec<Pt> = motif_shapes.iter().flat_map(|m| shape_to_paths(m).into_iter().flat_map(|q| q.pts)).collect();
    let mut add: Vec<Value> = Vec::new();
    let mut r = 0.0;
    while r < rows {
        let mut c = 0.0;
        while c < cols {
            let odd = (r % 2.0) != 0.0;
            let dx = x0 + c * sx + (if brick && odd { sx / 2.0 } else { 0.0 }) - mb.min_x;
            let dy = y0 + r * sy - mb.min_y;
            c += 1.0;
            let inside = |q: &Pt| in_region(&area_r, q.x + dx, q.y + dy);
            let all_in = motif_pts.iter().all(inside);
            let any_in = all_in || motif_pts.iter().any(inside);
            if all_in {
                // ganze Kopie: neue Kennungen, alle Teile einer Kopie in eine Gruppe
                let gid = new_id("pat-");
                for m in &motif_shapes {
                    let mut k = m.clone();
                    if let Some(o) = k.as_object_mut() {
                        o.insert("id".into(), json!(new_id("k")));
                        o.insert("groupId".into(), json!(gid));
                        o.remove("gen");
                    }
                    translate_shape(&mut k, dx, dy);
                    add.push(k);
                }
            } else if clip && any_in {
                if let Some(mr) = &motif_region {
                    let moved: Multi = mr.iter().map(|p| p.iter().map(|rg| rg.iter().map(|&[x, y]| [x + dx, y + dy]).collect()).collect()).collect();
                    let cut = polyclip::run(Op::Intersection, &[moved, area_r.clone()])?;
                    if !cut.is_empty() {
                        add.extend(to_shapes(&cut, motif_shapes.first()));
                    }
                }
            }
        }
        r += 1.0;
    }
    if add.is_empty() {
        return Ok(Err("pat.none"));
    }
    Ok(Ok(add))
}
/// imageFor: Kopie des Bilds für diesen Knoten (Kennung „…~Knoten“, alle Bild-Werte da, Voreinstellung „custom“)
fn image_for(s: &Value, node_id: &str) -> Result<Value, String> {
    let mut c = s.clone();
    let base = match &s["id"] {
        Value::String(x) => x.split('~').next().unwrap_or("").to_string(),
        // die Kennung kommt nicht in den Vergleich
        other => other.to_string(),
    };
    // cloneImage: `img: { ...s.img, src: "" }` – ein fehlendes img wird ein leeres
    if !c.get("img").is_some_and(|v| v.is_object()) {
        c["img"] = json!({});
    }
    let img = c["img"].as_object_mut().unwrap();
    if !img.contains_key("src") {
        img.insert("src".into(), json!(""));
    }
    let mut adjust = json!({ "black": 0, "white": 1, "gamma": 1, "brightness": 0, "contrast": 0, "sharpen": 0, "denoise": 0, "invert": false });
    if let Some(Value::Object(a)) = img.get("adjust") {
        for (k, v) in a {
            adjust[k] = v.clone();
        }
    }
    img.insert("adjust".into(), adjust);
    img.insert("preset".into(), json!("custom"));
    c["id"] = json!(format!("{base}~{node_id}"));
    Ok(c)
}
/// die Ecken 0, 1 und 3 eines Bilds (fehlt Ecke 3, bricht das Fenster ab)
fn image_corners(im: &Value) -> Result<[Pt; 3], String> {
    let pts = im["points"].as_array().filter(|a| a.len() >= 4).ok_or("image without corners")?;
    let g = |k: usize| pt(shapes::num(&pts[k], "x"), shapes::num(&pts[k], "y"));
    Ok([g(0), g(1), g(3)])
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

/// Eine Kopie der Formen am Eingang: verschieben um [dx, dy], danach drehen um [x, y, Winkel]
#[derive(Serialize, Default)]
struct Step {
    by: Option<[f64; 2]>,
    turn: Option<[f64; 3]>,
}
/// Kopien-Knoten (array, polar, onPath): wo jede Kopie hinkommt; path = der Pfad am Eingang kommt zuerst dazu
#[derive(Serialize)]
struct Copies {
    path: bool,
    steps: Vec<Step>,
}
/// None = keine Formen am Eingang
fn copy_plan(kind: &str, src: &[Value], path_in: &[Value], p: &Map<String, Value>, cx: &mut Ctx) -> Option<Copies> {
    let asis = || Some(Copies { path: false, steps: vec![Step::default()] });
    let n = src.len() as f64;
    let b = group_bounds(src);
    let mut steps = Vec::new();
    if kind == "onPath" {
        let paths: Vec<shapes::Path> = path_in.iter().flat_map(shape_to_paths).filter(|q| q.pts.len() >= 2).collect();
        let (Some(b), false) = (&b, paths.is_empty()) else {
            if !src.is_empty() || !path_in.is_empty() {
                cx.warn = Some("pathcopy.selectFirst".into());
            }
            return asis();
        };
        let count = js_round(clamp(num(p.get("count"), 8.0), 1.0, 1000.0));
        if count * n * paths.len() as f64 > MAX_OUT {
            cx.warn = Some("ng.w.tooMany".into());
            return asis();
        }
        let from = pt((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0);
        let turn = truthy(p.get("turn"));
        for q in &paths {
            let spots = spots_on_path(&q.pts.iter().map(tp).collect::<Vec<_>>(), q.closed, count);
            let f = |s: &Value, k: &str| s[k].as_f64().unwrap_or(f64::NAN);
            let a0 = spots.first().map(|s| f(s, "angle")).unwrap_or(f64::NAN);
            for s in &spots {
                let (x, y) = (f(s, "x"), f(s, "y"));
                steps.push(Step { by: Some([x - from.x, y - from.y]), turn: turn.then(|| [x, y, f(s, "angle") - a0]) });
            }
        }
        return Some(Copies { path: truthy(p.get("keepPath")), steps });
    }
    let b = b?;
    if kind == "polar" {
        let count = js_round(clamp(num(p.get("count"), 8.0), 1.0, 360.0));
        if count * n > MAX_OUT {
            cx.warn = Some("ng.w.tooMany".into());
            return asis();
        }
        let from = trim::Pt { x: (b.min_x + b.max_x) / 2.0, y: (b.min_y + b.max_y) / 2.0 };
        let (ccx, ccy) = (from.x, from.y - mx(0.0, num(p.get("radius"), 40.0)) * PX);
        let total = (clamp(num(p.get("total"), 360.0), -360.0, 360.0) * PI) / 180.0;
        let turn = truthy(p.get("turn"));
        steps.push(Step::default());
        for pl in polar_placements(count, ccx, ccy, from, total) {
            let f = |k: &str| pl[k].as_f64().unwrap_or(f64::NAN);
            steps.push(if turn { Step { by: None, turn: Some([ccx, ccy, f("angle")]) } } else { Step { by: Some([f("dx"), f("dy")]), turn: None } });
        }
        return Some(Copies { path: false, steps });
    }
    let cols = js_round(mn(100.0, mx(1.0, num(p.get("cols"), 1.0))));
    let rows = js_round(mn(100.0, mx(1.0, num(p.get("rows"), 1.0))));
    if cols * rows * n > MAX_OUT {
        cx.warn = Some("ng.w.tooMany".into());
        return asis();
    }
    let sx = b.max_x - b.min_x + num(p.get("gapX"), 0.0) * PX;
    let sy = b.max_y - b.min_y + num(p.get("gapY"), 0.0) * PX;
    let mut r = 0.0;
    while r < rows {
        let mut c = 0.0;
        while c < cols {
            steps.push(Step { by: Some([c * sx, r * sy]), turn: None });
            c += 1.0;
        }
        r += 1.0;
    }
    Some(Copies { path: false, steps })
}

/// Einen Knoten rechnen wie sein `run` im Fenster
fn run_node(kind: &str, node_id: &str, i: &Map<String, Value>, p: &Map<String, Value>, layers: &[String], cx: &mut Ctx) -> Result<Out, String> {
    // Bild-Knoten: ohne Bild am Eingang kommt kein Bild heraus
    let image_in = || -> Result<Option<Value>, String> {
        match i.get("image") {
            Some(v) if truthy(Some(v)) => Ok(Some(image_for(v, node_id)?)),
            _ => Ok(None),
        }
    };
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
            one("shapes", Value::Array(list))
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
            // unendlich gibt es in JSON nicht: als Text (das Fenster macht wieder eine Zahl daraus)
            one("value", if v.is_finite() { json!(v) } else { json!(jsmath::js_num(v)) })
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
            one("shapes", Value::Array(list))
        }
        "place" => {
            let mut list = cx.fresh(&shapes_in("shapes"));
            let Some(b) = group_bounds(&list) else { return Ok(one("shapes", json!([]))) };
            let c = s_eq(p, "anchor", "c");
            let (ax, ay) = if c { ((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0) } else { (b.min_x, b.min_y) };
            for s in list.iter_mut() {
                translate_shape(s, num(p.get("x"), 0.0) * PX - ax, num(p.get("y"), 0.0) * PX - ay);
            }
            one("shapes", Value::Array(list))
        }
        "offset" => {
            let src = shapes_in("shapes");
            let paths: Vec<Vec<Pt>> = src.iter().filter_map(|s| shape_to_paths(s).into_iter().next()).filter(|q| q.closed && q.pts.len() >= 3).map(|q| q.pts).collect();
            let areas: Vec<f64> = paths.iter().map(|q| path_area(q).abs()).collect();
            let d = mx(0.01, num(p.get("dist"), 0.0)) * PX;
            let mut out: Vec<Value> = if truthy(p.get("keep")) { cx.fresh(&src) } else { Vec::new() };
            let gid = new_id("offs-");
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
            one("shapes", Value::Array(out))
        }
        "fillet" => {
            let mut list = cx.fresh(&shapes_in("shapes"));
            let r = mx(0.01, num(p.get("r"), 0.0)) * PX;
            for s in list.iter_mut() {
                round_corners(s, r, truthy(p.get("chamfer")));
            }
            one("shapes", Value::Array(list))
        }
        "array" | "polar" | "onPath" => {
            let (src, path) = (shapes_in("shapes"), shapes_in("path"));
            let Some(plan) = copy_plan(kind, &src, &path, p, cx) else { return Ok(one("shapes", json!([]))) };
            let mut out: Vec<Value> = if plan.path { cx.fresh(&path) } else { Vec::new() };
            for st in &plan.steps {
                for mut s in cx.fresh(&src) {
                    if let Some([dx, dy]) = st.by {
                        translate_shape(&mut s, dx, dy);
                    }
                    if let Some([ccx, ccy, a]) = st.turn {
                        rotate_shape(&mut s, ccx, ccy, a);
                    }
                    out.push(s);
                }
            }
            one("shapes", Value::Array(out))
        }
        "merge" => {
            let mut out = cx.fresh(&shapes_in("a"));
            out.extend(cx.fresh(&shapes_in("b")));
            out.extend(cx.fresh(&shapes_in("c")));
            one("shapes", Value::Array(out))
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
            one("shapes", Value::Array(list))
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
                    return Ok(one("shapes", Value::Array(cx.fresh(&src))));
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
                keep.insert("groupId".into(), json!(new_id("perf-")));
                for pts in parts {
                    let q: Vec<Pt> = pts.iter().map(|c| pt(c.x, c.y)).collect();
                    out.push(create_polyline(&q, false, "on-line", keep.clone()));
                }
            }
            one("shapes", Value::Array(out))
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
            one("shapes", Value::Array(list))
        }
        "frame" => {
            let src = shapes_in("shapes");
            let Some(b) = group_bounds(&src) else { return Ok(one("shapes", json!([]))) };
            let m = num(p.get("margin"), 8.0) * PX;
            let (x0, y0, x1, y1) = (b.min_x - m, b.min_y - m, b.max_x + m, b.max_y + m);
            if x1 - x0 < 0.1 * PX || y1 - y0 < 0.1 * PX {
                return Ok(one("shapes", Value::Array(cx.fresh(&src))));
            }
            let pts = if s_eq(p, "frameShape", "oval") {
                make_ellipse_points((x0 + x1) / 2.0, (y0 + y1) / 2.0, ((x1 - x0) / 2.0) * std::f64::consts::SQRT_2, ((y1 - y0) / 2.0) * std::f64::consts::SQRT_2)
            } else {
                make_rect_points(x0, y0, x1, y1, mn(mn(mx(0.0, num(p.get("r"), 4.0)) * PX, (x1 - x0) / 2.0), (y1 - y0) / 2.0))
            };
            let mut out = if truthy(p.get("keepIn")) { cx.fresh(&src) } else { Vec::new() };
            out.push(create_polyline(&pts, true, "outside", Map::new()));
            one("shapes", Value::Array(out))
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
            one("shapes", Value::Array(cx.fresh(&list)))
        }
        "measure" => {
            let src = shapes_in("shapes");
            let b = group_bounds(&src);
            let mut m = Map::new();
            m.insert("width".into(), json!(b.map(|b| (b.max_x - b.min_x) / PX).unwrap_or(0.0)));
            m.insert("height".into(), json!(b.map(|b| (b.max_y - b.min_y) / PX).unwrap_or(0.0)));
            m
        }
        "mandala" => {
            let m = mandala(&MandalaOptions {
                d: mx(20.0, num(p.get("d"), 150.0)),
                n: num(p.get("sym"), 12.0),
                rings: num(p.get("rings"), 4.0),
                web: mx(0.3, num(p.get("web"), 2.0)),
                edge: pick(p, "edge", &MANDALA_EDGES, "petals"),
                center: pick(p, "center", &MANDALA_CENTERS, "flower"),
                seed: mx(1.0, js_round(num(p.get("seed"), 1.0))),
                motif: Some(pick(p, "motif", &MOTIFS, "mixed")),
            });
            let gid = new_id("grp-");
            let px = |l: &[crate::generators::Pt]| l.iter().map(|q| pt(q.x * PX, q.y * PX)).collect::<Vec<_>>();
            let mut list: Vec<Value> = m.holes.iter().map(|h| create_polyline(&px(h), true, "inside", group_extra(&gid))).collect();
            list.push(create_polyline(&px(&m.outer), true, "outside", group_extra(&gid)));
            to_origin(&mut list);
            one("shapes", Value::Array(list))
        }
        "puzzle" => {
            let r = puzzle(&PuzzleOptions {
                w: mx(20.0, num(p.get("w"), 200.0)),
                h: mx(20.0, num(p.get("h"), 150.0)),
                cols: js_round(clamp(num(p.get("cols"), 6.0), 1.0, 40.0)),
                rows: js_round(clamp(num(p.get("rows"), 4.0), 1.0, 40.0)),
                shape: pick(p, "outline", &PUZZLE_SHAPES, "rect"),
                tab: 100.0,
                jitter: 50.0,
                seed: mx(1.0, js_round(num(p.get("seed"), 1.0))),
                join: false,
            });
            let gid = new_id("grp-");
            // erst die Linien, dann der Umriss – alles auf der Linie
            let mut list: Vec<Value> = r["lines"].as_array().map(|a| a.iter().map(|l| mm_shape(&xy_list(&l["pts"]), false, "on-line", group_extra(&gid))).collect()).unwrap_or_default();
            list.push(mm_shape(&xy_list(&r["outline"]), true, "on-line", group_extra(&gid)));
            to_origin(&mut list);
            one("shapes", Value::Array(list))
        }
        "vent" => {
            let r = vent(&VentOptions {
                shape: "rect".into(),
                width: mx(10.0, num(p.get("w"), 120.0)),
                height: mx(10.0, num(p.get("h"), 80.0)),
                radius: 6.0,
                margin: mx(0.0, num(p.get("margin"), 6.0)),
                pattern: pick(p, "holePattern", &VENT_PATTERNS, "hex"),
                size: mx(0.5, num(p.get("hole"), 6.0)),
                web: mx(0.3, num(p.get("web"), 1.5)),
                slot_length: 20.0,
                plate: truthy(p.get("plate")),
                mount_d: 0.0,
                mount_inset: 6.0,
            });
            if r.holes.len() as f64 > MAX_OUT {
                cx.warn = Some("ng.w.tooMany".into());
                return Ok(one("shapes", json!([])));
            }
            if let Some(w) = r.warnings.first() {
                cx.warn = Some(w.clone());
            }
            let gid = new_id("grp-");
            let mut list: Vec<Value> = r.holes.iter().map(|h| mm_shape(h, true, "inside", group_extra(&gid))).collect();
            if let Some(o) = &r.outline {
                list.push(mm_shape(o, true, "outside", group_extra(&gid)));
            }
            to_origin(&mut list);
            one("shapes", Value::Array(list))
        }
        "hinge" => {
            let thick = mx(0.5, num(p.get("thick"), 3.0));
            let sg = suggest_for_thickness(thick);
            let f = |k: &str| sg[k].as_f64().unwrap_or(f64::NAN);
            let r = living_hinge(&HingeOptions {
                pattern: pick(p, "cuts", &HINGE_PATTERNS, "lines"),
                width: mx(10.0, num(p.get("w"), 200.0)),
                height: mx(10.0, num(p.get("h"), 100.0)),
                panel: truthy(p.get("plate")),
                length: mx(5.0, num(p.get("zone"), 60.0)),
                spacing: f("spacing"),
                cut: f("cut"),
                bridge: f("bridge"),
                amplitude: f("amplitude"),
                slot_width: f("slotWidth"),
                thickness: thick,
            });
            if r.lines.len() as f64 > MAX_OUT {
                cx.warn = Some("ng.w.tooMany".into());
                return Ok(one("shapes", json!([])));
            }
            if let Some(w) = r.warnings.first() {
                cx.warn = Some(w.clone());
            }
            let gid = new_id("grp-");
            let mut list: Vec<Value> = r.lines.iter().map(|l| mm_shape(&l.pts, l.closed, if l.closed { "inside" } else { "on-line" }, group_extra(&gid))).collect();
            if let Some(o) = &r.outline {
                list.push(mm_shape(o, true, "outside", group_extra(&gid)));
            }
            to_origin(&mut list);
            one("shapes", Value::Array(list))
        }
        "boolean" => {
            let (a, b) = (shapes_in("a"), shapes_in("b"));
            if s_eq(p, "op", "union") && b.is_empty() {
                // nur ein Eingang: alles darin miteinander verbinden (combine "union")
                let mut list: Vec<(Vec<usize>, Multi)> = Vec::new();
                for u in units(&a) {
                    if let Some(r) = region(&a, &u)? {
                        if !r.is_empty() {
                            list.push((u, r));
                        }
                    }
                }
                let res = if list.len() < 2 { None } else { Some(polyclip::run(Op::Union, &list.iter().map(|x| x.1.clone()).collect::<Vec<_>>())?) };
                return Ok(match res {
                    Some(r) if !r.is_empty() => one("shapes", Value::Array(to_shapes(&r, Some(&a[list[0].0[0]])))),
                    _ => {
                        if !a.is_empty() {
                            cx.warn = Some(if list.len() < 2 { "ops.needTwo" } else { "ops.empty" }.into());
                        }
                        one("shapes", Value::Array(cx.fresh(&a)))
                    }
                });
            }
            let regions = |list: &[Value]| -> Result<Vec<Multi>, String> {
                let mut out = Vec::new();
                for u in units(list) {
                    if let Some(r) = region(list, &u)? {
                        if !r.is_empty() {
                            out.push(r);
                        }
                    }
                }
                Ok(out)
            };
            let (ra, rb) = (regions(&a)?, regions(&b)?);
            if ra.is_empty() || rb.is_empty() {
                cx.warn = Some("ops.needTwo".into());
                return Ok(one("shapes", Value::Array(cx.fresh(&a))));
            }
            let ua = if ra.len() > 1 { polyclip::run(Op::Union, &ra)? } else { ra[0].clone() };
            let ub = if rb.len() > 1 { polyclip::run(Op::Union, &rb)? } else { rb[0].clone() };
            let op = match p.get("op").and_then(|x| x.as_str()) {
                Some("subtract") => Op::Difference,
                Some("intersect") => Op::Intersection,
                Some("xor") => Op::Xor,
                _ => Op::Union,
            };
            let res = polyclip::run(op, &[ua, ub])?;
            if res.is_empty() {
                cx.warn = Some(if s_eq(p, "op", "intersect") { "ops.noOverlap" } else { "ops.empty" }.into());
            }
            one("shapes", Value::Array(to_shapes(&res, a.first())))
        }
        "tiles" => {
            let src = shapes_in("shapes");
            if src.iter().any(|s| s["type"] == "image") {
                cx.warn = Some("ng.w.tileImage".into());
            }
            let tiles = match tile_shapes(&src, mx(1.0, num(p.get("w"), 0.0)) * PX, mx(1.0, num(p.get("h"), 0.0)) * PX)? {
                Ok(t) => t,
                Err(e) => {
                    if !src.is_empty() {
                        cx.warn = Some(e.into());
                    }
                    return Ok(one("shapes", json!([])));
                }
            };
            let gap = 8.0 * PX;
            let mut out = Vec::new();
            for (k, (col, row, bx, shapes)) in tiles.into_iter().filter(|t| !t.3.is_empty()).enumerate() {
                for mut s in shapes {
                    translate_shape(&mut s, col * gap, row * gap);
                    if truthy(p.get("toBeds")) {
                        s["ngBed"] = json!(k);
                        s["ngShift"] = json!([bx[0] + col * gap, bx[1] + row * gap]);
                    }
                    out.push(s);
                }
            }
            one("shapes", Value::Array(out))
        }
        "pattern" => {
            let mut area = cx.fresh(&shapes_in("area"));
            let mut motif = cx.fresh(&shapes_in("motif"));
            let back = |a: Vec<Value>, m: Vec<Value>| one("shapes", json!(a.into_iter().chain(m).collect::<Vec<_>>()));
            if area.is_empty() || motif.is_empty() {
                cx.warn = Some("pat.select".into());
                return Ok(back(area, motif));
            }
            // Fläche und Motiv als je eine Gruppe, damit die Musterfüllung sie auseinanderhält
            let (ga, gm) = (new_id("grp-"), new_id("grp-"));
            for s in area.iter_mut() {
                s["groupId"] = json!(ga);
            }
            for s in motif.iter_mut() {
                s["groupId"] = json!(gm);
            }
            let all: Vec<Value> = area.iter().chain(motif.iter()).cloned().collect();
            match pattern_fill(&all, mx(0.0, num(p.get("gapX"), 0.0)), mx(0.0, num(p.get("gapY"), 0.0)), truthy(p.get("brick")), truthy(p.get("clip")))? {
                Ok(add) => one("shapes", json!(all.into_iter().chain(add).collect::<Vec<_>>())),
                Err(e) => {
                    cx.warn = Some(e.into());
                    back(area, motif)
                }
            }
        }
        "output" => {
            let mut m = Map::new();
            m.insert("shapes".into(), i.get("shapes").cloned().unwrap_or(Value::Null));
            m.insert("image".into(), i.get("image").cloned().unwrap_or(Value::Null));
            m
        }
        "source" => {
            let all = arr(p.get("shapes").unwrap_or(&Value::Null));
            if all.is_empty() {
                cx.warn = Some("ng.w.takeFirst".into());
            }
            let img = all.iter().find(|s| s["type"] == "image");
            let mut m = Map::new();
            m.insert("shapes".into(), json!(all.iter().filter(|s| s["type"] != "image").cloned().collect::<Vec<_>>()));
            m.insert("image".into(), match img {
                Some(v) => image_for(v, node_id)?,
                None => Value::Null,
            });
            m
        }
        "bgRemove" => {
            let Some(mut im) = image_in()? else { return Ok(one("image", Value::Null)) };
            im["img"]["bg"] = json!({ "on": true, "tol": mn(100.0, mx(0.0, num(p.get("tol"), 25.0))) });
            one("image", im)
        }
        "curve" => {
            let Some(mut im) = image_in()? else { return Ok(one("image", Value::Null)) };
            let c = |k: &str| mn(50.0, mx(-50.0, num(p.get(k), 0.0))) / 200.0;
            let y = |base: f64, k: &str| mn(1.0, mx(0.0, base + c(k)));
            im["img"]["adjust"]["curve"] = json!([[0, 0], [0.25, y(0.25, "shadows")], [0.5, y(0.5, "mids")], [0.75, y(0.75, "lights")], [1, 1]]);
            one("image", im)
        }
        "adjust" => {
            let Some(mut im) = image_in()? else { return Ok(one("image", Value::Null)) };
            let cl = |k: &str, a: f64, b: f64, d: f64| mn(b, mx(a, num(p.get(k), d)));
            let a = &mut im["img"]["adjust"];
            a["brightness"] = json!(cl("brightness", -100.0, 100.0, 0.0));
            a["contrast"] = json!(cl("contrast", -100.0, 100.0, 0.0));
            a["gamma"] = json!(cl("gamma", 0.3, 3.0, 1.0));
            a["sharpen"] = json!(cl("sharpen", 0.0, 100.0, 0.0));
            a["invert"] = json!(truthy(p.get("invert")));
            one("image", im)
        }
        "engrave" => {
            let Some(mut im) = image_in()? else { return Ok(one("image", Value::Null)) };
            let method = pick(p, "method", &RASTER_METHODS, "jarvis");
            im["img"]["raster"] = json!({
                "method": method,
                "threshold": mn(1.0, mx(0.0, num(p.get("threshold"), 50.0) / 100.0)),
                "cell": mn(40.0, mx(2.0, num(p.get("cell"), 6.0))),
                "angle": num(p.get("angle"), 0.0),
            });
            im["img"]["interval"] = json!(mn(2.0, mx(0.02, num(p.get("interval"), 0.1))));
            one("image", im)
        }
        "imgSize" => {
            let Some(mut im) = image_in()? else { return Ok(one("image", Value::Null)) };
            let [p0, p1, p3] = image_corners(&im)?;
            let cur_w = crate::gcodesim::hypot2(p1.x - p0.x, p1.y - p0.y) / PX;
            let _cur_h = crate::gcodesim::hypot2(p3.x - p0.x, p3.y - p0.y) / PX;
            let k = mx(1.0, num(p.get("w"), 100.0)) / mx(0.01, cur_w);
            scale_shape(&mut im, p0.x, p0.y, k, k);
            let q0 = image_corners(&im)?[0];
            translate_shape(&mut im, num(p.get("x"), 0.0) * PX - q0.x, num(p.get("y"), 0.0) * PX - q0.y);
            one("image", im)
        }
        "mask" => {
            let Some(mut im) = image_in()? else { return Ok(one("image", Value::Null)) };
            let Some(list) = i.get("shapes").and_then(|v| v.as_array()) else { return Err("shapes input is not a list".into()) };
            let rings: Vec<Vec<Pt>> = list.iter().flat_map(|s| shape_to_paths(s).into_iter().filter(|q| q.closed && q.pts.len() >= 3).map(|q| q.pts)).collect();
            if !rings.is_empty() {
                let [p0, p1, p3] = image_corners(&im)?;
                let (ax, ay, bx, by) = (p1.x - p0.x, p1.y - p0.y, p3.x - p0.x, p3.y - p0.y);
                let d = ax * by - ay * bx;
                let det = if d == 0.0 || d.is_nan() { 1e-12 } else { d };
                let uv = |q: &Pt| {
                    let (dx, dy) = (q.x - p0.x, q.y - p0.y);
                    json!({ "u": (dx * by - dy * bx) / det, "v": (ax * dy - ay * dx) / det })
                };
                im["img"]["mask"] = json!(rings.iter().map(|r| r.iter().map(uv).collect::<Vec<_>>()).collect::<Vec<_>>());
            } else {
                if let Some(o) = im["img"].as_object_mut() {
                    o.remove("mask");
                }
                if !list.is_empty() {
                    cx.warn = Some("mask.needContour".into());
                }
            }
            one("image", im)
        }
        "dogbone" => {
            let src = shapes_in("shapes");
            if src.is_empty() {
                return Ok(one("shapes", json!([])));
            }
            let o = BoneOptions {
                kind: if s_eq(p, "bone", "tbone") { "tbone" } else { "dogbone" }.into(),
                tside: "long".into(),
                radius: mx(0.05, num(p.get("tool"), 3.0) / 2.0),
                extra: 0.05,
                max_angle: 100.0,
                min_edge: 0.5,
            };
            let (shapes, corners, tight) = dogbones_for_node(&src, &o);
            if corners == 0 {
                cx.warn = Some(if tight > 0 { "ng.w.boneTight" } else { "bone.found0" }.into());
            }
            one("shapes", Value::Array(cx.fresh(&shapes)))
        }
        "libShape" => {
            // die Pfad-Daten der gewählten Vorlage schickt das Fenster mit (`libD`, die Bibliothek ist eine Liste von Texten)
            let Some(d) = p.get("libD").and_then(|x| x.as_str()) else {
                cx.warn = Some("ng.w.noShape".into());
                return Ok(one("shapes", json!([])));
            };
            // Vorlagen stehen in einem Feld von 100 × 100 Einheiten, Y nach unten
            let k = (mx(1.0, num(p.get("size"), 50.0)) / 100.0) * PX;
            let loops: Vec<Vec<Pt>> = parse_path_data(d, 0.05).into_iter().filter(|q| q.pts.len() >= 3).map(|q| q.pts.iter().map(|c| pt(c.x * k, (100.0 - c.y) * k)).collect()).collect();
            // Löcher erkennen: eine Kontur, die in ungerade vielen größeren liegt, wird innen geschnitten
            let areas: Vec<f64> = loops.iter().map(|l| path_area(l).abs()).collect();
            let gid = if loops.len() > 1 { Some(new_id("grp-")) } else { None };
            let mut list: Vec<Value> = loops
                .iter()
                .enumerate()
                .map(|(a, l)| {
                    let depth = loops.iter().enumerate().filter(|(b, o)| *b != a && areas[*b] > areas[a] && point_in_path(l[0].x, l[0].y, o)).count();
                    create_polyline(l, true, if depth % 2 == 1 { "inside" } else { "outside" }, gid.as_deref().map(group_extra).unwrap_or_default())
                })
                .collect();
            to_origin(&mut list);
            one("shapes", Value::Array(list))
        }
        "gear" => {
            let bore = mx(0.0, num(p.get("bore"), 0.0));
            let o = GearOpts {
                kind: "spur".into(),
                teeth: js_round(clamp(num(p.get("teeth"), 20.0), 6.0, 300.0)),
                module: clamp(num(p.get("module"), 2.0), 0.2, 20.0),
                pressure_angle: 20.0,
                backlash: 0.1,
                shift: 0.0,
                bore: if bore > 0.0 { "round" } else { "none" }.into(),
                bore_d: bore,
                key_auto: true,
                key_w: 3.0,
                key_depth: 1.4,
                flat: 4.5,
                holes: js_round(clamp(num(p.get("holes"), 0.0), 0.0, 12.0)),
                pair: false,
                teeth2: 40.0,
                rack_back: 0.0,
                belt: String::new(),
                flanges: false,
                chain: String::new(),
                rim: 0.0,
                ring_hole: 0.0,
                planets: 0.0,
            };
            let (area, warnings) = gear_with_warnings(&o)?;
            if let Some(w) = warnings.first() {
                cx.warn = Some(w.clone());
                cx.vars = Some(json!({ "x": jsmath::to_fixed(mx(0.0, no_undercut_shift(o.teeth, o.pressure_angle)), 2) }));
            }
            let area: Multi = area.iter().map(|poly| poly.iter().map(|ring| ring.iter().map(|&[x, y]| [x * PX, y * PX]).collect()).collect()).collect();
            let mut list = to_shapes(&area, None);
            to_origin(&mut list);
            one("shapes", Value::Array(list))
        }
        "text" => {
            let text = match p.get("text") {
                None | Some(Value::Null) => String::new(),
                Some(v) => crate::twosided::js_string(v),
            };
            if crate::gcodelint::js_trim(&text).is_empty() {
                cx.warn = Some("ng.w.noText".into());
                return Ok(one("shapes", json!([])));
            }
            // Umriss-Schriften malt das Fenster auf eine Zeichenfläche – die bleiben im Fenster (kommen als `given`)
            if p.get("font").and_then(|x| x.as_str()) != Some(SINGLE_LINE_FONT) {
                return Err("only the single-line font is worked out in Rust".into());
            }
            let (height_mm, letter_spacing) = (mx(0.5, num(p.get("size"), 20.0)), num(p.get("spacing"), 0.0));
            // Text-Einstellungen an jeder Form (wie textShapes in textTool.ts mit TEXT_DEFAULTS)
            let data = json!({ "text": text, "font": SINGLE_LINE_FONT, "heightMm": height_mm, "bold": truthy(p.get("bold")), "italic": false,
                "align": "left", "lineSpacing": 170, "letterSpacing": letter_spacing });
            let t = singleline::trace(&singleline::TextParams { text, height_mm, width_mm: 0.0, italic: false, align: "left".into(), line_spacing: 170.0, letter_spacing });
            let gid = new_id("text-");
            let mut extra = group_extra(&gid);
            extra.insert("textData".into(), data);
            let mut list: Vec<Value> = t
                .loops
                .iter()
                .enumerate()
                .map(|(i, l)| create_polyline(&l.iter().map(|q| pt(q[0] * PX, q[1] * PX)).collect::<Vec<_>>(), t.closed.get(i).copied().unwrap_or(true), "on-line", extra.clone()))
                .collect();
            to_origin(&mut list);
            one("shapes", Value::Array(list))
        }
        _ => return Err(format!("node {kind} is not done in Rust")),
    })
}

/// `run_node`, vorher die Formen-Eingänge (`lists`) geprüft: eine Zahl an einem Formen-Eingang (Leitung aus einer fremden
/// Datei) ist ein Fehler; die Ausgabe reicht nur weiter, die Maske prüft erst das Bild
fn run_checked(kind: &str, node_id: &str, i: &Map<String, Value>, p: &Map<String, Value>, layers: &[String], lists: &[&str], cx: &mut Ctx) -> Result<Out, String> {
    if kind != "output" && kind != "mask" && lists.iter().any(|k| !i.get(*k).is_some_and(|v| v.is_array())) {
        return Err("shapes input is not a list".into());
    }
    run_node(kind, node_id, i, p, layers, cx)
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
/// Bild zum Vergleichen: Art, Ecken (als Pfad) und alle Bild-Einstellungen außer den Bilddaten
fn image_summary(v: &Value) -> Value {
    let paths: Vec<Value> = shape_to_paths(v).iter().map(|q| json!({ "pts": q.pts.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(), "closed": q.closed })).collect();
    let mut img = v.get("img").cloned().unwrap_or(Value::Null);
    if let Some(o) = img.as_object_mut() {
        o.remove("src");
    }
    json!({ "type": v.get("type").cloned().unwrap_or(Value::Null), "paths": paths, "img": img })
}
fn summarize_out(out: &Out) -> Value {
    let mut m = Map::new();
    for (k, v) in out {
        m.insert(
            k.clone(),
            match v {
                Value::Array(a) => summarize(a),
                Value::Number(_) => v.clone(),
                Value::Object(_) => image_summary(v),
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

/// Ergebnis eines Knotens; `own` = Rust hat ihn selbst gerechnet (sonst kam er fertig vom Fenster)
struct Res {
    out: Out,
    error: bool,
    warn: Option<String>,
    own: bool,
}

/// Alle Knoten in der Reihenfolge von `order` rechnen
fn run(job: &Job) -> HashMap<String, Res> {
    let mut res: HashMap<String, Res> = HashMap::new();
    let mut cx = Ctx { warn: None, vars: None };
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
        // fertiges Ergebnis des Fensters (Knoten, die Rust nicht rechnet, und „Vom Bett“ mit „live“)
        if let Some(g) = job.given.get(&n.id) {
            if let Some(g) = g {
                res.insert(n.id.clone(), Res { out: g.out.clone(), error: g.error, warn: None, own: false });
            }
            continue;
        }
        if RUST_NODES.contains(&n.kind.as_str()) {
            cx.warn = None;
            let lists: Vec<&str> = d.inputs.iter().filter(|p| p.kind == "shapes").map(|p| p.name.as_str()).collect();
            let r = run_checked(&n.kind, &n.id, &inp, &params, &job.layers, &lists, &mut cx);
            let warn = cx.warn.take();
            cx.vars = None;
            // im Fenster geht der Hinweis bei einem Fehler verloren
            res.insert(n.id.clone(), match r {
                Ok(out) => Res { out, error: false, warn, own: true },
                Err(_) => Res { out: Map::new(), error: true, warn: None, own: true },
            });
        }
    }
    res
}

/// Zusammenfassung je Knoten, den Rust selbst gerechnet hat (zum Vergleich mit dem Fenster)
fn summary(job: &Job, res: &HashMap<String, Res>) -> Value {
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

pub fn evaluate(job: &Job) -> Value {
    summary(job, &run(job))
}

/// `x | 0` in JavaScript (ToInt32)
fn to_int32(x: f64) -> i64 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4_294_967_296.0);
    (if m >= 2_147_483_648.0 { m - 4_294_967_296.0 } else { m }) as i64
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NodeJob {
    kind: String,
    node_id: String,
    /// Werte an den Eingängen (`shapes_in`: Namen der Formen-Eingänge)
    inputs: Map<String, Value>,
    shapes_in: Vec<String>,
    /// Einstellungen (Zahlen-Eingänge sind schon eingesetzt); libShape: `libD` = Pfad-Daten der Vorlage
    params: Map<String, Value>,
    /// Kennungen der Laser-Ebenen
    layers: Vec<String>,
}

/// Einen Knoten rechnen (src/nodes/nodeRust.ts): `{ out, warn: { key, vars } | null }` oder `{ error }` (steht am Knoten).
/// Kopien-Knoten antworten mit `copies` (Copies): das Fenster kopiert selbst – bei Tausenden Formen sonst viel zu langsam
pub fn node(a: &Value) -> Result<Value, String> {
    let j = NodeJob::deserialize(a).map_err(|e| e.to_string())?;
    let lists: Vec<&str> = j.shapes_in.iter().map(|s| s.as_str()).collect();
    let mut cx = Ctx { warn: None, vars: None };
    let mut m = Map::new();
    let copies = ["array", "polar", "onPath"].contains(&j.kind.as_str());
    let lists_ok = lists.iter().all(|k| j.inputs.get(*k).is_some_and(|v| v.is_array()));
    if copies && lists_ok {
        let list = |k: &str| j.inputs.get(k).and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&[]);
        m.insert("copies".into(), json!(copy_plan(&j.kind, list("shapes"), list("path"), &j.params, &mut cx).unwrap_or(Copies { path: false, steps: Vec::new() })));
    } else {
        match run_checked(&j.kind, &j.node_id, &j.inputs, &j.params, &j.layers, &lists, &mut cx) {
            Ok(out) => m.insert("out".into(), Value::Object(out)),
            Err(e) => m.insert("error".into(), json!(e)),
        };
    }
    m.insert("warn".into(), cx.warn.map(|k| json!({ "key": k, "vars": cx.vars })).unwrap_or(Value::Null));
    Ok(Value::Object(m))
}

/// „Aufs Bett“ für einen Ausgabe-Knoten: `{ out, nodeId, ids }` → fertige Formen und Bett-Nummern (siehe place_output)
pub fn put(a: &Value) -> Result<Value, String> {
    let out: Out = a["out"].as_object().cloned().ok_or("no output")?;
    let ids: Vec<String> = serde_json::from_value(a["ids"].clone()).map_err(|e| e.to_string())?;
    place_output(&out, a["nodeId"].as_str().ok_or("no node id")?, &mut Pool { ids: ids.iter() }).ok_or_else(|| "shapes input is not a list".into())
}

/// Kennungen aus dem Vorrat des Fensters, der Reihe nach; reicht er nicht, steht „?“ darin
struct Pool<'a> {
    ids: std::slice::Iter<'a, String>,
}
impl Pool<'_> {
    fn next(&mut self) -> String {
        self.ids.next().cloned().unwrap_or_else(|| "?".into())
    }
}

/// Was „Aufs Bett“ mit dem Ergebnis eines Ausgabe-Knotens macht: Bild und Formen
/// kopieren (neue Kennungen und Gruppen aus dem Vorrat, ohne gen/link/linkFrame), `ngOut` = Knoten, Kacheln um `ngShift`
/// zurückschieben; `beds` = Bett-Nummer je Form (`ngBed | 0`). None = geht so nicht.
fn place_output(out: &Out, node_id: &str, pool: &mut Pool) -> Option<Value> {
    let mut list: Vec<Value> = Vec::new();
    match out.get("image") {
        None | Some(Value::Null) => {}
        Some(v) if truthy(Some(v)) => list.push(v.clone()),
        Some(_) => {}
    }
    match out.get("shapes") {
        None | Some(Value::Null) => {}
        Some(Value::Array(a)) => list.extend(a.iter().cloned()),
        Some(v) if !truthy(Some(v)) => {}
        Some(_) => return None,
    }
    let mut groups: Vec<(String, String)> = Vec::new();
    let mut shapes = Vec::with_capacity(list.len());
    let mut beds = Vec::with_capacity(list.len());
    for mut s in list {
        let o = s.as_object_mut()?;
        o.insert("id".into(), json!(pool.next()));
        o.remove("gen");
        o.remove("link");
        o.remove("linkFrame");
        if let Some(g) = o.get("groupId").filter(|g| truthy(Some(g))) {
            let k = g.to_string();
            let id = match groups.iter().find(|(a, _)| *a == k) {
                Some((_, id)) => id.clone(),
                None => {
                    let id = format!("grp-{}", pool.next());
                    groups.push((k, id.clone()));
                    id
                }
            };
            o.insert("groupId".into(), json!(id));
        }
        o.insert("ngOut".into(), json!(node_id));
        beds.push(to_int32(js_to_number(o.get("ngBed"))));
        let shift = match o.get("ngShift") {
            Some(Value::Array(a)) => Some((-js_to_number(a.first()), -js_to_number(a.get(1)))),
            _ => None,
        };
        o.remove("ngBed");
        o.remove("ngShift");
        if let Some((dx, dy)) = shift {
            translate_shape(&mut s, dx, dy);
        }
        shapes.push(s);
    }
    Some(json!({ "shapes": shapes, "beds": beds }))
}

/// „Aufs Bett“: Zusammenfassung wie `evaluate` und je Ausgabe-Knoten ohne Fehler die fertigen Formen (`placed`). Die
/// Kennungen kommen aus `ids` (Vorrat des Fensters). Bilder tragen keine Bilddaten (die setzt das Fenster wieder ein).
pub fn place(job: &Job) -> Value {
    let res = run(job);
    let mut pool = Pool { ids: job.ids.iter() };
    let mut placed = Map::new();
    for n in job.nodes.iter().filter(|n| n.kind == "output") {
        let Some(r) = res.get(&n.id) else { continue };
        if r.error {
            continue;
        }
        placed.insert(n.id.clone(), place_output(&r.out, &n.id, &mut pool).unwrap_or(Value::Null));
    }
    json!({ "summary": summary(job, &res), "placed": placed })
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

    /// „Aufs Bett“: die fertigen Formen je Ausgabe-Knoten (Kennungen aus dem Vorrat) genau wie im Fenster
    #[test]
    fn same_placement_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/nodegraph-place.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 150, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&place(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }

    #[test]
    fn short_id_pool_marks_the_rest() {
        let job: Job = serde_json::from_value(json!({
            "nodes": [{ "id": "r", "type": "rect", "params": { "w": 10, "h": 5, "r": 0 } }, { "id": "o", "type": "output", "params": {} }],
            "links": [{ "from": "r", "out": "shapes", "to": "o", "inp": "shapes" }],
            "defs": { "rect": { "inputs": [], "ports": [] }, "output": { "inputs": [{ "name": "shapes", "type": "shapes" }, { "name": "image", "type": "image" }], "ports": [] } },
            "given": {}, "ids": []
        }))
        .unwrap();
        let r = place(&job);
        assert_eq!(r["placed"]["o"]["shapes"][0]["id"], "?");
        assert_eq!(r["placed"]["o"]["beds"], json!([0]));
        assert_eq!(r["placed"]["o"]["shapes"][0]["ngOut"], "o");
    }

    /// Einzelne Knoten: Ergebnis, Hinweis mit Werten, Fehler; Kopien bekommen eigene Kennungen und Gruppen
    #[test]
    fn single_node_and_put() {
        let run = |kind: &str, inputs: Value, shapes_in: Value, params: Value| node(&json!({ "kind": kind, "nodeId": "n1", "inputs": inputs, "shapesIn": shapes_in, "params": params, "layers": [] })).unwrap();
        let r = run("rect", json!({}), json!([]), json!({ "w": 10, "h": 5, "r": 0 }));
        assert_eq!(r["warn"], Value::Null);
        let mut a = r["out"]["shapes"][0].clone();
        a["groupId"] = json!("g");
        let mut b = a.clone();
        b["id"] = json!("b");
        let m = run("merge", json!({ "a": [a, b], "b": [a], "c": [] }), json!(["a", "b", "c"]), json!({}));
        let l = m["out"]["shapes"].as_array().unwrap();
        assert_eq!(l.len(), 3);
        assert!(l[0]["groupId"] == l[1]["groupId"] && l[0]["groupId"] != l[2]["groupId"] && l[0]["id"] != l[1]["id"]);
        let g = run("gear", json!({}), json!([]), json!({ "teeth": 8, "module": 1.5, "bore": 4 }));
        assert_eq!(g["warn"]["key"], "gear.warnUndercut");
        assert_eq!(g["warn"]["vars"]["x"], "0.53");
        assert_eq!(run("merge", json!({ "a": 3, "b": [], "c": [] }), json!(["a", "b", "c"]), json!({}))["error"], "shapes input is not a list");
        let c = run("array", json!({ "shapes": m["out"]["shapes"] }), json!(["shapes"]), json!({ "cols": 2, "rows": 1, "gapX": 1, "gapY": 0 }));
        assert_eq!(c["copies"], json!({ "path": false, "steps": [{ "by": [0.0, 0.0], "turn": null }, { "by": [22.0, 0.0], "turn": null }] }));
        assert_eq!(run("polar", json!({ "shapes": [] }), json!(["shapes"]), json!({}))["copies"]["steps"], json!([]));
        assert_eq!(run("math", json!({}), json!([]), json!({ "a": 1e308, "op": "mul", "b": 1e10 }))["out"]["value"], "Infinity");
        let p = put(&json!({ "out": m["out"], "nodeId": "o", "ids": ["i1", "i2", "i3", "i4", "i5"] })).unwrap();
        assert_eq!(p["shapes"][2]["groupId"], "grp-i5");
        assert_eq!(p["beds"], json!([0, 0, 0]));
        assert!(put(&json!({ "out": { "shapes": 3 }, "nodeId": "o", "ids": [] })).is_err());
    }

    #[test]
    fn to_int32_like_javascript() {
        for (x, want) in [(0.0, 0), (2.9, 2), (-2.9, -2), (4_294_967_297.0, 1), (2_147_483_648.0, -2_147_483_648), (f64::NAN, 0), (f64::INFINITY, 0)] {
            assert_eq!(to_int32(x), want, "{x}");
        }
    }
}
