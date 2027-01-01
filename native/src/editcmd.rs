//! BEARBEITEN-BEFEHLE des Probestücks wie in der App: Formen vereinen/abziehen/schneiden, an einer Linie teilen,
//! verbinden + anritzen, Linien verbinden und auflösen, vereinfachen, doppelte Linien, Richtung und Startpunkt,
//! verteilen, Ähnliches auswählen, Versatz, Ecken abrunden, Dogbones, Materialstärke, Anordnen, auf einer Linie
//! verteilen, Scheren, Skalieren, Strecken, Muster, Perforieren, Teile trennen, mittig fixieren.
//! Abläufe wie in src-ui/edcmd.rs, src-ui/edtools.rs und src-ui/cmdlhost.rs; gerechnet wird mit denselben Rust-Teilen
//! wie in der App (shapeops, pathops, polyoffset, offsetopen, layoutops, editops, editmath, trim, shapes).
//! Jede Funktion ändert Formen + Auswahl des aktiven Betts und gibt die Meldungen fürs Protokoll zurück; der Aufrufer
//! (editwin.rs) macht daraus genau einen Rückgängig-Schritt (Editor::change).
use crate::edgerows::Outline;
use crate::edit::{self, new_id};
use crate::project::{Project, MM_TO_PX};
use crate::shapes::{self, Pt};
use crate::{editmath, editops, jsmath, layoutops, offsetopen, pathops, polyoffset, shapeops, trim};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

pub type Sel = BTreeSet<usize>;

/// eine Zeile fürs Protokoll: Text-Schlüssel und Platzhalter
#[derive(Debug, Clone, PartialEq)]
pub struct Msg {
    pub key: String,
    pub vars: Vec<(&'static str, String)>,
}

impl Msg {
    pub fn new(key: &str) -> Msg {
        Msg { key: key.to_string(), vars: Vec::new() }
    }
    /// Zahlen wie String(n) in JavaScript
    pub(crate) fn nums(key: &str, vars: &[(&'static str, f64)]) -> Msg {
        Msg { key: key.to_string(), vars: vars.iter().map(|(k, v)| (*k, jsmath::js_num(*v))).collect() }
    }
    pub(crate) fn var(mut self, k: &'static str, v: String) -> Msg {
        self.vars.push((k, v));
        self
    }
}

fn one(key: &str) -> Vec<Msg> {
    vec![Msg::new(key)]
}

/// Was die Befehle über die Maschine wissen müssen
pub struct Ctx {
    /// "laser", "plasma" oder "mill" (machineKind der App)
    pub machine: &'static str,
    pub layers: Vec<Value>,
    pub cuts: Vec<Value>,
}

impl Ctx {
    pub fn of(p: &Project) -> Ctx {
        let list = |k: &str| p.data.get(k).and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let machine = match p.bed_mode(p.active) {
            "laser" => "laser",
            "plasma" => "plasma",
            _ => "mill",
        };
        Ctx { machine, layers: list("laserLayers"), cuts: list("plasmaCuts") }
    }
}

// ------------------------------------------------------------------ kleine Helfer

fn mm() -> f64 {
    MM_TO_PX
}
pub(crate) fn ty(s: &Value) -> &str {
    s.get("type").and_then(|t| t.as_str()).unwrap_or("")
}
fn truthy(v: Option<&Value>) -> bool {
    shapes::truthy(v)
}
fn str_of<'a>(s: &'a Value, k: &str) -> Option<&'a str> {
    s.get(k).and_then(|v| v.as_str()).filter(|v| !v.is_empty())
}
/// ausgewählte Formen in der Reihenfolge der Zeichnung
pub(crate) fn picked(shapes: &[Value], sel: &Sel) -> Vec<Value> {
    sel.iter().filter_map(|&i| shapes.get(i).cloned()).collect()
}
pub(crate) fn select_ids(shapes: &[Value], sel: &mut Sel, ids: &[Value]) {
    let ids = id_set(ids);
    *sel = shapes.iter().enumerate().filter(|(_, s)| ids.contains(&s["id"])).map(|(i, _)| i).collect();
}
/// Kennungen zum schnellen Nachschlagen (eine Liste würde bei vielen Formen für jede einzelne ganz durchsucht)
pub(crate) fn id_set(ids: &[Value]) -> HashSet<&Value> {
    ids.iter().collect()
}
/// Kennung -> Stelle in der Zeichnung (die erste, falls es sie doppelt gibt)
pub(crate) fn places(shapes: &[Value]) -> HashMap<Value, usize> {
    shapes.iter().enumerate().rev().map(|(i, s)| (s["id"].clone(), i)).collect()
}
/// Formen mit diesen Kennungen wegnehmen
pub(crate) fn drop_ids(shapes: &mut Vec<Value>, gone: &[Value]) {
    let gone = id_set(gone);
    shapes.retain(|s| !gone.contains(&s["id"]));
}
fn ids_of(list: &[Value]) -> Vec<Value> {
    list.iter().map(|s| s["id"].clone()).collect()
}
pub(crate) fn first_path(s: &Value) -> Option<shapes::Path> {
    shapes::shape_to_paths(s).into_iter().next()
}
pub(crate) fn tpts(pts: &[Pt]) -> Vec<trim::Pt> {
    pts.iter().map(|q| trim::Pt { x: q.x, y: q.y }).collect()
}
pub(crate) fn pts_value(pts: &[Pt]) -> Value {
    Value::Array(pts.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect())
}
fn xy(v: &Value) -> Pt {
    Pt { x: shapes::num(v, "x"), y: shapes::num(v, "y") }
}
fn bounds_center(b: &shapes::Bounds) -> (f64, f64) {
    ((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0)
}
/// Teil-Schlüssel wie unit_key in der App: Gruppe, sonst Kennung
fn unit_key(s: &Value) -> Value {
    if truthy(s.get("groupId")) {
        s["groupId"].clone()
    } else {
        s["id"].clone()
    }
}
/// Teile (Gruppen als ein Teil) in der Reihenfolge ihres ersten Auftretens
fn units_of(shapes: &[Value], idx: impl IntoIterator<Item = usize>) -> Vec<Vec<usize>> {
    let mut at: HashMap<Value, usize> = HashMap::new();
    let mut out: Vec<Vec<usize>> = Vec::new();
    for i in idx {
        let u = *at.entry(unit_key(&shapes[i])).or_insert(out.len());
        if u == out.len() {
            out.push(Vec::new());
        }
        out[u].push(i);
    }
    out
}
fn bounds_of(shapes: &[Value], idx: &[usize]) -> Option<shapes::Bounds> {
    let list: Vec<Value> = idx.iter().map(|&i| shapes[i].clone()).collect();
    shapes::group_bounds(&list)
}

/// createPolyline der App mit Zusatzfeldern (…extra hinten dran, vorhandene Felder an ihrer Stelle)
pub(crate) fn create_polyline(seed: &mut u64, pts: &[Pt], closed: bool, mode: &str, extra: Map<String, Value>) -> Value {
    let mut s = edit::polyline(seed, pts, closed, mode);
    if let Some(o) = s.as_object_mut() {
        o.extend(extra);
    }
    s
}
/// createArc der App
fn create_arc(seed: &mut u64, a: Pt, b: Pt, m: Pt) -> Value {
    json!({ "id": new_id(seed), "type": "arc", "x": a.x, "y": a.y, "w": b.x - a.x, "h": b.y - a.y, "midX": m.x, "midY": m.y,
        "rotation": 0, "millingMode": "on-line", "millingDepth": -2.0 })
}

/// Neue Formen aus der Zusammenfassung von shapeops (buildAdds in shapeOpsRust.ts): Gruppen wie dort
pub fn build_adds(list: &[Value], seed: &mut u64) -> Vec<Value> {
    let mut gid: Option<String> = None;
    list.iter()
        .map(|a| {
            let mode = a["mode"].as_str().unwrap_or("outside");
            if !truthy(a.get("grouped")) {
                gid = None;
            } else if gid.is_none() || mode == "outside" {
                gid = Some(format!("grp-{}", &new_id(seed)[..8]));
            }
            let mut extra = a.get("keep").and_then(|k| k.as_object()).cloned().unwrap_or_default();
            if truthy(a.get("isScore")) {
                extra.insert("isScore".into(), true.into());
            }
            if let Some(g) = &gid {
                extra.insert("groupId".into(), g.clone().into());
            }
            let pts: Vec<Pt> = a["pts"]
                .as_array()
                .map(|l| l.iter().map(|q| Pt { x: q[0].as_f64().unwrap_or(f64::NAN), y: q[1].as_f64().unwrap_or(f64::NAN) }).collect())
                .unwrap_or_default();
            create_polyline(seed, &pts, truthy(a.get("closed")), mode, extra)
        })
        .collect()
}

/// apply_op der App: Fehler melden, sonst entfernte Formen raus, neue hinten an und ausgewählt
fn apply_summary(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, sum: &Value, done: &str) -> Result<Msg, Msg> {
    if let Some(e) = str_of(sum, "error") {
        return Err(Msg::new(e));
    }
    let remove: Vec<Value> = sum["remove"].as_array().cloned().unwrap_or_default();
    let add = build_adds(sum["add"].as_array().map(|v| v.as_slice()).unwrap_or(&[]), seed);
    drop_ids(shapes, &remove);
    let start = shapes.len();
    let m = add.len();
    shapes.extend(add);
    *sel = (start..shapes.len()).collect();
    Ok(Msg::nums(done, &[("n", remove.len() as f64), ("m", m as f64)]))
}

// ------------------------------------------------------------------ Formen kombinieren

/// Vereinen / Abziehen / Schnittmenge (op: union, subtract, intersect)
pub fn combine(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, op: &str) -> Vec<Msg> {
    let list = picked(shapes, sel);
    if list.len() < 2 {
        return one("ops.needTwo");
    }
    let done = match op {
        "union" => "ops.unionDone",
        "intersect" => "ops.intersectDone",
        _ => "ops.subtractDone",
    };
    match shapeops::combine(op, &list) {
        Ok(sum) => vec![apply_summary(shapes, sel, seed, &sum, done).unwrap_or_else(|e| e)],
        Err(_) => one("ops.empty"),
    }
}

/// An einer Linie zerschneiden
pub fn split_by_line(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64) -> Vec<Msg> {
    let list = picked(shapes, sel);
    if list.is_empty() {
        return one("ops.needCutLine");
    }
    match shapeops::split_by_lines(&list) {
        Ok(sum) => vec![apply_summary(shapes, sel, seed, &sum, "ops.splitDone").unwrap_or_else(|e| e)],
        Err(_) => one("ops.empty"),
    }
}

/// Ritzlinien: schwächste Linien-Ebene (Laser), 0,3 mm tief (Fräse) – mark_extra der App
pub fn mark_extra(ctx: &Ctx) -> Value {
    let mut best: Option<(&Value, f64)> = None;
    for l in ctx.layers.iter().filter(|l| l["mode"] == "line") {
        let p = l["power"].as_f64().unwrap_or(f64::NAN);
        // Array.sort stabil: bei gleicher Leistung bleibt die frühere vorn
        if best.is_none_or(|(_, b)| p < b) {
            best = Some((l, p));
        }
    }
    let mut o = Map::new();
    if let Some((l, _)) = best {
        if truthy(l.get("id")) {
            o.insert("laserLayerId".into(), l["id"].clone());
        }
    }
    o.insert("millingDepth".into(), json!(-0.3));
    Value::Object(o)
}

/// Verbinden und Anritzen
pub fn weld_score(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, ctx: &Ctx) -> Vec<Msg> {
    let list = picked(shapes, sel);
    if list.len() < 2 {
        return one("ops.needTwo");
    }
    match shapeops::weld_and_score(&list, &mark_extra(ctx)) {
        Ok(sum) => match apply_summary(shapes, sel, seed, &sum, "weld.done") {
            Ok(m) => vec![m, Msg::nums("weld.scores", &[("n", sum["scores"].as_f64().unwrap_or(0.0))])],
            Err(e) => vec![e],
        },
        Err(_) => one("ops.empty"),
    }
}

// ------------------------------------------------------------------ Linien verbinden / auflösen

/// offene Linien für Verbinden und Versatz: offene Polylinien, Linien, Bögen (keine Texte)
pub fn is_open_line(s: &Value) -> bool {
    let k = ty(s);
    !truthy(s.get("textData"))
        && ((k == "polyline" && !truthy(s.get("closed")) && s["points"].as_array().is_some_and(|a| a.len() >= 2)) || k == "line" || k == "arc")
}

/// as_polyline der App: Kopie von `like` als Linienzug mit neuen Punkten
pub(crate) fn as_polyline(like: &Value, pts: &[Pt], closed: bool, seed: &mut u64) -> Value {
    let mut c = like.clone();
    if let Some(o) = c.as_object_mut() {
        o.insert("id".into(), new_id(seed).into());
        o.insert("type".into(), "polyline".into());
        o.insert("points".into(), pts_value(pts));
        o.insert("closed".into(), closed.into());
        for k in ["midX", "midY", "bez", "tabPts", "gcons", "feat3d", "textData", "radius", "warp"] {
            o.shift_remove(k);
        }
        if o.get("tabMode").and_then(|v| v.as_str()) == Some("manual") {
            o.insert("tabMode".into(), "auto".into());
        }
        let m = o.get("millingMode").and_then(|v| v.as_str()).unwrap_or("");
        if !closed && matches!(m, "outside" | "inside" | "pocket") {
            o.insert("millingMode".into(), "on-line".into());
        }
    }
    shapes::update_polyline_bounds(&mut c);
    c
}

/// Verbinden: offene Linien der Auswahl, deren Enden sich treffen, werden ein Linienzug (an der Stelle der ersten)
pub fn join_lines(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64) -> Vec<Msg> {
    let list: Vec<Value> = picked(shapes, sel).into_iter().filter(is_open_line).collect();
    if list.len() < 2 {
        return one("join.select");
    }
    let items: Vec<Vec<trim::Pt>> = list.iter().map(|s| first_path(s).map(|p| tpts(&p.pts)).unwrap_or_default()).collect();
    let chains = pathops::join_open(&items, 0.05 * mm());
    let mut made: Vec<Value> = Vec::new();
    let (mut joined, mut closed_n) = (0usize, 0usize);
    for c in chains {
        let from: Vec<usize> = c["from"].as_array().map(|a| a.iter().filter_map(|v| v.as_u64()).map(|v| v as usize).collect()).unwrap_or_default();
        if from.len() < 2 {
            continue;
        }
        let first = &list[from[0]];
        let closed = c["closed"].as_bool().unwrap_or(false);
        let pts: Vec<Pt> = c["pts"].as_array().map(|a| a.iter().map(xy).collect()).unwrap_or_default();
        let mut nw = as_polyline(first, &pts, closed, seed);
        if closed && first["millingMode"] == "on-line" {
            nw["millingMode"] = "on-line".into();
        }
        let gone: Vec<Value> = from.iter().map(|&i| list[i]["id"].clone()).collect();
        let pos = shapes.iter().position(|s| s["id"] == first["id"]).map(|p| p as i64).unwrap_or(-1);
        shapes.retain(|s| !gone.contains(&s["id"]));
        // splice(Math.min(at, length), 0, neu): at = -1 heißt vor dem letzten Eintrag
        let l = shapes.len() as i64;
        let k = pos.min(l);
        let at = if k < 0 { (l + k).max(0) } else { k } as usize;
        closed_n += closed as usize;
        joined += from.len();
        made.push(nw["id"].clone());
        shapes.insert(at, nw);
    }
    if made.is_empty() {
        return one("join.none");
    }
    select_ids(shapes, sel, &made);
    vec![Msg::nums("join.done", &[("n", joined as f64), ("m", made.len() as f64), ("c", closed_n as f64)])]
}

/// Auflösen: Linienzüge/Rechtecke der Auswahl in einzelne Strecken; ausgewählte Gruppen werden aufgelöst
pub fn explode(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64) -> Vec<Msg> {
    if sel.is_empty() {
        return one("explode.select");
    }
    let (mut ungrouped, mut skipped) = (0usize, 0usize);
    // Stelle in der Zeichnung -> ihre Strecken
    let mut cut: HashMap<usize, Vec<[trim::Pt; 2]>> = HashMap::new();
    for &i in sel.iter() {
        let s = &mut shapes[i];
        if truthy(s.get("groupId")) {
            if let Some(o) = s.as_object_mut() {
                o.shift_remove("groupId");
            }
            ungrouped += 1;
        }
        if ty(s) != "polyline" && ty(s) != "rect" {
            continue;
        }
        let np = s["points"].as_array().map(|a| a.len()).unwrap_or(0);
        if truthy(s.get("textData")) || np > 2000 {
            skipped += 1;
            continue;
        }
        let Some(p) = first_path(s).filter(|p| p.pts.len() >= 3) else { continue };
        let segs = pathops::explode_path(&tpts(&p.pts), p.closed);
        if segs.len() >= 2 {
            cut.insert(i, segs);
        }
    }
    // in einem Durchgang: jede zerlegte Form wird an ihrer Stelle durch die Strecken ersetzt
    let mut made: Vec<Value> = Vec::new();
    if !cut.is_empty() {
        for (i, mut s) in std::mem::take(shapes).into_iter().enumerate() {
            let Some(segs) = cut.get(&i) else {
                shapes.push(s);
                continue;
            };
            // die alten Punkte braucht keine der Strecken (sonst würden sie für jede kopiert)
            if s.get("points").is_some() {
                s["points"] = Value::Null;
            }
            for [a, b] in segs {
                let part = as_polyline(&s, &[Pt { x: a.x, y: a.y }, Pt { x: b.x, y: b.y }], false, seed);
                made.push(part["id"].clone());
                shapes.push(part);
            }
        }
    }
    if made.is_empty() && ungrouped == 0 {
        return one(if skipped > 0 { "explode.tooMany" } else { "explode.none" });
    }
    if !made.is_empty() {
        select_ids(shapes, sel, &made);
    }
    vec![Msg::nums("explode.done", &[("n", made.len() as f64), ("g", ungrouped as f64)])]
}

// ------------------------------------------------------------------ Vereinfachen, doppelte Linien

/// Linienzüge mit mehr als 2 Punkten aus der Auswahl
pub fn simplify_list(shapes: &[Value], sel: &Sel) -> Vec<usize> {
    sel.iter().copied().filter(|&i| ty(&shapes[i]) == "polyline" && shapes[i]["points"].as_array().is_some_and(|a| a.len() > 2)).collect()
}
fn simplified(s: &Value, tol_mm: f64) -> Vec<trim::Pt> {
    let pts: Vec<trim::Pt> = s["points"].as_array().map(|a| a.iter().map(|q| trim::Pt { x: shapes::num(q, "x"), y: shapes::num(q, "y") }).collect()).unwrap_or_default();
    pathops::simplify_path(&pts, truthy(s.get("closed")), tol_mm.max(0.001) * mm())
}
/// Punkte vorher und nachher (für das Fenster)
pub fn simplify_count(shapes: &[Value], sel: &Sel, tol_mm: f64) -> (usize, usize) {
    let list = simplify_list(shapes, sel);
    let before = list.iter().map(|&i| shapes[i]["points"].as_array().map(|a| a.len()).unwrap_or(0)).sum();
    let after = list.iter().map(|&i| simplified(&shapes[i], tol_mm).len()).sum();
    (before, after)
}
pub fn simplify(shapes: &mut [Value], sel: &mut Sel, tol_mm: f64) -> Vec<Msg> {
    let list = simplify_list(shapes, sel);
    if list.is_empty() {
        return one("simplify.select");
    }
    let (mut before, mut after) = (0, 0);
    for i in list {
        let res = simplified(&shapes[i], tol_mm);
        let n = shapes[i]["points"].as_array().map(|a| a.len()).unwrap_or(0);
        before += n;
        after += res.len();
        if res.len() == n {
            continue;
        }
        let s = &mut shapes[i];
        s["points"] = Value::Array(res.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect());
        if let Some(o) = s.as_object_mut() {
            o.shift_remove("bez"); // die Griffe passen nicht mehr zu den neuen Punkten
        }
        shapes::update_polyline_bounds(s);
    }
    vec![Msg::nums("simplify.done", &[("before", before as f64), ("after", after as f64)])]
}

/// Trim-Toleranz (0,01 mm) wie TRIM_EPS in trim.ts
const TRIM_EPS: f64 = 0.02;
/// Felder, die Teilstücke von der Ausgangsform übernehmen (KEEP in trim.ts)
const KEEP: [&str; 6] = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source", "groupId"];

/// piecesFromSpans (src/editor/trim.ts): eine Form → Teilstücke als neue Formen. Bogen und Kreis geben echte Bögen
pub fn pieces_from_spans(shape: &Value, path: &trim::Path, spans: &[trim::Span], seed: &mut u64) -> Vec<Value> {
    let len = trim::path_length(path);
    let extra: Map<String, Value> = KEEP.iter().filter_map(|k| shape.get(*k).map(|v| (k.to_string(), v.clone()))).collect();
    let k = ty(shape);
    let was_open = k == "line" || k == "arc" || (k == "polyline" && !truthy(shape.get("closed")));
    let mode = if was_open { str_of(shape, "millingMode").unwrap_or("on-line") } else { "on-line" }.to_string();
    let with_props = |mut s: Value| {
        if let Some(o) = s.as_object_mut() {
            o.extend(extra.clone());
            o.insert("millingMode".into(), mode.clone().into());
        }
        s
    };
    let g = if k == "arc" { shapes::arc_geometry(shape) } else { None };
    let mut out = Vec::new();
    for sp in spans {
        if sp.to - sp.from <= TRIM_EPS {
            continue;
        }
        if let Some(g) = g {
            let at = |f: f64| {
                let a = g.start + g.sweep * f;
                Pt { x: g.cx + g.r * jsmath::cos(a), y: g.cy + g.r * jsmath::sin(a) }
            };
            let (a, b, m) = (at(sp.from / len), at(sp.to / len), at((sp.from + sp.to) / 2.0 / len));
            out.push(with_props(create_arc(seed, a, b, m)));
        } else if k == "circle" {
            // die Kreis-Kontur beginnt bei 0° und läuft gegen den Uhrzeigersinn
            let r = shapes::num(shape, "w").abs();
            let (cx, cy) = (shapes::num(shape, "x"), shapes::num(shape, "y"));
            let at = |st: f64| {
                let a = (st / len) * 2.0 * std::f64::consts::PI;
                Pt { x: cx + r * jsmath::cos(a), y: cy + r * jsmath::sin(a) }
            };
            let (a, b, m) = (at(sp.from), at(sp.to), at((sp.from + sp.to) / 2.0));
            out.push(with_props(create_arc(seed, a, b, m)));
        } else {
            let pts: Vec<Pt> = trim::slice_path(path, *sp).iter().map(|q| Pt { x: q.x, y: q.y }).collect();
            if pts.len() >= 2 {
                out.push(with_props(create_polyline(seed, &pts, false, &mode, Map::new())));
            }
        }
    }
    out
}

/// Formen für „doppelte Linien“: Auswahl, sonst das ganze Bett; ohne Bilder und mit Kontur
pub fn dedupe_scope(shapes: &[Value], sel: &Sel) -> Vec<usize> {
    let from: Vec<usize> = if sel.is_empty() { crate::drawlayers::open(shapes) } else { sel.iter().copied().collect() };
    from.into_iter().filter(|&i| ty(&shapes[i]) != "image" && first_path(&shapes[i]).is_some_and(|p| p.pts.len() >= 2)).collect()
}
struct Dupes {
    list: Vec<usize>,
    paths: Vec<trim::Path>,
    whole: Vec<usize>,
    trims: Vec<(usize, Vec<trim::Span>)>,
}
fn find_dupes(shapes: &[Value], sel: &Sel, tol_mm: f64) -> Dupes {
    let list = dedupe_scope(shapes, sel);
    let paths: Vec<trim::Path> = list
        .iter()
        .map(|&i| {
            let (pts, closed) = first_path(&shapes[i]).map(|p| (tpts(&p.pts), p.closed)).unwrap_or_default();
            trim::normalize_path(&trim::Path { pts, closed }, TRIM_EPS)
        })
        .collect();
    let r = pathops::find_duplicates(&paths, tol_mm.max(0.001) * mm());
    let whole: Vec<usize> = r["removeWhole"].as_array().map(|a| a.iter().filter_map(|v| v.as_u64()).map(|v| v as usize).collect()).unwrap_or_default();
    let trims = r["trims"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|t| Some((t["ref"].as_u64()? as usize, serde_json::from_value::<Vec<trim::Span>>(t["keep"].clone()).ok()?)))
                .collect()
        })
        .unwrap_or_default();
    Dupes { list, paths, whole, trims }
}
/// (ganz entfernt, gekürzt) – oder die Meldung, warum nicht
pub fn dedupe_count(shapes: &[Value], sel: &Sel, tol_mm: f64) -> Result<(usize, usize), Msg> {
    if dedupe_scope(shapes, sel).len() < 2 {
        return Err(Msg::new("dedupe.needTwo"));
    }
    let d = find_dupes(shapes, sel, tol_mm);
    Ok((d.whole.len(), d.trims.len()))
}
pub fn dedupe(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, tol_mm: f64) -> Vec<Msg> {
    if dedupe_scope(shapes, sel).len() < 2 {
        return one("dedupe.needTwo");
    }
    let d = find_dupes(shapes, sel, tol_mm);
    if d.whole.is_empty() && d.trims.is_empty() {
        return one("dedupe.none");
    }
    let gone: Vec<Value> = d.whole.iter().map(|&k| shapes[d.list[k]]["id"].clone()).collect();
    let mut swap: Vec<(Value, Vec<Value>)> = Vec::new();
    for (r, keep) in &d.trims {
        let s = &shapes[d.list[*r]];
        swap.push((s["id"].clone(), pieces_from_spans(s, &d.paths[*r], keep, seed)));
    }
    let was: Vec<Value> = picked(shapes, sel).iter().map(|s| s["id"].clone()).collect();
    let old = std::mem::take(shapes);
    let gone = id_set(&gone);
    let swap: HashMap<Value, Vec<Value>> = swap.into_iter().rev().collect();
    for s in old {
        if gone.contains(&s["id"]) {
            continue;
        }
        match swap.get(&s["id"]) {
            Some(l) => shapes.extend(l.iter().cloned()),
            None => shapes.push(s),
        }
    }
    select_ids(shapes, sel, &was);
    vec![Msg::nums("dedupe.done", &[("n", d.whole.len() as f64), ("m", d.trims.len() as f64)])]
}

// ------------------------------------------------------------------ Richtung und Startpunkt (wie src-ui/cutset.rs)

/// Hat die Form eine Kontur (kein Bild, erste Kontur mit mindestens 2 Punkten)?
pub fn has_contour(s: &Value) -> bool {
    ty(s) != "image" && first_path(s).is_some_and(|p| p.pts.len() >= 2)
}
pub fn cut_list(shapes: &[Value], sel: &Sel) -> Vec<usize> {
    sel.iter().copied().filter(|&i| has_contour(&shapes[i])).collect()
}
/// cutDir, nur gültige Werte
pub fn cut_dir_of(s: &Value) -> Option<String> {
    str_of(s, "cutDir").filter(|d| matches!(*d, "cw" | "ccw" | "forward" | "reverse")).map(String::from)
}
/// cutStart, nur gültige Werte
pub fn cut_start_of(s: &Value) -> Option<f64> {
    s.get("cutStart").and_then(|v| v.as_f64()).filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
}
pub fn first_closed(s: &Value) -> bool {
    first_path(s).is_some_and(|p| p.closed)
}
/// Fläche wie area() in cutset.rs (Schnürsenkel, gegen den Uhrzeigersinn positiv)
fn area(pts: &[Pt]) -> f64 {
    let n = pts.len();
    let mut a = 0.0;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        a += pts[j].x * pts[i].y - pts[i].x * pts[j].y;
        j = i;
    }
    a / 2.0
}
/// effective_direction (src-ui/cutset.rs, dort an js_sys gebunden): (geschlossen, gegen den Uhrzeigersinn, vorwärts)
pub fn effective_direction(s: &Value, machine: &str) -> (bool, bool, bool) {
    let path = first_path(s);
    let closed = path.as_ref().is_some_and(|q| q.closed);
    let dir = cut_dir_of(s);
    let dir = dir.as_deref();
    if !closed {
        return (false, false, dir != Some("reverse"));
    }
    if dir == Some("cw") || dir == Some("ccw") {
        return (true, dir == Some("ccw"), true);
    }
    let drawn = path.map(|q| area(&q.pts) > 0.0).unwrap_or(true);
    let mode = str_of(s, "millingMode").unwrap_or("outside");
    let side = mode == "outside" || mode == "inside";
    let mut ccw = drawn;
    if machine == "plasma" && side {
        ccw = mode == "inside";
    }
    // auf der Linie mit Gleich-/Gegenlauf: wie außen (millgcode.rs, Issue #35)
    if machine == "mill" && mode == "on-line" {
        if let Some(md @ ("climb" | "conventional")) = s.get("millDir").and_then(|v| v.as_str()) {
            ccw = md == "conventional";
        }
    }
    if machine == "mill" && side {
        ccw = match s.get("millDir").and_then(|v| v.as_str()) {
            Some(md @ ("climb" | "conventional")) => (mode == "inside") == (md == "climb"),
            _ if ty(s) == "circle" => false, // Vollkreis ohne Vorgabe: immer G2
            _ => mode == "outside",
        };
    }
    (true, ccw, true)
}
/// Richtung umkehren
pub fn reverse_dir(shapes: &mut [Value], sel: &mut Sel, ctx: &Ctx) -> Vec<Msg> {
    let list = cut_list(shapes, sel);
    if list.is_empty() {
        return one("cut.select");
    }
    for &i in &list {
        let (closed, ccw, forward) = effective_direction(&shapes[i], ctx.machine);
        let d = if closed {
            if ccw { "cw" } else { "ccw" }
        } else if forward {
            "reverse"
        } else {
            "forward"
        };
        shapes[i]["cutDir"] = d.into();
    }
    vec![Msg::nums("cut.reversed", &[("n", list.len() as f64)])]
}
/// Anteil 0..1 des nächsten Konturpunkts (fraction_at in cutset.rs)
pub fn fraction_at(pts: &[Pt], closed: bool, at: Pt) -> f64 {
    let mut list = pts.to_vec();
    if closed && !pts.is_empty() {
        list.push(pts[0]);
    }
    let (mut total, mut run, mut best, mut best_s) = (0.0, 0.0, f64::INFINITY, 0.0);
    for i in 1..list.len() {
        let (a, b) = (list[i - 1], list[i]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l = dx.hypot(dy);
        let u = if l > 0.0 {
            let v = ((at.x - a.x) * dx + (at.y - a.y) * dy) / (l * l);
            if v.is_nan() { v } else { v.clamp(0.0, 1.0) }
        } else {
            0.0
        };
        let d = (a.x + dx * u - at.x).hypot(a.y + dy * u - at.y);
        if d < best {
            best = d;
            best_s = run + u * l;
        }
        run += l;
        total += l;
    }
    if total > 0.0 { best_s / total } else { 0.0 }
}
/// Punkt beim Anteil f (0..1) entlang der ersten Kontur (point_at_fraction in cutset.rs) – für die Startpunkt-Marke
pub fn start_point(s: &Value, f: f64) -> Option<Pt> {
    let p = first_path(s)?;
    let mut list = p.pts.clone();
    if p.closed && !list.is_empty() {
        list.push(list[0]);
    }
    let seg = |w: &[Pt]| (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
    let total: f64 = list.windows(2).map(seg).sum();
    let mut left = f.clamp(0.0, 1.0) * total;
    for w in list.windows(2) {
        let l = seg(w);
        if left <= l && l > 0.0 {
            let u = left / l;
            return Some(Pt { x: w[0].x + (w[1].x - w[0].x) * u, y: w[0].y + (w[1].y - w[0].y) * u });
        }
        left -= l;
    }
    list.last().copied()
}
/// Klick im Startpunkt-Fenster: nächste Kontur der Liste; geschlossen → Startpunkt, offen → Richtung zum näheren Ende
pub enum CutPick {
    Start(f64),
    Dir(&'static str),
}
pub fn cut_click(shapes: &[Value], list: &[usize], at: Pt, max_dist: f64) -> Option<(usize, CutPick)> {
    let mut best: Option<(usize, f64)> = None;
    for &i in list {
        let d = shapes::distance_to_shape(at.x, at.y, &shapes[i]);
        if best.is_none_or(|(_, b)| d < b) {
            best = Some((i, d));
        }
    }
    let (i, d) = best?;
    if d > max_dist {
        return None;
    }
    let p = first_path(&shapes[i])?;
    if p.closed {
        return Some((i, CutPick::Start(fraction_at(&p.pts, true, at))));
    }
    let (a, b) = (p.pts[0], p.pts[p.pts.len() - 1]);
    let (da, db) = ((a.x - at.x).hypot(a.y - at.y), (b.x - at.x).hypot(b.y - at.y));
    Some((i, CutPick::Dir(if da <= db { "forward" } else { "reverse" })))
}
/// OK im Startpunkt-Fenster: je Form (Kennung, Richtung, Startpunkt) – leer = Feld weg
pub fn apply_cut(shapes: &mut [Value], set: &[(Value, Option<String>, Option<f64>)]) -> Vec<Msg> {
    let at = places(shapes);
    for (id, dir, start) in set {
        let Some(o) = at.get(id).and_then(|&i| shapes[i].as_object_mut()) else { continue };
        match dir.as_deref().filter(|d| !d.is_empty()) {
            Some(d) => {
                o.insert("cutDir".into(), d.into());
            }
            None => {
                o.shift_remove("cutDir");
            }
        }
        match start {
            Some(f) => {
                o.insert("cutStart".into(), json!(f));
            }
            None => {
                o.shift_remove("cutStart");
            }
        }
    }
    vec![Msg::nums("cut.done", &[("n", set.len() as f64)])]
}

// ------------------------------------------------------------------ Verteilen, Ähnliches auswählen

/// Gleichmäßig verteilen (x_axis: waagerecht) – Gruppen zählen als ein Teil
pub fn distribute(shapes: &mut [Value], sel: &mut Sel, x_axis: bool) -> Vec<Msg> {
    let units: Vec<(Vec<usize>, shapes::Bounds)> =
        units_of(shapes, sel.iter().copied()).into_iter().filter_map(|u| bounds_of(shapes, &u).map(|b| (u, b))).collect();
    let items: Vec<Value> = units
        .iter()
        .map(|(_, b)| if x_axis { json!({ "min": b.min_x, "max": b.max_x }) } else { json!({ "min": b.min_y, "max": b.max_y }) })
        .collect();
    let r = serde_json::from_value::<editmath::Job>(json!({ "op": "distribute", "items": items })).map(|j| editmath::run(&j)).unwrap_or(Value::Null);
    let Some(deltas) = r["deltas"].as_array() else { return one("dist.needThree") };
    for (k, (u, _)) in units.iter().enumerate() {
        let d = deltas.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        for &i in u {
            let (dx, dy) = if x_axis { (d, 0.0) } else { (0.0, d) };
            shapes::translate_shape(&mut shapes[i], dx, dy);
        }
    }
    let gap = r["gap"].as_f64().unwrap_or(0.0);
    let key = if gap < 0.0 { "dist.overlap" } else { "dist.done" };
    vec![Msg::nums(key, &[("n", units.len() as f64)]).var("gap", jsmath::to_fixed(gap / mm(), 2))]
}

/// offene Form (isOpenShape in rules.rs)
pub fn is_open_shape(s: &Value) -> bool {
    let t = ty(s);
    t == "line" || t == "arc" || (t == "polyline" && !truthy(s.get("closed")))
}
pub fn select_open(shapes: &[Value], sel: &mut Sel) -> Vec<Msg> {
    *sel = crate::drawlayers::open(shapes).into_iter().filter(|&i| is_open_shape(&shapes[i])).collect();
    vec![Msg::nums("selsim.open", &[("n", sel.len() as f64)])]
}
/// „Ebene“ je Maschine (layer_key der App): Laser-Ebene, Plasma-Schnitt; an der Fräse Werkzeug|Art|Tiefe
fn layer_key(s: &Value, ctx: &Ctx) -> String {
    let id_in = |list: &[Value], k: &str| -> String {
        // layerForShape / cutForShape: eigene, sonst die erste (aktive kennt das Probestück nicht)
        let own = list.iter().find(|l| truthy(s.get(k)) && l["id"] == s[k]);
        own.or(list.first()).and_then(|l| l.get("id")).map(jobtext_str).unwrap_or_default()
    };
    match ctx.machine {
        "laser" => {
            let id = id_in(&ctx.layers, "laserLayerId");
            // eigene Werte der Form (laserOverride): eigene „Ebene“ wie effectiveLayer der App
            match s.get("laserOverride").filter(|o| o.is_object()) {
                Some(o) => format!("{id}~{o}"),
                None => id,
            }
        }
        "plasma" => id_in(&ctx.cuts, "plasmaCutId"),
        _ => ["toolId", "millingMode", "millingDepth"].iter().map(|k| s.get(*k).filter(|v| !v.is_null()).map(jobtext_str).unwrap_or_default()).collect::<Vec<_>>().join("|"),
    }
}
/// Wert als Text wie String(v) in JavaScript
fn jobtext_str(v: &Value) -> String {
    crate::jobtext::js_string(v)
}
pub fn select_same_layer(shapes: &[Value], sel: &mut Sel, ctx: &Ctx) -> Vec<Msg> {
    if sel.is_empty() {
        return one("selsim.needOne");
    }
    let keys: HashSet<String> = sel.iter().map(|&i| layer_key(&shapes[i], ctx)).collect();
    *sel = crate::drawlayers::open(shapes).into_iter().filter(|&i| keys.contains(&layer_key(&shapes[i], ctx))).collect();
    vec![Msg::nums("selsim.layer", &[("n", sel.len() as f64)])]
}
/// gleich groß auf 0,1 mm, auch um 90° gedreht (SIZE_TOL_MM und same_size in rules.rs)
const SIZE_TOL_MM: f64 = 0.1;
pub fn select_same_size(shapes: &[Value], sel: &mut Sel) -> Vec<Msg> {
    if sel.is_empty() {
        return one("selsim.needOne");
    }
    let sizes: Vec<(Value, f64, f64)> = units_of(shapes, crate::drawlayers::open(shapes))
        .into_iter()
        .filter_map(|u| bounds_of(shapes, &u).map(|b| (unit_key(&shapes[u[0]]), (b.max_x - b.min_x) / mm(), (b.max_y - b.min_y) / mm())))
        .collect();
    let refs: HashSet<Value> = sel.iter().map(|&i| unit_key(&shapes[i])).collect();
    let eq = |x: f64, y: f64| (x - y).abs() <= SIZE_TOL_MM;
    let same = |a: &(Value, f64, f64), b: &(Value, f64, f64)| (eq(a.1, b.1) && eq(a.2, b.2)) || (eq(a.1, b.2) && eq(a.2, b.1));
    let ref_sizes: Vec<&(Value, f64, f64)> = sizes.iter().filter(|u| refs.contains(&u.0)).collect();
    let keys: HashSet<Value> = sizes.iter().filter(|u| ref_sizes.iter().any(|r| same(u, r))).map(|u| u.0.clone()).collect();
    *sel = crate::drawlayers::open(shapes).into_iter().filter(|&i| keys.contains(&unit_key(&shapes[i]))).collect();
    vec![Msg::nums("selsim.size", &[("n", keys.len() as f64)])]
}

// ------------------------------------------------------------------ Versatz

/// Versatz geschlossener Formen: Löcher werden andersherum versetzt (nach außen = Teil größer, Löcher kleiner)
pub fn offset_closed(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, d_mm: f64, dir: &str, delete_original: bool) -> Vec<Msg> {
    let list: Vec<Value> = picked(shapes, sel).into_iter().filter(shapes::is_closed_shape).collect();
    let d = d_mm * mm();
    let paths: Vec<Vec<Pt>> = list.iter().filter_map(first_path).filter(|p| p.closed && p.pts.len() >= 3).map(|p| p.pts).collect();
    let areas: Vec<f64> = paths.iter().map(|p| shapes::path_area(p).abs()).collect();
    let outlines: Vec<Outline> = paths.iter().map(|p| Outline::of(p)).collect();
    let mut created: Vec<Value> = Vec::new();
    let gid = format!("offs-{}", new_id(seed));
    for (i, p) in paths.iter().enumerate() {
        let depth = (0..paths.len()).filter(|&j| j != i && areas[j] > areas[i] && outlines[j].holds(p[0].x, p[0].y)).count();
        let sign = if depth % 2 == 1 { -1.0 } else { 1.0 };
        let dists = match dir {
            "both" => vec![d, -d],
            "in" => vec![-d],
            _ => vec![d],
        };
        let poly: Vec<polyoffset::P> = p.iter().map(|q| [q.x, q.y]).collect();
        for dd in dists {
            for lp in polyoffset::offset_polygon(&poly, dd * sign, 0.02) {
                let mode = if depth % 2 == 1 { "inside" } else { "outside" };
                let pts: Vec<Pt> = lp.iter().map(|q| Pt { x: q[0], y: q[1] }).collect();
                let mut extra = Map::new();
                extra.insert("groupId".into(), gid.clone().into());
                created.push(create_polyline(seed, &pts, true, mode, extra));
            }
        }
    }
    if delete_original {
        drop_ids(shapes, &ids_of(&list));
    }
    let start = shapes.len();
    let n = created.len();
    shapes.extend(created);
    *sel = (start..shapes.len()).collect();
    if n == 0 { one("offset.none") } else { vec![Msg::nums("offset.created", &[("n", n as f64)])] }
}

/// Versatz offener Linien. at = Punkt für die Seite (geklickt), None = beide Seiten. keep_sel: Auswahl bleibt dazu
pub fn offset_open(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, ids: &[Value], d_mm: f64, at: Option<Pt>, delete_original: bool, keep_sel: bool) -> Vec<Msg> {
    let want = id_set(ids);
    let open: Vec<Value> = shapes.iter().filter(|s| want.contains(&s["id"])).cloned().collect();
    let d = d_mm * mm();
    let gid = format!("offs-{}", new_id(seed));
    let mut created: Vec<Value> = Vec::new();
    for s in &open {
        let Some(p) = first_path(s).filter(|p| p.pts.len() >= 2) else { continue };
        let pts: Vec<offsetopen::P> = p.pts.iter().map(|q| offsetopen::P { x: q.x, y: q.y }).collect();
        let sides = match at {
            Some(a) => vec![offsetopen::side_of(&pts, offsetopen::P { x: a.x, y: a.y })],
            None => vec![1.0, -1.0],
        };
        for k in sides {
            for line in offsetopen::offset_open_path(&pts, d * k, 0.01 * mm()) {
                let lp: Vec<Pt> = line.iter().map(|q| Pt { x: q.x, y: q.y }).collect();
                let mut extra = Map::new();
                extra.insert("groupId".into(), gid.clone().into());
                created.push(create_polyline(seed, &lp, false, "on-line", extra));
            }
        }
    }
    let mut keep: Vec<Value> = if keep_sel { ids_of(&picked(shapes, sel)) } else { vec![] };
    if delete_original {
        drop_ids(shapes, ids);
    }
    keep.extend(ids_of(&created));
    let n = created.len();
    shapes.extend(created);
    select_ids(shapes, sel, &keep);
    if n == 0 { one("offset.openNone") } else { vec![Msg::nums("offset.created", &[("n", n as f64)])] }
}

/// Vorschau für die Seite beim Versatz offener Linien (gelb gestrichelt in der App)
pub fn offset_open_preview(shapes: &[Value], ids: &[Value], d_mm: f64, at: Pt) -> Vec<Vec<Pt>> {
    let mut out = Vec::new();
    let ids = id_set(ids);
    for s in shapes.iter().filter(|s| ids.contains(&s["id"])) {
        let Some(p) = first_path(s).filter(|p| p.pts.len() >= 2) else { continue };
        let pts: Vec<offsetopen::P> = p.pts.iter().map(|q| offsetopen::P { x: q.x, y: q.y }).collect();
        let side = offsetopen::side_of(&pts, offsetopen::P { x: at.x, y: at.y });
        for line in offsetopen::offset_open_path(&pts, d_mm * mm() * side, 0.02 * mm()) {
            out.push(line.iter().map(|q| Pt { x: q.x, y: q.y }).collect());
        }
    }
    out
}

// ------------------------------------------------------------------ Ecken, Dogbones, Materialstärke

pub fn fillet_list(shapes: &[Value], sel: &Sel) -> Vec<usize> {
    sel.iter().copied().filter(|&i| ty(&shapes[i]) == "rect" || (ty(&shapes[i]) == "polyline" && truthy(shapes[i].get("closed")))).collect()
}
/// Ecken abrunden (Bogen) oder fasen – r in mm
pub fn fillet(shapes: &mut [Value], sel: &mut Sel, r_mm: f64, chamfer: bool) -> Vec<Msg> {
    let list = fillet_list(shapes, sel);
    if list.is_empty() {
        return one("ops.filletSelect");
    }
    let corners: usize = list.iter().map(|&i| shapeops::round_corners(&mut shapes[i], r_mm * mm(), chamfer)).sum();
    if corners == 0 {
        return one("ops.filletNone");
    }
    vec![Msg::nums("ops.filletDone", &[("n", corners as f64), ("r", r_mm)])]
}

/// Formen für Dogbones und Materialstärke: Auswahl (sonst alle) ohne Bilder; None = keine geschlossene Kontur dabei
pub fn fix_source(shapes: &[Value], sel: &Sel) -> Option<Vec<usize>> {
    let from: Vec<usize> = if sel.is_empty() { crate::drawlayers::open(shapes) } else { sel.iter().copied().collect() };
    let src: Vec<usize> = from.into_iter().filter(|&i| ty(&shapes[i]) != "image").collect();
    let closed = |s: &Value| (ty(s) == "polyline" && truthy(s.get("closed"))) || ty(s) == "rect";
    src.iter().any(|&i| closed(&shapes[i])).then_some(src)
}
/// geänderte Formen (gleiche Kennungen) übernehmen und auswählen (apply_shapes in fixw.rs)
fn apply_shapes(shapes: &mut [Value], sel: &mut Sel, list: &[Value]) {
    let at = places(shapes);
    for n in list {
        if let Some(&i) = at.get(&n["id"]) {
            shapes[i] = n.clone();
        }
    }
    select_ids(shapes, sel, &ids_of(list));
}
#[derive(Clone, Debug, PartialEq)]
pub struct BoneOpts {
    pub kind: String,
    pub tside: String,
    pub radius: f64,
    pub extra: f64,
    pub max_angle: f64,
    pub min_edge: f64,
}
impl BoneOpts {
    fn rust(&self) -> Option<editops::BoneOptions> {
        serde_json::from_value(json!({ "kind": self.kind, "tside": self.tside, "radius": self.radius, "extra": self.extra,
            "maxAngle": self.max_angle, "minEdge": self.min_edge }))
        .ok()
    }
}
/// (Ecken, zu kurze Kanten) für die Anzeige im Fenster
pub fn dogbone_count(shapes: &[Value], src: &[usize], o: &BoneOpts) -> (usize, usize) {
    let list: Vec<Value> = src.iter().map(|&i| shapes[i].clone()).collect();
    match o.rust().filter(|_| o.radius > 0.0) {
        Some(r) => {
            let (_, c, t) = editops::dogbones_for_node(&list, &r);
            (c, t)
        }
        None => (0, 0),
    }
}
pub fn dogbone(shapes: &mut [Value], sel: &mut Sel, o: &BoneOpts) -> Vec<Msg> {
    let Some(src) = fix_source(shapes, sel) else { return one("bone.none") };
    let Some(r) = o.rust().filter(|_| o.radius > 0.0) else { return one("bone.found0") };
    let list: Vec<Value> = src.iter().map(|&i| shapes[i].clone()).collect();
    let (out, corners, _) = editops::dogbones_for_node(&list, &r);
    if corners == 0 {
        return one("bone.found0");
    }
    apply_shapes(shapes, sel, &out);
    let r = jsmath::to_fixed(o.radius + o.extra, 3).parse::<f64>().unwrap_or(o.radius + o.extra);
    vec![Msg::nums("bone.done", &[("n", corners as f64), ("r", r)])]
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThickOpts {
    pub from: f64,
    pub to: f64,
    pub tol: f64,
    pub slots: bool,
    pub tabs: bool,
    pub holes: bool,
    pub scale: f64,
    pub kerf: f64,
}
impl ThickOpts {
    fn rust(&self) -> Option<editops::ThickOptions> {
        let scale = if self.scale == 0.0 { 100.0 } else { self.scale };
        serde_json::from_value(json!({ "from": self.from, "to": self.to, "tol": self.tol, "slots": self.slots, "tabs": self.tabs,
            "holes": self.holes, "scale": scale, "kerf": self.kerf }))
        .ok()
        .filter(|_| self.from > 0.0 && self.to > 0.0)
    }
}
/// Vorschlag für die alte Stärke (guessThickness)
pub fn guess_thickness(shapes: &[Value], src: &[usize]) -> Option<f64> {
    let list: Vec<Value> = src.iter().map(|&i| shapes[i].clone()).collect();
    editops::guess_thickness(&list)
}
/// Ergebnis von adjustThickness: Formen und (Schlitze, Zapfen, Löcher, zu eng); None = ungültig
fn thick_result(shapes: &[Value], src: &[usize], o: &ThickOpts) -> Option<(Vec<Value>, [usize; 4])> {
    let r = o.rust()?;
    let list: Vec<Value> = src.iter().map(|&i| shapes[i].clone()).collect();
    let v = editops::adjust_thickness(&list, &r, true);
    let n = |k: &str| v[k].as_u64().unwrap_or(0) as usize;
    Some((v["shapes"].as_array().cloned().unwrap_or_default(), [n("slots"), n("tabs"), n("holes"), n("tight")]))
}
/// nichts zu tun: keine Stelle gefunden, keine Schnittbreite, Maßstab 100 %
fn thick_nothing(c: &[usize; 4], o: &ThickOpts) -> bool {
    c[0] + c[1] + c[2] == 0 && !(o.kerf > 0.0) && ((if o.scale == 0.0 { 100.0 } else { o.scale }) - 100.0).abs() < 1e-9
}
pub fn thickness_count(shapes: &[Value], src: &[usize], o: &ThickOpts) -> Option<([usize; 4], bool)> {
    thick_result(shapes, src, o).map(|(_, c)| (c, thick_nothing(&c, o)))
}
pub fn thickness(shapes: &mut [Value], sel: &mut Sel, o: &ThickOpts) -> Vec<Msg> {
    let Some(src) = fix_source(shapes, sel) else { return one("thick.none") };
    let Some((out, c)) = thick_result(shapes, &src, o) else { return vec![] };
    if thick_nothing(&c, o) {
        return vec![Msg::nums("thick.found0", &[("v", o.from)])];
    }
    apply_shapes(shapes, sel, &out);
    vec![Msg::nums("thick.done", &[("s", c[0] as f64), ("t", c[1] as f64), ("h", c[2] as f64), ("v", o.to)])]
}

// ------------------------------------------------------------------ Kopien: Anordnen, auf einer Linie, Muster

/// makeCopies der App: neue Kennungen, eigene Gruppen und Generator-Läufe, Bezüge auf die neuen Kennungen
pub fn make_copies(source: &[Value], seed: &mut u64) -> Vec<Value> {
    let mut groups: Vec<(Value, String)> = Vec::new();
    let mut gens: Vec<(Value, String)> = Vec::new();
    let mut out: Vec<Value> = source
        .iter()
        .map(|s| {
            let mut c = s.clone();
            let Some(o) = c.as_object_mut() else { return c };
            o.insert("id".into(), new_id(seed).into());
            o.shift_remove("ngOut"); // Kopie gehört nicht mehr zum Ergebnis des Knotengraphen
            o.shift_remove("from3d");
            if let Some(g) = o.get_mut("gen").filter(|g| g.is_object()) {
                let gid = g["id"].clone();
                let k = match gens.iter().find(|(a, _)| *a == gid) {
                    Some((_, v)) => v.clone(),
                    None => {
                        let v = new_id(seed);
                        gens.push((gid, v.clone()));
                        v
                    }
                };
                g["id"] = k.into();
            }
            if truthy(o.get("groupId")) {
                let grp = o["groupId"].clone();
                let k = match groups.iter().find(|(a, _)| *a == grp) {
                    Some((_, v)) => v.clone(),
                    None => {
                        let v = format!("grp-{}", new_id(seed));
                        groups.push((grp, v.clone()));
                        v
                    }
                };
                o.insert("groupId".into(), k.into());
            }
            o.shift_remove("linkFrame");
            c
        })
        .collect();
    // Bezüge (Insel einer Tasche, Bedingungen) auf die Kopien umstellen
    let map: std::collections::HashMap<String, String> = source.iter().zip(out.iter()).filter_map(|(a, b)| Some((a["id"].as_str()?.to_string(), b["id"].as_str()?.to_string()))).collect();
    for c in out.iter_mut() {
        crate::insertproj::point_to_copies(c, &map);
    }
    // Schritte eines 3D-Körpers gehören zu den Kopien, sonst stünde der Körper der Vorlage doppelt da
    let to = |id: &str| map.get(id).cloned();
    crate::bodywin::rebind(&mut out, &to, &mut || new_id(seed));
    crate::patterns::recopy(source, &mut out, seed);
    out
}

pub const MAX_SETS: f64 = 2500.0;
#[derive(Clone, Debug, PartialEq)]
pub struct ArrayOpts {
    /// grid, brick, honey, polar
    pub kind: String,
    pub cols: f64,
    pub rows: f64,
    /// gap oder pitch
    pub spacing: String,
    pub gap_x: f64,
    pub gap_y: f64,
    pub count: f64,
    pub total: f64,
    pub rotate: bool,
    /// Mittelpunkt (mm) für den Kreis
    pub cx: f64,
    pub cy: f64,
}
/// Vorschlag für den Kreis-Mittelpunkt (mm): unter der Auswahl
pub fn array_center(shapes: &[Value], sel: &Sel) -> Option<(f64, f64)> {
    let b = shapes::group_bounds(&picked(shapes, sel))?;
    let h = b.max_y - b.min_y;
    Some(((b.min_x + b.max_x) / 2.0 / mm(), (b.min_y - h.max(20.0 * mm())) / mm()))
}
/// die Plätze der Kopien (ohne das Original)
pub fn array_places(shapes: &[Value], sel: &Sel, o: &ArrayOpts) -> Vec<Value> {
    let Some(b) = shapes::group_bounds(&picked(shapes, sel)) else { return vec![] };
    let m = mm();
    let job = if o.kind != "polar" {
        json!({ "op": o.kind, "spacing": o.spacing, "sizeX": b.max_x - b.min_x, "sizeY": b.max_y - b.min_y, "gapX": o.gap_x * m,
            "gapY": o.gap_y * m, "cols": o.cols.round().max(1.0), "rows": o.rows.round().max(1.0) })
    } else {
        let (fx, fy) = bounds_center(&b);
        json!({ "op": "polar", "count": o.count.round().max(1.0), "cx": o.cx * m, "cy": o.cy * m, "from": { "x": fx, "y": fy },
            "totalRad": o.total * std::f64::consts::PI / 180.0 })
    };
    serde_json::from_value::<layoutops::Job>(job).ok().map(|j| layoutops::run(&j)).and_then(|v| v.as_array().cloned()).unwrap_or_default()
}
pub fn array(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, o: &ArrayOpts) -> Vec<Msg> {
    let src = picked(shapes, sel);
    if src.is_empty() {
        return one("array.selectFirst");
    }
    let places = array_places(shapes, sel, o);
    if places.len() as f64 + 1.0 > MAX_SETS {
        return vec![Msg::nums("array.tooMany", &[("max", MAX_SETS)])];
    }
    if places.is_empty() {
        return one("array.nothing");
    }
    let mut copies: Vec<Value> = Vec::new();
    for q in &places {
        let mut set = make_copies(&src, seed);
        for s in set.iter_mut() {
            if o.kind == "polar" && o.rotate {
                shapes::rotate_shape(s, o.cx * mm(), o.cy * mm(), q["angle"].as_f64().unwrap_or(0.0));
            } else {
                shapes::translate_shape(s, shapes::num(q, "dx"), shapes::num(q, "dy"));
            }
        }
        copies.extend(set);
    }
    let mut ids = ids_of(&src);
    ids.extend(ids_of(&copies));
    shapes.extend(copies);
    select_ids(shapes, sel, &ids);
    vec![Msg::nums("array.done", &[("n", places.len() as f64)])]
}

/// Die Strecke ist die längste offene Linie der Auswahl, sonst die längste geschlossene; alles andere wird verteilt
pub fn path_and_parts(shapes: &[Value], sel: &Sel) -> Option<(usize, Vec<usize>)> {
    let list: Vec<usize> = sel.iter().copied().collect();
    // wie viele gewählte Formen jede Gruppe hat
    let mut groups: HashMap<&Value, usize> = HashMap::new();
    for &i in &list {
        if let Some(g) = shapes[i].get("groupId").filter(|g| truthy(Some(g))) {
            *groups.entry(g).or_insert(0) += 1;
        }
    }
    let in_group = |i: usize| groups.get(&shapes[i]["groupId"]).is_some_and(|n| *n > 1);
    let score = |i: usize| match first_path(&shapes[i]) {
        Some(q) => (if q.closed { 0.0 } else { 1e12 }) + q.pts.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).sum::<f64>(),
        None => -1.0,
    };
    let mut best: Option<(usize, f64)> = None;
    for &i in list.iter().filter(|&&i| ty(&shapes[i]) != "image" && !in_group(i)) {
        let v = score(i);
        if best.is_none_or(|(_, b)| v > b) {
            best = Some((i, v));
        }
    }
    let path = best.map(|b| b.0);
    let path = path?;
    let parts: Vec<usize> = list.into_iter().filter(|&i| i != path).collect();
    (!parts.is_empty()).then_some((path, parts))
}
/// Länge der ersten Kontur in mm (ohne Schlussstück, wie path_length in edtools.rs)
pub fn path_length_mm(s: &Value) -> f64 {
    first_path(s).map(|q| q.pts.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).sum::<f64>()).unwrap_or(0.0) / mm()
}
pub fn path_spots(shapes: &[Value], path: usize, count: f64) -> Vec<Value> {
    let Some(q) = first_path(&shapes[path]) else { return vec![] };
    pathops::spots_on_path(&tpts(&q.pts), q.closed, count.round().clamp(1.0, MAX_SETS))
}
pub fn copies_on_path(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, count: f64, rotate: bool, remove: bool) -> Vec<Msg> {
    let Some((path, parts)) = path_and_parts(shapes, sel) else { return one("pathcopy.selectFirst") };
    let list = path_spots(shapes, path, count);
    if list.is_empty() {
        return vec![];
    }
    let src: Vec<Value> = parts.iter().map(|&i| shapes[i].clone()).collect();
    let Some(b) = shapes::group_bounds(&src) else { return vec![] };
    let from = bounds_center(&b);
    let first = list[0]["angle"].as_f64().unwrap_or(0.0);
    let mut copies: Vec<Value> = Vec::new();
    for spot in &list {
        let (x, y) = (shapes::num(spot, "x"), shapes::num(spot, "y"));
        let mut set = make_copies(&src, seed);
        for s in set.iter_mut() {
            shapes::translate_shape(s, x - from.0, y - from.1);
            if rotate {
                shapes::rotate_shape(s, x, y, shapes::num(spot, "angle") - first);
            }
        }
        copies.extend(set);
    }
    if remove {
        drop_ids(shapes, &ids_of(&src));
    }
    let start = shapes.len();
    shapes.extend(copies);
    *sel = (start..shapes.len()).collect();
    vec![Msg::nums("pathcopy.done", &[("n", list.len() as f64)])]
}

/// Muster: Motiv wiederholt in einer Fläche (patternFromPlan in shapeOpsRust.ts)
pub fn pattern(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, gap_x: f64, gap_y: f64, brick: bool, clip: bool) -> Vec<Msg> {
    let list = picked(shapes, sel);
    if list.len() < 2 {
        return one("pat.select");
    }
    let o = shapeops::PatternOptions { gap_x: gap_x * mm(), gap_y: gap_y * mm(), brick, clip };
    let s = match shapeops::pattern_fill(&list, &o, true) {
        Ok(s) => s,
        Err(_) => return one("pat.none"),
    };
    if let Some(e) = str_of(&s, "error") {
        return one(e);
    }
    let motif: Vec<Value> = s["motif"].as_array().map(|a| a.iter().filter_map(|id| list.iter().find(|x| x["id"] == *id).cloned()).collect()).unwrap_or_default();
    let mut add: Vec<Value> = Vec::new();
    let mut run: Vec<Value> = Vec::new();
    for e in s["add"].as_array().cloned().unwrap_or_default() {
        let Some(c) = e.get("copy") else {
            run.push(e);
            continue;
        };
        add.extend(build_adds(&std::mem::take(&mut run), seed));
        let gid = format!("pat-{}", new_id(seed));
        for m in &motif {
            let mut k = m.clone();
            k["id"] = new_id(seed).into();
            k["groupId"] = gid.clone().into();
            if let Some(o) = k.as_object_mut() {
                o.shift_remove("gen");
            }
            shapes::translate_shape(&mut k, shapes::num(c, "dx"), shapes::num(c, "dy"));
            add.push(k);
        }
    }
    add.extend(build_adds(&run, seed));
    if add.is_empty() {
        return one("pat.none");
    }
    let mut keys: Vec<Value> = Vec::new();
    for a in &add {
        let k = unit_key(a);
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    let start = shapes.len();
    shapes.extend(add);
    *sel = (start..shapes.len()).collect();
    vec![Msg::nums("pat.done", &[("n", keys.len() as f64)])]
}

// ------------------------------------------------------------------ Perforieren, Scheren, Skalieren, Strecken

pub const MAX_PIECES: usize = 20000;
pub fn perforate_list(shapes: &[Value], sel: &Sel) -> Vec<usize> {
    sel.iter().copied().filter(|&i| ty(&shapes[i]) != "image").collect()
}
fn perforated(s: &Value, cut_mm: f64, gap_mm: f64) -> Vec<Vec<trim::Pt>> {
    let (cut, gap) = (cut_mm.max(0.1) * mm(), gap_mm.max(0.05) * mm());
    shapes::shape_to_paths(s).iter().flat_map(|q| pathops::perforate(&tpts(&q.pts), q.closed, cut, gap)).collect()
}
/// ungefähre Zahl der Stücke, nur aus den Längen (Millionen Stücke gar nicht erst anlegen)
fn perforate_guess(shapes: &[Value], list: &[usize], cut_mm: f64, gap_mm: f64) -> f64 {
    let step = cut_mm.max(0.1) + gap_mm.max(0.05);
    let len = |q: &[Pt]| q.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).sum::<f64>();
    list.iter().map(|&i| shapes::shape_to_paths(&shapes[i]).iter().map(|q| len(&q.pts)).sum::<f64>()).sum::<f64>() / mm() / step
}
pub fn perforate_count(shapes: &[Value], sel: &Sel, cut_mm: f64, gap_mm: f64) -> usize {
    let n = perforate_guess(shapes, &perforate_list(shapes, sel), cut_mm, gap_mm);
    if n > 3.0 * MAX_PIECES as f64 {
        return n as usize;
    }
    perforate_list(shapes, sel).iter().map(|&i| perforated(&shapes[i], cut_mm, gap_mm).len()).sum()
}
pub fn perforate(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, cut_mm: f64, gap_mm: f64) -> Vec<Msg> {
    let list = perforate_list(shapes, sel);
    if list.is_empty() {
        return one("perf.selectFirst");
    }
    if perforate_guess(shapes, &list, cut_mm, gap_mm) > 3.0 * MAX_PIECES as f64 {
        return vec![Msg::nums("perf.tooMany", &[("max", MAX_PIECES as f64)])];
    }
    let all: Vec<(Value, Vec<Vec<trim::Pt>>)> = list.iter().map(|&i| (shapes[i].clone(), perforated(&shapes[i], cut_mm, gap_mm))).collect();
    if all.iter().map(|(_, p)| p.len()).sum::<usize>() > MAX_PIECES {
        return vec![Msg::nums("perf.tooMany", &[("max", MAX_PIECES as f64)])];
    }
    let mut made: Vec<Value> = Vec::new();
    for (s, parts) in &all {
        let group_id = format!("perf-{}", new_id(seed));
        let mut keep = Map::new();
        if truthy(s.get("laserLayerId")) {
            keep.insert("laserLayerId".into(), s["laserLayerId"].clone());
        }
        if let Some(d) = s.get("millingDepth") {
            keep.insert("millingDepth".into(), d.clone());
        }
        for k in ["toolId", "source"] {
            if truthy(s.get(k)) {
                keep.insert(k.into(), s[k].clone());
            }
        }
        keep.insert("groupId".into(), group_id.into());
        for pts in parts {
            let p: Vec<Pt> = pts.iter().map(|q| Pt { x: q.x, y: q.y }).collect();
            made.push(create_polyline(seed, &p, false, "on-line", keep.clone()));
        }
    }
    drop_ids(shapes, &all.iter().map(|(s, _)| s["id"].clone()).collect::<Vec<_>>());
    let start = shapes.len();
    let n = made.len();
    shapes.extend(made);
    *sel = (start..shapes.len()).collect();
    vec![Msg::nums("perf.done", &[("n", n as f64)])]
}

pub const SHEAR_MAX_DEG: f64 = 75.0;
pub fn shear_list(shapes: &[Value], sel: &Sel) -> Vec<usize> {
    sel.iter().copied().filter(|&i| ty(&shapes[i]) != "image" && !shapes::shape_to_paths(&shapes[i]).is_empty()).collect()
}
/// Scheren um die Mitte der Auswahl (Winkel in Grad, ±75° begrenzt)
pub fn shear(shapes: &mut [Value], sel: &mut Sel, x_deg: f64, y_deg: f64) -> Vec<Msg> {
    let list = shear_list(shapes, sel);
    if list.is_empty() {
        return one("shear.select");
    }
    let t = |v: f64| jsmath::tan(v.clamp(-SHEAR_MAX_DEG, SHEAR_MAX_DEG) * std::f64::consts::PI / 180.0);
    let (shx, shy) = (t(x_deg), t(y_deg));
    if shx == 0.0 && shy == 0.0 {
        return vec![];
    }
    let Some(b) = bounds_of(shapes, &list) else { return vec![] };
    let (cx, cy) = bounds_center(&b);
    for &i in &list {
        shapes::shear_shape(&mut shapes[i], cx, cy, shx, shy);
    }
    vec![Msg::nums("shear.done", &[("n", list.len() as f64)])]
}

/// Skalieren um einen Punkt (Welt-Pixel) mit Faktor f
pub fn scale(shapes: &mut [Value], sel: &mut Sel, base: Pt, f: f64) -> Vec<Msg> {
    if sel.is_empty() {
        return one("cl.selectFirst");
    }
    if !(f > 0.0) || !f.is_finite() {
        return one("cl.badNumber");
    }
    for &i in sel.iter() {
        shapes::scale_shape(&mut shapes[i], base.x, base.y, f, f);
    }
    vec![Msg::nums("cl.scaled", &[("f", f)])]
}

/// Strecken (STRETCH): alle Punkte im Rechteck a–b um (dx, dy) verschieben; ganze Formen mit der Mitte im Rechteck
pub fn stretch(shapes: &mut [Value], a: Pt, b: Pt, dx: f64, dy: f64) -> Vec<Msg> {
    let inside = |p: Pt| p.x >= a.x.min(b.x) && p.x <= a.x.max(b.x) && p.y >= a.y.min(b.y) && p.y <= a.y.max(b.y);
    let bx: pathops::BoxR = match serde_json::from_value(json!({ "x0": a.x, "y0": a.y, "x1": b.x, "y1": b.y })) {
        Ok(v) => v,
        Err(_) => return vec![],
    };
    let mut n = 0;
    for s in shapes.iter_mut().filter(|s| crate::drawlayers::free(s)) {
        if ty(s) == "rect" {
            let (x, y, w, h) = (shapes::num(s, "x"), shapes::num(s, "y"), shapes::num(s, "w"), shapes::num(s, "h"));
            if !shapes::make_rect_points(x, y, x + w, y + h, 0.0).into_iter().any(inside) {
                continue;
            }
            shapes::convert_to_polyline(s);
        }
        if ty(s) == "polyline" && s["bez"].as_array().is_some_and(|l| !l.is_empty()) {
            // Kurven: Knoten (mit ihren Griffen) verschieben, dann neu glätten
            let mut hit = false;
            if let Some(list) = s["bez"].as_array_mut() {
                for k in list.iter_mut() {
                    if !inside(xy(k)) {
                        continue;
                    }
                    hit = true;
                    k["x"] = json!(shapes::num(k, "x") + dx);
                    k["y"] = json!(shapes::num(k, "y") + dy);
                    for h in ["hi", "ho"] {
                        if k.get(h).is_some_and(|v| v.is_object()) {
                            let p = xy(&k[h]);
                            k[h] = json!({ "x": p.x + dx, "y": p.y + dy });
                        }
                    }
                }
            }
            if hit {
                let job = json!({ "op": "flatten", "nodes": s["bez"], "closed": truthy(s.get("closed")) });
                if let Ok(j) = serde_json::from_value::<editmath::Job>(job) {
                    s["points"] = editmath::run(&j);
                }
                if let Some(o) = s.as_object_mut() {
                    o.shift_remove("tabPts");
                }
                shapes::update_polyline_bounds(s);
                n += 1;
            }
            continue;
        }
        if ty(s) == "polyline" {
            let pts: Vec<trim::Pt> = s["points"].as_array().map(|l| l.iter().map(|q| trim::Pt { x: shapes::num(q, "x"), y: shapes::num(q, "y") }).collect()).unwrap_or_default();
            if let Some(r) = pathops::stretch_points(&pts, bx, dx, dy) {
                s["points"] = Value::Array(r.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect());
                if let Some(o) = s.as_object_mut() {
                    o.shift_remove("tabPts");
                }
                shapes::update_polyline_bounds(s);
                n += 1;
            }
            continue;
        }
        if ty(s) == "line" || ty(s) == "arc" {
            let (x, y, w, h) = (shapes::num(s, "x"), shapes::num(s, "y"), shapes::num(s, "w"), shapes::num(s, "h"));
            let (in_a, in_b) = (inside(Pt { x, y }), inside(Pt { x: x + w, y: y + h }));
            let in_m = ty(s) == "arc" && inside(Pt { x: shapes::num(s, "midX"), y: shapes::num(s, "midY") });
            if !in_a && !in_b && !in_m {
                continue;
            }
            let add = |s: &mut Value, k: &str, d: f64| s[k] = json!(shapes::num(s, k) + d);
            if in_a {
                add(s, "x", dx);
                add(s, "y", dy);
                add(s, "w", -dx);
                add(s, "h", -dy);
            }
            if in_b {
                add(s, "w", dx);
                add(s, "h", dy);
            }
            if in_m {
                add(s, "midX", dx);
                add(s, "midY", dy);
            }
            n += 1;
            continue;
        }
        if let Some(bb) = shapes::shape_bounds(s) {
            let (cx, cy) = bounds_center(&bb);
            if inside(Pt { x: cx, y: cy }) {
                shapes::translate_shape(s, dx, dy);
                n += 1;
            }
        }
    }
    vec![Msg::nums("cl.stretched", &[("n", n as f64)])]
}

// ------------------------------------------------------------------ Teile trennen, mittig fixieren

/// Teile erkennen: jede Kontur mit ihren Löchern wird eine eigene Gruppe (Auswahl, sonst alle)
pub fn split_parts(shapes: &mut [Value], sel: &mut Sel, seed: &mut u64) -> Vec<Msg> {
    let idx: Vec<usize> = if sel.is_empty() { crate::drawlayers::open(shapes) } else { sel.iter().copied().collect() };
    let mut list: Vec<Value> = idx.iter().map(|&i| shapes[i].clone()).collect();
    let n = crate::import::assign_parts(&mut list, seed);
    for (k, &i) in idx.iter().enumerate() {
        shapes[i] = list[k].clone();
    }
    sel.clear();
    vec![Msg::nums("edit.splitParts", &[("n", n as f64)])]
}

/// Mittig fixieren: die größte ausgewählte geschlossene Form ist der Bezug, alle anderen Teile bekommen die Bedingung
/// „Mitte auf Mitte“ (cons wie center_on in dimtool.rs) und werden gleich dorthin geschoben. Die App hält sie danach mit
/// ihrem Bedingungs-Löser dort; das Probestück hat noch keinen und schiebt nur einmal.
pub fn center_fix(shapes: &mut [Value], sel: &mut Sel) -> Vec<Msg> {
    let mut rf: Option<usize> = None;
    let mut best = 0.0;
    for &i in sel.iter() {
        let a = shapes::shape_to_paths(&shapes[i]).into_iter().find(|q| q.closed && q.pts.len() >= 3).map(|q| shapes::path_area(&q.pts).abs()).unwrap_or(0.0);
        if a > best {
            best = a;
            rf = Some(i);
        }
    }
    let Some(r) = rf else { return one("dims.needTwo") };
    let rid = shapes[r]["id"].clone();
    let rg = shapes[r]["groupId"].clone();
    let others: Vec<usize> = sel.iter().copied().filter(|&i| i != r && !(truthy(shapes[i].get("groupId")) && shapes[i]["groupId"] == rg)).collect();
    if others.is_empty() {
        return one("dims.needTwo");
    }
    for &i in &others {
        let mut list: Vec<Value> = shapes[i]["cons"].as_array().cloned().unwrap_or_default().into_iter().filter(|c| c["ref"] != rid).collect();
        for axis in ["x", "y"] {
            list.push(json!({ "axis": axis, "ref": rid, "rk": "c", "ok": "c", "value": 0, "pos": 0, "force": true, "center": true }));
        }
        shapes[i]["cons"] = Value::Array(list);
    }
    // je Teil (Gruppe) einmal auf die Mitte des Bezugs schieben
    if let Some(rb) = shapes::shape_bounds(&shapes[r]) {
        let (rx, ry) = bounds_center(&rb);
        // jede Gruppe mit allen ihren Formen, auch den nicht gewählten
        let mut groups: HashMap<Value, Vec<usize>> = HashMap::new();
        for (i, s) in shapes.iter().enumerate().filter(|(_, s)| truthy(s.get("groupId"))) {
            groups.entry(s["groupId"].clone()).or_default().push(i);
        }
        for u in units_of(shapes, others.iter().copied()) {
            let members = groups.get(&shapes[u[0]]["groupId"]).cloned().unwrap_or(u);
            let Some(b) = bounds_of(shapes, &members) else { continue };
            let (cx, cy) = bounds_center(&b);
            for i in members {
                shapes::translate_shape(&mut shapes[i], rx - cx, ry - cy);
            }
        }
    }
    vec![Msg::nums("dims.centered", &[("n", others.len() as f64)])]
}

#[cfg(test)]
mod tests;
