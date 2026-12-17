//! MUSTER, DIE ÄNDERBAR BLEIBEN: Raster, Ziegel, Waben und Kreis aus dem Array-Fenster. Das Original trägt die Werte, die
//! Kopien wissen nur ihren Platz. Wird das Original geändert, folgen alle Kopien; Spalten, Abstände, Anzahl … lassen sich
//! im Objekt-Reiter jederzeit ändern, auch als Formel mit Variablen (livevars.rs).
//!
//! In der Datei steht es an den Formen (`arr`), damit Rückgängig, Löschen und Betten ohne Zutun passen:
//!   Original: {id, o: {kind, cols, rows, spacing, gapX, gapY, count, total, rotate, cx, cy, l?, skip?, fx?}}
//!   Kopie:    {id, k: "Spalte,Reihe"}  (Kreis: "Nummer,0")
//! `l` = Richtung eines gedrehten oder gespiegelten Rasters, `skip` = Plätze, die leer bleiben (Kopie gelöscht oder von Hand
//! geändert – sie ist dann eine normale Form, nichts geht verloren).
//!
//! `sync` läuft nach jeder Aktion, bevor sie ein Rückgängig-Schritt wird (Editor::record). Projekte ohne `arr` bleiben
//! unberührt, und der G-Code sieht nur fertige Formen.
use crate::editcmd::{self as ec, ArrayOpts, Msg, Sel};
use crate::linkedcopies::{self as lc, apply_rigid, control_points, fit_rigid, invert, Mat, FIT_TOL};
use crate::livevars::{self, Vars, E};
use crate::project::MM_TO_PX;
use crate::shapes::{self, Pt};
use crate::{rpsect, App};
use eframe::egui::{self, Color32, Rect, Stroke};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const ARR: &str = "arr";
/// Felder, die eine Formel tragen können
const FIELDS: [&str; 8] = ["cols", "rows", "gapX", "gapY", "count", "total", "cx", "cy"];
/// steht nur am Original: Maße, Bedingungen, Formeln, Verknüpfung, Generator
const SOURCE_ONLY: [&str; 10] = ["fx", "cons", "gcons", "dims", "lineDims", "link", "linkFrame", "gen", "ngOut", "from3d"];
/// zählt beim Vergleich Kopie ↔ Original nicht
const IDS: [&str; 3] = ["id", "groupId", ARR];
/// so genau muss eine Kopie passen (Welt-Pixel)
const SAME: f64 = 0.002;

#[derive(Clone, Debug, PartialEq)]
pub struct Pat {
    pub o: ArrayOpts,
    /// Richtung des Rasters (a b c d wie bei einer Abbildung)
    l: [f64; 4],
    pub skip: BTreeSet<String>,
    pub fx: BTreeMap<String, String>,
}

const STRAIGHT: [f64; 4] = [1.0, 0.0, 0.0, 1.0];

struct Place {
    key: String,
    dx: f64,
    dy: f64,
    angle: f64,
}

fn limits(key: &str) -> (f64, f64) {
    match key {
        "cols" | "rows" => (1.0, 500.0),
        "gapX" | "gapY" => (-1000.0, 1000.0),
        "count" => (1.0, ec::MAX_SETS),
        "total" => (-360.0, 360.0),
        _ => (-100_000.0, 100_000.0),
    }
}

impl Pat {
    pub fn new(o: &ArrayOpts) -> Pat {
        Pat { o: o.clone(), l: STRAIGHT, skip: BTreeSet::new(), fx: BTreeMap::new() }
    }

    pub fn get(&self, key: &str) -> f64 {
        let o = &self.o;
        match key {
            "cols" => o.cols,
            "rows" => o.rows,
            "gapX" => o.gap_x,
            "gapY" => o.gap_y,
            "count" => o.count,
            "total" => o.total,
            "cx" => o.cx,
            _ => o.cy,
        }
    }
    /// Wert setzen (Anzahlen gerundet); false = außerhalb der Grenzen, nichts geändert
    pub fn set(&mut self, key: &str, v: f64) -> bool {
        let v = if matches!(key, "cols" | "rows" | "count") { v.round() } else { v };
        let (lo, hi) = limits(key);
        if !(lo..=hi).contains(&v) {
            return false;
        }
        let was = self.o.clone();
        let o = &mut self.o;
        *match key {
            "cols" => &mut o.cols,
            "rows" => &mut o.rows,
            "gapX" => &mut o.gap_x,
            "gapY" => &mut o.gap_y,
            "count" => &mut o.count,
            "total" => &mut o.total,
            "cx" => &mut o.cx,
            _ => &mut o.cy,
        } = v;
        if self.sets() > ec::MAX_SETS {
            self.o = was;
            return false;
        }
        true
    }
    fn polar(&self) -> bool {
        self.o.kind == "polar"
    }
    /// Teile insgesamt, mit dem Original
    fn sets(&self) -> f64 {
        if self.polar() {
            self.o.count
        } else {
            self.o.cols * self.o.rows
        }
    }

    /// aus der Datei, geprüft
    fn parse(v: &Value) -> Option<Pat> {
        let o = v.get("o")?;
        let text = |k: &str, of: &[&str]| o.get(k).and_then(Value::as_str).filter(|t| of.contains(t)).map(str::to_string);
        let start = ArrayOpts { kind: text("kind", &["grid", "brick", "honey", "polar"])?, cols: 1.0, rows: 1.0, spacing: text("spacing", &["gap", "pitch"])?, gap_x: 0.0, gap_y: 0.0, count: 1.0, total: 360.0, rotate: o.get("rotate")?.as_bool()?, cx: 0.0, cy: 0.0 };
        let mut p = Pat::new(&start);
        for k in FIELDS {
            if !p.set(k, o.get(k)?.as_f64()?) {
                return None;
            }
        }
        if let Some(l) = o.get("l").and_then(Value::as_array) {
            let m: Vec<Value> = l.iter().cloned().chain([json!(0), json!(0)]).collect();
            let m = lc::clean_mat(Some(&Value::Array(m)))?;
            p.l = [m[0], m[1], m[2], m[3]];
        }
        p.skip = o.get("skip").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter(|t| t.len() < 12).take(ec::MAX_SETS as usize).map(String::from).collect();
        for k in FIELDS {
            if let Some(t) = o.get(livevars::FX).and_then(|f| f.get(k)).and_then(Value::as_str).filter(|t| t.len() <= livevars::MAX_TEXT) {
                p.fx.insert(k.into(), t.into());
            }
        }
        Some(p)
    }
    fn json(&self) -> Value {
        let o = &self.o;
        let mut v = json!({ "kind": o.kind, "cols": o.cols, "rows": o.rows, "spacing": o.spacing, "gapX": o.gap_x, "gapY": o.gap_y,
            "count": o.count, "total": o.total, "rotate": o.rotate, "cx": o.cx, "cy": o.cy });
        if self.l != STRAIGHT {
            v["l"] = json!(self.l);
        }
        if !self.skip.is_empty() {
            v["skip"] = json!(self.skip);
        }
        if !self.fx.is_empty() {
            v[livevars::FX] = json!(self.fx);
        }
        v
    }

    /// Plätze der Kopien (ohne das Original)
    fn places(&self, src: &[Value]) -> Vec<Place> {
        let m: Mat = [self.l[0], self.l[1], self.l[2], self.l[3], 0.0, 0.0];
        let turned = self.l != STRAIGHT && !self.polar();
        let list = if turned {
            // gedrehtes Raster: die Größe zählt in der Richtung des Rasters
            let inv = invert(&m);
            let mut s = src.to_vec();
            s.iter_mut().for_each(|s| apply_rigid(s, &inv));
            s
        } else {
            src.to_vec()
        };
        let all: Sel = (0..list.len()).collect();
        let f = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        ec::array_places(&list, &all, &self.o)
            .iter()
            .map(|q| {
                let (x, y) = (f(q, "dx"), f(q, "dy"));
                let (dx, dy) = if turned { (m[0] * x + m[2] * y, m[1] * x + m[3] * y) } else { (x, y) };
                let key = if self.polar() { format!("{},0", f(q, "index")) } else { format!("{},{}", f(q, "col"), f(q, "row")) };
                Place { key, dx, dy, angle: f(q, "angle") }
            })
            .collect()
    }

    /// Das ganze Muster wurde mit `r` bewegt, gedreht oder gespiegelt
    fn moved(&mut self, r: &Mat) {
        if self.polar() {
            let c = lc::apply_pt(r, Pt { x: self.o.cx * MM_TO_PX, y: self.o.cy * MM_TO_PX });
            self.center(c);
            if r[0] * r[3] - r[1] * r[2] < 0.0 {
                self.o.total = -self.o.total;
                self.fx.remove("total");
            }
        } else {
            let l = [self.l[0], self.l[1], self.l[2], self.l[3], 0.0, 0.0];
            let n = lc::compose(&[r[0], r[1], r[2], r[3], 0.0, 0.0], &l);
            let n = [n[0], n[1], n[2], n[3]];
            self.l = if n.iter().zip(STRAIGHT).all(|(a, b)| (a - b).abs() < 1e-9) { STRAIGHT } else { n };
        }
    }
    fn center(&mut self, c: Pt) {
        for (k, v) in [("cx", c.x / MM_TO_PX), ("cy", c.y / MM_TO_PX)] {
            if (self.get(k) - v).abs() > 1e-9 {
                self.set(k, v);
                self.fx.remove(k);
            }
        }
    }
    /// Das ganze Muster wurde größer oder kleiner gezogen (um `at`)
    fn scaled(&mut self, at: Pt, sx: f64, sy: f64) {
        if self.polar() {
            let (x, y) = (self.o.cx * MM_TO_PX, self.o.cy * MM_TO_PX);
            self.center(Pt { x: at.x + (x - at.x) * sx, y: at.y + (y - at.y) * sy });
            return;
        }
        let l = self.l;
        for (k, f) in [("gapX", (l[0] * sx).hypot(l[1] * sy)), ("gapY", (l[2] * sx).hypot(l[3] * sy))] {
            if (f - 1.0).abs() > 1e-9 {
                self.set(k, self.get(k) * f);
                self.fx.remove(k);
            }
        }
    }
}

fn id_of(s: &Value) -> &str {
    s.get("id").and_then(Value::as_str).unwrap_or("")
}
/// Kennung des Musters einer Form
pub fn pat_id(s: &Value) -> Option<&str> {
    s.get(ARR)?.get("id")?.as_str()
}
pub fn is_source(s: &Value) -> bool {
    s.get(ARR).is_some_and(|a| a.get("o").is_some())
}
fn key_of(s: &Value) -> &str {
    s.get(ARR).and_then(|a| a.get("k")).and_then(Value::as_str).unwrap_or("")
}
fn strip(s: &mut Value) {
    if let Some(o) = s.as_object_mut() {
        o.shift_remove(ARR);
    }
}
fn members(list: &[Value], id: &str) -> Vec<usize> {
    (0..list.len()).filter(|&i| pat_id(&list[i]) == Some(id)).collect()
}
fn sources(list: &[Value], id: &str) -> Vec<usize> {
    members(list, id).into_iter().filter(|&i| is_source(&list[i])).collect()
}
pub fn of(list: &[Value], id: &str) -> Option<Pat> {
    sources(list, id).iter().find_map(|&i| Pat::parse(&list[i][ARR]))
}
fn store(list: &mut [Value], id: &str, p: &Pat) {
    let o = p.json();
    for i in sources(list, id) {
        list[i][ARR] = json!({ "id": id, "o": o });
    }
}
/// alle Muster einer Liste, jede Kennung einmal
fn ids(list: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in list {
        if let Some(id) = pat_id(s) {
            if out.last().is_none_or(|l| l != id) && !out.iter().any(|o| o == id) {
                out.push(id.into());
            }
        }
    }
    out
}

/// gleicher Inhalt, Zahlen bis auf SAME
fn near(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap_or(0.0) - y.as_f64().unwrap_or(0.0)).abs() <= SAME,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| near(a, b)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| near(v, w))),
        _ => a == b,
    }
}
/// Kopie wie gewünscht? Kennung und Gruppe zählen nicht. Eine Kopie mit eigenem Maß, eigener Bedingung oder Formel passt nicht
/// mehr (sie würde sonst bei jedem Bild hin und her geschoben)
fn fits(a: &Value, b: &Value) -> bool {
    let part = |v: &Value| -> Map<String, Value> { v.as_object().into_iter().flatten().filter(|(k, _)| !IDS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect() };
    let (a, b) = (part(a), part(b));
    a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| near(v, w)))
}

/// Kopie für einen Platz; `old` = Formen, die dort schon liegen (Kennungen und Gruppe bleiben)
fn build(src: &[Value], pat: &Pat, at: &Place, id: &str, old: &[Value], one_group: bool, seed: &mut u64) -> Vec<Value> {
    let mut set = ec::make_copies(src, seed);
    let mut renamed: Vec<(Value, Value)> = Vec::new();
    for (i, s) in set.iter_mut().enumerate() {
        if pat.polar() && pat.o.rotate {
            shapes::rotate_shape(s, pat.o.cx * MM_TO_PX, pat.o.cy * MM_TO_PX, at.angle);
        } else {
            shapes::translate_shape(s, at.dx, at.dy);
        }
        let Some(o) = s.as_object_mut() else { continue };
        for k in SOURCE_ONLY {
            o.shift_remove(k);
        }
        let group = match old.get(i) {
            Some(q) => {
                renamed.push((o["id"].clone(), q["id"].clone()));
                o.insert("id".into(), q["id"].clone());
                Some(q.get("groupId").cloned())
            }
            None => one_group.then(|| src[i].get("groupId").cloned()),
        };
        match group {
            Some(Some(g)) => drop(o.insert("groupId".into(), g)),
            Some(None) => drop(o.shift_remove("groupId")),
            None => {}
        }
        o.insert(ARR.into(), json!({ "id": id, "k": at.key }));
    }
    for s in set.iter_mut() {
        if let Some((_, n)) = renamed.iter().find(|(w, _)| s.get("islandFor") == Some(w)) {
            s["islandFor"] = n.clone();
        }
    }
    set
}

/// Kopien eines Musters neu legen. `before` = Formen vor der Aktion: was der Benutzer selbst geändert oder gelöscht hat,
/// wird eine normale Form bzw. bleibt weg; ohne `before` gelten nur die Werte (Objekt-Reiter, Variablen).
/// Antwort: so viele Plätze sind frei geworden
fn lay(list: &mut Vec<Value>, id: &str, before: Option<&HashMap<&str, &Value>>, seed: &mut u64) -> usize {
    let Some(mut pat) = of(list, id) else { return 0 };
    let src: Vec<Value> = sources(list, id).iter().map(|&i| list[i].clone()).collect();
    let mut there: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for i in members(list, id) {
        if !is_source(&list[i]) {
            there.entry(key_of(&list[i]).into()).or_default().push(i);
        }
    }
    let group = |s: &Value| s.get("groupId").filter(|g| shapes::truthy(Some(g))).cloned();
    let one_group = src.iter().find_map(group).is_some_and(|g| there.values().flatten().any(|&i| group(&list[i]).as_ref() == Some(&g)));
    let last = there.values().flatten().max().copied();
    let (mut gone, mut add): (BTreeSet<usize>, Vec<Value>) = (BTreeSet::new(), Vec::new());
    let mut freed = 0;
    // so viele Formen lagen vorher auf jedem Platz
    let mut count: HashMap<&str, usize> = HashMap::new();
    for w in before.into_iter().flat_map(|b| b.values()).filter(|w| pat_id(w) == Some(id)) {
        *count.entry(key_of(w)).or_default() += 1;
    }
    for at in pat.places(&src) {
        let Some(idx) = there.remove(&at.key) else {
            if before.is_some() {
                pat.skip.insert(at.key);
            } else if !pat.skip.contains(&at.key) {
                add.extend(build(&src, &pat, &at, id, &[], one_group, seed));
            }
            continue;
        };
        let old: Vec<Value> = idx.iter().map(|&i| list[i].clone()).collect();
        let want = build(&src, &pat, &at, id, &old, one_group, seed);
        if old.len() == want.len() && old.iter().zip(&want).all(|(a, b)| fits(a, b)) {
            continue;
        }
        if let Some(was) = before {
            let same = old.iter().all(|s| was.get(id_of(s)).is_some_and(|w| *w == s)) && count.get(at.key.as_str()) == Some(&old.len());
            if !same {
                idx.iter().for_each(|&i| strip(&mut list[i]));
                pat.skip.insert(at.key);
                freed += 1;
                continue;
            }
        }
        gone.extend(idx.iter().skip(want.len()));
        for (n, s) in want.into_iter().enumerate() {
            match idx.get(n) {
                Some(&i) => list[i] = s,
                None => add.push(s),
            }
        }
    }
    // Plätze, die es nicht mehr gibt
    for i in there.into_values().flatten() {
        if before.is_some() {
            strip(&mut list[i]);
        } else {
            gone.insert(i);
        }
    }
    let at = last.map_or(list.len(), |l| l + 1 - gone.range(..=l).count());
    if !gone.is_empty() {
        let mut i = 0;
        list.retain(|_| {
            i += 1;
            !gone.contains(&(i - 1))
        });
    }
    list.splice(at..at, add);
    store(list, id, &pat);
    freed
}

/// Wurde alles, was zum Muster gehört, zusammen bewegt oder skaliert? Dann gehen Mittelpunkt, Richtung und Abstände mit
fn follow_whole(list: &mut [Value], id: &str, before: &[Value]) {
    let was = members(before, id);
    let now: Vec<&Value> = was.iter().filter_map(|&i| list.iter().find(|s| s.get("id") == before[i].get("id"))).collect();
    if now.len() != was.len() || was.is_empty() {
        return;
    }
    let Some(mut pat) = of(list, id) else { return };
    let from: Vec<Pt> = was.iter().flat_map(|&i| control_points(&before[i])).collect();
    let to: Vec<Pt> = now.iter().flat_map(|s| control_points(s)).collect();
    if from.len() != to.len() || from.iter().zip(&to).all(|(a, b)| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9) {
        return;
    }
    let old: Vec<Value> = was.iter().map(|&i| before[i].clone()).collect();
    let new: Vec<Value> = now.into_iter().cloned().collect();
    if let Some(r) = fit_rigid(&from, &to, FIT_TOL) {
        pat.moved(&r);
    } else {
        let (Some(a), Some(b)) = (shapes::group_bounds(&old), shapes::group_bounds(&new)) else { return };
        let f = |lo: f64, hi: f64, lo2: f64, hi2: f64| if hi - lo > 1e-6 { (hi2 - lo2) / (hi - lo) } else { 1.0 };
        let (sx, sy) = (f(a.min_x, a.max_x, b.min_x, b.max_x), f(a.min_y, a.max_y, b.min_y, b.max_y));
        let ok = from.iter().zip(&to).all(|(p, q)| (b.min_x + (p.x - a.min_x) * sx - q.x).abs() <= FIT_TOL && (b.min_y + (p.y - a.min_y) * sy - q.y).abs() <= FIT_TOL);
        if !ok {
            return;
        }
        // Verschiebung und Faktor: erst skalieren um die alte Ecke, dann die Ecke mitnehmen
        pat.scaled(Pt { x: a.min_x, y: a.min_y }, sx, sy);
        if pat.polar() {
            pat.moved(&[1.0, 0.0, 0.0, 1.0, b.min_x - a.min_x, b.min_y - a.min_y]);
        }
    }
    store(list, id, &pat);
}

/// Nach einer Aktion (Editor::record): Kopien dem Original nachziehen, von Hand geänderte Kopien freigeben
pub fn sync(list: &mut Vec<Value>, before: &[Value], seed: &mut u64) -> Vec<Msg> {
    let mut out = Vec::new();
    if !list.iter().any(|s| s.get(ARR).is_some()) {
        return out;
    }
    let was: HashMap<&str, &Value> = before.iter().map(|s| (id_of(s), s)).collect();
    let (mut freed, mut loose) = (0, 0);
    for id in ids(list) {
        let old = members(before, &id);
        let now = members(list, &id);
        if old.len() == now.len() && old.iter().zip(&now).all(|(&a, &b)| before[a] == list[b]) {
            continue;
        }
        if !old.is_empty() {
            let here: BTreeSet<String> = list.iter().map(|s| id_of(s).to_string()).collect();
            let lost = old.iter().any(|&i| is_source(&before[i]) && !here.contains(id_of(&before[i])));
            let calm = old.iter().filter(|&&i| !is_source(&before[i])).all(|&i| list.iter().any(|s| *s == before[i]));
            let copies = old.iter().any(|&i| !is_source(&before[i]));
            let tag = old.iter().find(|&&i| is_source(&before[i])).map(|&i| before[i][ARR].clone());
            // Plätze, an denen noch die alten Formen liegen ("" = das Original)
            let taken: BTreeSet<String> = old.iter().filter(|&&i| here.contains(id_of(&before[i]))).map(|&i| key_of(&before[i]).to_string()).collect();
            for s in list.iter_mut().filter(|s| !was.contains_key(id_of(s))) {
                match &tag {
                    // Original ersetzt (Text oder Generator bearbeitet, verschmolzen …): die neuen Formen treten an seine Stelle
                    Some(t) if lost && calm && copies && pat_id(s).is_none_or(|p| p == id) => s[ARR] = t.clone(),
                    // doppelt: nur eine Kopie der Form, keine des Musters (neue Plätze nach „Spalten: 5“ sind nicht doppelt)
                    _ if pat_id(s) == Some(&id) && taken.contains(key_of(s)) => strip(s),
                    _ => {}
                }
            }
            follow_whole(list, &id, before);
        }
        let Some(_) = of(list, &id) else {
            // Original gelöscht: was noch da ist, sind normale Formen
            let left = members(list, &id);
            left.iter().for_each(|&i| strip(&mut list[i]));
            loose += usize::from(!left.is_empty());
            continue;
        };
        let had = members(list, &id).len();
        let n = lay(list, &id, Some(&was), seed);
        let src = sources(list, &id);
        if n > 1 && members(list, &id).len() == src.len() && had > src.len() {
            // alles von Hand verschoben (z. B. verschachtelt): kein Muster mehr
            src.iter().for_each(|&i| strip(&mut list[i]));
            loose += 1;
        } else {
            freed += n;
        }
    }
    if freed > 0 {
        out.push(Msg::nums("nat.pat.freed", &[("n", freed as f64)]));
    }
    if loose > 0 {
        out.push(Msg::new("nat.pat.loose"));
    }
    out
}

/// Formen haben sich ohne Schritt bewegt (Maße zwischen Formen, measure.rs): Kopien nachziehen
pub fn refresh(list: &mut Vec<Value>, seed: &mut u64) {
    for id in ids(list) {
        lay(list, &id, None, seed);
    }
}

/// Kopierte Formen (Einfügen, Duplizieren): ein ganzes Muster wird ein eigenes Muster, einzelne Teile normale Formen
pub fn recopy(copies: &mut [Value], seed: &mut u64) {
    for id in ids(copies) {
        let m = members(copies, &id);
        let src = m.iter().filter(|&&i| is_source(&copies[i])).count();
        let new = crate::edit::new_id(seed);
        for i in m.iter().copied() {
            if src > 0 && src < m.len() {
                copies[i][ARR]["id"] = new.clone().into();
            } else {
                strip(&mut copies[i]);
            }
        }
    }
}

/// „Array erstellen“ mit Haken „bleibt änderbar“: gleiche Formen wie ec::array, dazu die Kennzeichnung
pub fn create(list: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, o: &ArrayOpts) -> Vec<Msg> {
    let pat = Pat::new(o);
    if pat.sets().round() > ec::MAX_SETS || Pat::parse(&json!({ "o": pat.json() })).is_none() || pat.places(&ec::picked(list, sel)).is_empty() {
        return ec::array(list, sel, seed, o);
    }
    let mut out = Vec::new();
    let id = crate::edit::new_id(seed);
    let tag = json!({ "id": id, "o": pat.json() });
    let mut nested = false;
    for &i in sel.iter() {
        if let Some(s) = list.get_mut(i) {
            nested |= s.get(ARR).is_some();
            s[ARR] = tag.clone();
        }
    }
    if nested {
        out.push(Msg::new("nat.pat.nested"));
    }
    let n = pat.places(&ec::picked(list, sel)).len();
    lay(list, &id, None, seed);
    *sel = members(list, &id).into_iter().collect();
    out.push(Msg::nums("array.done", &[("n", n as f64)]));
    out
}

/// Das eine Muster der Auswahl
pub fn of_sel(list: &[Value], sel: &Sel) -> Option<String> {
    let mut it = sel.iter().filter_map(|&i| list.get(i)).map(pat_id);
    let first = it.next()??.to_string();
    it.all(|p| p == Some(&first)).then_some(first)
}

/// Werte eines Musters ändern und alles neu legen
pub fn change(list: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, id: &str, pat: &Pat) {
    let all = sel.len() > sources(list, id).len();
    let chosen: BTreeSet<String> = sel.iter().filter_map(|&i| list.get(i)).map(|s| id_of(s).to_string()).collect();
    let whole = all && sel.len() == members(list, id).len();
    store(list, id, pat);
    lay(list, id, None, seed);
    *sel = if whole { members(list, id).into_iter().collect() } else { (0..list.len()).filter(|&i| chosen.contains(id_of(&list[i]))).collect() };
    if sel.is_empty() {
        *sel = sources(list, id).into_iter().collect();
    }
}

pub fn dissolve(list: &mut [Value], id: &str) {
    members(list, id).into_iter().for_each(|i| strip(&mut list[i]));
}

/// Formeln der Muster eines Betts anwenden; `gone` = gelöschte Variable (Formel fällt weg, der Wert bleibt)
pub fn enforce(list: &mut Vec<Value>, vars: &Vars, gone: Option<&str>, seed: &mut u64) {
    for id in ids(list) {
        let Some(was) = of(list, &id).filter(|p| !p.fx.is_empty()) else { continue };
        let mut p = was.clone();
        if let Some(n) = gone {
            p.fx.retain(|_, t| !livevars::names_in(t).contains(n));
        }
        for (k, t) in p.fx.clone() {
            if let Ok(v) = vars.eval(&t) {
                p.set(&k, v);
            }
        }
        if p != was {
            store(list, &id, &p);
            lay(list, &id, None, seed);
        }
    }
}

/// so viele Formeln in Mustern benutzen diese Variable
pub fn uses(p: &crate::project::Project, name: &str) -> usize {
    let one = |b: &Vec<Value>| ids(b).iter().filter_map(|id| of(b, id)).map(|p| p.fx.values().filter(|t| livevars::names_in(t).contains(name)).count()).sum::<usize>();
    p.beds.iter().map(one).sum()
}

// ------------------------------------------------------------------ Objekt-Reiter und Zeichenfläche

const MARK: Color32 = Color32::from_rgb(0x5e, 0xd0, 0xa8);

impl App {
    pub(crate) fn pattern_selected(&self) -> bool {
        of_sel(self.project.shapes(), &self.ed.sel).is_some()
    }

    /// Befehle aus dem Rechtsklick-Menü und dem Objekt-Reiter
    pub(crate) fn pattern_command(&mut self, name: &str) -> bool {
        if !matches!(name, "patternAll" | "patternSource" | "patternFree" | "patternHoles") {
            return false;
        }
        let Some(id) = of_sel(self.project.shapes(), &self.ed.sel) else { return true };
        match name {
            "patternAll" => self.ed.sel = members(self.project.shapes(), &id).into_iter().collect(),
            "patternSource" => self.ed.sel = sources(self.project.shapes(), &id).into_iter().collect(),
            "patternFree" => self.edit_run(|l, _, _| {
                dissolve(l, &id);
                vec![Msg::new("nat.pat.loose")]
            }),
            _ => {
                if let Some(mut p) = of(self.project.shapes(), &id) {
                    p.skip.clear();
                    self.edit_run(|l, sel, seed| {
                        change(l, sel, seed, &id, &p);
                        Vec::new()
                    });
                }
            }
        }
        true
    }

    /// Bereich „Muster“ im Objekt-Reiter: alle Werte, sofort wirksam
    pub(crate) fn pattern_panel(&mut self, ui: &mut egui::Ui) {
        let Some(id) = of_sel(self.project.shapes(), &self.ed.sel) else { return };
        let Some(was) = of(self.project.shapes(), &id) else { return };
        let vars = Vars::of(&self.project);
        let only_copies = !self.ed.sel.iter().any(|&i| is_source(&self.project.shapes()[i]));
        let mut p = was.clone();
        let mut err: Option<String> = None;
        let mut cmd: Option<&str> = None;
        let title = self.tx.t("nat.pat.title");
        rpsect::show(ui, "nat.pattern", &title, true, |ui| {
            rpsect::hint(ui, &self.tx.t(if only_copies { "nat.pat.hintCopy" } else { "nat.pat.hint" }), if only_copies { crate::theme::WARNING } else { crate::theme::MUTED });
            let kinds = ["grid", "brick", "honey", "polar"];
            let tx = &self.tx;
            rpsect::plain_row(ui, &tx.t("array.kind"), "", |ui| {
                rpsect::combo("nat-pat-kind").width(130.0).selected_text(rpsect::combo_text(tx.t(&format!("array.{}", p.o.kind)))).show_ui(ui, |ui| {
                    for k in kinds {
                        ui.selectable_value(&mut p.o.kind, k.to_string(), tx.t(&format!("array.{k}")));
                    }
                });
            });
            let polar = p.polar();
            let rows: &[(&str, &str)] = match p.o.kind.as_str() {
                "polar" => &[("count", "array.count"), ("total", "array.total"), ("cx", "array.centerX"), ("cy", "array.centerY")],
                "honey" => &[("cols", "array.cols"), ("rows", "array.rows"), ("gapX", "array.gapX")],
                _ => &[("cols", "array.cols"), ("rows", "array.rows"), ("gapX", "array.gapX"), ("gapY", "array.gapY")],
            };
            if polar {
                rpsect::check(ui, &tx.t("array.rotate"), &mut p.o.rotate, true);
            } else {
                rpsect::plain_row(ui, &tx.t("array.spacing"), "", |ui| {
                    rpsect::combo("nat-pat-spacing").width(130.0).selected_text(rpsect::combo_text(tx.t(&format!("array.{}", p.o.spacing)))).show_ui(ui, |ui| {
                        for k in ["gap", "pitch"] {
                            ui.selectable_value(&mut p.o.spacing, k.to_string(), tx.t(&format!("array.{k}")));
                        }
                    });
                });
            }
            for (k, label) in rows {
                let len = k.starts_with("gap") || k.starts_with('c') && k.len() == 2;
                let label = if len { crate::unitfld::label(&tx.t(label)) } else { tx.t(label) };
                let fx = p.fx.get(*k).cloned();
                let fid = egui::Id::unique(("nat-pat", *k));
                let mem = fid.with("text");
                let shown = if len { crate::unitfld::to_field(&crate::view2d::fix(p.get(k), 2)) } else { crate::view2d::fix(p.get(k), 2) };
                let mut buf: String = ui.data(|d| d.get_temp(mem)).filter(|_| livevars::editing(ui, fid)).unwrap_or_else(|| shown.clone());
                let r = rpsect::plain_row(ui, &label, "", |ui| livevars::field(ui, fid, &mut buf, fx.as_deref(), &vars, tx, |b| rpsect::field_w(b, 72.0)));
                let text = buf.trim().to_string();
                ui.data_mut(|d| d.insert_temp(mem, buf));
                if !r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Escape)) || text.is_empty() || text == shown || Some(&text) == fx.as_ref() {
                    continue;
                }
                let formula = vars.is_formula(&text);
                let v = if formula {
                    vars.eval(&text).map_err(|e| e.text(tx))
                } else if len {
                    Ok(crate::measure::typed_mm(&text, Some(p.get(k))))
                } else {
                    crate::calcnum::eval(&text).ok_or_else(|| tx.t("calc.syntax"))
                };
                match v {
                    Ok(v) if v.is_finite() && p.set(k, v) => {
                        p.fx.remove(*k);
                        if formula {
                            p.fx.insert(k.to_string(), livevars::clean(&text).to_string());
                        }
                    }
                    Ok(v) if v.is_finite() && limits(k).0 <= v && v <= limits(k).1 => err = Some(tx.tv("array.tooMany", &[("max", crate::jsmath::js_num(ec::MAX_SETS))])),
                    Ok(_) => err = Some(E::Range.text(tx)),
                    Err(e) => err = Some(e),
                }
            }
            if p.o.kind != was.o.kind {
                // andere Anordnung: Lücken passen nicht mehr, ein Kreis ohne Mittelpunkt bekommt einen Vorschlag
                if p.polar() != was.polar() {
                    p.skip.clear();
                    p.l = STRAIGHT;
                    let src: Vec<Value> = sources(self.project.shapes(), &id).iter().map(|&i| self.project.shapes()[i].clone()).collect();
                    if p.polar() {
                        if let Some((x, y)) = ec::array_center(&src, &(0..src.len()).collect()) {
                            (p.o.cx, p.o.cy) = (x, y);
                            p.fx.remove("cx");
                            p.fx.remove("cy");
                        }
                    }
                }
            }
            let n = p.sets() as usize;
            let holes = p.skip.iter().filter(|k| {
                let mut q = k.split(',').filter_map(|t| t.parse::<f64>().ok());
                let (a, b) = (q.next().unwrap_or(0.0), q.next().unwrap_or(0.0));
                if polar { a < p.o.count } else { a < p.o.cols && b < p.o.rows }
            });
            let holes = holes.count();
            rpsect::hint(ui, &self.tx.tv(if holes > 0 { "nat.pat.infoHoles" } else { "nat.pat.info" }, &[("n", (n.saturating_sub(holes)).to_string()), ("k", holes.to_string())]), crate::theme::MUTED);
            for (key, name, on) in [("nat.pat.source", "patternSource", true), ("nat.pat.all", "patternAll", true), ("nat.pat.holes", "patternHoles", holes > 0), ("nat.pat.free", "patternFree", true)] {
                if on && rpsect::wide(ui, &mut self.icons, None, &self.tx.t(key), true).clicked() {
                    cmd = Some(name);
                }
            }
        });
        if let Some(e) = err {
            self.log(e);
        }
        if p != was {
            self.edit_run(|l, sel, seed| {
                change(l, sel, seed, &id, &p);
                Vec::new()
            });
        }
        if let Some(c) = cmd {
            self.pattern_command(c);
        }
    }

    /// Muster der Auswahl: Original mit kräftigem, Kopien mit gestricheltem Umriss
    pub(crate) fn pattern_overlay(&self, p: &egui::Painter, vr: Rect) {
        let list = self.project.shapes();
        let Some(id) = of_sel(list, &self.ed.sel) else { return };
        for i in members(list, &id).into_iter().filter(|i| !self.ed.sel.contains(i)).take(600) {
            let src = is_source(&list[i]);
            for path in shapes::shape_to_paths(&list[i]).into_iter().filter(|q| q.pts.len() > 1) {
                let mut pts: Vec<egui::Pos2> = path.pts.iter().map(|q| self.view.to_screen(vr, q.x as f32, q.y as f32)).collect();
                if path.closed {
                    pts.push(pts[0]);
                }
                if src {
                    p.add(egui::Shape::line(pts, Stroke::new(2.5, MARK)));
                } else {
                    p.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.4, MARK), 5.0, 4.0));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::livevars::Var;
    use crate::project::Project;

    fn opts(kind: &str) -> ArrayOpts {
        ArrayOpts { kind: kind.into(), cols: 3.0, rows: 2.0, spacing: "gap".into(), gap_x: 5.0, gap_y: 5.0, count: 6.0, total: 360.0, rotate: true, cx: 100.0, cy: 100.0 }
    }
    /// Dreieck (unsymmetrisch, damit Drehen und Spiegeln auffallen), 20 × 10 mm
    fn tri(id: &str, x: f64, y: f64) -> Value {
        let mut s = json!({ "id": id, "type": "polyline", "closed": true, "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "millingMode": "outside", "millingDepth": -2.0,
            "points": [{ "x": x, "y": y }, { "x": x + 40.0, "y": y }, { "x": x + 10.0, "y": y + 20.0 }] });
        shapes::update_polyline_bounds(&mut s);
        s
    }
    fn made(kind: &str) -> (Project, Editor, String) {
        let mut p = Project::empty();
        p.shapes_mut().push(tri("a", 0.0, 0.0));
        let mut ed = Editor::new(7);
        ed.sel = [0].into();
        ed.change(&mut p, |l, sel, seed| drop(create(l, sel, seed, &opts(kind))));
        let id = pat_id(&p.shapes()[0]).unwrap().to_string();
        (p, ed, id)
    }
    /// Kopien liegen genau da, wo die Werte sie haben wollen
    fn exact(p: &Project, id: &str) {
        let mut l = p.shapes().to_vec();
        let n = l.len();
        lay(&mut l, id, None, &mut 99);
        assert_eq!(l.len(), n);
        assert_eq!(l.as_slice(), p.shapes());
    }
    fn x_of(s: &Value) -> f64 {
        s["points"][0]["x"].as_f64().unwrap()
    }

    #[test]
    fn same_shapes_as_the_plain_array() {
        for kind in ["grid", "brick", "honey", "polar"] {
            let (p, ed, id) = made(kind);
            assert!(ed.notes.is_empty() && ed.pos == 1, "{kind}");
            let mut l = vec![tri("a", 0.0, 0.0)];
            ec::array(&mut l, &mut [0].into(), &mut 5, &opts(kind));
            assert_eq!(l.len(), p.shapes().len());
            for (a, b) in l.iter().zip(p.shapes()) {
                assert_eq!(a["points"], b["points"], "{kind}");
                assert!(fits(a, b));
            }
            assert_eq!(ed.sel.len(), 6);
            exact(&p, &id);
        }
    }

    #[test]
    fn copies_follow_the_original() {
        let (mut p, mut ed, id) = made("grid");
        let ids_before: Vec<Value> = p.shapes().iter().map(|s| s["id"].clone()).collect();
        // Einstellung am Original
        ed.sel = [0].into();
        ed.set_field(&mut p, "millingDepth", json!(-7.0));
        assert!(p.shapes().iter().all(|s| s["millingDepth"] == -7.0));
        // Original verschoben: alle mit
        ed.change(&mut p, |l, _, _| shapes::translate_shape(&mut l[0], 10.0, 4.0));
        assert_eq!(x_of(&p.shapes()[1]), 60.0);
        // Original breiter: der freie Abstand bleibt
        ed.set_size(&mut p, Some(30.0), None, false);
        assert!((x_of(&p.shapes()[1]) - x_of(&p.shapes()[0]) - 70.0).abs() < 1e-9);
        exact(&p, &id);
        assert!(ed.notes.is_empty(), "{:?}", ed.notes.len());
        assert_eq!(ids_before, p.shapes().iter().map(|s| s["id"].clone()).collect::<Vec<_>>());
        // alles zurück, Schritt für Schritt
        let steps = ed.pos;
        while ed.undo(&mut p) {}
        assert_eq!(p.shapes().len(), 1);
        ed.jump(&mut p, steps);
        exact(&p, &id);
    }

    #[test]
    fn values_can_be_changed_later() {
        let (mut p, mut ed, id) = made("grid");
        let keep: Vec<String> = p.shapes().iter().map(|s| id_of(s).to_string()).collect();
        let mut q = of(p.shapes(), &id).unwrap();
        assert!(q.set("cols", 5.0) && q.set("gapX", 1.0));
        ed.change(&mut p, |l, sel, seed| change(l, sel, seed, &id, &q));
        assert_eq!((p.shapes().len(), ed.sel.len()), (10, 10));
        assert!(p.shapes().iter().all(|s| pat_id(s) == Some(&id)) && ed.notes.is_empty());
        assert!(keep.iter().all(|k| p.shapes().iter().any(|s| id_of(s) == k)));
        // weniger Spalten; das Original bleibt ausgewählt, wenn nur es gewählt war
        ed.sel = [0].into();
        q.set("cols", 2.0);
        ed.change(&mut p, |l, sel, seed| change(l, sel, seed, &id, &q));
        assert_eq!((p.shapes().len(), ed.sel.clone()), (4, [0].into()));
        // zum Kreis
        q.o.kind = "polar".into();
        ed.change(&mut p, |l, sel, seed| change(l, sel, seed, &id, &q));
        assert_eq!(p.shapes().len(), 6);
        exact(&p, &id);
        // 1 × 1 und wieder zurück
        q.o.kind = "grid".into();
        q.set("cols", 1.0);
        q.set("rows", 1.0);
        ed.change(&mut p, |l, sel, seed| change(l, sel, seed, &id, &q));
        assert_eq!(p.shapes().len(), 1);
        assert!(!q.set("cols", 0.0) && !q.set("cols", 501.0));
        q.set("cols", 500.0);
        assert!(!q.set("rows", 6.0), "zu viele Teile");
    }

    #[test]
    fn hand_changed_and_deleted_copies() {
        let (mut p, mut ed, id) = made("grid");
        // Kopie verschoben: normale Form, ihr Platz bleibt leer
        let moved = id_of(&p.shapes()[1]).to_string();
        ed.change(&mut p, |l, _, _| shapes::translate_shape(&mut l[1], 3.0, 0.0));
        assert_eq!(ed.notes.pop().unwrap().key, "nat.pat.freed");
        let free = p.shapes().iter().find(|s| id_of(s) == moved).unwrap().clone();
        assert!(free.get(ARR).is_none());
        // Kopie gelöscht
        ed.sel = [2].into();
        ed.delete(&mut p);
        assert_eq!(of(p.shapes(), &id).unwrap().skip.len(), 2);
        // Original ändern: freie Form bleibt, Lücken bleiben
        ed.sel = [0].into();
        ed.set_field(&mut p, "millingDepth", json!(-9.0));
        assert_eq!(p.shapes().len(), 5);
        assert_eq!(p.shapes().iter().find(|s| id_of(s) == moved), Some(&free));
        // Lücken füllen
        let mut q = of(p.shapes(), &id).unwrap();
        q.skip.clear();
        ed.change(&mut p, |l, sel, seed| change(l, sel, seed, &id, &q));
        assert_eq!(p.shapes().len(), 7);
        // Original gelöscht: der Rest sind normale Formen
        ed.sel = sources(p.shapes(), &id).into_iter().collect();
        ed.delete(&mut p);
        assert_eq!(ed.notes.pop().unwrap().key, "nat.pat.loose");
        assert!(p.shapes().iter().all(|s| s.get(ARR).is_none()));
        assert_eq!(p.shapes().len(), 6);
    }

    #[test]
    fn the_whole_pattern_moves_turns_mirrors_and_scales() {
        for kind in ["grid", "brick", "polar"] {
            let (mut p, mut ed, id) = made(kind);
            let shape_list = |p: &Project| p.shapes().iter().map(|s| s["points"].clone()).collect::<Vec<_>>();
            ed.select_all(&p);
            for act in 0..5 {
                let b = ed.bounds(&p).unwrap();
                match act {
                    0 => ed.set_center(&mut p, Some(77.0), Some(33.0)),
                    1 => ed.rotate_by(&mut p, 90.0),
                    2 => ed.rotate_by(&mut p, 33.0),
                    3 => ed.transform(&mut p, "mirrorH"),
                    _ => ed.set_size(&mut p, Some((b.max_x - b.min_x) / MM_TO_PX * 1.5), None, true),
                }
                assert!(ed.notes.is_empty(), "{kind} {act}: {}", ed.notes[0].key);
                assert!(p.shapes().iter().all(|s| pat_id(s) == Some(&id)), "{kind} {act}");
                // danach am Original drehen: die Kopien folgen richtig, nichts springt
                let before = shape_list(&p);
                let mut l = p.shapes().to_vec();
                lay(&mut l, &id, None, &mut 3);
                for (a, b) in l.iter().zip(&before) {
                    assert!(near(&a["points"], b), "{kind} {act}");
                }
            }
        }
        // gerades Raster in der Breite gezogen: die Abstände gehen mit
        let (mut p, mut ed, id) = made("grid");
        ed.select_all(&p);
        ed.set_size(&mut p, Some(140.0), None, false);
        assert!(ed.notes.is_empty());
        assert!((of(p.shapes(), &id).unwrap().o.gap_x - 10.0).abs() < 1e-9);
    }

    #[test]
    fn copied_replaced_and_nested() {
        // ganzes Muster kopieren: ein eigenes Muster
        let (mut p, mut ed, _) = made("grid");
        ed.select_all(&p);
        ed.copy(&p);
        ed.paste(&mut p);
        assert_eq!((p.shapes().len(), ids(p.shapes()).len()), (12, 2));
        assert!(ed.notes.is_empty());
        // nur das Original kopieren: normale Form
        ed.sel = [0].into();
        ed.copy(&p);
        ed.paste(&mut p);
        assert!(p.shapes()[12].get(ARR).is_none());
        // Original ersetzt (z. B. Text bearbeitet): die neue Form tritt an seine Stelle
        let (mut p, mut ed, id2) = made("grid");
        ed.replace(&mut p, &[0].into(), vec![tri("neu", 8.0, 0.0), tri("neu2", 8.0, 30.0)]);
        assert_eq!(p.shapes().len(), 12);
        assert_eq!(sources(p.shapes(), &id2).len(), 2);
        exact(&p, &id2);
        // ein Muster aus einem Muster: das innere wird fest
        ed.select_all(&p);
        ed.change(&mut p, |l, sel, seed| assert_eq!(create(l, sel, seed, &opts("grid"))[0].key, "nat.pat.nested"));
        assert_eq!((p.shapes().len(), ids(p.shapes()).len()), (72, 1));
    }

    #[test]
    fn groups_and_islands_keep_their_links() {
        let mut p = Project::empty();
        let mut b = tri("b", 5.0, 2.0);
        b["islandFor"] = json!("a");
        b["groupId"] = json!("g");
        let mut a = tri("a", 0.0, 0.0);
        a["groupId"] = json!("g");
        *p.shapes_mut() = vec![a, b];
        let mut ed = Editor::new(5);
        ed.sel = [0, 1].into();
        ed.change(&mut p, |l, sel, seed| drop(create(l, sel, seed, &opts("grid"))));
        let check = |p: &Project| {
            for c in p.shapes().chunks(2) {
                assert_eq!(c[1]["islandFor"], c[0]["id"]);
                assert_eq!(c[1]["groupId"], c[0]["groupId"]);
            }
        };
        check(&p);
        assert_ne!(p.shapes()[2]["groupId"], "g");
        ed.sel = [0, 1].into();
        ed.set_field(&mut p, "millingDepth", json!(-5.0));
        check(&p);
        // alles zu einer Gruppe: bleibt ein Muster, neue Kopien kommen in die Gruppe
        ed.select_all(&p);
        ed.group(&mut p);
        let id = of_sel(p.shapes(), &ed.sel).unwrap();
        let mut q = of(p.shapes(), &id).unwrap();
        q.set("cols", 4.0);
        ed.change(&mut p, |l, sel, seed| change(l, sel, seed, &id, &q));
        assert_eq!(p.shapes().len(), 16);
        assert!(p.shapes().iter().all(|s| s["groupId"] == p.shapes()[0]["groupId"]));
    }

    #[test]
    fn variables_drive_the_pattern() {
        let (mut p, mut ed, id) = made("grid");
        let var = |e: &str| vec![Var { name: "anzahl".into(), expr: e.into() }];
        ed.set_vars(&mut p, &var("3"), None);
        let mut q = of(p.shapes(), &id).unwrap();
        q.fx.insert("cols".into(), "anzahl".into());
        ed.change(&mut p, |l, sel, seed| change(l, sel, seed, &id, &q));
        ed.set_vars(&mut p, &var("5"), None);
        assert_eq!((p.shapes().len(), uses(&p, "anzahl")), (10, 1));
        // zu viele: der alte Wert bleibt
        ed.set_vars(&mut p, &var("5000"), None);
        assert_eq!(p.shapes().len(), 10);
        ed.undo(&mut p);
        ed.undo(&mut p);
        assert_eq!(p.shapes().len(), 6);
        ed.redo(&mut p);
        ed.set_vars(&mut p, &[], Some("anzahl"));
        assert_eq!(p.shapes().len(), 10);
        assert!(of(p.shapes(), &id).unwrap().fx.is_empty());
    }

    #[test]
    #[ignore = "Zeitmessung: cargo test --release big_pattern -- --ignored --nocapture"]
    fn big_pattern_time() {
        let (mut p, mut ed, id) = made("grid");
        let mut q = of(p.shapes(), &id).unwrap();
        q.set("cols", 50.0);
        q.set("rows", 50.0);
        let t = std::time::Instant::now();
        ed.change(&mut p, |l, sel, seed| change(l, sel, seed, &id, &q));
        eprintln!("anlegen {:?}", t.elapsed());
        ed.sel = [0].into();
        let t = std::time::Instant::now();
        ed.set_center(&mut p, Some(5.0), None);
        eprintln!("Original verschieben {:?}", t.elapsed());
        ed.select_all(&p);
        let t = std::time::Instant::now();
        ed.set_center(&mut p, Some(500.0), None);
        eprintln!("alles verschieben {:?}", t.elapsed());
        assert!(p.shapes().len() == 2500 && p.shapes().iter().all(|s| pat_id(s) == Some(&id)));
    }

    #[test]
    fn foreign_files_are_checked() {
        let (p, _, _) = made("polar");
        let good = p.shapes()[0][ARR].clone();
        assert_eq!(Pat::parse(&good).unwrap().json(), good["o"]);
        for (k, v) in [("kind", json!("spiral")), ("cols", json!(1e9)), ("count", json!("x")), ("l", json!([5, 0, 0, 5])), ("cx", Value::Null)] {
            let mut bad = good.clone();
            bad["o"][k] = v;
            assert!(Pat::parse(&bad).is_none(), "{k}");
        }
        // kaputte Kennzeichnung: die Formen bleiben
        let mut l = vec![tri("a", 0.0, 0.0), tri("b", 60.0, 0.0)];
        l[0][ARR] = json!({ "id": "q", "o": 7 });
        l[1][ARR] = json!({ "id": "q", "k": "1,0" });
        sync(&mut l, &[], &mut 3);
        assert!(l.len() == 2 && l.iter().all(|s| s.get(ARR).is_none()));
    }

    #[test]
    fn texts_in_all_languages() {
        for l in ["de", "en", "fr", "es", "it", "nl", "pl"] {
            let t = crate::texts::Texts::new(l);
            for k in ["title", "hint", "hintCopy", "live", "liveTip", "info", "infoHoles", "source", "all", "holes", "free", "freed", "loose", "nested"] {
                assert!(t.has(&format!("nat.pat.{k}")), "{l}: {k}");
            }
        }
    }
}
