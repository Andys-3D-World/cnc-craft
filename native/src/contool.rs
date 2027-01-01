//! WERKZEUG „BEDINGUNG“ WIE IN DER APP (src-ui/contool.rs mit der Hülle src/editor/constrainTool.ts und der Maus in
//! src-ui/drawtools.rs). Art oben in der Leiste wählen (drawtools.rs, `con_kind`), dann Strecke(n), Punkte oder Kreise
//! anklicken: Waagerecht, Senkrecht, Parallel, Rechtwinklig, Winkel, Gleich lang, Länge, Punkte verbinden, Auf Linie/Kreis,
//! Festhalten, Tangential, Gleiche Mitte. Gelöst wird mit dem Rechenkern der App (sketchsolve.rs, 60 Schritte, gleiche
//! Gewichte); gespeichert an der zuerst angeklickten Form als „gcons“ mit „ns“ (gleiche Felder wie die App, also gleiche
//! Dateien). Zeichen an den Strecken (Klick = auswählen, Entf löscht, Doppelklick = Wert ändern bzw. wieder herstellen),
//! Anzeige „voll bestimmt / n frei“ je Gruppe, Nachrechnen nach dem Ziehen eines Knotens (nodeedit.rs) und nach dem
//! Verschieben mit der Auswahl (shell.rs). Jede fertige Änderung ist genau ein Rückgängig-Schritt.
//! Unterschied: die App löst zuerst über readInRust und rechnet nur bei unbrauchbarer Antwort im Fenster nach (auch Rust);
//! hier gilt eine unbrauchbare Antwort (nicht endliche Punkte) gleich als Widerspruch.
use crate::edit::Tool;
use crate::gcodesim::hypot2;
use crate::project::MM_TO_PX;
use crate::sketchsolve::{self, GCon, P};
use crate::texts::Texts;
use crate::{inputs, jsmath, shapes, App};
use eframe::egui::{self, pos2, vec2, Color32, FontId, Pos2, Rect, Response, Stroke};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;

const MM: f64 = MM_TO_PX;

/// Was bei jedem Klick angeklickt werden darf
pub fn steps(k: &str) -> &'static [&'static [&'static str]] {
    match k {
        "h" | "v" => &[&["seg"]],
        "len" => &[&["seg", "cir"]],
        "fix" => &[&["pt"]],
        "par" | "perp" | "ang" => &[&["seg"], &["seg"]],
        "eq" => &[&["seg", "cir"], &["seg", "cir"]],
        "coin" => &[&["pt"], &["pt"]],
        "on" => &[&["pt"], &["seg", "cir"]],
        "tan" => &[&["seg", "cir"], &["seg", "cir"]],
        _ => &[&["cir"], &["cir"]], // conc
    }
}

// ------------------------------------------------------------------ Helfer wie in JavaScript

fn num(v: &Value, k: &str) -> f64 {
    shapes::num(v, k)
}
fn truthy(v: Option<&Value>) -> bool {
    shapes::truthy(v)
}
fn ty(s: &Value) -> &str {
    s.get("type").and_then(Value::as_str).unwrap_or("")
}
fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}
fn id_of(s: &Value) -> &str {
    s.get("id").and_then(Value::as_str).unwrap_or("")
}
fn by_id(list: &[Value], id: &str) -> Option<usize> {
    list.iter().position(|s| s.get("id").and_then(Value::as_str) == Some(id))
}
/// `a === b` für zwei Felder (Zahlen als Zahl verglichen)
fn same_val(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (x, y) => x == y,
    }
}
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}
fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}
fn xy(v: &Value) -> P {
    P { x: num(v, "x"), y: num(v, "y") }
}
fn pj(p: P) -> Value {
    json!({ "x": p.x, "y": p.y })
}
/// `+x.toFixed(d)` als Zahl
fn round_to(x: f64, d: usize) -> f64 {
    jsmath::to_fixed(x, d).parse::<f64>().unwrap_or(f64::NAN)
}
/// Zahl in einer Bedingung als JSON (ganze Zahlen ohne „.0“ wie JSON.stringify)
fn jn(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 9e15 {
        json!(v as i64)
    } else {
        json!(v)
    }
}
/// `txt.replace(/^[øØ⌀]\s*/, "")`
pub fn strip_dia(s: &str) -> String {
    match s.strip_prefix(['ø', 'Ø', '⌀']) {
        Some(r) => r.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}').to_string(),
        None => s.to_string(),
    }
}
/// numText: Zahl für das Eingabefeld (bei Zoll 4 Stellen)
pub fn num_text(mm_v: f64, inch: bool) -> String {
    let v = if inch { mm_v / 25.4 } else { mm_v };
    jsmath::js_num(round_to(v, if inch { 4 } else { 3 }))
}
/// fmtLenShort(mm, 2)
fn fmt_len_short(mm: f64, inch: bool) -> String {
    crate::units::fmt_len_short(mm, 2.0, inch)
}

// ------------------------------------------------------------------ Formen

pub fn usable_line(s: &Value) -> bool {
    if !s.is_object() || truthy(s.get("textData")) || truthy(s.get("isText")) || ty(s) == "image" {
        return false;
    }
    if ty(s) == "rect" {
        return true;
    }
    let n = arr(s, "points").len();
    if ty(s) != "polyline" || n < 2 || n > 2000 {
        return false;
    }
    let differs = |n: &Value, k: &str| {
        let q = n.get(k);
        truthy(q) && (!same_val(q.and_then(|q| q.get("x")), n.get("x")) || !same_val(q.and_then(|q| q.get("y")), n.get("y")))
    };
    !arr(s, "bez").iter().any(|n| differs(n, "hi") || differs(n, "ho"))
}
pub fn is_circle(s: &Value) -> bool {
    ty(s) == "circle" && !truthy(s.get("textData"))
}
pub fn is_arc(s: &Value) -> bool {
    ty(s) == "arc" && !truthy(s.get("textData"))
}
pub fn is_curve(s: &Value) -> bool {
    ty(s) == "polyline" && !truthy(s.get("textData")) && arr(s, "bez").len() >= 2 && !usable_line(s)
}
/// Kennung der Form in ns: Polylinie = Punktzahl, -1 Kreis, -2 Bogen, -(100000 + Knoten) Kurve
fn ns_of(s: &Value) -> Value {
    if is_circle(s) {
        json!(-1)
    } else if is_arc(s) {
        json!(-2)
    } else if is_curve(s) {
        json!(-(100000 + arr(s, "bez").len() as i64))
    } else {
        match s.get("points").and_then(Value::as_array) {
            Some(a) => json!(a.len()),
            None => Value::Null,
        }
    }
}
/// Punktliste für den Rechenkern: Polylinie = ihre Punkte, Kreis = [Mitte, {x: Radius}], Bogen = [Start, Ende, Mitte des Bogens]
pub fn vec_of(s: &Value) -> Vec<P> {
    if is_circle(s) {
        return vec![xy(s), P { x: num(s, "w").abs(), y: 0.0 }];
    }
    if is_arc(s) {
        let (x, y) = (num(s, "x"), num(s, "y"));
        return vec![P { x, y }, P { x: x + num(s, "w"), y: y + num(s, "h") }, P { x: num(s, "midX"), y: num(s, "midY") }];
    }
    if is_curve(s) {
        return arr(s, "bez").iter().map(xy).collect();
    }
    arr(s, "points").iter().map(xy).collect()
}
/// Kreis oder Bogen einer Form: Mitte und Radius
pub fn circle_of(s: &Value) -> Option<(P, f64)> {
    if is_circle(s) {
        return Some((xy(s), num(s, "w").abs()));
    }
    if is_arc(s) {
        let v = vec_of(s);
        return sketchsolve::circumcircle(v[0], v[1], v[2]);
    }
    None
}
fn set(s: &mut Value, k: &str, v: Value) {
    if let Some(m) = s.as_object_mut() {
        m.insert(k.into(), v);
    }
}
fn del(s: &mut Value, k: &str) {
    if let Some(m) = s.as_object_mut() {
        m.shift_remove(k);
    }
}
/// Gelöste Punkte zurück in die Form
pub fn write_back(s: &mut Value, pts: &[P]) {
    let p = |i: usize| pts.get(i).copied().unwrap_or(P { x: f64::NAN, y: f64::NAN });
    if is_circle(s) {
        set(s, "x", json!(p(0).x));
        set(s, "y", json!(p(0).y));
        set(s, "w", json!(p(1).x.abs()));
        set(s, "h", json!(p(1).x.abs()));
        return;
    }
    if is_arc(s) {
        set(s, "x", json!(p(0).x));
        set(s, "y", json!(p(0).y));
        set(s, "w", json!(p(1).x - p(0).x));
        set(s, "h", json!(p(1).y - p(0).y));
        set(s, "midX", json!(p(2).x));
        set(s, "midY", json!(p(2).y));
        return;
    }
    if is_curve(s) {
        // Knoten verschieben, ihre Griffe gleich mit, dann die Kurve neu glätten
        let bez: Vec<Value> = arr(s, "bez")
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let q = p(i);
                let (dx, dy) = (q.x - num(n, "x"), q.y - num(n, "y"));
                let mut o = n.clone();
                set(&mut o, "x", json!(q.x));
                set(&mut o, "y", json!(q.y));
                for k in ["hi", "ho"] {
                    if truthy(n.get(k)) {
                        let h = &n[k];
                        set(&mut o, k, json!({ "x": num(h, "x") + dx, "y": num(h, "y") + dy }));
                    }
                }
                o
            })
            .collect();
        set(s, "bez", Value::Array(bez));
        crate::nodeedit::sync_points(s);
        del(s, "tabPts");
        return;
    }
    set(s, "points", Value::Array(pts.iter().map(|q| pj(*q)).collect()));
    let bez = s.get("bez").cloned();
    match bez {
        Some(Value::Array(b)) if b.len() == pts.len() => {
            let nb: Vec<Value> = b
                .iter()
                .zip(pts)
                .map(|(n, q)| {
                    let mut o = n.clone();
                    set(&mut o, "x", json!(q.x));
                    set(&mut o, "y", json!(q.y));
                    o
                })
                .collect();
            set(s, "bez", Value::Array(nb)); // gerade Knoten 1:1
        }
        _ => del(s, "bez"),
    }
    del(s, "tabPts");
    if s.get("tabMode").and_then(Value::as_str) == Some("manual") {
        set(s, "tabMode", json!("auto"));
    }
    shapes::update_polyline_bounds(s);
}

// ------------------------------------------------------------------ Gespeicherte Bedingungen

fn ns_ids(con: &Value) -> Vec<String> {
    con.get("ns").and_then(Value::as_object).map(|m| m.keys().cloned().collect()).unwrap_or_default()
}
fn parse(con: &Value) -> Option<GCon> {
    serde_json::from_value(con.clone()).ok()
}
/// idsOf: beteiligte Formen in der Reihenfolge der Punkte
pub fn ids_of(con: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    if let Some(c) = parse(con) {
        for (id, _) in sketchsolve::refs_of(&c) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}
/// gilt die Bedingung noch? (Formen da, Punktzahl unverändert, Besitzer ist beteiligt)
fn alive(con: &Value, owner: &str, list: &[Value]) -> bool {
    let ids = ns_ids(con);
    if !ids.iter().any(|i| i == owner) {
        return false;
    }
    let ns = &con["ns"];
    let shape_ok = ids.iter().all(|id| {
        let Some(s) = by_id(list, id).map(|k| &list[k]) else { return false };
        let n = ns.get(id).and_then(Value::as_f64).unwrap_or(f64::NAN);
        if n == -1.0 {
            is_circle(s)
        } else if n == -2.0 {
            is_arc(s)
        } else if n <= -100000.0 {
            is_curve(s) && arr(s, "bez").len() as f64 == -n - 100000.0
        } else {
            ty(s) == "polyline" && !is_curve(s) && s.get("points").and_then(Value::as_array).is_some_and(|a| a.len() as f64 == n)
        }
    });
    shape_ok && ids_of(con).iter().all(|id| ids.contains(id))
}
/// Bedingung an einer Form: Besitzer (Index), Stelle in gcons, Bedingung
pub struct Entry {
    pub owner: usize,
    pub idx: usize,
    pub c: Value,
}
pub fn all_cons(list: &[Value]) -> Vec<Entry> {
    let mut out = vec![];
    for (k, s) in list.iter().enumerate() {
        for (idx, con) in arr(s, "gcons").iter().enumerate() {
            if alive(con, id_of(s), list) {
                out.push(Entry { owner: k, idx, c: con.clone() });
            }
        }
    }
    out
}
pub fn has_cons(list: &[Value], id: &str) -> bool {
    all_cons(list).iter().any(|e| e.c.get("ns").and_then(Value::as_object).is_some_and(|m| m.contains_key(id)))
}
fn prune(list: &mut [Value]) {
    let snapshot = list.to_vec();
    for s in list.iter_mut() {
        if arr(s, "gcons").is_empty() {
            continue;
        }
        let owner = id_of(s).to_string();
        let keep: Vec<Value> = arr(s, "gcons").iter().filter(|c| alive(c, &owner, &snapshot)).cloned().collect();
        if keep.is_empty() {
            del(s, "gcons");
        } else {
            set(s, "gcons", Value::Array(keep));
        }
    }
}
/// Alle Bedingungen, die über gemeinsame Formen mit ids verbunden sind, und die beteiligten Formen
fn component(list: &[Value], ids: &[String], extra: &[Value]) -> (Vec<Value>, Vec<String>) {
    let all: Vec<Value> = all_cons(list).into_iter().map(|e| e.c).chain(extra.iter().cloned()).collect();
    let mut shapes: Vec<String> = vec![];
    for id in ids {
        if !shapes.contains(id) {
            shapes.push(id.clone());
        }
    }
    let mut taken = vec![false; all.len()];
    let mut order = vec![];
    let mut grew = true;
    while grew {
        grew = false;
        for (k, con) in all.iter().enumerate() {
            if taken[k] {
                continue;
            }
            let cid = ns_ids(con);
            if cid.iter().any(|id| shapes.contains(id)) {
                taken[k] = true;
                order.push(con.clone());
                for id in cid {
                    if !shapes.contains(&id) {
                        shapes.push(id);
                    }
                }
                grew = true;
            }
        }
    }
    (order, shapes)
}

/// Lösen und in die Zeichnung schreiben; false = Widerspruch (nichts geändert). weight(id, i): wie schwer ein Punkt geht
pub fn solve_apply(list: &mut [Value], ids: &[String], extra: &[Value], weight: &dyn Fn(&str, usize) -> f64) -> bool {
    let (cons, comp) = component(list, ids, extra);
    if cons.is_empty() {
        return true;
    }
    let mut shapes: sketchsolve::Shapes = vec![];
    for id in &comp {
        let Some(k) = by_id(list, id) else { return false };
        shapes.push((id.clone(), vec_of(&list[k])));
    }
    // Kreise verschieben sich lieber, als ihre Größe zu ändern
    let circ: Vec<&String> = comp.iter().filter(|id| by_id(list, id).is_some_and(|k| is_circle(&list[k]))).collect();
    let mut weights: HashMap<String, Vec<f64>> = HashMap::new();
    for (id, pts) in &shapes {
        let w = (0..pts.len()).map(|i| weight(id, i) * if i == 1 && circ.contains(&id) { 1e4 } else { 1.0 }).collect();
        weights.insert(id.clone(), w);
    }
    let Some(gc) = cons.iter().map(parse).collect::<Option<Vec<GCon>>>() else { return false };
    let r = sketchsolve::solve(&shapes, &gc, &weights, 60);
    if !r.ok {
        return false;
    }
    let usable = r.shapes.iter().all(|(id, pts)| {
        shapes.iter().find(|s| &s.0 == id).is_some_and(|s| s.1.len() == pts.len()) && pts.iter().all(|q| q.x.is_finite() && q.y.is_finite())
    });
    if !usable {
        return false;
    }
    for (id, pts) in &r.shapes {
        let before = shapes.iter().find(|s| &s.0 == id).map(|s| s.1.as_slice()).unwrap_or(&[]);
        let changed = !pts.iter().enumerate().all(|(i, q)| before.get(i).is_some_and(|b| b.x == q.x && b.y == q.y));
        if !changed {
            continue;
        }
        if let Some(k) = by_id(list, id) {
            write_back(&mut list[k], pts);
        }
    }
    true
}

// ------------------------------------------------------------------ Anklicken

/// Ziel unter der Maus: was angeklickt würde (pick { t, ref }) und was die Vorschau zeigt
#[derive(Clone, Debug)]
pub struct Found {
    pub pick: Value,
    d: f64,
    si: usize,
    pub a: Option<P>,
    pub b: Option<P>,
    pub p: Option<P>,
    pub c: Option<P>,
    pub r: Option<f64>,
}
fn found(pick: Value, d: f64, si: usize) -> Found {
    Found { pick, d, si, a: None, b: None, p: None, c: None, r: None }
}

/// Nächstes Ziel unter der Maus; Punkte haben Vorrang (sie liegen ja auch auf Strecken)
pub fn find_at(list: &[Value], w: P, types: &[&str], seg_tol: f64, pt_tol: f64) -> Option<Found> {
    let mut best: Option<Found> = None;
    let mut take = |mut f: Found, tol: f64, bonus: f64| {
        if f.d <= tol && best.as_ref().is_none_or(|b| f.d - bonus < b.d) {
            f.d -= bonus;
            best = Some(f);
        }
    };
    let has = |k: &str| types.contains(&k);
    for (si, s) in list.iter().enumerate().filter(|(_, s)| !crate::laserview::unseen(s)) {
        let id = s.get("id").cloned().unwrap_or(Value::Null);
        if is_circle(s) {
            let (x, y) = (num(s, "x"), num(s, "y"));
            let r = num(s, "w").abs();
            let dc = hypot2(w.x - x, w.y - y);
            if has("pt") {
                let mut f = found(json!({ "t": "pt", "ref": { "id": id, "i": 0 } }), dc, si);
                f.p = Some(xy(s));
                take(f, pt_tol, pt_tol);
            }
            if has("cir") {
                let mut f = found(json!({ "t": "cir", "ref": { "id": id } }), (dc - r).abs(), si);
                f.c = Some(xy(s));
                f.r = Some(r);
                take(f, seg_tol, 0.0);
            }
            continue;
        }
        if is_arc(s) {
            // Bogen: Endpunkte sind Punkte, der Bogen selbst zählt wie ein Kreis
            let v = vec_of(s);
            let g = shapes::arc_geometry(s);
            if has("pt") {
                for i in [0usize, 1] {
                    let q = v[i];
                    let mut f = found(json!({ "t": "pt", "ref": { "id": id, "i": i } }), hypot2(w.x - q.x, w.y - q.y), si);
                    f.p = Some(q);
                    take(f, pt_tol, pt_tol);
                }
            }
            if let (true, Some(g)) = (has("cir"), g) {
                let dc = hypot2(w.x - g.cx, w.y - g.cy);
                let mut f = found(json!({ "t": "cir", "ref": { "id": id, "arc": true } }), (dc - g.r).abs(), si);
                f.c = Some(P { x: g.cx, y: g.cy });
                f.r = Some(g.r);
                take(f, seg_tol, 0.0);
            }
            continue;
        }
        if is_curve(s) {
            // freie Kurve: nur ihre Knoten
            if has("pt") {
                for (i, n) in arr(s, "bez").iter().enumerate() {
                    let q = xy(n);
                    let mut f = found(json!({ "t": "pt", "ref": { "id": id, "i": i } }), hypot2(w.x - q.x, w.y - q.y), si);
                    f.p = Some(q);
                    take(f, pt_tol, pt_tol);
                }
            }
            continue;
        }
        if !usable_line(s) {
            continue;
        }
        let rect = ty(s) == "rect";
        let list_p: Vec<P> = if rect {
            let (x, y) = (num(s, "x"), num(s, "y"));
            shapes::make_rect_points(x, y, x + num(s, "w"), y + num(s, "h"), 0.0).iter().map(|q| P { x: q.x, y: q.y }).collect()
        } else {
            arr(s, "points").iter().map(xy).collect()
        };
        let closed = rect || truthy(s.get("closed"));
        let n = list_p.len();
        if has("pt") && !rect {
            for (i, q) in list_p.iter().enumerate() {
                let mut f = found(json!({ "t": "pt", "ref": { "id": id, "i": i } }), hypot2(w.x - q.x, w.y - q.y), si);
                f.p = Some(*q);
                take(f, pt_tol, pt_tol);
            }
        }
        if has("seg") {
            let end = if closed { n } else { n.saturating_sub(1) };
            for i in 0..end {
                let (a, b) = (list_p[i], list_p[(i + 1) % n]);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let l2 = dx * dx + dy * dy;
                if l2 < 1e-12 {
                    continue;
                }
                let u = jmax(0.0, jmin(1.0, ((w.x - a.x) * dx + (w.y - a.y) * dy) / l2));
                let j = (i + 1) % n;
                let mut f = found(json!({ "t": "seg", "ref": { "id": id, "i": i, "j": j } }), hypot2(w.x - a.x - dx * u, w.y - a.y - dy * u), si);
                f.a = Some(a);
                f.b = Some(b);
                take(f, seg_tol, 0.0);
            }
        }
    }
    best
}

fn same_pick(a: &Value, b: &Value) -> bool {
    let (ra, rb) = (&a["ref"], &b["ref"]);
    a.get("t") == b.get("t") && ra.get("id") == rb.get("id") && (a.get("t").and_then(Value::as_str) == Some("cir") || same_val(ra.get("i"), rb.get("i")))
}
fn pt_at(list: &[Value], r: &Value, k: &str) -> P {
    let Some(s) = r.get("id").and_then(Value::as_str).and_then(|id| by_id(list, id)) else { return P { x: f64::NAN, y: f64::NAN } };
    let i = num(r, k);
    arr(&list[s], "points").get(i as usize).filter(|_| i >= 0.0).map(xy).unwrap_or(P { x: f64::NAN, y: f64::NAN })
}

/// Winkel von Strecke a nach b in Grad (gegen den Uhrzeigersinn, 0…180)
fn angle_of(a: &Value, b: &Value, list: &[Value]) -> f64 {
    let (ai, aj, bi, bj) = (pt_at(list, a, "i"), pt_at(list, a, "j"), pt_at(list, b, "i"), pt_at(list, b, "j"));
    let (dx, dy) = (aj.x - ai.x, aj.y - ai.y);
    let (ex, ey) = (bj.x - bi.x, bj.y - bi.y);
    let mut deg = (jsmath::atan2(dx * ey - dy * ex, dx * ex + dy * ey) * 180.0) / std::f64::consts::PI;
    if deg < 0.0 {
        deg += 180.0;
    }
    deg
}

/// Bedingung aus den Klicks – oder ein Text-Schlüssel, warum es nicht geht
pub fn build(k: &str, p: &[Value], list: &[Value]) -> Result<Value, &'static str> {
    let ra = p[0]["ref"].clone();
    let rb = p.get(1).map(|b| b["ref"].clone()).unwrap_or(Value::Null);
    let ta = p[0].get("t").and_then(Value::as_str).unwrap_or("");
    let tb = p.get(1).and_then(|b| b.get("t")).and_then(Value::as_str).unwrap_or("");
    let same = ra.get("id").is_some() && ra.get("id") == rb.get("id");
    let shape = |r: &Value| r.get("id").and_then(Value::as_str).and_then(|id| by_id(list, id)).map(|k| &list[k]);
    Ok(match k {
        "h" | "v" => json!({ "k": k, "a": ra }),
        "par" | "perp" => json!({ "k": k, "a": ra, "b": rb }),
        "eq" => {
            if ta != tb {
                return Err("con.mixEq");
            }
            if ta == "cir" {
                json!({ "k": "eqR", "c": ra, "d": rb })
            } else {
                json!({ "k": "eq", "a": ra, "b": rb })
            }
        }
        "coin" => {
            if same {
                return Err("con.samePoint");
            }
            json!({ "k": "coin", "p": ra, "q": rb })
        }
        "fix" => {
            let s = shape(&ra);
            let i = num(&ra, "i") as usize;
            // Polylinie: der Punkt selbst (alle seine Felder), sonst { x, y }
            let at = match s {
                Some(s) if !is_circle(s) && !is_arc(s) && !is_curve(s) => arr(s, "points").get(i).cloned().unwrap_or(Value::Null),
                Some(s) => vec_of(s).get(i).map(|q| pj(*q)).unwrap_or(Value::Null),
                None => Value::Null,
            };
            json!({ "k": "fix", "p": ra, "at": at })
        }
        "on" => {
            if same {
                return Err("con.sameShape");
            }
            if tb == "cir" {
                json!({ "k": "onCirc", "p": ra, "c": rb })
            } else {
                json!({ "k": "onLine", "p": ra, "a": rb })
            }
        }
        "tan" => {
            if ta == "seg" && tb == "seg" {
                return Err("con.tanNeedsCircle");
            }
            if ta == "cir" && tb == "cir" {
                if same {
                    return Err("con.sameShape");
                }
                let (Some(k1), Some(k2)) = (shape(&ra).and_then(circle_of), shape(&rb).and_then(circle_of)) else { return Err("con.pickCircle") };
                let d = hypot2(k1.0.x - k2.0.x, k1.0.y - k2.0.y);
                json!({ "k": "tanC", "c": ra, "d": rb, "inner": d < jmax(k1.1, k2.1) })
            } else {
                let (seg, cir) = if ta == "seg" { (ra, rb) } else { (rb, ra) };
                json!({ "k": "tanL", "a": seg, "c": cir })
            }
        }
        "conc" => {
            if same {
                return Err("con.sameShape");
            }
            json!({ "k": "conc", "c": ra, "d": rb })
        }
        _ => return Err("con.pickSeg"),
    })
}

/// Art in der Leiste zu einer gespeicherten Bedingung (für Meldungen)
fn ui_kind(con: &Value) -> String {
    let k = con.get("k").and_then(Value::as_str).unwrap_or("").to_string();
    match k.as_str() {
        "eqR" => "eq".into(),
        "rad" => "len".into(),
        "onLine" | "onCirc" => "on".into(),
        "tanL" | "tanC" => "tan".into(),
        _ => k,
    }
}

/// Meldung für das Protokoll: Schlüssel und Werte (Werte „con.k.…“ werden übersetzt)
#[derive(Clone, Debug, PartialEq)]
pub struct Msg {
    pub key: &'static str,
    pub vars: Vec<(&'static str, String)>,
}
impl Msg {
    fn key(key: &'static str) -> Msg {
        Msg { key, vars: vec![] }
    }
    pub fn text(&self, tx: &Texts) -> String {
        if self.vars.is_empty() {
            return tx.t(self.key);
        }
        let vars: Vec<(&str, String)> = self.vars.iter().map(|(k, v)| (*k, if v.starts_with("con.k.") { tx.t(v) } else { v.clone() })).collect();
        tx.tv(self.key, &vars)
    }
}

/// Bedingung setzen und lösen. heavy: diese Formen bleiben eher stehen (die zuerst angeklickte). Gibt die Meldung zurück
pub fn add_con(list: &mut [Value], con: Value, heavy_ids: Vec<String>) -> (bool, Msg) {
    prune(list);
    let ids = ids_of(&con);
    let mut ns = serde_json::Map::new();
    for id in &ids {
        ns.insert(id.clone(), by_id(list, id).map(|k| ns_of(&list[k])).unwrap_or(Value::Null));
    }
    let mut stored = con.clone();
    set(&mut stored, "ns", Value::Object(ns));
    let heavy: Vec<String> = if ids.len() > 1 { heavy_ids } else { vec![] };
    let w = |id: &str, _: usize| if heavy.iter().any(|h| h == id) { 20.0 } else { 1.0 };
    if !solve_apply(list, &ids, std::slice::from_ref(&stored), &w) {
        return (false, Msg::key("con.conflict"));
    }
    if let Some(k) = ids.first().and_then(|id| by_id(list, id)) {
        let mut g: Vec<Value> = arr(&list[k], "gcons").to_vec();
        g.push(stored);
        set(&mut list[k], "gcons", Value::Array(g));
    }
    (true, Msg { key: "con.added", vars: vec![("k", format!("con.k.{}", ui_kind(&con)))] })
}

/// Wert-Eingabe nach dem Klick bzw. Doppelklick
#[derive(Clone, Debug, PartialEq)]
pub enum AskWhat {
    Rad { r: Value, first: String },
    Len { r: Value, first: String },
    Ang { a: Value, b: Value, first: String },
    Edit { owner: String, idx: usize },
}

/// Ergebnis eines Klicks
#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    /// nichts (weiterer Klick nötig, schon gewählt)
    Nothing,
    /// Hinweis, nichts geändert
    Note(Msg),
    /// Wert eingeben (Anfangstext)
    Ask(String, AskWhat),
    /// Bedingung gesetzt (true) oder Widerspruch (false)
    Done(bool, Msg),
}

/// Klick mit dem Werkzeug (conClick). picks: bisher angeklickt
pub fn click(list: &mut [Value], kind: &str, picks: &mut Vec<Value>, w: P, seg_tol: f64, pt_tol: f64, inch: bool) -> Click {
    let all = steps(kind);
    let Some(step) = all.get(picks.len()) else {
        picks.clear();
        return Click::Nothing;
    };
    let Some(f) = find_at(list, w, step, seg_tol, pt_tol) else {
        let key = if step.len() == 1 && step[0] == "pt" {
            "con.pickPoint"
        } else if step.contains(&"seg") {
            "con.pickSeg"
        } else {
            "con.pickCircle"
        };
        return Click::Note(Msg::key(key));
    };
    if picks.iter().any(|p| same_pick(p, &f.pick)) {
        return Click::Nothing;
    }
    if f.pick.get("t").and_then(Value::as_str) != Some("cir") && ty(&list[f.si]) == "rect" {
        shapes::convert_to_polyline(&mut list[f.si]);
    }
    picks.push(f.pick);
    if picks.len() < all.len() {
        return Click::Nothing;
    }
    let picks = std::mem::take(picks);
    let first = picks[0]["ref"].get("id").and_then(Value::as_str).unwrap_or("").to_string();
    if kind == "len" {
        let p = &picks[0];
        let r = p["ref"].clone();
        let shape = r.get("id").and_then(Value::as_str).and_then(|id| by_id(list, id)).map(|k| &list[k]);
        match p.get("t").and_then(Value::as_str) {
            Some("cir") => {
                let d = (shape.and_then(circle_of).map_or(0.0, |k| k.1) * 2.0) / MM;
                return Click::Ask(num_text(d, inch), AskWhat::Rad { r, first });
            }
            Some("seg") => {
                let (a, b) = (pt_at(list, &r, "i"), pt_at(list, &r, "j"));
                let cur = hypot2(b.x - a.x, b.y - a.y) / MM;
                return Click::Ask(num_text(cur, inch), AskWhat::Len { r, first });
            }
            _ => return Click::Nothing,
        }
    }
    if kind == "ang" {
        let (a, b) = (picks[0]["ref"].clone(), picks[1]["ref"].clone());
        let init = jsmath::js_num(round_to(angle_of(&a, &b, list), 2));
        return Click::Ask(init, AskWhat::Ang { a, b, first });
    }
    match build(kind, &picks, list) {
        Err(key) => Click::Note(Msg::key(key)),
        Ok(con) => {
            let (ok, m) = add_con(list, con, vec![first]);
            Click::Done(ok, m)
        }
    }
}

/// Eingegebener Wert (None = abgebrochen): Bedingung setzen bzw. ändern. None = nichts getan
pub fn answer(list: &mut [Value], what: &AskWhat, txt: Option<&str>, inch: bool) -> Option<(bool, Msg)> {
    let txt = txt?;
    match what {
        AskWhat::Rad { r, first } => {
            let m = inputs::typed_len(&strip_dia(txt), inch);
            (m > 0.0).then(|| add_con(list, json!({ "k": "rad", "c": r, "v": jn((m / 2.0) * MM) }), vec![first.clone()]))
        }
        AskWhat::Len { r, first } => {
            let m = inputs::typed_len(txt, inch);
            (m > 0.0).then(|| add_con(list, json!({ "k": "len", "a": r, "v": jn(m * MM) }), vec![first.clone()]))
        }
        AskWhat::Ang { a, b, first } => {
            let v = inputs::typed_angle(txt);
            v.is_finite().then(|| add_con(list, json!({ "k": "ang", "a": a, "b": b, "v": jn(v) }), vec![first.clone()]))
        }
        AskWhat::Edit { owner, idx } => {
            let k = stored(list, owner, *idx)?.get("k").and_then(Value::as_str).unwrap_or("").to_string();
            if k == "ang" {
                let v = inputs::typed_angle(txt);
                return v.is_finite().then(|| change(list, owner, *idx, v, Msg { key: "con.angSet", vars: vec![("v", jsmath::js_num(round_to(v, 3)))] }));
            }
            let m = inputs::typed_len(&strip_dia(txt), inch);
            if !(m > 0.0) {
                return None;
            }
            let v = if k == "rad" { (m / 2.0) * MM } else { m * MM };
            let shown = format!("{} {}", crate::units::fmt_len(m, 2.0, inch), if inch { "in" } else { "mm" });
            Some(change(list, owner, *idx, v, Msg { key: "con.lenSet", vars: vec![("v", shown)] }))
        }
    }
}

fn stored<'a>(list: &'a [Value], owner: &str, idx: usize) -> Option<&'a Value> {
    by_id(list, owner).and_then(|k| arr(&list[k], "gcons").get(idx)).filter(|c| truthy(Some(c)))
}
/// Wert einer gespeicherten Bedingung ändern und lösen; Widerspruch = alter Wert zurück
fn change(list: &mut [Value], owner: &str, idx: usize, v: f64, msg: Msg) -> (bool, Msg) {
    let Some(k) = by_id(list, owner) else { return (false, msg) };
    let Some(con) = list[k].get_mut("gcons").and_then(Value::as_array_mut).and_then(|g| g.get_mut(idx)) else { return (false, msg) };
    let old = con.get("v").cloned();
    let ids = ns_ids(con);
    set(con, "v", jn(v));
    if !solve_apply(list, &ids, &[], &|_, _| 1.0) {
        if let Some(con) = list[k].get_mut("gcons").and_then(Value::as_array_mut).and_then(|g| g.get_mut(idx)) {
            match old {
                Some(o) => set(con, "v", o),
                None => del(con, "v"),
            }
        }
        return (false, Msg::key("con.conflict"));
    }
    (true, msg)
}

/// Doppelklick auf ein Zeichen: Länge/Durchmesser/Winkel neu eingeben, sonst die Bedingung wieder herstellen
pub enum Edit {
    Ask(String, AskWhat),
    Done(Msg),
}
pub fn edit(list: &mut [Value], owner: &str, idx: usize, inch: bool) -> Option<Edit> {
    let con = stored(list, owner, idx)?.clone();
    let ids = ns_ids(&con);
    let k = con.get("k").and_then(Value::as_str).unwrap_or("").to_string();
    if k == "len" || k == "rad" || k == "ang" {
        let v0 = num(&con, "v");
        let initial = match k.as_str() {
            "len" => num_text(v0 / MM, inch),
            "rad" => num_text((v0 * 2.0) / MM, inch),
            _ => jsmath::js_num(round_to(v0, 3)),
        };
        return Some(Edit::Ask(initial, AskWhat::Edit { owner: owner.to_string(), idx }));
    }
    let ok = solve_apply(list, &ids, &[], &|_, _| 1.0);
    Some(Edit::Done(Msg::key(if ok { "con.restored" } else { "con.conflict" })))
}

/// Gewählte Bedingung löschen (nicht die Form)
pub fn delete(list: &mut [Value], owner: &str, idx: usize) -> bool {
    let Some(k) = by_id(list, owner) else { return false };
    if stored(list, owner, idx).is_none() {
        return false;
    }
    let keep: Vec<Value> = arr(&list[k], "gcons").iter().enumerate().filter(|(i, _)| *i != idx).map(|(_, c)| c.clone()).collect();
    if keep.is_empty() {
        del(&mut list[k], "gcons");
    } else {
        set(&mut list[k], "gcons", Value::Array(keep));
    }
    true
}

/// Nach dem Ziehen eines Punkts: nachrechnen, der gezogene Punkt bleibt bei der Maus (sonst zurück auf prev)
pub fn after_node_move(list: &mut [Value], si: usize, node: usize, prev: &[P]) {
    let id = id_of(&list[si]).to_string();
    if !has_cons(list, &id) {
        return;
    }
    let me = id.clone();
    let w = move |s: &str, i: usize| if s == me && i == node { 1e6 } else { 1.0 };
    if !solve_apply(list, std::slice::from_ref(&id), &[], &w) {
        write_back(&mut list[si], prev);
    }
}

/// Nach dem Verschieben mit der Auswahl: verbundene Formen folgen. None = nichts zu tun, Some(false) = Widerspruch
pub fn after_move(list: &mut [Value], ids: &[String]) -> Option<bool> {
    let mut moved: Vec<String> = vec![];
    for id in ids {
        if has_cons(list, id) && !moved.contains(id) {
            moved.push(id.clone());
        }
    }
    if moved.is_empty() {
        return None;
    }
    let m2 = moved.clone();
    let w = move |id: &str, _: usize| if m2.iter().any(|m| m == id) { 1e4 } else { 1.0 };
    Some(solve_apply(list, &moved, &[], &w))
}

// ------------------------------------------------------------------ Zeichen und Freiheitsgrade

pub fn glyph_text(con: &Value, inch: bool) -> String {
    let v = num(con, "v");
    match con.get("k").and_then(Value::as_str).unwrap_or("") {
        "len" => fmt_len_short(v / MM, inch),
        "rad" => format!("Ø{}", fmt_len_short((v * 2.0) / MM, inch)),
        "ang" => format!("{}°", jsmath::js_num(round_to(v, 2))),
        "h" => "H".into(),
        "v" => "V".into(),
        "par" => "∥".into(),
        "perp" => "⊥".into(),
        "eq" | "eqR" => "=".into(),
        "coin" => "●".into(),
        "fix" => "■".into(),
        "onLine" | "onCirc" => "∘".into(),
        "tanL" | "tanC" => "T".into(),
        "conc" => "◎".into(),
        _ => "?".into(),
    }
}

type PtsMap = HashMap<String, Vec<P>>;
/// Wo die Zeichen einer Bedingung stehen (Welt) und in welche Richtung sie von der Linie weg rücken
fn spots(con: &Value, sh: &PtsMap) -> Vec<(P, f64, f64)> {
    let nan = P { x: f64::NAN, y: f64::NAN };
    let get = |r: &Value, i: f64| -> P {
        let v = r.get("id").and_then(Value::as_str).and_then(|id| sh.get(id));
        v.and_then(|v| (i >= 0.0).then(|| v.get(i as usize).copied()).flatten()).unwrap_or(nan)
    };
    let seg = |s: &Value| {
        let (a, b) = (get(s, num(s, "i")), get(s, num(s, "j")));
        (P { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 }, -(b.y - a.y), b.x - a.x)
    };
    let cir = |r: &Value| {
        if truthy(r.get("arc")) {
            return (get(r, 2.0), 0.0, 1.0); // Bogen: Zeichen am Punkt auf dem Bogen
        }
        let (c0, c1) = (get(r, 0.0), get(r, 1.0));
        (P { x: c0.x, y: c0.y + c1.x }, 0.0, 1.0)
    };
    let pnt = |r: &Value| (get(r, num(r, "i")), 1.0, 1.0);
    let g = |k: &str| &con[k];
    match con.get("k").and_then(Value::as_str).unwrap_or("") {
        "h" | "v" | "len" => vec![seg(g("a"))],
        "par" | "perp" | "eq" | "ang" => vec![seg(g("a")), seg(g("b"))],
        "coin" | "fix" | "onLine" | "onCirc" => vec![pnt(g("p"))],
        "rad" => vec![cir(g("c"))],
        "conc" | "eqR" | "tanC" => vec![cir(g("c")), cir(g("d"))],
        "tanL" => vec![seg(g("a")), cir(g("c"))],
        _ => vec![],
    }
}

/// Gruppen: Formen, die über Bedingungen zusammenhängen (Kennungen, Bedingungen) in der Reihenfolge der App
pub fn groups(list: &[Entry]) -> Vec<(Vec<String>, Vec<Value>)> {
    let mut parent: HashMap<String, String> = HashMap::new();
    fn find(p: &HashMap<String, String>, a: &str) -> String {
        let mut a = a.to_string();
        while p.get(&a) != Some(&a) {
            a = p[&a].clone();
        }
        a
    }
    for e in list {
        let ids = ns_ids(&e.c);
        for id in &ids {
            parent.entry(id.clone()).or_insert_with(|| id.clone());
        }
        for id in ids.iter().skip(1) {
            let (ra, rb) = (find(&parent, id), find(&parent, &ids[0]));
            parent.insert(ra, rb);
        }
    }
    let mut out: Vec<(String, Vec<String>, Vec<Value>)> = vec![];
    for e in list {
        let ids = ns_ids(&e.c);
        let Some(first) = ids.first() else { continue };
        let root = find(&parent, first);
        let gi = match out.iter().position(|g| g.0 == root) {
            Some(i) => i,
            None => {
                out.push((root, vec![], vec![]));
                out.len() - 1
            }
        };
        for id in ids {
            if !out[gi].1.contains(&id) {
                out[gi].1.push(id);
            }
        }
        out[gi].2.push(e.c.clone());
    }
    out.into_iter().map(|g| (g.1, g.2)).collect()
}

/// Freiheiten einer Gruppe (0 = voll bestimmt)
pub fn group_freedom(list: &[Value], ids: &[String], cons: &[Value]) -> Option<usize> {
    let mut sh: sketchsolve::Shapes = vec![];
    let mut circles = vec![];
    for id in ids {
        let k = by_id(list, id)?;
        sh.push((id.clone(), vec_of(&list[k])));
        if is_circle(&list[k]) {
            circles.push(id.clone());
        }
    }
    let gc = cons.iter().map(parse).collect::<Option<Vec<GCon>>>()?;
    Some(sketchsolve::freedom(&sh, &gc, &circles))
}

/// Text für die Statuszeile: was als Nächstes angeklickt wird
pub fn prompt(kind: &str, n: usize, tx: &Texts) -> String {
    let st = steps(kind);
    let step = st.get(n).unwrap_or(&st[0]);
    let what = if step.len() > 1 {
        if step.contains(&"pt") {
            "any"
        } else if step.contains(&"seg") {
            "segOrCircle"
        } else {
            "circle"
        }
    } else if step[0] == "seg" {
        "seg"
    } else if step[0] == "pt" {
        "point"
    } else {
        "circle"
    };
    tx.tv(&format!("con.prompt.{what}"), &[("k", tx.t(&format!("con.k.{kind}"))), ("n", (n + 1).to_string()), ("of", st.len().to_string())])
}

// ------------------------------------------------------------------ Zustand und Oberfläche

struct Glyph {
    r: Rect,
    owner: String,
    idx: usize,
}

/// offenes Eingabefeld an der Maus
struct Ask {
    at: Pos2,
    text: String,
    focused: bool,
    what: AskWhat,
}

#[derive(Default)]
pub struct ConState {
    picks: Vec<Value>,
    hover: Option<Found>,
    /// gewähltes Zeichen (Besitzer, Stelle)
    sel: Option<(String, usize)>,
    glyphs: RefCell<Vec<Glyph>>,
    free: RefCell<HashMap<String, Option<usize>>>,
    ask: Option<Ask>,
    /// Zeichnung vor dem ersten Klick (ein Rückgängig-Schritt für alles bis zum Ende)
    before: Option<Vec<Value>>,
    /// Maus auf einem Zeichen gedrückt: bis zum Loslassen nichts anderes
    press_glyph: bool,
}

fn kind_of(app: &App) -> String {
    let k = app.dt.opts.con_kind.as_str();
    if crate::drawtools::CON_KINDS.contains(&k) {
        k.to_string()
    } else {
        "h".into()
    }
}

impl App {
    /// conReset (Werkzeug oder Art gewechselt); was bis hier geändert wurde (Rechteck → Polylinie), wird ein Schritt
    pub fn con_reset(&mut self) {
        self.con.picks.clear();
        self.con.hover = None;
        self.con.ask = None;
        self.con_commit();
    }
    /// Werkzeug gewechselt: auch das gewählte Zeichen vergessen
    pub fn con_tool_changed(&mut self) {
        self.con.sel = None;
        self.con_reset();
    }
    fn con_begin(&mut self) {
        if self.con.before.is_none() {
            self.con.before = Some(self.project.shapes().to_vec());
        }
    }
    fn con_commit(&mut self) {
        if let Some(b) = self.con.before.take() {
            self.ed.record_since(&mut self.project, b);
            self.refresh(false);
        }
    }
    fn con_log(&mut self, m: &Msg) {
        let s = m.text(&self.tx);
        self.log(s);
    }

    /// Text für die Statuszeile
    pub fn con_hint(&self) -> String {
        format!("{} · {}", prompt(&kind_of(self), self.con.picks.len(), &self.tx), self.tx.t("hint.constrain"))
    }

    /// Befehlszeile: Art gewählt (HOR, PAR …) – Werkzeug mit dieser Art einschalten
    pub fn con_from_command(&mut self, ck: &str) -> String {
        self.dt.opts.con_kind = ck.to_string();
        self.dt_save();
        self.set_tool(Tool::Constrain);
        self.ms_kind_changed();
        self.tx.t(&format!("con.k.{ck}"))
    }

    /// Maus auf der Zeichenfläche (nach Bemaßung): Eingabefeld, Zeichen anklicken/doppelklicken, Werkzeug „Bedingung“.
    /// true = verbraucht
    pub fn con_input(&mut self, ui: &egui::Ui, resp: &Response, vr: Rect) -> bool {
        if self.con_ask_field(ui) {
            return true;
        }
        let tool = self.ed.tool;
        let (pressed, released, dbl) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released(), i.pointer.button_double_clicked(egui::PointerButton::Primary)));
        let hover = resp.hover_pos();
        let glyph = hover.and_then(|h| self.con.glyphs.borrow().iter().rev().find(|g| g.r.expand(2.0).contains(h)).map(|g| (g.owner.clone(), g.idx)));
        // Doppelklick auf ein Zeichen: Wert eingeben bzw. wieder herstellen
        if dbl && resp.hovered() {
            if let (Some((owner, idx)), Some(h)) = (glyph.clone(), hover) {
                self.con.press_glyph = false;
                self.con_edit(&owner, idx, h);
                return true;
            }
        }
        if self.con.press_glyph {
            if released || !ui.input(|i| i.pointer.primary_down()) {
                self.con.press_glyph = false;
            }
            return true;
        }
        // Zeichen angeklickt (Auswahl oder Bedingung): auswählen (Entf löscht, Doppelklick ändert)
        if pressed && resp.hovered() && matches!(tool, Tool::Select | Tool::Constrain) {
            self.con.sel = glyph.clone();
            if glyph.is_some() {
                self.con.press_glyph = true;
                return true;
            }
        }
        if tool != Tool::Constrain {
            return false;
        }
        let Some(h) = hover else {
            self.con.hover = None;
            return true;
        };
        let raw = self.view.to_world(vr, h);
        let w = P { x: raw[0], y: raw[1] };
        let k = kind_of(self);
        let (seg_tol, pt_tol) = (self.screen_dist(10.0), self.screen_dist(12.0));
        self.con.hover = steps(&k).get(self.con.picks.len()).and_then(|st| find_at(self.project.shapes(), w, st, seg_tol, pt_tol));
        if resp.clicked_by(egui::PointerButton::Primary) {
            self.con_begin();
            let inch = crate::unitfld::inch();
            let mut picks = std::mem::take(&mut self.con.picks);
            let out = click(self.project.shapes_mut(), &k, &mut picks, w, seg_tol, pt_tol, inch);
            self.con.picks = picks;
            if matches!(out, Click::Nothing | Click::Note(_)) && self.con.before.as_deref() == Some(self.project.shapes()) {
                self.con.before = None; // nichts geändert: kein offener Schritt
            }
            match out {
                Click::Nothing => {}
                Click::Note(m) => self.con_log(&m),
                Click::Ask(initial, what) => self.con.ask = Some(Ask { at: h, text: initial, focused: false, what }),
                Click::Done(_, m) => {
                    self.con_log(&m);
                    self.con_commit();
                }
            }
            self.refresh(false);
        }
        true
    }

    fn con_edit(&mut self, owner: &str, idx: usize, at: Pos2) {
        self.con_begin();
        match edit(self.project.shapes_mut(), owner, idx, crate::unitfld::inch()) {
            Some(Edit::Ask(initial, what)) => self.con.ask = Some(Ask { at, text: initial, focused: false, what }),
            Some(Edit::Done(m)) => {
                self.con_log(&m);
                self.con_commit();
            }
            None => self.con_commit(),
        }
    }

    /// kleines Eingabefeld an der Maus; true = es ist offen. Enter übernimmt, Escape oder Klick daneben bricht ab
    fn con_ask_field(&mut self, ui: &egui::Ui) -> bool {
        let Some(mut a) = self.con.ask.take() else { return false };
        let mut done = None;
        egui::Area::new(egui::Id::unique("con-edit")).order(egui::Order::Foreground).fixed_pos(a.at + vec2(12.0, -10.0)).show(ui.ctx(), |ui| {
            let r = ui.add(crate::theme::line(&mut a.text).desired_width(90.0).font(FontId::monospace(12.0)));
            if !a.focused {
                r.request_focus();
            }
            let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if esc {
                done = Some(false);
            } else if enter {
                done = Some(true);
            } else if a.focused && r.lost_focus() {
                done = Some(false);
            }
        });
        match done {
            None => {
                a.focused = true;
                self.con.ask = Some(a);
            }
            Some(ok) => {
                let inch = crate::unitfld::inch();
                let res = answer(self.project.shapes_mut(), &a.what, ok.then_some(a.text.as_str()), inch);
                if let Some((_, m)) = res {
                    self.con_log(&m);
                }
                self.con_commit();
            }
        }
        true
    }

    /// Taste: Entf löscht die gewählte Bedingung (nicht die Form). true = verbraucht
    pub fn con_key(&mut self, key: &str) -> bool {
        if key != "delete" {
            return false;
        }
        let Some((owner, idx)) = self.con.sel.take() else { return false };
        let mut ok = false;
        self.ed.change(&mut self.project, |list, _, _| ok = delete(list, &owner, idx));
        self.refresh(false);
        if ok {
            let m = self.tx.t("con.deleted");
            self.log(m);
        }
        true
    }
    pub fn con_escape(&mut self) -> bool {
        let busy = self.con.ask.is_some();
        if busy {
            self.con.ask = None;
            self.con_commit();
        }
        busy
    }

    /// Nach dem Ziehen eines Knotens (nodeedit.rs): Form si, Knoten node, Punkte davor
    pub fn con_after_node(&mut self, si: usize, node: usize, prev: &[P]) {
        if si < self.project.shapes().len() {
            after_node_move(self.project.shapes_mut(), si, node, prev);
        }
    }
    /// Punkte einer Form vor dem Ziehen (conSnapshot)
    pub fn con_snapshot(&self, si: usize) -> Option<Vec<P>> {
        self.project.shapes().get(si).filter(|s| s.get("points").is_some()).map(vec_of)
    }
    /// Nach dem Verschieben mit der Auswahl (vor dem Rückgängig-Schritt): verbundene Formen folgen
    pub fn con_after_move_sel(&mut self) {
        let ids: Vec<String> = self.ed.sel.iter().filter_map(|&i| self.project.shapes().get(i)).map(|s| id_of(s).to_string()).collect();
        if after_move(self.project.shapes_mut(), &ids) == Some(false) {
            let m = self.tx.t("con.brokenByMove");
            self.log(m);
        }
    }

    /// Zeichen der Bedingungen, „bestimmt / frei“ und die Vorschau des Werkzeugs (über der Zeichnung)
    pub fn con_overlay(&self, p: &egui::Painter, vr: Rect) {
        let v = &self.view;
        let scr = |q: P| v.to_screen(vr, q.x as f32, q.y as f32);
        let list = self.project.shapes();
        let mut glyphs = self.con.glyphs.borrow_mut();
        glyphs.clear();
        let mut entries = if crate::facts::of(&self.project).tied.is_empty() { vec![] } else { all_cons(list) };
        entries.retain(|e| !crate::laserview::unseen(&list[e.owner]));
        let inch = crate::unitfld::inch();
        if !entries.is_empty() {
            let mut sh: PtsMap = HashMap::new();
            let mut order: Vec<String> = vec![];
            for e in &entries {
                for id in ns_ids(&e.c) {
                    if !sh.contains_key(&id) {
                        if let Some(k) = by_id(list, &id) {
                            sh.insert(id.clone(), vec_of(&list[k]));
                            order.push(id);
                        }
                    }
                }
            }
            let shapes_v: sketchsolve::Shapes = order.iter().map(|id| (id.clone(), sh[id].clone())).collect();
            let font = FontId::proportional(11.0);
            let mut used: Vec<(f32, f32)> = vec![];
            for e in &entries {
                let ok = parse(&e.c).is_some_and(|c| sketchsolve::valid(&c, &shapes_v) && sketchsolve::satisfied(&c, &shapes_v, 0.002 * MM));
                let owner = id_of(&list[e.owner]).to_string();
                let selected = self.con.sel.as_ref().is_some_and(|(o, i)| *o == owner && *i == e.idx);
                let text = glyph_text(&e.c, inch);
                for (q, nx, ny) in spots(&e.c, &sh) {
                    let c = scr(q);
                    let nl = hypot2(nx, ny);
                    let nl = if nl == 0.0 || nl.is_nan() { 1.0 } else { nl };
                    let mut x = c.x + (nx / nl) as f32 * 12.0;
                    let y = c.y - (ny / nl) as f32 * 12.0;
                    while used.iter().any(|u| (u.0 - x).abs() < 14.0 && (u.1 - y).abs() < 14.0) {
                        x += 15.0;
                    }
                    used.push((x, y));
                    let fg = if selected { Color32::from_rgb(0x22, 0x22, 0x22) } else { Color32::WHITE };
                    // ∥ und ⊥ fehlen in den Schriften: als Striche zeichnen (theme.rs prüft die übrigen Zeichen)
                    let lines = text == "∥" || text == "⊥";
                    let g = p.layout_no_wrap(if lines { String::new() } else { text.clone() }, font.clone(), fg);
                    let w = (g.size().x + 6.0).max(14.0);
                    let r = Rect::from_center_size(pos2(x, y), vec2(w, 14.0));
                    let bg = if selected {
                        Color32::from_rgba_unmultiplied(255, 225, 77, 242)
                    } else if ok {
                        Color32::from_rgba_unmultiplied(40, 110, 170, 235)
                    } else {
                        Color32::from_rgba_unmultiplied(200, 50, 50, 242)
                    };
                    p.rect_filled(r, 3.0, bg);
                    if lines {
                        let (c, st) = (r.center(), Stroke::new(1.4, fg));
                        if text == "∥" {
                            for dx in [-2.0, 2.0] {
                                p.line_segment([c + vec2(dx + 1.5, -4.0), c + vec2(dx - 1.5, 4.0)], st);
                            }
                        } else {
                            p.line_segment([c + vec2(0.0, -4.0), c + vec2(0.0, 4.0)], st);
                            p.line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, 4.0)], st);
                        }
                    } else {
                        p.galley(r.center() - g.size() / 2.0 + vec2(0.0, 0.5), g, fg);
                    }
                    glyphs.push(Glyph { r, owner: owner.clone(), idx: e.idx });
                }
            }
            // Wie weit ist die Skizze bestimmt? (je Gruppe, Ergebnis gemerkt)
            for (ids, cons) in groups(&entries) {
                let mut sig = String::new();
                for id in &ids {
                    let pts = sh.get(id).map(Vec::as_slice).unwrap_or(&[]);
                    let sum = pts.iter().fold(0.0, |a, q| a + q.x * 1.3 + q.y * 0.7);
                    sig += &format!("{id}:{}:{};", pts.len(), jsmath::to_fixed(sum, 4));
                }
                for c in &cons {
                    sig += &format!("{}={};", c.get("k").and_then(Value::as_str).unwrap_or(""), c.get("v").map(|v| v.to_string()).unwrap_or_default());
                }
                let cached = self.con.free.borrow().get(&sig).copied();
                let free = match cached {
                    Some(f) => f,
                    None => {
                        let f = group_freedom(list, &ids, &cons);
                        let mut m = self.con.free.borrow_mut();
                        if m.len() > 200 {
                            m.clear();
                        }
                        m.insert(sig, f);
                        f
                    }
                };
                let Some(free) = free else { continue };
                let (mut x0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
                for id in &ids {
                    if let Some(b) = by_id(list, id).and_then(|k| shapes::shape_bounds(&list[k])) {
                        x0 = x0.min(b.min_x);
                        y1 = y1.max(b.max_y);
                    }
                }
                if !x0.is_finite() {
                    continue;
                }
                let at = scr(P { x: x0, y: y1 });
                let text = if free == 0 { format!("✓ {}", self.tx.t("con.full")) } else { self.tx.tv("con.free", &[("n", free.to_string())]) };
                let g = p.layout_no_wrap(text, FontId::proportional(11.0), Color32::WHITE);
                let r = Rect::from_min_size(pos2(at.x, at.y - 30.0), vec2(g.size().x + 10.0, 16.0));
                p.rect_filled(r, 4.0, if free == 0 { Color32::from_rgba_unmultiplied(30, 140, 80, 235) } else { Color32::from_rgba_unmultiplied(190, 120, 20, 235) });
                p.galley(pos2(r.min.x + 5.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
            }
        }
        drop(glyphs);
        if self.ed.tool != Tool::Constrain {
            return;
        }
        // Vorschau: angeklickte (gelb) und überfahrene (blau) Strecke, Punkt oder Kreis
        let draw = |a: Option<P>, b: Option<P>, pt: Option<P>, c: Option<P>, r: Option<f64>, col: Color32| {
            if let (Some(a), Some(b)) = (a, b) {
                p.line_segment([scr(a), scr(b)], Stroke::new(3.0, col));
            }
            if let Some(q) = pt {
                p.circle_filled(scr(q), 5.0, col);
            }
            if let (Some(c), Some(r)) = (c, r) {
                let sc = scr(c);
                let ex = scr(P { x: c.x + r, y: c.y });
                p.circle_stroke(sc, (ex.x - sc.x).abs(), Stroke::new(3.0, col));
            }
        };
        let yellow = Color32::from_rgb(0xff, 0xe1, 0x4d);
        for pk in &self.con.picks {
            let r = &pk["ref"];
            let Some(s) = r.get("id").and_then(Value::as_str).and_then(|id| by_id(list, id)).map(|k| &list[k]) else { continue };
            match pk.get("t").and_then(Value::as_str) {
                Some("cir") => {
                    if let Some((c, rad)) = circle_of(s) {
                        draw(None, None, None, Some(c), Some(rad), yellow);
                    }
                }
                Some("pt") => draw(None, None, vec_of(s).get(num(r, "i") as usize).copied(), None, None, yellow),
                _ => draw(Some(pt_at(list, r, "i")), Some(pt_at(list, r, "j")), None, None, None, yellow),
            }
        }
        if let Some(h) = &self.con.hover {
            draw(h.a, h.b, h.p, h.c, h.r, Color32::from_rgba_unmultiplied(94, 200, 255, 230));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poly(id: &str, pts: &[(f64, f64)], closed: bool) -> Value {
        let mut s = json!({ "id": id, "type": "polyline", "points": pts.iter().map(|p| json!({ "x": p.0, "y": p.1 })).collect::<Vec<_>>(), "closed": closed });
        shapes::update_polyline_bounds(&mut s);
        s
    }
    fn circle(id: &str, x: f64, y: f64, r: f64) -> Value {
        json!({ "id": id, "type": "circle", "x": x, "y": y, "w": r, "h": r })
    }

    #[test]
    fn horizontal_line_and_stored_constraint() {
        let mut list = vec![poly("a", &[(0.0, 0.0), (100.0, 10.0)], false)];
        let mut picks = vec![];
        let out = click(&mut list, "h", &mut picks, P { x: 50.0, y: 5.0 }, 10.0, 12.0, false);
        assert!(matches!(out, Click::Done(true, _)), "{out:?}");
        let pts = vec_of(&list[0]);
        assert!((pts[0].y - pts[1].y).abs() < 1e-6);
        assert_eq!(arr(&list[0], "gcons").len(), 1);
        assert_eq!(list[0]["gcons"][0]["ns"]["a"], json!(2));
        assert!(has_cons(&list, "a"));
        // Punkt zählt nicht mehr: Bedingung fällt weg
        list[0]["points"].as_array_mut().unwrap().push(json!({ "x": 5, "y": 5 }));
        assert!(!has_cons(&list, "a"));
    }

    #[test]
    fn length_asks_and_rect_becomes_polyline() {
        let mut list = vec![json!({ "id": "r", "type": "rect", "x": 0, "y": 0, "w": 40, "h": 20 })];
        let mut picks = vec![];
        let out = click(&mut list, "len", &mut picks, P { x: 20.0, y: 0.0 }, 10.0, 12.0, false);
        let Click::Ask(init, what) = out else { panic!("{out:?}") };
        assert_eq!(init, "20");
        assert_eq!(ty(&list[0]), "polyline");
        let (ok, m) = answer(&mut list, &what, Some("30"), false).unwrap();
        assert!(ok);
        assert_eq!(m.key, "con.added");
        let e = &all_cons(&list)[0];
        let pts = vec_of(&list[0]);
        let r = &e.c["a"];
        let (i, j) = (num(r, "i") as usize, num(r, "j") as usize);
        assert!((hypot2(pts[j].x - pts[i].x, pts[j].y - pts[i].y) - 60.0).abs() < 1e-6);
        // Doppelklick: neuer Wert
        let Some(Edit::Ask(init, what)) = edit(&mut list, "r", 0, false) else { panic!() };
        assert_eq!(init, "30");
        assert!(answer(&mut list, &what, Some("25"), false).unwrap().0);
        assert_eq!(num(&list[0]["gcons"][0], "v"), 50.0);
        assert!(delete(&mut list, "r", 0));
        assert!(list[0].get("gcons").is_none());
    }

    #[test]
    fn circles_tangent_and_freedom() {
        let mut list = vec![circle("c1", 0.0, 0.0, 10.0), circle("c2", 30.0, 0.0, 5.0)];
        let mut picks = vec![];
        assert_eq!(click(&mut list, "tan", &mut picks, P { x: 10.0, y: 0.0 }, 10.0, 12.0, false), Click::Nothing);
        let out = click(&mut list, "tan", &mut picks, P { x: 35.0, y: 0.0 }, 10.0, 12.0, false);
        assert!(matches!(out, Click::Done(true, _)), "{out:?}");
        let (a, b) = (circle_of(&list[0]).unwrap(), circle_of(&list[1]).unwrap());
        assert!((hypot2(a.0.x - b.0.x, a.0.y - b.0.y) - (a.1 + b.1)).abs() < 1e-6);
        let g = groups(&all_cons(&list));
        assert_eq!(g.len(), 1);
        assert_eq!(group_freedom(&list, &g[0].0, &g[0].1), Some(5));
    }

    #[test]
    fn move_and_node_drag_follow() {
        let mut list = vec![poly("a", &[(0.0, 0.0), (100.0, 0.0)], false), poly("b", &[(100.0, 0.0), (100.0, 50.0)], false)];
        let mut picks = vec![];
        click(&mut list, "coin", &mut picks, P { x: 100.0, y: 0.0 }, 10.0, 12.0, false);
        // gleicher Punkt der ersten Form zweimal: zählt nicht
        assert_eq!(click(&mut list, "coin", &mut picks, P { x: 100.0, y: 0.0 }, 10.0, 12.0, false), Click::Nothing);
        let out = click(&mut list, "coin", &mut picks, P { x: 100.0, y: 50.0 }, 10.0, 12.0, false);
        assert!(matches!(out, Click::Done(true, _)), "{out:?}");
        let y0 = vec_of(&list[0])[1].y;
        shapes::translate_shape(&mut list[0], 0.0, 20.0);
        assert_eq!(after_move(&mut list, &["a".into()]), Some(true));
        let (pa, pb) = (vec_of(&list[0]), vec_of(&list[1]));
        assert!((pa[1].y - y0 - 20.0).abs() < 0.01, "moved shape (almost) stays: {} {y0}", pa[1].y);
        assert!(hypot2(pa[1].x - pb[1].x, pa[1].y - pb[1].y) < 1e-6);
        assert_eq!(after_move(&mut list, &["x".into()]), None);
    }

    /// gleiche Zahlen (als f64), gleiche Felder (Reihenfolge egal)
    fn diff(a: &Value, b: &Value, path: &str) -> Option<String> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => (x.as_f64() != y.as_f64()).then(|| format!("{path}: {x} vs {y}")),
            (Value::Array(x), Value::Array(y)) => {
                if x.len() != y.len() {
                    return Some(format!("{path}: len {} vs {}", x.len(), y.len()));
                }
                x.iter().zip(y).enumerate().find_map(|(i, (p, q))| diff(p, q, &format!("{path}[{i}]")))
            }
            (Value::Object(x), Value::Object(y)) => {
                let mut kx: Vec<&String> = x.keys().collect();
                let mut ky: Vec<&String> = y.keys().collect();
                kx.sort();
                ky.sort();
                if kx != ky {
                    return Some(format!("{path}: keys {kx:?} vs {ky:?}"));
                }
                x.iter().find_map(|(k, v)| diff(v, &y[k], &format!("{path}.{k}")))
            }
            _ => (a != b).then(|| format!("{path}: {a} vs {b}")),
        }
    }

    /// Zwilling: dieselben Klicks, Eingaben, Verschiebungen wie das Werkzeug der App (tests/contool-fixtures.ts)
    #[test]
    fn contool_twins() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/contool-twins.json")).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 16);
        let mut bad = vec![];
        let mut steps_n = 0;
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let mut list: Vec<Value> = c["shapes"].as_array().unwrap().clone();
            let mut picks: Vec<Value> = vec![];
            let mut asking: Option<AskWhat> = None;
            for (n, st) in c["steps"].as_array().unwrap().iter().enumerate() {
                steps_n += 1;
                let a = &st["act"];
                let mut log: Vec<Msg> = vec![];
                let mut res = json!({});
                if let Some(at) = a.get("click") {
                    let out = click(&mut list, a["kind"].as_str().unwrap(), &mut picks, P { x: at[0].as_f64().unwrap(), y: at[1].as_f64().unwrap() }, 10.0, 12.0, false);
                    res = match out {
                        Click::Nothing => json!({ "nothing": true }),
                        Click::Note(m) => {
                            log.push(m);
                            json!({ "note": true })
                        }
                        Click::Ask(init, what) => {
                            asking = Some(what);
                            json!({ "ask": init })
                        }
                        Click::Done(ok, m) => {
                            log.push(m);
                            json!({ "done": ok })
                        }
                    };
                } else if let Some(t) = a.get("answer") {
                    if let Some(w) = asking.take() {
                        if let Some((_, m)) = answer(&mut list, &w, t.as_str(), false) {
                            log.push(m);
                        }
                    }
                } else if let Some(e) = a.get("edit") {
                    res = match edit(&mut list, e[0].as_str().unwrap(), e[1].as_u64().unwrap() as usize, false) {
                        Some(Edit::Ask(init, what)) => {
                            asking = Some(what);
                            json!({ "ask": init })
                        }
                        Some(Edit::Done(m)) => {
                            let ok = m.key != "con.conflict";
                            log.push(m);
                            json!({ "done": ok })
                        }
                        None => json!({ "none": true }),
                    };
                } else if let Some(d) = a.get("del") {
                    let ok = delete(&mut list, d[0].as_str().unwrap(), d[1].as_u64().unwrap() as usize);
                    if ok {
                        log.push(Msg::key("con.deleted"));
                    }
                    res = json!({ "done": ok });
                } else if let Some(m) = a.get("move") {
                    let ids: Vec<String> = m[0].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
                    for id in &ids {
                        let k = by_id(&list, id).unwrap();
                        shapes::translate_shape(&mut list[k], m[1].as_f64().unwrap(), m[2].as_f64().unwrap());
                    }
                    if after_move(&mut list, &ids) == Some(false) {
                        log.push(Msg::key("con.brokenByMove"));
                    }
                } else if let Some(m) = a.get("node") {
                    let si = by_id(&list, m[0].as_str().unwrap()).unwrap();
                    let i = m[1].as_u64().unwrap() as usize;
                    let prev = vec_of(&list[si]);
                    list[si]["points"][i] = json!({ "x": m[2], "y": m[3] });
                    shapes::update_polyline_bounds(&mut list[si]);
                    after_node_move(&mut list, si, i, &prev);
                }
                let at = format!("{name} step {n}");
                let got_log: Vec<Value> = log
                    .iter()
                    .map(|m| if m.vars.is_empty() { json!({ "key": m.key }) } else { json!({ "key": m.key, "vars": m.vars.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>() }) })
                    .collect();
                let entries = all_cons(&list);
                let free: Vec<Value> = groups(&entries).iter().map(|(ids, cons)| json!({ "ids": ids, "free": group_freedom(&list, ids, cons) })).collect();
                let mut order: Vec<String> = vec![];
                for e in &entries {
                    for id in ns_ids(&e.c) {
                        if !order.contains(&id) {
                            order.push(id);
                        }
                    }
                }
                let sh: sketchsolve::Shapes = order.iter().map(|id| (id.clone(), vec_of(&list[by_id(&list, id).unwrap()]))).collect();
                let sat: Vec<Value> = entries.iter().map(|e| json!(sketchsolve::satisfied(&parse(&e.c).unwrap(), &sh, 0.002 * MM))).collect();
                for (what, got, want) in [
                    ("res", res, st["res"].clone()),
                    ("log", Value::Array(got_log), st["log"].clone()),
                    ("shapes", Value::Array(list.clone()), st["shapes"].clone()),
                    ("picks", json!(picks.len()), st["picks"].clone()),
                    ("free", Value::Array(free), st["free"].clone()),
                    ("sat", Value::Array(sat), st["sat"].clone()),
                ] {
                    if let Some(d) = diff(&got, &want, what) {
                        bad.push(format!("{at}: {d}"));
                    }
                }
            }
        }
        assert!(steps_n > 50, "{steps_n}");
        assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn hints_and_texts() {
        assert_eq!(strip_dia("Ø 12"), "12");
        assert_eq!(strip_dia("12"), "12");
        assert_eq!(num_text(25.4, true), "1");
        let tx = Texts::new("en");
        assert!(!prompt("par", 1, &tx).contains("{"));
        assert_eq!(glyph_text(&json!({ "k": "rad", "v": 10 }), false), "Ø10");
        assert_eq!(glyph_text(&json!({ "k": "ang", "v": 33.333 }), false), "33.33°");
    }
}
