//! ZEICHNUNG NEU EINLESEN, ANWENDEN – Zwilling von `applyPlan` in `src/reimportApply.ts`: den Plan (aus reimport.rs bzw.
//! reimportMatch.ts) ausführen – gleiche und geänderte Formen bekommen die Geometrie der Datei (Stege und Startpunkt
//! wandern mit), weggefallene Formen und ihre verknüpften Kopien gehen, neue Formen kommen an ihren Platz in der
//! Reihenfolge der Datei (mit Gruppe, Rahmen und Herkunfts-Notiz ihres Teils, auch in jede verknüpfte Kopie), danach
//! folgen die verknüpften Kopien.
//!
//! Neue Kennungen erzeugt im Fenster `newId()` (Zufall). Damit der Vergleich genau ist, gibt das Fenster die Reihe der
//! Kennungen mit, die es benutzt hat (`ids`); Rust nimmt sie in derselben Reihenfolge. Ob eine Liste geändert ist, sagt im
//! Fenster die Objekt-Identität – hier ein Merker je Form, woher sie stammt.
//! Nur Vergleich: übernommen wird das Ergebnis des Fensters. Fälle: `tests/fixtures/reimportapply-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::linkedcopies::{canon, clean_mat, compose, invert, is_linked, js_json, link_of, materialize, placement_of, source_stamp, without_link, Mat, IDENT};
use crate::reimport::{apply_similar, clean_imp, stamp_import, Imp};
use crate::shapes::{is_closed_shape, shape_to_paths, Pt};
use crate::twosided::js_to_number;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const GEOMETRY: [&str; 12] = ["type", "points", "closed", "x", "y", "w", "h", "midX", "midY", "rotation", "bez", "textPath"];

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn js_str(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(x) => crate::twosided::js_string(x),
    }
}
/// eine Abbildung aus JSON (Zahlen, sonst NaN)
fn mat_of(v: Option<&Value>) -> Mat {
    let mut m = [f64::NAN; 6];
    if let Some(a) = v.and_then(|x| x.as_array()) {
        for (i, x) in a.iter().take(6).enumerate() {
            m[i] = x.as_f64().unwrap_or(f64::NAN);
        }
    }
    m
}

// ---- Punkt bei einem Anteil, Anteil eines Punkts (cutSetting.ts) ----

fn point_at_fraction(pts: &[Pt], closed: bool, f: f64) -> Pt {
    let list: Vec<Pt> = if closed && !pts.is_empty() { pts.iter().chain(std::iter::once(&pts[0])).copied().collect() } else { pts.to_vec() };
    let mut total = 0.0;
    for i in 1..list.len() {
        total += hypot2(list[i].x - list[i - 1].x, list[i].y - list[i - 1].y);
    }
    let mut left = mx(0.0, mn(1.0, f)) * total;
    for i in 1..list.len() {
        let l = hypot2(list[i].x - list[i - 1].x, list[i].y - list[i - 1].y);
        if left <= l && l > 0.0 {
            let u = left / l;
            return Pt { x: list[i - 1].x + (list[i].x - list[i - 1].x) * u, y: list[i - 1].y + (list[i].y - list[i - 1].y) * u };
        }
        left -= l;
    }
    list.last().copied().unwrap_or(Pt { x: f64::NAN, y: f64::NAN })
}
fn fraction_at(pts: &[Pt], closed: bool, at: Pt) -> f64 {
    let list: Vec<Pt> = if closed && !pts.is_empty() { pts.iter().chain(std::iter::once(&pts[0])).copied().collect() } else { pts.to_vec() };
    let (mut total, mut run, mut best, mut best_s) = (0.0, 0.0, f64::INFINITY, 0.0);
    for i in 1..list.len() {
        let (a, b) = (list[i - 1], list[i]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l = hypot2(dx, dy);
        let u = if l > 0.0 { mx(0.0, mn(1.0, ((at.x - a.x) * dx + (at.y - a.y) * dy) / (l * l))) } else { 0.0 };
        let d = hypot2(a.x + dx * u - at.x, a.y + dy * u - at.y);
        if d < best {
            best = d;
            best_s = run + u * l;
        }
        run += l;
        total += l;
    }
    if total > 0.0 {
        best_s / total
    } else {
        0.0
    }
}

#[derive(Deserialize)]
pub struct Choices {
    pub changed: bool,
    pub added: bool,
    pub gone: bool,
    #[serde(default)]
    pub skip: Vec<f64>,
    #[serde(default)]
    pub off: Vec<f64>,
    /// [Eintrag, Datei-Form oder "gone"]
    #[serde(default)]
    pub unclear: Vec<(f64, Value)>,
    #[serde(rename = "openNew", default)]
    pub open_new: bool,
}

#[derive(Deserialize)]
pub struct Job {
    pub lists: Vec<Vec<Value>>,
    pub plan: Value,
    pub choices: Choices,
    pub source: String,
    #[serde(default)]
    pub ids: Vec<String>,
}

/// eine Form der Listen und woher sie stammt (Stelle in der Liste vorher; None = neu oder ersetzt)
#[derive(Clone)]
struct Slot {
    s: Value,
    from: Option<usize>,
}

struct Run<'a> {
    plan: &'a Value,
    ids: std::slice::Iter<'a, String>,
}
impl Run<'_> {
    /// newId(): die nächste Kennung aus der Reihe des Fensters
    fn new_id(&mut self) -> String {
        self.ids.next().cloned().unwrap_or_else(|| "?".into())
    }
    fn cluster(&self, c: usize) -> Option<&Value> {
        self.plan["clusters"].get(c).filter(|v| truthy(Some(v)))
    }
    fn fresh(&self, nu: usize) -> &Value {
        &self.plan["fresh"][nu]
    }
    fn fresh_len(&self) -> usize {
        self.plan["fresh"].as_array().map(|a| a.len()).unwrap_or(0)
    }
    /// placeMat: wohin die Geometrie der Datei für ein Teil kommt
    fn place_mat(&self, c: usize) -> Mat {
        let m = self.cluster(c).and_then(|cl| cl.get("m")).filter(|m| !m.is_null()).map(|m| mat_of(Some(m))).unwrap_or(IDENT);
        let grow = self.plan.get("grow").and_then(|g| g.as_f64());
        if grow == Some(1.0) {
            m
        } else {
            let k = grow.unwrap_or(f64::NAN);
            compose(&m, &[k, 0.0, 0.0, k, 0.0, 0.0])
        }
    }
    /// placedShape: Form der Datei auf dem Bett
    fn placed_shape(&self, c: usize, nu: usize) -> Value {
        let mut s = self.fresh(nu).clone();
        apply_similar(&mut s, &self.place_mat(c));
        s
    }
}

/// withGeometry: Geometrie von `nu` in eine Kopie von `old`; Stege und Startpunkt bleiben an ihrer Stelle
fn with_geometry(old: &Value, nu: &Value) -> Value {
    let mut s = old.clone();
    let before = shape_to_paths(old).into_iter().next();
    if let Some(o) = s.as_object_mut() {
        for k in GEOMETRY {
            o.shift_remove(k);
        }
        for k in GEOMETRY {
            if let Some(v) = nu.get(k) {
                o.insert(k.into(), v.clone());
            }
        }
    }
    let after = shape_to_paths(&s).into_iter().next();
    if let (Some(b), Some(a)) = (before, after) {
        let mv = |f: f64| fraction_at(&a.pts, a.closed, point_at_fraction(&b.pts, b.closed, f));
        if let Some(tabs) = s.get("tabPts").and_then(|v| v.as_array()).cloned() {
            let mut t: Vec<f64> = tabs
                .iter()
                .map(|f| {
                    let n = js_to_number(Some(f));
                    mv(if n == 0.0 || n.is_nan() { 0.0 } else { n })
                })
                .collect();
            t.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
            s["tabPts"] = json!(t);
        }
        if let Some(cs) = s.get("cutStart").and_then(|v| if v.is_number() { v.as_f64() } else { None }) {
            if is_closed_shape(&s) {
                s["cutStart"] = json!(mv(cs));
            }
        }
    }
    loosen(&mut s);
    s
}

/// loosen: Abstandsmaße – die Form behält den Platz aus der Datei, die Zahl passt sich an
fn loosen(s: &mut Value) {
    let Some(cons) = s.get("cons").and_then(|v| v.as_array()).cloned() else { return };
    let out: Vec<Value> = cons
        .iter()
        .map(|c| {
            let mut k = match c {
                Value::Object(o) => o.clone(),
                _ => Map::new(),
            };
            k.insert("force".into(), json!(false));
            k.shift_remove("lastRef");
            Value::Object(k)
        })
        .collect();
    s["cons"] = json!(out);
}

/// Herkunfts-Notiz als Teile für stampImport (fehlende Werte = kein Feld)
fn meta(f: String, k: Option<&Vec<String>>, l: Option<&String>, d: Option<f64>, m: Option<&Value>) -> Value {
    let mut o = Map::new();
    o.insert("f".into(), json!(f));
    if let Some(k) = k {
        o.insert("k".into(), json!(k));
    }
    if let Some(l) = l {
        o.insert("l".into(), json!(l));
    }
    if let Some(d) = d {
        o.insert("d".into(), json!(d));
    }
    if let Some(m) = m {
        o.insert("m".into(), m.clone());
    }
    Value::Object(o)
}

/// refreshLinks mit einem festen Verzeichnis (shapeIndex vor dem Auffrischen, wie im Fenster)
fn refresh_with(list: &mut [Slot], index: &HashMap<String, Value>) -> bool {
    let mut changed = false;
    for slot in list.iter_mut() {
        let c = &mut slot.s;
        if !is_linked(c) {
            continue;
        }
        let src = index.get(link_of(c));
        // `src === c` kann hier nicht vorkommen (c ist eine Kopie) – eine Form, die auf sich selbst zeigt, ist verknüpft
        let Some(src) = src.filter(|s| !is_linked(s)) else {
            c.as_object_mut().unwrap().shift_remove("link");
            changed = true;
            continue;
        };
        let stamp = source_stamp(src);
        if c["link"].get("h").and_then(|h| h.as_str()) == Some(stamp.as_str()) {
            continue;
        }
        let Some(m) = clean_mat(c["link"].get("m")).or_else(|| placement_of(src, c)) else {
            c.as_object_mut().unwrap().shift_remove("link");
            changed = true;
            continue;
        };
        let keep = c.clone();
        let old = canon(&without_link(&keep));
        materialize(src, c, &m);
        if canon(&without_link(c)) == old {
            let mut k = keep;
            k.as_object_mut().unwrap().insert("link".into(), json!({ "of": src.get("id").cloned().unwrap_or(Value::Null), "m": crate::linkedcopies::mat_json(&m), "h": stamp }));
            *c = k;
        }
        changed = true;
    }
    changed
}

pub fn apply_plan(job: &Job) -> Value {
    let plan = &job.plan;
    let ch = &job.choices;
    let mut r = Run { plan, ids: job.ids.iter() };
    let mut out: Vec<Vec<Slot>> = job.lists.iter().map(|l| l.iter().enumerate().map(|(i, s)| Slot { s: s.clone(), from: Some(i) }).collect()).collect();
    let (mut d_changed, mut d_added, mut d_removed, mut d_copies) = (0usize, 0usize, 0usize, 0usize);
    let mut touched: Vec<Value> = Vec::new();
    let items: Vec<Value> = plan["items"].as_array().cloned().unwrap_or_default();
    let num = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_f64());
    let idx = |v: &Value, k: &str| num(v, k).map(|x| x as usize);
    let run = |r: &Run, i: &Value| {
        let c = idx(i, "cluster").unwrap_or(usize::MAX);
        r.cluster(c).is_some() && !ch.skip.contains(&(c as f64)) && !ch.off.contains(&num(i, "id").unwrap_or(f64::NAN))
    };
    let at = |out: &Vec<Vec<Slot>>, list: usize, id: Option<&Value>| out[list].iter().position(|s| id.is_some() && s.s.get("id") == id);

    // ---- welche Datei-Form wohin ----
    struct Take {
        item: Value,
        nu: usize,
        geometry: bool,
    }
    let mut take: Vec<Take> = Vec::new();
    let mut remove: Vec<Value> = Vec::new();
    let mut used_new: Vec<String> = Vec::new();
    for i in &items {
        if !run(&r, i) {
            continue;
        }
        let kind = i.get("kind").and_then(|k| k.as_str()).unwrap_or("");
        let nu = idx(i, "nu").unwrap_or(usize::MAX);
        match kind {
            "same" => take.push(Take { item: i.clone(), nu, geometry: false }),
            "changed" if ch.changed => take.push(Take { item: i.clone(), nu, geometry: true }),
            "gone" if ch.gone => remove.push(i.clone()),
            "unclear" => {
                let id = num(i, "id").unwrap_or(f64::NAN);
                match ch.unclear.iter().find(|(k, _)| *k == id).map(|(_, v)| v) {
                    Some(Value::String(g)) if g == "gone" => remove.push(i.clone()),
                    Some(Value::Number(c)) => {
                        let c = c.as_f64().unwrap_or(f64::NAN);
                        let cands = i.get("cands").and_then(|v| v.as_array());
                        let key = format!("{}|{}", js_str(i.get("cluster")), crate::jsmath::js_num(c));
                        if cands.is_some_and(|a| a.iter().any(|x| x.as_f64() == Some(c))) && !used_new.contains(&key) {
                            used_new.push(key);
                            take.push(Take { item: i.clone(), nu: c as usize, geometry: true });
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    // Läufe älterer Projekte: ein Name je Teil
    let mut run_name: HashMap<String, String> = HashMap::new();
    let cluster_ids = |r: &Run, c: usize| -> Vec<Value> { r.cluster(c).and_then(|cl| cl.get("ids")).and_then(|v| v.as_array()).cloned().unwrap_or_default() };

    // ---- gleiche und geänderte Formen ----
    let mut pair_of: HashMap<String, Value> = HashMap::new();
    for t in &take {
        let list = idx(&t.item, "list").unwrap_or(0);
        let Some(k) = at(&out, list, t.item.get("oldId")) else { continue };
        let cl = idx(&t.item, "cluster").unwrap_or(usize::MAX);
        let old = out[list][k].s.clone();
        let mut s = if t.geometry && !truthy(t.item.get("depthOnly")) { with_geometry(&old, &r.placed_shape(cl, t.nu)) } else { old.clone() };
        if truthy(t.item.get("depth")) {
            match t.item["depth"].get(1) {
                Some(v) => s["millingDepth"] = v.clone(),
                // = undefined: das Feld verschwindet im JSON
                None => {
                    s.as_object_mut().map(|o| o.shift_remove("millingDepth"));
                }
            }
        }
        // record
        let f: Option<Imp> = clean_imp(r.fresh(t.nu).get("imp"));
        let was: Option<Imp> = clean_imp(s.get("imp"));
        let ids = cluster_ids(&r, cl);
        // ids.join(): null wird ein leerer Text
        let key = ids.iter().map(crate::twosided::js_string).collect::<Vec<_>>().join(",");
        if was.is_none() && !run_name.contains_key(&key) {
            let id = r.new_id();
            run_name.insert(key.clone(), id);
        }
        let mf = was.as_ref().map(|w| w.f.clone()).unwrap_or_else(|| run_name[&key].clone());
        let m = meta(
            mf,
            f.as_ref().and_then(|f| f.k.as_ref()),
            f.as_ref().and_then(|f| f.l.as_ref()),
            f.as_ref().and_then(|f| f.d).or(was.as_ref().and_then(|w| w.d)),
            f.as_ref().and_then(|f| f.m.as_ref()).or(was.as_ref().and_then(|w| w.m.as_ref())),
        );
        stamp_import(&mut s, Some(&invert(&r.place_mat(cl))), &m);
        if js_json(&s) != js_json(&old) {
            out[list][k] = Slot { s: s.clone(), from: None };
        }
        pair_of.insert(format!("{}|{}", cl, t.nu), s.get("id").cloned().unwrap_or(Value::Null));
        if t.geometry {
            d_changed += 1;
            touched.push(s.get("id").cloned().unwrap_or(Value::Null));
        }
    }

    // ---- weggefallene Formen und ihre verknüpften Kopien ----
    let gone: Vec<Value> = remove.iter().map(|i| i.get("oldId").cloned().unwrap_or(Value::Null)).collect();
    if !gone.is_empty() {
        for l in out.iter_mut() {
            let mut keep = Vec::with_capacity(l.len());
            for sl in l.drain(..) {
                if sl.s.get("id").is_some_and(|id| gone.contains(id)) {
                    d_removed += 1;
                    continue;
                }
                if is_linked(&sl.s) && gone.iter().any(|g| g.as_str() == Some(link_of(&sl.s))) {
                    d_copies += 1;
                    continue;
                }
                keep.push(sl);
            }
            *l = keep;
        }
    }

    // ---- neue Formen ----
    struct Add {
        cluster: usize,
        list: usize,
        nu: usize,
    }
    let mut adds: Vec<Add> = items
        .iter()
        .filter(|i| i.get("kind").and_then(|k| k.as_str()) == Some("new") && run(&r, i) && ch.added)
        .map(|i| Add { cluster: idx(i, "cluster").unwrap_or(usize::MAX), list: idx(i, "list").unwrap_or(0), nu: idx(i, "nu").unwrap_or(usize::MAX) })
        .collect();
    if ch.open_new {
        for o in plan["openNew"].as_array().cloned().unwrap_or_default() {
            let c = idx(&o, "cluster").unwrap_or(usize::MAX);
            let nu = idx(&o, "nu").unwrap_or(usize::MAX);
            let key = format!("{}|{}", js_str(o.get("cluster")), js_str(o.get("nu")));
            if r.cluster(c).is_some() && !ch.skip.contains(&(c as f64)) && !used_new.contains(&key) {
                adds.push(Add { cluster: c, list: idx(&o, "list").unwrap_or(0), nu });
            }
        }
    }
    let part_of = |r: &Run, nu: usize| -> Value {
        let f = r.fresh(nu);
        if truthy(f.get("groupId")) {
            f["groupId"].clone()
        } else {
            json!(format!("s:{}", js_str(f.get("id"))))
        }
    };
    let mut new_groups: HashMap<String, String> = HashMap::new();
    for a in &adds {
        let mut s = r.placed_shape(a.cluster, a.nu);
        let sid = r.new_id();
        s["id"] = json!(sid);
        s["source"] = json!(job.source);
        s.as_object_mut().map(|o| o.shift_remove("groupId"));
        // die Formen desselben Teils, die schon da sind
        let my_part = part_of(&r, a.nu);
        let mates: Vec<Value> = (0..r.fresh_len())
            .filter(|&j| part_of(&r, j) == my_part)
            .filter_map(|j| pair_of.get(&format!("{}|{}", a.cluster, j)).cloned())
            .filter(|id| truthy(Some(id)))
            .filter_map(|id| out[a.list].iter().find(|x| x.s.get("id") == Some(&id)).map(|x| x.s.clone()))
            .collect();
        let mut groups: Vec<(Value, usize)> = Vec::new();
        for m in &mates {
            if truthy(m.get("groupId")) {
                let g = m["groupId"].clone();
                match groups.iter_mut().find(|x| x.0 == g) {
                    Some(e) => e.1 += 1,
                    None => groups.push((g, 1)),
                }
            }
        }
        groups.sort_by(|x, y| y.1.cmp(&x.1));
        if let Some((g, _)) = groups.first() {
            s["groupId"] = g.clone();
        } else if mates.is_empty() && truthy(r.fresh(a.nu).get("groupId")) {
            let key = format!("{}|{}", a.cluster, js_str(r.fresh(a.nu).get("groupId")));
            if !new_groups.contains_key(&key) {
                let id = r.new_id();
                new_groups.insert(key.clone(), format!("part-{id}"));
            }
            s["groupId"] = json!(new_groups[&key]);
        }
        let mate = mates.iter().find(|m| m.get("groupId") == s.get("groupId")).or(mates.first()).cloned();
        if let Some(lf) = mate.as_ref().and_then(|m| m.get("linkFrame")).filter(|v| truthy(Some(v))) {
            s["linkFrame"] = lf.clone();
        }
        let mmeta = clean_imp(mate.as_ref().and_then(|m| m.get("imp")));
        let f = clean_imp(r.fresh(a.nu).get("imp"));
        let any = cluster_ids(&r, a.cluster)
            .iter()
            .map(|id| clean_imp(out[a.list].iter().find(|x| x.s.get("id") == Some(id)).and_then(|x| x.s.get("imp"))))
            .find(|x| x.is_some())
            .flatten();
        let mf = match mmeta.as_ref().or(any.as_ref()) {
            Some(i) => i.f.clone(),
            None => r.new_id(),
        };
        let m = meta(mf, f.as_ref().and_then(|f| f.k.as_ref()), f.as_ref().and_then(|f| f.l.as_ref()), f.as_ref().and_then(|f| f.d), f.as_ref().and_then(|f| f.m.as_ref()));
        stamp_import(&mut s, Some(&invert(&r.place_mat(a.cluster))), &m);
        // dieselbe Stelle in der Reihenfolge wie in der Datei: vor der nächsten Form der Datei, die schon da ist
        let list = &out[a.list];
        let find = |j: usize| pair_of.get(&format!("{}|{}", a.cluster, j)).filter(|id| truthy(Some(id))).and_then(|id| list.iter().position(|x| x.s.get("id") == Some(id)));
        let mut pos: Option<usize> = None;
        let mut j = a.nu + 1;
        while j < r.fresh_len() && pos.is_none() {
            pos = find(j);
            j += 1;
        }
        let mut j = a.nu as i64 - 1;
        while j >= 0 && pos.is_none() {
            pos = find(j as usize).map(|p| p + 1);
            j -= 1;
        }
        let at_pos = pos.unwrap_or(out[a.list].len());
        out[a.list].insert(at_pos, Slot { s: s.clone(), from: None });
        pair_of.insert(format!("{}|{}", a.cluster, a.nu), json!(sid));
        d_added += 1;
        touched.push(json!(sid));
        // das Teil hat verknüpfte Kopien: auch sie bekommen die neue Form
        if let Some(mate) = &mate {
            for li in 0..out.len() {
                let hits: Vec<usize> = (0..out[li].len())
                    .filter(|&q| {
                        let x = &out[li][q].s;
                        is_linked(x) && x["link"].get("of") == mate.get("id") && x["link"].get("m").is_some_and(|m| m.is_array())
                    })
                    .collect();
                for (n, q) in hits.into_iter().enumerate() {
                    let pos = q + n;
                    let c = out[li][pos].s.clone();
                    let mut k = Map::new();
                    k.insert("id".into(), json!(r.new_id()));
                    if truthy(c.get("groupId")) {
                        k.insert("groupId".into(), c["groupId"].clone());
                    }
                    let mut k = Value::Object(k);
                    materialize(&s, &mut k, &mat_of(c["link"].get("m")));
                    out[li].insert(pos + 1, Slot { s: k, from: None });
                    d_copies += 1;
                }
            }
        }
    }

    // ---- verknüpfte Kopien folgen ----
    let mut index: HashMap<String, Value> = HashMap::new();
    for l in &out {
        for sl in l {
            if let Some(id) = sl.s.get("id").and_then(|v| v.as_str()) {
                index.insert(id.to_string(), sl.s.clone());
            }
        }
    }
    for l in out.iter_mut() {
        if !l.iter().any(|x| is_linked(&x.s)) {
            continue;
        }
        let mut fresh: Vec<Slot> = l.iter().map(|x| if is_linked(&x.s) { Slot { s: x.s.clone(), from: None } } else { x.clone() }).collect();
        if refresh_with(&mut fresh, &index) {
            *l = fresh;
        }
    }

    let changed: Vec<bool> = out.iter().enumerate().map(|(li, l)| l.len() != job.lists[li].len() || l.iter().enumerate().any(|(i, x)| x.from != Some(i))).collect();
    json!({
        "lists": out.iter().map(|l| l.iter().map(|x| x.s.clone()).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "changed": changed,
        "touched": touched,
        "done": { "changed": d_changed, "added": d_added, "removed": d_removed, "copies": d_copies },
    })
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
        job: Job,
        want: Value,
    }

    #[test]
    fn same_reimport_apply_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/reimportapply-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 20, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            if let Some(d) = exact_diff(&apply_plan(&c.job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
