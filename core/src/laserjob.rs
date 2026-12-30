//! LASER-AUFTRAG – baut aus der Zeichnung den Auftrag für lasergcode.rs (früher laserJob in src/laserJob.ts).
//!
//! Das Fenster schickt die Formen (Bilder mit den Maßen ihrer gerasterten Punkte statt des Bilds selbst), die Ebenen in
//! ihrer Reihenfolge, die Laser-Einstellungen und die Texte der Sprache. Hier: jede Form ihrer Ebene zuordnen (mit eigenen
//! Werten der Form, layercuts.rs), Ebenen ordnen (Liste, Faltlinien zuerst, Testkarte nach Stufe), je Ebene die Bilder
//! (Lage in mm, wo ihre Punkte im Datenblock liegen), die Bahnen in mm mit Richtung/Startpunkt von Hand, Freischnitt und
//! Haltestege (cutplan.rs) und alles wie bisher zum Auftrag. Die Bildpunkte selbst bleiben im Fenster (laserBody);
//! `blobOrder` sagt, in welcher Reihenfolge sie angehängt werden.
//! Mit „Teil für Teil fertig machen“ (`partByPart`, Issue #44) steht jede Ebene einmal je Teil im Auftrag, mit den Formen
//! dieses Teils (partorder.rs); gerechnet wird sie trotzdem als Ganzes, die Bahnen sind also dieselben.

use crate::cutplan::{self, Pt};
use crate::jobtext::{ascii, fill, js_number, js_string};
use crate::jsmath::js_num;
use crate::layercuts;
use crate::partorder;
use crate::plasmajob::{shape_cut_data, PX};
use crate::polyoffset::polygon_area;
use crate::shapes;
use serde_json::{json, Map, Value};

/// gleiche Zahl wie JOB_VERSION in lasergcode.rs
const JOB_VERSION: u32 = 2;

/// Winkel der Füll-Linien: im Fenster (WebAssembly) mit dem Kosinus/Sinus des Fensters gerechnet (jsmath::with_window,
/// Math.cos/Math.sin aus rustNow.ts) – so bleibt die Füllung Stelle für Stelle wie früher. Sonst (Tests) libm.
mod win {
    pub fn cos(x: f64) -> f64 {
        crate::jsmath::with_window(|| crate::jsmath::cos(x))
    }
    pub fn sin(x: f64) -> f64 {
        crate::jsmath::with_window(|| crate::jsmath::sin(x))
    }
}

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.as_object().and_then(|o| o.get(k))
}
fn truthy(v: Option<&Value>) -> bool {
    shapes::truthy(v)
}
/// fin (laserJob.ts): eine endliche Zahl, sonst 0
fn fin(v: Option<&Value>) -> f64 {
    v.and_then(|x| x.as_f64()).filter(|x| x.is_finite()).unwrap_or(0.0)
}
/// Zahl in den Auftrag; keine endliche Zahl = kein Auftrag (JSON überträgt sie nicht)
fn n(v: f64, ok: &mut bool) -> Value {
    if !v.is_finite() {
        *ok = false;
    }
    json!(v)
}
fn xy(p: &Pt, ok: &mut bool) -> Value {
    json!([n(p.x, ok), n(p.y, ok)])
}
fn xy_list(l: &[Pt], ok: &mut bool) -> Value {
    json!(l.iter().map(|p| xy(p, ok)).collect::<Vec<_>>())
}
fn plain(l: &[Pt]) -> Value {
    json!(l.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect::<Vec<_>>())
}

/// cutDirOf (cutSetting.ts)
fn cut_dir_of(s: &Value) -> Option<&str> {
    get(s, "cutDir")
        .and_then(|v| v.as_str())
        .filter(|d| matches!(*d, "cw" | "ccw" | "forward" | "reverse"))
}
/// cutStartOf (cutSetting.ts) gesetzt?
fn has_cut_start(s: &Value) -> bool {
    get(s, "cutStart")
        .and_then(|v| v.as_f64())
        .is_some_and(|v| v.is_finite() && (0.0..=1.0).contains(&v))
}

/// scanOffsetAt (scanOffset.ts): Versatz hin/zurück bei dieser Geschwindigkeit aus der Tabelle (gerade dazwischen)
fn scan_offset_at(points: Option<&Value>, speed: f64) -> f64 {
    let Some(list) = points.and_then(|v| v.as_array()).filter(|l| !l.is_empty()) else {
        return 0.0;
    };
    let sp = |i: usize| js_number(get(&list[i], "speed"));
    let mm = |i: usize| js_number(get(&list[i], "mm"));
    if speed <= sp(0) {
        return mm(0);
    }
    for i in 1..list.len() {
        if speed <= sp(i) {
            return mm(i - 1) + ((mm(i) - mm(i - 1)) * (speed - sp(i - 1))) / (sp(i) - sp(i - 1));
        }
    }
    mm(list.len() - 1)
}

/// Ebene einer Form (layerForShape + effectiveLayer in laserLayers.ts): eigene Ebene, sonst die gewählte, sonst die
/// erste – mit den eigenen Werten der Form (laserOverride)
pub fn layer_of(s: &Value, layers: &[Value], fallback: Option<&Value>) -> Result<Option<Value>, String> {
    let own = get(s, "laserLayerId")
        .and_then(|v| v.as_str())
        .filter(|id| !id.is_empty())
        .and_then(|id| layers.iter().find(|l| get(l, "id").and_then(|v| v.as_str()) == Some(id)));
    let Some(l) = own.or(fallback).or(layers.first()) else {
        return Ok(None);
    };
    let o = get(s, "laserOverride");
    if !truthy(o) || !o.is_some_and(|o| o.is_object() || o.is_array()) {
        return Ok(Some(l.clone()));
    }
    let e = layercuts::effective_layer(l, o);
    let good = get(&e, "id").is_some_and(|v| v.is_string())
        && get(&e, "name").is_some_and(|v| v.is_string())
        && ["power", "speed", "interval"]
            .iter()
            .all(|k| get(&e, k).and_then(|v| v.as_f64()).is_some_and(|v| v.is_finite()));
    if !good {
        return Err("effectiveLayer: no usable answer".into());
    }
    Ok(Some(e))
}
fn id_of(l: &Value) -> String {
    get(l, "id").map(js_string).unwrap_or_else(|| "undefined".into())
}

/// Der Auftrag (laserJob in laserJob.ts). Antwort { job, blobOrder } oder { no: Grund }; mit `record` dazu je Ebene
/// mit Linie { input, out } der Planung für tests/cutPlanRust.test.ts
/// Neighbours share a cut: what an earlier contour of the layer already cuts is left out (pathops::shared_cuts)
fn share(paths: &mut Vec<(usize, Value)>) {
    let line = |v: &Value| -> Vec<[f64; 2]> { v.as_array().map(|l| l.iter().map(|q| [js_number(q.get(0)), js_number(q.get(1))]).collect()).unwrap_or_default() };
    let cuts: Vec<(Vec<Vec<[f64; 2]>>, bool)> = paths
        .iter()
        .map(|(_, p)| match p["runs"].as_array() {
            Some(r) => (r.iter().map(line).collect(), false),
            None => (vec![line(&p["pts"])], truthy(p.get("closed"))),
        })
        .collect();
    let left = crate::pathops::shared_cuts(&cuts, SHARE_TOL);
    let mut ok = true;
    for ((_, p), l) in paths.iter_mut().zip(&left) {
        if let Some(l) = l {
            p["runs"] = json!(l.iter().map(|r| json!(r.iter().map(|q| json!([n(q[0], &mut ok), n(q[1], &mut ok)])).collect::<Vec<_>>())).collect::<Vec<_>>());
            p["lead"] = Value::Null;
        }
    }
    let mut left = left.into_iter();
    paths.retain(|_| left.next().flatten().is_none_or(|l| !l.is_empty()));
}
/// AUSGLEICH DER SCHNITTBREITE (`kerfOff` der Ebene, mm je Seite): eine geschlossene Linie, die in keiner oder in zwei, vier …
/// anderen liegt, ist die Außenkante eines Teils und wandert nach außen, ein Loch nach innen. Gezählt werden die geschnittenen
/// Linien aller Ebenen, weil Löcher oft auf einer eigenen liegen
struct Nest(Vec<([f64; 4], Vec<shapes::Pt>)>);

/// x0 y0 x1 y1
fn frame(pts: &[shapes::Pt]) -> [f64; 4] {
    pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)])
}

impl Nest {
    fn new(shapes_in: &[(&Value, bool)]) -> Self {
        let line = |v: &&(&Value, bool)| v.1 && !truthy(get(v.0, "foldLine")) && get(v.0, "type").and_then(|t| t.as_str()) != Some("image");
        let mut l: Vec<([f64; 4], Vec<shapes::Pt>)> = shapes_in
            .iter()
            .filter(line)
            .flat_map(|(s, _)| crate::jsmath::with_window(|| shapes::shape_to_paths(s)))
            .filter(|p| p.closed && p.pts.len() > 2)
            .map(|p| (frame(&p.pts), p.pts))
            .collect();
        // liegt dieselbe Linie zweimal da, zählt sie nur einmal
        l.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        let e = 0.01 * PX;
        let area = |p: &[shapes::Pt]| polygon_area(&p.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>()).abs();
        let mut one: Vec<([f64; 4], Vec<shapes::Pt>)> = Vec::with_capacity(l.len());
        for x in l {
            let near = |o: &&([f64; 4], Vec<shapes::Pt>)| x.0[0] - o.0[0] <= e;
            let twin = |o: &([f64; 4], Vec<shapes::Pt>)| (0..4).all(|i| (o.0[i] - x.0[i]).abs() <= e) && (area(&o.1) - area(&x.1)).abs() <= e * (x.0[2] - x.0[0] + x.0[3] - x.0[1]);
            if !one.iter().rev().take_while(near).any(twin) {
                one.push(x);
            }
        }
        Nest(one)
    }

    /// liegt die Kontur (Welt-Pixel) in einem Loch-Rang?
    fn hole(&self, pts: &[shapes::Pt]) -> bool {
        let b = frame(pts);
        let e = 0.01 * PX;
        let inside = |(o, q): &&([f64; 4], Vec<shapes::Pt>)| {
            // dieselbe Linie auf zwei Ebenen umschließt sich nicht
            let larger = o[2] - o[0] > b[2] - b[0] + e || o[3] - o[1] > b[3] - b[1] + e;
            larger && o[0] <= b[0] + e && o[1] <= b[1] + e && o[2] >= b[2] - e && o[3] >= b[3] - e && shapes::point_in_path(pts[0].x, pts[0].y, q)
        };
        self.0.iter().filter(inside).count() % 2 == 1
    }
}

/// Kontur (mm) um `d` nach außen, Umlaufsinn wie vorher. Zu klein dafür: sie bleibt, wie sie ist
fn grown(pts: &[Pt], d: f64) -> Vec<Vec<Pt>> {
    let mut p: Vec<[f64; 2]> = pts.iter().map(|q| [q.x, q.y]).collect();
    if p.len() > 1 && p[0] == p[p.len() - 1] {
        p.pop();
    }
    let cw = polygon_area(&p) < 0.0;
    let loops = crate::polyoffset::offset_polygon(&p, d, 0.005);
    if loops.is_empty() {
        return vec![pts.to_vec()];
    }
    let back = |mut l: Vec<[f64; 2]>| {
        if cw {
            l.reverse();
        }
        l.iter().map(|q| Pt { x: q[0], y: q[1] }).collect()
    };
    loops.into_iter().map(back).collect()
}

/// how close two lines have to lie to count as the same cut (mm)
const SHARE_TOL: f64 = 0.05;

pub fn run(a: &Value) -> Result<Value, String> {
    let nul = Value::Null;
    let shapes_in: &[Value] = get(a, "shapes").and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&[]);
    if shapes_in.is_empty() {
        return Ok(json!({ "no": "no shapes" }));
    }
    let layers: &[Value] = get(a, "layers").and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&[]);
    let fallback = get(a, "active").filter(|v| truthy(Some(v)));
    let settings = get(a, "settings").unwrap_or(&nul);
    let empty = Map::new();
    let tmm = get(a, "tmm").and_then(|v| v.as_object()).unwrap_or(&empty);
    let tx = get(a, "t").and_then(|v| v.as_object()).unwrap_or(&empty);
    let record = truthy(get(a, "record"));
    let text = |m: &Map<String, Value>, k: &str| m.get(k).and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| k.to_string());
    let mut ok = true;

    // ---- Formen nach Ebene, Reihenfolge der Ebenen (Liste; Faltlinien zuerst; Testkarte nach Stufe) ----
    let mut groups: Vec<(Value, Vec<(usize, &Value)>)> = vec![];
    let mut fold_ids: Vec<Option<String>> = vec![];
    for (i, s) in shapes_in.iter().enumerate() {
        let l = layer_of(s, layers, fallback)?;
        if truthy(get(s, "foldLine")) {
            fold_ids.push(l.as_ref().map(id_of));
        }
        let Some(l) = l else { continue };
        let id = id_of(&l);
        match groups.iter_mut().find(|g| id_of(&g.0) == id) {
            Some(g) => g.1.push((i, s)),
            None => groups.push((l, vec![(i, s)])),
        }
    }
    let rank = |l: &Value| {
        let base = id_of(l).split('~').next().unwrap_or("").to_string();
        // new Map(…): bei doppelter Kennung gilt die letzte
        layers.iter().rposition(|x| id_of(x) == base).unwrap_or(0)
    };
    groups.sort_by_key(|g| rank(&g.0)); // stabil wie Array.sort
    let (fold, rest): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| fold_ids.contains(&Some(id_of(&g.0))));
    let mut order: Vec<(Value, Vec<(usize, &Value)>)> = fold.into_iter().chain(rest).collect();
    // orderByStage (testCard.ts): Felder der Testkarte nach ihrer Stufe ans Ende
    if order.iter().any(|g| get(&g.0, "cardStage").is_some()) {
        let (mut card, plain_l): (Vec<_>, Vec<_>) = order.into_iter().partition(|g| get(&g.0, "cardStage").is_some());
        card.sort_by(|a, b| {
            let d = js_number(get(&a.0, "cardStage")) - js_number(get(&b.0, "cardStage"));
            if d.is_nan() || d == 0.0 {
                std::cmp::Ordering::Equal
            } else {
                d.partial_cmp(&0.0).unwrap()
            }
        });
        order = plain_l.into_iter().chain(card).collect();
    }

    let kerf_of = |l: &Value| js_number(get(l, "kerfOff").or(Some(&json!(0)))).clamp(-2.0, 2.0);
    let is_line = |l: &Value| get(l, "mode").and_then(|m| m.as_str()).is_some_and(|m| m == "line" || m == "fill+line");
    // Formen, die dieser Lauf auslässt, aber zum Teil gehören (Ebene ohne Haken „Lasern“, verbrauchte Platte), und Umrisse,
    // die der Fräser schneidet: Ohne sie sähe ein Loch wie die Außenkante eines Teils aus
    let list = |k: &str| get(a, k).and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&[]);
    let mut left_out: Vec<(&Value, Value)> = vec![];
    for s in list("around") {
        if let Some(l) = layer_of(s, layers, fallback)?.filter(is_line) {
            left_out.push((s, l));
        }
    }
    let milled = list("milled");
    let nest = order.iter().any(|g| is_line(&g.0) && kerf_of(&g.0) != 0.0).then(|| {
        let all: Vec<(&Value, bool)> = order.iter().flat_map(|g| g.1.iter().map(|s| (s.1, is_line(&g.0)))).chain(left_out.iter().map(|x| (x.0, true))).chain(milled.iter().map(|s| (s, true))).collect();
        Nest::new(&all)
    });
    // so viel Energie je mm: Was viel schwächer brennt, ist eine Gravur und kein Schnitt
    let dose = |l: &Value| js_number(get(l, "power")) * js_number(get(l, "passes")).max(1.0) / js_number(get(l, "speed")).max(1e-9);

    // ---- Teil für Teil: welche Form gehört zu welchem Teil? (partorder.rs) Testkarte und Rohr behalten ihre Reihenfolge ----
    let whole = |s: &Value| get(s, "partOff").and_then(Value::as_f64).is_some_and(|n| n > 0.0);
    let split = if truthy(get(settings, "partByPart")) && !order.iter().any(|g| get(&g.0, "cardStage").is_some()) && !shapes_in.iter().any(whole) {
        // „schneidet durch“ wie bei der Anfahrt: Was viel schwächer brennt als der stärkste Schnitt, ist graviert
        let top = order.iter().map(|g| &g.0).filter(|l| is_line(l)).map(dose).fold(0.0, f64::max);
        let mut lines = vec![];
        for (li, (l, list)) in order.iter().enumerate() {
            let cut = is_line(l) && dose(l) >= 0.5 * top;
            let fill = get(l, "mode").and_then(|m| m.as_str()).is_some_and(|m| m == "fill" || m == "fill+line");
            for (i, s) in list {
                let group = get(s, "groupId").filter(|g| truthy(Some(g))).map(js_string);
                let mm = |x: f64, y: f64| [x / PX, y / PX];
                if get(s, "type").and_then(|v| v.as_str()) == Some("image") {
                    let pts = get(s, "points").and_then(|v| v.as_array()).map(|l| l.iter().take(4).map(|p| mm(shapes::num(p, "x"), shapes::num(p, "y"))).collect()).unwrap_or_default();
                    lines.push(partorder::Line { shape: *i, group, pts, closed: true, cut: false, fill: None });
                    continue;
                }
                for p in crate::jsmath::with_window(|| shapes::shape_to_paths(s)) {
                    let pts = p.pts.iter().map(|q| mm(q.x, q.y)).collect();
                    lines.push(partorder::Line { shape: *i, group: group.clone(), pts, closed: p.closed, cut: cut && !truthy(get(s, "foldLine")), fill: fill.then_some(li) });
                }
            }
        }
        lines.retain(|l| l.pts.len() > 1 && l.pts.iter().all(|p| p[0].is_finite() && p[1].is_finite()));
        partorder::parts(&lines, truthy(get(settings, "optimizeOrder")))
    } else {
        None
    };
    // Rang der Form: in welchem Stück sie drankommt (ohne Aufteilung alle im selben)
    let mut rank_of = vec![0usize; shapes_in.len()];
    for (k, l) in split.iter().flat_map(|p| p.list.iter().enumerate()) {
        l.iter().for_each(|&i| rank_of[i] = k);
    }

    let mut out_layers: Vec<(usize, Value)> = vec![];
    let mut blob_order = vec![];
    let mut offset: f64 = 0.0;
    let mut rec = vec![];
    for (li, (layer, list)) in order.iter().enumerate() {
        let lg = |k: &str| get(layer, k).cloned().unwrap_or(Value::Null);
        let mode = get(layer, "mode").map(js_string).unwrap_or_else(|| "undefined".into());
        let has_fill = mode == "fill" || mode == "fill+line";
        let has_line = mode == "line" || mode == "fill+line";
        // ---- Bilder (Bildgravur): Lage in mm und wo ihre Punkte liegen (gerastert hat das Fenster mit Rust) ----
        let mut images = vec![];
        for (i, s) in list {
            if get(s, "type").and_then(|v| v.as_str()) != Some("image") {
                continue;
            }
            let img = get(s, "img").ok_or("image without raster")?;
            let pts = get(s, "points")
                .and_then(|v| v.as_array())
                .filter(|p| p.len() >= 4)
                .ok_or("image without corners")?;
            let (p0, p1, p3) = (&pts[0], &pts[1], &pts[3]);
            let c = |p: &Value, k: &str| shapes::num(p, k);
            let source = get(s, "source").filter(|v| truthy(Some(v))).map(js_string).unwrap_or_default();
            let comment = format!(
                "({})",
                ascii(&fill(&text(tmm, "lgc.image"), &[("name", source), ("rows", "{rows}".into())]))
            );
            images.push((*i, json!({
                "comment": comment,
                "o": [n(c(p0, "x") / PX, &mut ok), n(c(p0, "y") / PX, &mut ok)],
                "ex": [n((c(p1, "x") - c(p0, "x")) / PX, &mut ok), n((c(p1, "y") - c(p0, "y")) / PX, &mut ok)],
                "ey": [n((c(p3, "x") - c(p0, "x")) / PX, &mut ok), n((c(p3, "y") - c(p0, "y")) / PX, &mut ok)],
                "overscan": fin(get(img, "overscan")), "minPower": fin(get(img, "minPower")), "gray": truthy(get(img, "gray")),
                "gw": get(img, "gw"), "gh": get(img, "gh"), "offset": if offset >= 0.0 && offset.fract() == 0.0 && offset < 9e15 { json!(offset as u64) } else { json!(offset) },
            })));
            blob_order.push(*i);
            offset += js_number(get(img, "len"));
        }
        let both = mode == "fill+line";
        let fill_f = js_number(get(layer, if both { "fillSpeed" } else { "speed" }));
        // ---- Bahnen in mm, Richtung/Startpunkt von Hand (cutplan.rs) ----
        let mut raws: Vec<(&Value, bool, Vec<Pt>, Value, usize)> = vec![];
        for (i, s) in list {
            for p in crate::jsmath::with_window(|| shapes::shape_to_paths(s)) {
                if p.pts.len() < 2 {
                    continue;
                }
                let raw: Vec<Pt> = p.pts.iter().map(|q| Pt { x: q.x / PX, y: q.y / PX }).collect();
                raws.push((s, p.closed, raw, shape_cut_data(s), *i));
            }
        }
        // je Linie: ihre Punkte und zu welcher geschlossenen Kontur sie gehört (der Ausgleich kann eine Kontur teilen)
        let kerf = kerf_of(layer);
        let lines: Vec<(Vec<Pt>, usize)> = raws
            .iter()
            .filter(|r| r.1)
            .enumerate()
            .flat_map(|(i, r)| {
                let l = match &nest {
                    Some(n) if has_line && kerf != 0.0 && !truthy(get(r.0, "foldLine")) => {
                        let px: Vec<shapes::Pt> = r.2.iter().map(|q| shapes::Pt { x: q.x * PX, y: q.y * PX }).collect();
                        grown(&r.2, if n.hole(&px) { -kerf } else { kerf })
                    }
                    _ => vec![r.2.clone()],
                };
                l.into_iter().map(move |p| (p, i))
            })
            .collect();
        let cuts: Vec<&Value> = raws.iter().filter(|r| r.1).map(|r| &r.3).collect();
        let rust_closed: Vec<Value> = lines.iter().map(|(p, i)| json!({ "pts": plain(p), "cut": cuts[*i] })).collect();
        let rust_open: Vec<Value> = raws
            .iter()
            .filter(|r| !r.1)
            .map(|r| json!([plain(&r.2), cut_dir_of(r.0)]))
            .collect();
        let (mut closed, mut open): (Vec<(Vec<Pt>, &Value, usize)>, Vec<(Vec<Pt>, bool, &Value, usize)>) = (vec![], vec![]);
        for (s, is_closed, raw, cut, i) in &raws {
            // wie im Fenster über JSON: eine Zahl, die keine ist, kommt als null an und passt nicht
            let parsed: cutplan::ShapeCut = serde_json::from_value(cut.clone()).map_err(|e| format!("applyCuts: {e}"))?;
            let pts: Vec<Pt> = serde_json::from_value(plain(raw)).map_err(|e| format!("applyCuts: {e}"))?;
            let applied = cutplan::apply_cut(pts, *is_closed, &parsed);
            if applied.len() < 2 {
                return Err("applyCuts: no usable answer".into());
            }
            if *is_closed {
                closed.push((applied, s, *i));
            } else {
                open.push((applied, cut_dir_of(s).is_some(), s, *i));
            }
        }
        // ---- Linie: Freischnitt und Haltestege je Kontur, kleine (innere) Konturen zuerst, offene Linien am Anfang ----
        let mut start_in_tab = 0usize;
        let mut paths: Vec<(usize, Value)> = vec![];
        if has_line {
            let mut input = json!({ "leadIn": lg("leadIn"), "closed": rust_closed, "open": rust_open });
            // Schnitte der anderen Ebenen: Liegt ein Loch auf einer eigenen, gehört der Einstich trotzdem ins Loch
            if js_number(get(layer, "leadIn")) > 0.0 {
                let cuts_too = |l: &Value| is_line(l) && dose(l) >= 0.5 * dose(layer);
                let other: Vec<(&Value, bool)> = order
                    .iter()
                    .enumerate()
                    .filter(|(i, g)| *i != li && cuts_too(&g.0))
                    .flat_map(|(_, g)| g.1.iter().map(|s| (s.1, true)))
                    .chain(left_out.iter().filter(|x| cuts_too(&x.1)).map(|x| (x.0, true)))
                    .chain(milled.iter().map(|s| (s, true)))
                    .collect();
                let other = Nest::new(&other).0;
                if !other.is_empty() {
                    input["other"] = other.iter().map(|(_, p)| plain(&p.iter().map(|q| Pt { x: q.x / PX, y: q.y / PX }).collect::<Vec<_>>())).collect();
                }
            }
            let parsed: cutplan::LaserIn = serde_json::from_value(input.clone()).map_err(|e| format!("laserPlan: {e}"))?;
            let r = cutplan::laser_plan(&parsed);
            if r.closed.len() != lines.len() {
                return Err("laserPlan: no usable answer".into());
            }
            start_in_tab = r.start_in_tab;
            for (pts, fixed, s, i) in &open {
                let mut p = json!({ "pts": xy_list(pts, &mut ok), "closed": false, "lead": null, "runs": null, "reversible": !fixed, "freeStart": false });
                // trennt das Teil ab (Rohr-Ende): kommt nach allem anderen
                if let Some(n) = get(s, "partOff").and_then(Value::as_f64).filter(|n| *n > 0.0) {
                    p["partOff"] = json!(n);
                }
                paths.push((*i, p));
            }
            let mut plans: Vec<(f64, usize, Value)> = r
                .closed
                .iter()
                .zip(&lines)
                .map(|(p, (_, i))| {
                    let (pts, s, shape) = &closed[*i];
                    let area = polygon_area(&pts.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>()).abs();
                    let runs = p.runs.as_ref().map(|rs| rs.iter().map(|r| xy_list(r, &mut ok)).collect::<Vec<_>>());
                    let lead = p.lead.as_ref().map(|q| xy(q, &mut ok));
                    (area, *shape, json!({ "pts": xy_list(&p.pts, &mut ok), "closed": true, "lead": lead, "runs": runs, "reversible": false, "freeStart": !has_cut_start(s) }))
                })
                .collect();
            plans.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            paths.extend(plans.into_iter().map(|p| (p.1, p.2)));
            // Teil für Teil: Eine gemeinsame Linie schneidet das Teil, das zuerst drankommt
            paths.sort_by_key(|p| rank_of[p.0]);
            if truthy(get(settings, "shareCuts")) {
                share(&mut paths);
            }
            if record {
                rec.push(json!({ "input": input, "out": serde_json::to_value(&r).map_err(|e| e.to_string())? }));
            }
        }
        let rad = |deg: f64| (deg * std::f64::consts::PI) / 180.0;
        let angle = js_number(get(layer, "angle"));
        let mode_name = text(tx, &format!("laser.mode.{mode}"));
        let head = fill(
            &text(tmm, "lgc.layer"),
            &[
                ("i", js_num((li + 1) as f64)),
                // `gcName`: Name für den Kommentar, wenn die Steuerung den der Oberfläche nicht lesen kann (shipnames.rs)
                ("name", get(layer, "gcName").or(get(layer, "name")).map(js_string).unwrap_or_else(|| "undefined".into())),
                ("mode", mode_name),
                ("p", get(layer, "power").map(js_string).unwrap_or_else(|| "undefined".into())),
                ("f", get(layer, "speed").map(js_string).unwrap_or_else(|| "undefined".into())),
                ("x", get(layer, "passes").map(js_string).unwrap_or_else(|| "undefined".into())),
            ],
        );
        let scan = match get(layer, "scanMm") {
            Some(v) if !v.is_null() => v.clone(),
            _ => n(scan_offset_at(get(settings, "scanOffsets"), fill_f), &mut ok),
        };
        let fill_kind = match get(layer, "fillKind") {
            None | Some(Value::Null) => String::new(),
            Some(v) => js_string(v),
        };
        let z_step = Some(js_number(get(layer, "zStep"))).filter(|z| z.is_finite()).unwrap_or(0.0);
        let corners = [
            win::cos(rad(angle)),
            win::sin(rad(angle)),
            win::cos(rad(angle + 90.0)),
            win::sin(rad(angle + 90.0)),
        ]
        .map(|v| n(v, &mut ok));
        let [ca, sa, ca90, sa90] = corners;
        // ohne Aufteilung ein Block mit allem, sonst einer je Stück, das auf dieser Ebene etwas hat
        let ranks: std::collections::BTreeSet<usize> = list.iter().map(|(i, _)| rank_of[*i]).collect();
        let sorted = |l: Vec<(usize, Value)>| {
            let mut by: std::collections::HashMap<usize, Vec<Value>> = Default::default();
            l.into_iter().for_each(|(i, v)| by.entry(rank_of[i]).or_default().push(v));
            by
        };
        let (mut images, mut paths) = (sorted(images), sorted(paths));
        for (nth, &rank) in ranks.iter().enumerate() {
            let here = |i: usize| rank_of[i] == rank;
            let closed_json: Vec<Value> = closed.iter().filter(|c| here(c.2)).map(|(p, _, _)| xy_list(p, &mut ok)).collect();
            let mut block = json!({
                // Überschrift der Ebene (mit ihrem Namen) fertig als Kommentar; alle anderen Kommentare setzt Rust aus `texts`
                "head": format!("({})", ascii(&head)),
                "name": get(layer, "name").map(js_string).unwrap_or_else(|| "undefined".into()),
                "hasFill": has_fill, "hasLine": has_line, "both": both,
                "power": lg("power"), "speed": lg("speed"), "fillPower": lg("fillPower"), "fillSpeed": lg("fillSpeed"), "passes": lg("passes"),
                "scanMm": scan,
                "zOff": fin(get(layer, "zOff")), "air": truthy(get(layer, "air")), "interval": lg("interval"),
                "fillKind": fill_kind,
                "ca": ca, "sa": sa, "ca90": ca90, "sa90": sa90,
                "overcut": fin(get(layer, "overcut")), "zStep": z_step,
                "thickness": fin(get(layer, "thickness")),
                "images": images.remove(&rank).unwrap_or_default(),
                "closed": closed_json, "open": open.iter().filter(|o| here(o.3)).count(),
                "paths": paths.remove(&rank).unwrap_or_default(),
                "startInTab": if nth == 0 { start_in_tab } else { 0 },
            });
            if split.is_some() {
                block["nr"] = json!(li + 1);
            }
            out_layers.push((rank, block));
        }
    }
    if let Some(p) = &split {
        out_layers.sort_by_key(|b| b.0); // stabil: im Stück bleibt die Reihenfolge der Ebenen
        let mut last = None;
        for (rank, block) in &mut out_layers {
            if last.replace(*rank) == Some(*rank) {
                continue;
            }
            // Überschrift des Stücks
            let before = usize::from(p.first);
            let t = if *rank < before {
                text(tmm, "lgc.partRest")
            } else {
                fill(&text(tmm, "lgc.part"), &[("i", (*rank + 1 - before).to_string()), ("n", (p.list.len() - before).to_string())])
            };
            block["part"] = json!(format!("({})", ascii(&t)));
        }
    }
    let sb = |k: &str| truthy(get(settings, k));
    let sg = |k: &str| get(settings, k).cloned().unwrap_or(Value::Null);
    let texts: Map<String, Value> = tmm
        .iter()
        .filter(|(k, _)| !["lgc.layer", "lgc.image", "lgc.part", "lgc.partRest"].contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), json!(ascii(v.as_str().unwrap_or(k)))))
        .collect();
    let job = json!({
        "version": JOB_VERSION,
        "sMax": sg("sMax"), "dynamic": sb("dynamic"), "avoidCut": sb("avoidCut"), "optimizeOrder": sb("optimizeOrder"),
        // Ecken-Leistung nur ohne M4 (mit M4 regelt das Board selbst)
        "corner": if sb("cornerPower") && !sb("dynamic") { json!({ "accel": sg("cornerAccel"), "deviation": 0.02, "minPct": sg("cornerMin") }) } else { Value::Null },
        // Arbeitsfläche: Umwege bleiben darauf (ohne Angabe keine Grenze)
        "bed": get(a, "bed").cloned().unwrap_or(Value::Null),
        // Fokus-Leiter der Testkarte: der Job fährt Z von selbst
        "zJob": shapes_in.iter().any(|s| js_number(get(s, "laserOverride").and_then(|o| get(o, "zOff"))) > 0.0),
        "layers": out_layers.into_iter().map(|b| b.1).collect::<Vec<_>>(),
        "texts": texts,
        "warnTexts": get(a, "warnTexts").cloned().unwrap_or(json!({})),
    });
    let mut r = if ok {
        json!({ "job": job, "blobOrder": blob_order })
    } else {
        json!({ "no": "a value is not a number" })
    };
    if record {
        r["record"] = json!(rec);
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
        let p = |x: f64, y: f64| json!({ "x": x * PX, "y": y * PX });
        json!({ "type": "polyline", "closed": true, "points": [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)] })
    }
    fn layer(id: &str, mode: &str) -> Value {
        json!({ "id": id, "name": format!("Ebene {id}"), "mode": mode, "power": 80, "speed": 1000, "fillPower": 40, "fillSpeed": 3000,
                "passes": 1, "interval": 0.1, "angle": 0, "fillKind": "lines", "air": false, "leadIn": 0, "overcut": 0, "zStep": 0, "thickness": 0 })
    }
    fn args(shapes: Vec<Value>) -> Value {
        json!({ "shapes": shapes, "layers": [layer("L1", "line"), layer("L2", "fill")], "active": null,
                "settings": { "sMax": 1000, "dynamic": true, "avoidCut": false, "optimizeOrder": true, "cornerPower": false, "scanOffsets": [] },
                "tmm": { "lgc.layer": "Ebene {i}: {name} ({mode}) {p}% F{f} x{x}", "gc.end": "Ende" }, "t": { "laser.mode.line": "Linie" }, "warnTexts": {} })
    }

    #[test]
    fn the_cut_width_is_made_up_for_outside_and_in_holes() {
        let on = |mut s: Value, l: &str| {
            s["laserLayerId"] = json!(l);
            s
        };
        let size = |p: &Value| {
            let v = |i: usize| p["pts"].as_array().unwrap().iter().map(|q| q[i].as_f64().unwrap()).fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)));
            [v(0).0, v(1).0, v(0).1, v(1).1].map(|x| (x * 1000.0).round() / 1000.0)
        };
        // Loch auf eigener Ebene, darin wieder ein Teil; dieselbe Außenlinie liegt doppelt da
        let shapes = vec![on(rect(0.0, 0.0, 50.0, 50.0), "L1"), on(rect(10.0, 10.0, 40.0, 40.0), "L3"), on(rect(20.0, 20.0, 30.0, 30.0), "L1"), on(rect(0.0, 0.0, 50.0, 50.0), "L3")];
        let mut a = args(shapes);
        a["layers"] = json!([layer("L1", "line"), layer("L3", "line"), layer("L2", "fill")]);
        let before = run(&a).unwrap();
        a["layers"][0]["kerfOff"] = json!(0);
        assert_eq!(run(&a).unwrap(), before);
        a["layers"][0]["kerfOff"] = json!(0.1);
        a["layers"][1]["kerfOff"] = json!(0.1);
        let r = run(&a).unwrap();
        let p = |l: usize, i: usize| size(&r["job"]["layers"][l]["paths"][i]);
        assert_eq!((p(0, 0), p(0, 1)), ([19.9, 19.9, 30.1, 30.1], [-0.1, -0.1, 50.1, 50.1]));
        assert_eq!((p(1, 0), p(1, 1)), ([10.1, 10.1, 39.9, 39.9], [-0.1, -0.1, 50.1, 50.1]));
        // nur eine Ebene mit Ausgleich: die andere bleibt, wie sie ist
        a["layers"][0]["kerfOff"] = json!(0);
        let r = run(&a).unwrap();
        assert_eq!(size(&r["job"]["layers"][0]["paths"][1]), [0.0, 0.0, 50.0, 50.0]);
        // Loch schmaler als der Strahl: bleibt auf seiner Linie
        assert_eq!(grown(&[Pt { x: 0.0, y: 0.0 }, Pt { x: 0.1, y: 0.0 }, Pt { x: 0.1, y: 0.1 }, Pt { x: 0.0, y: 0.1 }], -0.2).len(), 1);
    }

    #[test]
    fn layers_in_list_order_small_contours_first() {
        let mut big = rect(0.0, 0.0, 50.0, 50.0);
        big["laserLayerId"] = json!("L1");
        let mut fill_s = rect(60.0, 0.0, 70.0, 10.0);
        fill_s["laserLayerId"] = json!("L2");
        let r = run(&args(vec![fill_s, big, rect(10.0, 10.0, 20.0, 20.0)])).unwrap();
        let ls = r["job"]["layers"].as_array().unwrap();
        assert_eq!(ls.len(), 2);
        assert_eq!(ls[0]["head"], "(Ebene 1: Ebene L1 Linie 80% F1000 x1)");
        // kleine Kontur zuerst
        let paths = ls[0]["paths"].as_array().unwrap();
        assert_eq!(paths[0]["pts"][0], json!([10.0, 10.0]));
        assert_eq!(ls[1]["paths"], json!([]));
        assert_eq!(ls[1]["hasFill"], true);
        let parsed: crate::lasergcode::Job = serde_json::from_value(r["job"].clone()).unwrap();
        assert_eq!(parsed.layers.len(), 2);
    }

    #[test]
    fn neighbours_share_a_cut_only_when_asked() {
        let shapes = vec![rect(0.0, 0.0, 40.0, 30.0), rect(40.0, 0.0, 80.0, 30.0)];
        let mut a = args(shapes);
        let before = run(&a).unwrap();
        assert!(before["job"]["layers"][0]["paths"].as_array().unwrap().iter().all(|p| p["runs"].is_null()));
        a["settings"]["shareCuts"] = json!(true);
        let r = run(&a).unwrap();
        let p = r["job"]["layers"][0]["paths"].as_array().unwrap().clone();
        assert!(p[0]["runs"].is_null());
        assert_eq!(p[1]["runs"], json!([[[40.0, 0.0], [80.0, 0.0], [80.0, 30.0], [40.0, 30.0]]]));
        let parsed: crate::lasergcode::Job = serde_json::from_value(r["job"].clone()).unwrap();
        assert!(crate::lasergcode::generate(&parsed, &[]).is_ok());
    }

    #[test]
    fn scan_offset_between_points() {
        let pts = json!([{ "speed": 1000, "mm": 0.1 }, { "speed": 3000, "mm": 0.3 }]);
        assert_eq!(scan_offset_at(Some(&pts), 500.0), 0.1);
        assert!((scan_offset_at(Some(&pts), 2000.0) - 0.2).abs() < 1e-12);
        assert_eq!(scan_offset_at(Some(&pts), 9000.0), 0.3);
        assert_eq!(scan_offset_at(None, 9000.0), 0.0);
    }

    #[test]
    fn test_card_stages_last_and_image_offsets() {
        let mut a = rect(0.0, 0.0, 5.0, 5.0);
        a["laserOverride"] = json!({ "power": 50, "speed": 500, "stage": 2 });
        let mut b = rect(10.0, 0.0, 15.0, 5.0);
        b["laserOverride"] = json!({ "power": 60, "speed": 500, "stage": 1 });
        let img = |x: f64| {
            json!({ "type": "image", "laserLayerId": "L2", "source": "Foto (1).png",
                    "points": [{ "x": x, "y": 0 }, { "x": x + 20.0, "y": 0 }, { "x": x + 20.0, "y": 10 }, { "x": x, "y": 10 }],
                    "img": { "gw": 10, "gh": 5, "gray": false, "len": 50, "overscan": 2, "minPower": null } })
        };
        let mut ar = args(vec![a, rect(30.0, 0.0, 35.0, 5.0), b, img(0.0), img(40.0)]);
        ar["tmm"]["lgc.image"] = json!("Bild {name} {rows}");
        let r = run(&ar).unwrap();
        let ls = r["job"]["layers"].as_array().unwrap();
        let names: Vec<&str> = ls.iter().map(|l| l["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Ebene L1", "Ebene L2", "Ebene L1", "Ebene L1"]);
        assert!(ls[2]["head"].as_str().unwrap().contains("60%"));
        let ims = ls[1]["images"].as_array().unwrap();
        assert_eq!(ims[0]["comment"], "(Bild Foto 1.png {rows})");
        assert_eq!(ims[1]["offset"], json!(50));
        assert_eq!(ims[1]["ex"], json!([10.0, 0.0]));
        assert_eq!(r["blobOrder"], json!([3, 4]));
    }

    fn sized(p: &Value) -> [f64; 4] {
        let v = |i: usize| p["pts"].as_array().unwrap().iter().map(|q| q[i].as_f64().unwrap()).fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)));
        [v(0).0, v(1).0, v(0).1, v(1).1].map(|x| (x * 1000.0).round() / 1000.0)
    }
    /// The outline of the part is on a layer that is not lasered now, or it is milled: the hole is still a hole
    #[test]
    fn a_hole_stays_a_hole_when_its_outline_is_left_out() {
        let on = |mut s: Value, l: &str| {
            s["laserLayerId"] = json!(l);
            s
        };
        let hole = || vec![on(rect(10.0, 10.0, 20.0, 20.0), "L1")];
        let outer = on(rect(0.0, 0.0, 50.0, 50.0), "L3");
        let mut a = args(hole());
        a["layers"] = json!([layer("L1", "line"), layer("L3", "line"), layer("L2", "fill")]);
        a["layers"][0]["kerfOff"] = json!(0.1);
        let first = |a: &Value| sized(&run(a).unwrap()["job"]["layers"][0]["paths"][0]);
        assert_eq!(first(&a), [9.9, 9.9, 20.1, 20.1], "alone it is a part");
        for key in ["around", "milled"] {
            let mut b = a.clone();
            b[key] = json!([outer]);
            assert_eq!(first(&b), [10.1, 10.1, 19.9, 19.9], "{key}");
        }
        // a filled area around it is no cut
        let mut b = a.clone();
        b["around"] = json!([on(rect(0.0, 0.0, 50.0, 50.0), "L2")]);
        assert_eq!(first(&b), [9.9, 9.9, 20.1, 20.1]);
    }
    /// Run-up of a hole on its own layer: it burns into the waste inside the hole, not into the part. An engraved frame around
    /// parts changes nothing
    #[test]
    fn the_run_up_of_a_hole_on_its_own_layer_stays_inside() {
        let on = |mut s: Value, l: &str| {
            s["laserLayerId"] = json!(l);
            s
        };
        let mut a = args(vec![on(rect(10.0, 10.0, 30.0, 30.0), "L1"), on(rect(0.0, 0.0, 50.0, 50.0), "L3")]);
        a["layers"] = json!([layer("L1", "line"), layer("L3", "line"), layer("L2", "fill")]);
        a["layers"][0]["leadIn"] = json!(3);
        let from = |a: &Value| run(a).unwrap()["job"]["layers"][0]["paths"][0]["lead"].clone();
        let inside = |a: &Value| {
            let p = from(a);
            let at = |i: usize| p[i].as_f64().unwrap_or_else(|| panic!("no run-up: {p}"));
            (10.0..=30.0).contains(&at(0)) && (10.0..=30.0).contains(&at(1))
        };
        assert!(inside(&a), "{}", from(&a));
        let mut b = a.clone();
        b["shapes"].as_array_mut().unwrap().pop();
        assert!(!inside(&b), "alone it is a part, the run-up lies outside: {}", from(&b));
        for key in ["around", "milled"] {
            let mut c = b.clone();
            c[key] = json!([on(rect(0.0, 0.0, 50.0, 50.0), "L3")]);
            assert!(inside(&c), "{key}");
        }
        // the frame only engraves: a tenth of the energy
        a["layers"][1]["power"] = json!(8);
        assert_eq!(run(&a).unwrap()["job"]["layers"][0], run(&b).unwrap()["job"]["layers"][0]);
    }

    /// Two tags beside each other, each with an engraved field, a hole and an outline (layers: engrave, cut)
    fn tags() -> Value {
        let on = |mut s: Value, l: &str| {
            s["laserLayerId"] = json!(l);
            s
        };
        let mut shapes = vec![];
        for x in [0.0, 60.0] {
            shapes.push(on(rect(x, 0.0, x + 50.0, 30.0), "L1"));
            shapes.push(on(rect(x + 10.0, 10.0, x + 30.0, 20.0), "L2"));
            shapes.push(on(rect(x + 3.0, 3.0, x + 6.0, 6.0), "L1"));
        }
        let mut a = args(shapes);
        a["layers"] = json!([layer("L2", "fill"), layer("L1", "line")]);
        a["settings"]["partByPart"] = json!(true);
        a["tmm"]["lgc.part"] = json!("--- Teil {i}/{n} ---");
        a["tmm"]["lgc.partRest"] = json!("--- vorab ---");
        a["tmm"]["lgc.header"] = json!("{n} Ebenen");
        a
    }
    fn off(a: &Value) -> Value {
        let mut b = a.clone();
        b["settings"]["partByPart"] = json!(false);
        b
    }
    /// the blocks as "heading of the part|layer"
    fn blocks(r: &Value) -> Vec<String> {
        r["job"]["layers"].as_array().unwrap().iter().map(|l| format!("{}|{}", l["part"].as_str().unwrap_or(""), l["name"].as_str().unwrap().replace("Ebene ", ""))).collect()
    }
    fn code(a: &Value) -> crate::lasergcode::Output {
        let r = run(a).unwrap();
        let len = r["job"]["layers"].as_array().unwrap().iter().flat_map(|l| l["images"].as_array().unwrap()).map(|i| i["offset"].as_u64().unwrap() + i["gw"].as_u64().unwrap() * i["gh"].as_u64().unwrap()).max().unwrap_or(0);
        crate::lasergcode::generate(&serde_json::from_value(r["job"].clone()).unwrap(), &vec![1u8; len as usize]).unwrap()
    }

    /// issue #44: engrave 1, cut 1, engrave 2, cut 2 instead of engrave 1 and 2, cut 1 and 2
    #[test]
    fn part_by_part_every_part_is_finished_before_the_next() {
        let mut a = tags();
        let r = run(&a).unwrap();
        assert_eq!(blocks(&r), ["(--- Teil 1/2 ---)|L2", "|L1", "(--- Teil 2/2 ---)|L2", "|L1"]);
        let ls = r["job"]["layers"].as_array().unwrap();
        assert_eq!(ls.iter().map(|l| l["nr"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 2, 1, 2]);
        // the same heads as before (live values look for them), the hole before the outline
        assert_eq!(ls[0]["head"], run(&off(&a)).unwrap()["job"]["layers"][0]["head"]);
        assert_eq!((sized(&ls[1]["paths"][0]), sized(&ls[1]["paths"][1])), ([3.0, 3.0, 6.0, 6.0], [0.0, 0.0, 50.0, 30.0]));
        assert_eq!((sized(&ls[3]["paths"][0]), sized(&ls[3]["paths"][1])), ([63.0, 3.0, 66.0, 6.0], [60.0, 0.0, 110.0, 30.0]));

        // nothing is lost, nothing twice: the same burning moves in another order
        a["settings"]["optimizeOrder"] = json!(false);
        let burn = |g: &str| {
            let mut l: Vec<String> = g.lines().filter(|l| l.starts_with("G1")).map(String::from).collect();
            l.sort();
            l
        };
        let (on, was) = (code(&a).gcode, code(&off(&a)).gcode);
        assert!(burn(&on).len() > 100 && burn(&on) == burn(&was) && on != was);
        assert!(on.contains("(2 Ebenen)") && was.contains("(2 Ebenen)"));
        // the left tag is done before the right one starts
        let xs: Vec<f64> = on.lines().filter(|l| l.starts_with("G1") && !l.contains("S0")).filter_map(|l| l.split(' ').find_map(|w| w.strip_prefix('X')?.parse().ok())).collect();
        let turn = xs.iter().position(|x| *x > 55.0).unwrap();
        assert!(turn > 0 && xs[turn..].iter().all(|x| *x > 55.0));
    }

    #[test]
    fn part_by_part_off_or_nothing_to_split_changes_nothing() {
        let a = tags();
        let mut none = a.clone();
        none["settings"].as_object_mut().unwrap().remove("partByPart");
        assert_eq!(run(&off(&a)).unwrap(), run(&none).unwrap());
        assert!(run(&none).unwrap()["job"]["layers"].as_array().unwrap().iter().all(|l| l.get("part").is_none() && l.get("nr").is_none()));
        // one part, a test card, a tube with its end cut
        let mut one = a.clone();
        one["shapes"].as_array_mut().unwrap().truncate(3);
        let mut card = a.clone();
        card["shapes"][1]["laserOverride"] = json!({ "power": 50, "speed": 500, "stage": 1 });
        let mut tube = a.clone();
        tube["shapes"][0]["partOff"] = json!(1);
        for (i, b) in [one, card, tube].iter().enumerate() {
            assert_eq!(run(b).unwrap(), run(&off(b)).unwrap(), "{i}");
        }
    }

    /// plates in one group are one part; engraving across both comes before all parts; a scored line (weak) is no cut
    #[test]
    fn part_by_part_groups_and_engravings_across_parts() {
        let mut a = tags();
        for i in 0..6 {
            a["shapes"][i]["groupId"] = json!("g1");
        }
        let mut third = rect(120.0, 0.0, 150.0, 30.0);
        third["laserLayerId"] = json!("L1");
        a["shapes"].as_array_mut().unwrap().push(third);
        assert_eq!(blocks(&run(&a).unwrap()), ["(--- Teil 1/2 ---)|L2", "|L1", "(--- Teil 2/2 ---)|L1"]);

        let mut a = tags();
        let mut score = layer("L3", "line");
        score["power"] = json!(10);
        a["layers"].as_array_mut().unwrap().insert(1, score);
        let mut across = rect(35.0, 22.0, 80.0, 25.0);
        across["laserLayerId"] = json!("L3");
        a["shapes"].as_array_mut().unwrap().push(across);
        let r = run(&a).unwrap();
        assert_eq!(blocks(&r), ["(--- vorab ---)|L3", "(--- Teil 1/2 ---)|L2", "|L1", "(--- Teil 2/2 ---)|L2", "|L1"]);
        let g = code(&a).gcode;
        let at = |t: &str| g.find(t).unwrap_or_else(|| panic!("{t}"));
        assert!(g.contains("(3 Ebenen)") && at("vorab") < at("Teil 1/2") && at("Teil 1/2") < at("Teil 2/2"));
    }

    /// a common line is cut with the part that comes first, whatever its size
    #[test]
    fn part_by_part_the_first_part_cuts_the_common_line() {
        let mut a = tags();
        a["shapes"] = json!([rect(0.0, 0.0, 40.0, 30.0), rect(40.0, 0.0, 70.0, 30.0)]);
        a["layers"].as_array_mut().unwrap().remove(0);
        a["settings"]["shareCuts"] = json!(true);
        a["settings"]["optimizeOrder"] = json!(false);
        let r = run(&a).unwrap();
        let ls = r["job"]["layers"].as_array().unwrap();
        assert_eq!(blocks(&r), ["(--- Teil 1/2 ---)|L1", "(--- Teil 2/2 ---)|L1"]);
        assert_eq!((sized(&ls[0]["paths"][0]), &ls[0]["paths"][0]["runs"]), ([0.0, 0.0, 40.0, 30.0], &Value::Null));
        assert_eq!(ls[1]["paths"][0]["runs"], json!([[[40.0, 0.0], [70.0, 0.0], [70.0, 30.0], [40.0, 30.0]]]));
    }

    /// pictures keep their place in the data; run-up, cut width and tabs are the ones of the whole layer
    #[test]
    fn part_by_part_pictures_and_run_up_stay_the_same() {
        let mut a = tags();
        for (k, x) in [(1, 60.0), (4, 0.0)] {
            let p = |x: f64, y: f64| json!({ "x": x * PX, "y": y * PX });
            // drawn the other way round: the first picture lies on the second tag
            a["shapes"][k] = json!({ "type": "image", "laserLayerId": "L2", "source": "a.png", "points": [p(x + 10.0, 20.0), p(x + 20.0, 20.0), p(x + 20.0, 10.0), p(x + 10.0, 10.0)],
                "img": { "gw": 10, "gh": 5, "gray": false, "len": 50, "overscan": 2, "minPower": null } });
        }
        a["layers"][1]["leadIn"] = json!(1);
        a["layers"][1]["kerfOff"] = json!(0.1);
        let (r, was) = (run(&a).unwrap(), run(&off(&a)).unwrap());
        assert_eq!(r["blobOrder"], was["blobOrder"]);
        let ls = r["job"]["layers"].as_array().unwrap();
        assert_eq!((&ls[0]["images"][0]["offset"], &ls[2]["images"][0]["offset"]), (&json!(50), &json!(0)));
        let all = |r: &Value| {
            let mut l: Vec<String> = r["job"]["layers"].as_array().unwrap().iter().flat_map(|l| l["paths"].as_array().unwrap()).map(|p| p.to_string()).collect();
            l.sort();
            l
        };
        assert!(all(&r) == all(&was) && all(&r).len() == 4 && all(&r).iter().all(|p| !p.contains("\"lead\":null")));
        assert!(code(&a).gcode.contains("Teil 2/2"));
    }

    /// air stays on from block to block, own lines run only when the layer changes, a hint comes once
    #[test]
    fn part_by_part_air_own_lines_and_hints() {
        let mut a = tags();
        a["settings"]["optimizeOrder"] = json!(false);
        a["warnTexts"]["lgw.openNoFill"] = json!("{name}: {n} offen");
        for x in [5.0, 65.0] {
            let mut open = rect(x, 25.0, x + 5.0, 26.0);
            open["closed"] = json!(false);
            open["laserLayerId"] = json!("L2");
            a["shapes"].as_array_mut().unwrap().push(open);
        }
        for l in 0..2 {
            a["layers"][l]["air"] = json!(true);
        }
        let o = code(&a);
        let count = |g: &str, w: &str| g.lines().filter(|l| l.starts_with(w)).count();
        assert_eq!((count(&o.gcode, "M8"), count(&o.gcode, "M9")), (1, 1));
        assert_eq!(o.warnings.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["Ebene L2: 2 offen"]);
        assert_eq!(code(&off(&a)).warnings.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["Ebene L2: 2 offen"]);
        // air only while cutting: on and off for every part
        a["layers"][0]["air"] = json!(false);
        let g = code(&a).gcode;
        assert_eq!((count(&g, "M8"), count(&g, "M9")), (2, 2));
        assert!(g.rfind("M9").unwrap() > g.rfind("M8").unwrap());
    }

    /// "around cut-out parts": the way to the next engraving goes around the part that is already loose
    #[test]
    fn part_by_part_the_way_to_the_next_engraving_avoids_loose_parts() {
        // three in a row, the third drawn first: from the first to the third lies the second
        let mut a = tags();
        let on = |mut s: Value, l: &str| {
            s["laserLayerId"] = json!(l);
            s
        };
        let mut shapes = vec![];
        for x in [60.0, 0.0, 120.0] {
            shapes.push(on(rect(x, 0.0, x + 50.0, 30.0), "L1"));
            shapes.push(on(rect(x + 10.0, 10.0, x + 30.0, 20.0), "L2"));
        }
        a["shapes"] = json!(shapes);
        a["settings"]["optimizeOrder"] = json!(false);
        a["tmm"]["gc.avoid"] = json!("Umweg");
        let plain = code(&a).gcode;
        a["settings"]["avoidCut"] = json!(true);
        let g = code(&a).gcode;
        assert!(!plain.contains("Umweg"));
        let third = g.find("Teil 3/3").unwrap();
        let cut = g[third..].find("Ebene 2").unwrap();
        assert!(g[third..third + cut].contains("(Umweg)"), "{}", &g[third..third + 400]);
        assert!(g.lines().filter(|l| l.contains("Umweg")).all(|l| l.starts_with("G0 ") && l.contains(" S0 ")));
    }

    /// Time for a full sheet (not in the normal run)
    #[test]
    #[ignore]
    fn speed_of_part_by_part() {
        let mut shapes = vec![];
        for k in 0..400 {
            let (x, y) = ((k % 20) as f64 * 40.0, (k / 20) as f64 * 40.0);
            let ring = |r: f64, n: usize, cx: f64, cy: f64, l: &str| {
                let pts: Vec<Value> = (0..n).map(|i| (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| json!({ "x": (cx + r * c) * PX, "y": (cy + r * s) * PX })).collect();
                json!({ "type": "polyline", "closed": true, "points": pts, "laserLayerId": l })
            };
            shapes.push(ring(18.0, 1500, x, y, "L1"));
            for i in 0..12 {
                shapes.push(ring(1.0, 60, x - 11.0 + 2.0 * i as f64, y, "L2"));
            }
        }
        let mut a = tags();
        a["shapes"] = json!(shapes);
        for b in [off(&a), a] {
            let t = std::time::Instant::now();
            let r = run(&b).unwrap();
            println!("{} blocks {} ms", r["job"]["layers"].as_array().unwrap().len(), t.elapsed().as_millis());
        }
    }
}
