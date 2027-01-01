//! MITLAUFENDE VARIABLEN UND FORMELN: „breite/2 - rand“ in einem Maß- oder Tiefenfeld bleibt als Formel an der Form stehen.
//! Ändert sich die Variable, ändern sich Form und Fräsbahn mit.
//!
//! - Die Variablen gehören zum Projekt (`vars`: [{name, expr}] in der Projektdatei); eine Variable darf andere benutzen.
//! - Formeln stehen an der Form: `fx` = {w, h, x, y, depth: Text; keep: Seitenverhältnis halten; grp: gilt für die ganze
//!   Gruppe}. Maßzahlen (Abstand, Linie) tragen ihre Formel als `fx` im eigenen Eintrag (`cons`, `lineDims`).
//! - Gerechnet wird immer in mm (3in geht als Zahl mit Einheit). x und y meinen den Bezugspunkt, der beim Eintippen galt
//!   (`ax`, `ay`: 0 links/unten, 1 rechts/oben, ohne Angabe die Mitte). Beim Ändern der Größe bleibt der Bezugspunkt
//!   `ox`, `oy` stehen (ohne Angabe die linke untere Ecke).
//! - Wird ein Maß von Hand geändert, passt der Wert nicht mehr zur Formel: die Formel wird gelöst (`release`).
//! - Lässt sich eine Formel nicht ausrechnen, bleibt der alte Wert stehen.
//! Projekte ohne Variablen bleiben Zeichen für Zeichen gleich. Reine Rechnung (cargo test), nichts geht an die Maschine.
use crate::calc;
use crate::edit::along;
use crate::measure::{self, DimRef};
use crate::project::{Project, MM_TO_PX};
use crate::shapes;
use crate::theme;
use eframe::egui;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Schlüssel in der Projektdatei und an der Form
pub const VARS: &str = "vars";
pub const FX: &str = "fx";
pub const MAX_VARS: usize = 100;
pub const MAX_TEXT: usize = 400;
/// Grenzen in mm: größer oder kleiner ist sicher ein Tippfehler
const SIZE_MIN: f64 = 0.001;
const POS_MAX: f64 = 100_000.0;
const DEPTH_MAX: f64 = 1000.0;
/// so weit darf der Wert neben der Formel liegen, bevor sie als „von Hand geändert“ gilt (mm)
const TOL: f64 = 1e-3;

/// Maß-Felder einer Form (Reihenfolge wie rechts im Fenster)
pub const KEYS: [&str; 4] = ["x", "y", "w", "h"];

#[derive(Clone, Debug, PartialEq)]
pub struct Var {
    pub name: String,
    pub expr: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum E {
    Syntax,
    Unknown(String),
    Math,
    /// Variablen, die sich gegenseitig brauchen
    Circle,
    /// diese Variable lässt sich selbst nicht ausrechnen
    Dep(String),
    /// Wert außerhalb der Grenzen
    Range,
}

impl E {
    pub fn text(&self, tx: &crate::texts::Texts) -> String {
        match self {
            E::Syntax => tx.t("calc.syntax"),
            E::Math => tx.t("calc.math"),
            E::Unknown(n) => tx.tv("calc.unknown", &[("n", n.clone())]),
            E::Circle => tx.t("nat.var.circle"),
            E::Dep(n) => tx.tv("nat.var.dep", &[("n", n.clone())]),
            E::Range => tx.t("nat.var.range"),
        }
    }
}

/// Text ohne führendes „=“
pub fn clean(t: &str) -> &str {
    let t = t.trim();
    t.strip_prefix('=').unwrap_or(t).trim()
}
/// „name = …“ ist keine Formel, sondern merkt einen Maßnamen (calcnum.rs)
fn assigns(t: &str) -> bool {
    t.split_once('=').is_some_and(|(n, r)| !r.starts_with('=') && calc::name_ok(n.trim().to_lowercase().as_str()))
}
/// alle Namen, die in der Rechnung vorkommen
pub fn names_in(text: &str) -> BTreeSet<String> {
    let out = RefCell::new(BTreeSet::new());
    let _ = calc::eval(clean(text), &|n| {
        out.borrow_mut().insert(n.to_string());
        Some(1.0)
    });
    out.into_inner()
}

/// Die Variablen eines Projekts, ausgerechnet
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vars {
    pub list: Vec<Var>,
    vals: BTreeMap<String, Result<f64, E>>,
}

impl Vars {
    pub fn of(p: &Project) -> Vars {
        Vars::new(parse(p.data.get(VARS)))
    }

    pub fn new(list: Vec<Var>) -> Vars {
        let mut vals: BTreeMap<String, Result<f64, E>> = BTreeMap::new();
        // so lange, bis nichts mehr dazukommt (höchstens MAX_VARS Runden)
        loop {
            let mut more = false;
            for v in &list {
                if vals.contains_key(&v.name) {
                    continue;
                }
                let r = calc::eval(clean(&v.expr), &|n| vals.get(n).and_then(|r| r.clone().ok()));
                let r = match r {
                    Ok(x) => Ok(x),
                    Err(calc::Err::Syntax) => Err(E::Syntax),
                    Err(calc::Err::Math) => Err(E::Math),
                    Err(calc::Err::Unknown(n)) if !list.iter().any(|q| q.name == n) => Err(E::Unknown(n)),
                    Err(calc::Err::Unknown(n)) if matches!(vals.get(&n), Some(Err(_))) => Err(E::Dep(n)),
                    // wartet noch auf eine andere Variable
                    Err(calc::Err::Unknown(_)) => continue,
                };
                vals.insert(v.name.clone(), r);
                more = true;
            }
            if !more {
                break;
            }
        }
        // was übrig ist, braucht sich gegenseitig (oder hängt an einem solchen Kreis)
        for v in &list {
            vals.entry(v.name.clone()).or_insert(Err(E::Circle));
        }
        Vars { list, vals }
    }

    pub fn value(&self, name: &str) -> Option<&Result<f64, E>> {
        self.vals.get(name)
    }

    /// Rechnung mit den Variablen des Projekts (mm)
    pub fn eval(&self, text: &str) -> Result<f64, E> {
        if text.len() > MAX_TEXT {
            return Err(E::Syntax);
        }
        calc::eval(clean(text), &|n| self.vals.get(n).and_then(|r| r.clone().ok())).map_err(|e| match e {
            calc::Err::Syntax => E::Syntax,
            calc::Err::Math => E::Math,
            calc::Err::Unknown(n) if self.vals.contains_key(&n) => E::Dep(n),
            calc::Err::Unknown(n) => E::Unknown(n),
        })
    }

    /// Ist das eine mitlaufende Formel? (benutzt mindestens eine Variable des Projekts)
    pub fn is_formula(&self, text: &str) -> bool {
        !self.list.is_empty() && !assigns(clean(text)) && names_in(text).iter().any(|n| self.vals.contains_key(n))
    }

    /// Werte, die sich ausrechnen lassen (für die übrigen Zahlenfelder, calcnum.rs)
    pub fn known(&self) -> BTreeMap<String, f64> {
        self.vals.iter().filter_map(|(k, v)| Some((k.clone(), v.clone().ok()?))).collect()
    }

    /// Wert für ein Feld, mit dessen Grenzen
    pub fn field(&self, key: &str, text: &str) -> Result<f64, E> {
        let v = self.eval(text)?;
        let ok = match key {
            "w" | "h" | "line" => (SIZE_MIN..=POS_MAX).contains(&v),
            "cons" => (0.0..=POS_MAX).contains(&v),
            "depth" => v.abs() <= DEPTH_MAX,
            _ => v.abs() <= POS_MAX,
        };
        if ok {
            Ok(v)
        } else {
            Err(E::Range)
        }
    }
}

/// Variablen aus der Datei, geprüft (fremde Dateien: nur gültige Namen, kurze Texte, jeder Name einmal)
pub fn parse(v: Option<&Value>) -> Vec<Var> {
    let mut out: Vec<Var> = Vec::new();
    for o in v.and_then(Value::as_array).into_iter().flatten() {
        let (Some(name), Some(expr)) = (o.get("name").and_then(Value::as_str), o.get("expr").and_then(Value::as_str)) else { continue };
        if calc::name_ok(name) && expr.len() <= MAX_TEXT && !out.iter().any(|q| q.name == name) && out.len() < MAX_VARS {
            out.push(Var { name: name.into(), expr: expr.into() });
        }
    }
    out
}
/// Liste ins Projekt schreiben; leer = kein Feld
pub fn store(data: &mut Map<String, Value>, list: &[Var]) {
    if list.is_empty() {
        data.shift_remove(VARS);
    } else {
        data.insert(VARS.into(), Value::Array(list.iter().map(|v| json!({ "name": v.name, "expr": v.expr })).collect()));
    }
}

/// Neue oder geänderte Variable prüfen und eintragen; die Liste danach muss sich für diesen Namen ausrechnen lassen
pub fn put_var(list: &[Var], name: &str, expr: &str) -> Result<Vec<Var>, E> {
    let expr = clean(expr);
    if expr.is_empty() || expr.len() > MAX_TEXT {
        return Err(E::Syntax);
    }
    let mut l = list.to_vec();
    match l.iter_mut().find(|v| v.name == name) {
        Some(v) => v.expr = expr.into(),
        None => l.push(Var { name: name.into(), expr: expr.into() }),
    }
    match Vars::new(l.clone()).value(name) {
        Some(Err(e)) => Err(e.clone()),
        _ => Ok(l),
    }
}

// ------------------------------------------------------------------ Formeln an den Formen

/// Formel eines Felds (x, y, w, h, depth) an der Form
pub fn get<'a>(s: &'a Value, key: &str) -> Option<&'a str> {
    s.get(FX)?.get(key)?.as_str()
}
fn flag(s: &Value, key: &str) -> bool {
    s.get(FX).and_then(|f| f.get(key)) == Some(&Value::Bool(true))
}
/// Formel weg; ohne Formeln verschwindet das ganze Feld
pub fn drop_key(s: &mut Value, key: &str) -> bool {
    let Some(o) = s.as_object_mut() else { return false };
    let Some(f) = o.get_mut(FX) else { return false };
    let was = f.as_object_mut().is_some_and(|f| f.shift_remove(key).is_some());
    if !f.as_object().is_some_and(|f| f.keys().any(|k| !["keep", "grp", "ax", "ay", "ox", "oy"].contains(&k.as_str()))) {
        o.shift_remove(FX);
    }
    was
}
fn set_key(s: &mut Value, key: &str, v: Value) {
    if !s.get(FX).is_some_and(Value::is_object) {
        s[FX] = json!({});
    }
    s[FX][key] = v;
}
fn entries<'a>(s: &'a Value, key: &str) -> &'a [Value] {
    s.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
fn entry_fx(d: &Value) -> Option<&str> {
    d.get(FX)?.as_str()
}
/// Trägt die Form irgendeine Formel?
pub fn bound(s: &Value) -> bool {
    s.get(FX).is_some() || ["cons", "lineDims"].iter().any(|k| entries(s, k).iter().any(|d| d.get(FX).is_some()))
}
/// Verknüpfte Kopien folgen ihrem Original, sie haben keine eigenen Formeln
fn is_copy(s: &Value) -> bool {
    shapes::truthy(s.get("link"))
}

/// Formen, die sich ein Maß teilen: die Form selbst oder ihre ganze Gruppe
fn members(list: &[Value], i: usize) -> Vec<usize> {
    let g = list[i].get("groupId").and_then(Value::as_str).filter(|g| !g.is_empty());
    match g.filter(|_| flag(&list[i], "grp")) {
        Some(g) => (0..list.len()).filter(|&k| list[k].get("groupId").and_then(Value::as_str) == Some(g)).collect(),
        None => vec![i],
    }
}
fn bounds(list: &[Value], m: &[usize]) -> Option<shapes::Bounds> {
    shapes::group_bounds(&m.iter().map(|&k| list[k].clone()).collect::<Vec<_>>())
}
/// Bezugspunkt an der Form (Anteil 0..1), sonst `or`
fn anchor(s: &Value, key: &str, or: f64) -> f64 {
    s.get(FX).and_then(|f| f.get(key)).and_then(Value::as_f64).filter(|v| (0.0..=1.0).contains(v)).unwrap_or(or)
}
/// Bezugspunkt der Lage-Formeln
fn pos_at(s: &Value) -> [f64; 2] {
    [anchor(s, "ax", 0.5), anchor(s, "ay", 0.5)]
}
/// aktueller Wert eines Felds in mm (x, y am Bezugspunkt `at`)
fn measured(b: &shapes::Bounds, at: [f64; 2], key: &str) -> f64 {
    match key {
        "x" => along(b.min_x, b.max_x, at[0]) / MM_TO_PX,
        "y" => along(b.min_y, b.max_y, at[1]) / MM_TO_PX,
        "w" => (b.max_x - b.min_x) / MM_TO_PX,
        _ => (b.max_y - b.min_y) / MM_TO_PX,
    }
}
fn transform(list: &mut [Value], m: &[usize], op: &Value) -> bool {
    let part: Vec<Value> = m.iter().map(|&k| list[k].clone()).collect();
    match shapes::transform(&part, op) {
        Ok(out) if out.len() == m.len() => {
            for (s, &k) in out.into_iter().zip(m) {
                list[k] = s;
            }
            true
        }
        _ => false,
    }
}

/// Alle Formeln eines Betts anwenden. true = etwas hat sich geändert. Was sich nicht ausrechnen lässt, bleibt stehen
pub fn enforce(list: &mut [Value], vars: &Vars) -> bool {
    if !list.iter().any(bound) {
        return false;
    }
    const SAME: f64 = 1e-7;
    let mut changed = false;
    for i in 0..list.len() {
        if !bound(&list[i]) || is_copy(&list[i]) {
            continue;
        }
        let want = |s: &Value, k: &str| get(s, k).and_then(|t| vars.field(k, t).ok());
        let m = members(list, i);
        let id = list[i]["id"].as_str().unwrap_or("").to_string();
        let at = pos_at(&list[i]);
        // Größe, vom Bezugspunkt aus
        let (w, h) = (want(&list[i], "w"), want(&list[i], "h"));
        if w.is_some() || h.is_some() {
            if let Some(b) = bounds(list, &m) {
                let f = |v: Option<f64>, k: &str| v.filter(|v| (v - measured(&b, at, k)).abs() > SAME && measured(&b, at, k) > 1e-9).map(|v| v / measured(&b, at, k));
                let (mut sx, mut sy) = (f(w, "w"), f(h, "h"));
                let round = m.len() == 1 && list[i]["type"] == "circle";
                if round || flag(&list[i], "keep") {
                    sx = sx.or(if w.is_none() { sy } else { None });
                    sy = if h.is_none() || round { sx } else { sy };
                }
                if sx.is_some() || sy.is_some() {
                    let (ox, oy) = (along(b.min_x, b.max_x, anchor(&list[i], "ox", 0.0)), along(b.min_y, b.max_y, anchor(&list[i], "oy", 0.0)));
                    let op = json!({ "kind": "scale", "ox": ox, "oy": oy, "sx": sx.unwrap_or(1.0), "sy": sy.unwrap_or(1.0) });
                    changed |= transform(list, &m, &op);
                }
            }
        }
        // bemaßte Linien
        for k in 0..entries(&list[i], "lineDims").len() {
            let Some(v) = entry_fx(&entries(&list[i], "lineDims")[k]).and_then(|t| vars.field("line", t).ok()) else { continue };
            changed |= measure::set_dim_value(list, &DimRef { kind: "line", shape_id: id.clone(), idx: k }, v).0;
        }
        // Lage des Bezugspunkts
        let (x, y) = (want(&list[i], "x"), want(&list[i], "y"));
        if x.is_some() || y.is_some() {
            if let Some(b) = bounds(list, &m) {
                let d = |v: Option<f64>, k: &str| v.map_or(0.0, |v| v - measured(&b, at, k));
                let (dx, dy) = (d(x, "x"), d(y, "y"));
                if dx.abs() > SAME || dy.abs() > SAME {
                    changed |= transform(list, &m, &json!({ "kind": "translate", "dx": dx * MM_TO_PX, "dy": dy * MM_TO_PX }));
                }
            }
        }
        // Abstände zu anderen Formen
        for k in 0..entries(&list[i], "cons").len() {
            let Some(v) = entry_fx(&entries(&list[i], "cons")[k]).and_then(|t| vars.field("cons", t).ok()) else { continue };
            let rf = DimRef { kind: "cons", shape_id: id.clone(), idx: k };
            if measure::dim_value(list, &rf).is_some_and(|c| (c - v).abs() > SAME) {
                changed |= measure::set_dim_value(list, &rf, v).0;
            }
        }
        if let Some(v) = want(&list[i], "depth") {
            if list[i]["millingDepth"].as_f64() != Some(v) {
                list[i]["millingDepth"] = crate::rpanel::jn(v);
                changed = true;
            }
        }
    }
    if changed {
        // Formen, die mit einem Maß an einer geänderten hängen, gleich mitnehmen (sonst erst im nächsten Bild)
        measure::solve(list);
    }
    changed
}

/// Formeln lösen, deren Wert nicht mehr passt (von Hand geändert, gedreht, kopiert …). Ergebnis: wie viele.
/// Formeln, die sich gerade nicht ausrechnen lassen, bleiben stehen
pub fn release(list: &mut [Value], vars: &Vars) -> usize {
    if !list.iter().any(bound) {
        return 0;
    }
    if list.iter().any(|s| entries(s, "cons").iter().any(|c| c.get(FX).is_some())) {
        measure::solve(list);
    }
    let mut n = 0;
    for i in 0..list.len() {
        if !bound(&list[i]) {
            continue;
        }
        if is_copy(&list[i]) {
            strip(&mut list[i]);
            continue;
        }
        let off = |v: f64, key: &str, t: &str| vars.field(key, t).is_ok_and(|w| !((w - v).abs() <= TOL));
        // Gruppe aufgelöst: die Maße der Gruppe gibt es nicht mehr
        let lost = flag(&list[i], "grp") && list[i].get("groupId").and_then(Value::as_str).is_none_or(str::is_empty);
        let b = bounds(list, &members(list, i));
        for k in KEYS {
            let Some(t) = get(&list[i], k).map(str::to_string) else { continue };
            if lost || b.as_ref().is_none_or(|b| off(measured(b, pos_at(&list[i]), k), k, &t)) {
                drop_key(&mut list[i], k);
                n += 1;
            }
        }
        if let Some(t) = get(&list[i], "depth").map(str::to_string) {
            if off(list[i]["millingDepth"].as_f64().unwrap_or(f64::NAN), "depth", &t) {
                drop_key(&mut list[i], "depth");
                n += 1;
            }
        }
        let id = list[i]["id"].as_str().unwrap_or("").to_string();
        for (kind, field) in [("line", "lineDims"), ("cons", "cons")] {
            for k in 0..entries(&list[i], field).len() {
                let Some(t) = entry_fx(&entries(&list[i], field)[k]).map(str::to_string) else { continue };
                let v = measure::dim_value(list, &DimRef { kind, shape_id: id.clone(), idx: k });
                if v.is_none_or(|v| off(v, kind, &t)) {
                    if let Some(o) = list[i][field][k].as_object_mut() {
                        o.shift_remove(FX);
                    }
                    n += 1;
                }
            }
        }
    }
    n
}
/// alle Formeln einer Form entfernen
fn strip(s: &mut Value) {
    if let Some(o) = s.as_object_mut() {
        o.shift_remove(FX);
        for k in ["cons", "lineDims"] {
            for d in o.get_mut(k).and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
                d.shift_remove(FX);
            }
        }
    }
}

/// Wie viele Formeln (Formen und andere Variablen) benutzen diesen Namen?
pub fn uses(p: &Project, vars: &Vars, name: &str) -> usize {
    let has = |t: &str| names_in(t).contains(name);
    let shapes: usize = p.beds.iter().flatten().filter(|s| bound(s)).map(|s| formulas(s).iter().filter(|t| has(t)).count()).sum();
    shapes + crate::guides::uses(p, name) + crate::patterns::uses(p, name) + vars.list.iter().filter(|v| v.name != name && has(&v.expr)).count()
}
fn formulas(s: &Value) -> Vec<&str> {
    let own = KEYS.iter().chain(&["depth"]).filter_map(|k| get(s, k));
    own.chain(["cons", "lineDims"].iter().flat_map(|k| entries(s, k)).filter_map(entry_fx)).collect()
}
/// Variable gelöscht: Formeln, die sie benutzen, fallen weg, die Maße bleiben stehen
pub fn forget(list: &mut [Value], name: &str) {
    let has = |t: Option<&str>| t.is_some_and(|t| names_in(t).contains(name));
    for s in list.iter_mut().filter(|s| bound(s)) {
        for k in KEYS.iter().chain(&["depth"]) {
            if has(get(s, k)) {
                drop_key(s, k);
            }
        }
        for f in ["cons", "lineDims"] {
            for d in s.get_mut(f).and_then(Value::as_array_mut).into_iter().flatten() {
                if has(entry_fx(d)) {
                    d.as_object_mut().map(|o| o.shift_remove(FX));
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Auswahl

/// Die Form, an der die Maß-Formeln der Auswahl stehen: eine einzelne Form oder genau eine ganze Gruppe.
/// (Stelle, ganze Gruppe); None = mehrere Teile, nichts oder eine verknüpfte Kopie
pub fn owner(list: &[Value], sel: &BTreeSet<usize>) -> Option<(usize, bool)> {
    let &first = sel.first()?;
    if sel.iter().any(|&i| list.get(i).is_none_or(is_copy)) {
        return None;
    }
    if sel.len() == 1 {
        return Some((first, false));
    }
    let g = list[first].get("groupId").and_then(Value::as_str).filter(|g| !g.is_empty())?;
    let mine = |s: &Value| s.get("groupId").and_then(Value::as_str) == Some(g);
    if !sel.iter().all(|&i| mine(&list[i])) || list.iter().filter(|s| mine(s)).count() != sel.len() {
        return None;
    }
    Some((sel.iter().copied().find(|&i| flag(&list[i], "grp")).unwrap_or(first), true))
}

/// Formel eines Maß-Felds der Auswahl; bei x und y nur, wenn sie für den Bezugspunkt `at` gilt
pub fn of_sel(list: &[Value], sel: &BTreeSet<usize>, at: [f64; 2], key: &str) -> Option<String> {
    of_owner(list, owner(list, sel)?, at, key)
}
/// dasselbe, wenn `owner` schon bekannt ist (facts.rs merkt es sich für die vier Felder)
pub fn of_owner(list: &[Value], (i, grp): (usize, bool), at: [f64; 2], key: &str) -> Option<String> {
    if grp != flag(&list[i], "grp") {
        return None;
    }
    let own = pos_at(&list[i]);
    if (key == "x" && own[0] != at[0]) || (key == "y" && own[1] != at[1]) {
        return None;
    }
    get(&list[i], key).map(str::to_string)
}

/// Warum eine Formel nicht an das Feld geht
#[derive(Clone, Debug, PartialEq)]
pub enum No {
    Calc(E),
    /// mehrere Teile ausgewählt oder eine verknüpfte Kopie: nur einmal ausgerechnet
    Once(f64),
    /// diese Form lässt sich nicht genau auf das Maß bringen (z. B. schräg liegendes Bild)
    Cannot,
}

/// Formel an ein Maß-Feld der Auswahl hängen und gleich anwenden
pub fn bind(list: &mut Vec<Value>, sel: &BTreeSet<usize>, vars: &Vars, at: [f64; 2], key: &str, text: &str, keep: bool) -> Result<(), No> {
    let v = vars.field(key, text).map_err(No::Calc)?;
    let Some((i, grp)) = owner(list, sel) else { return Err(No::Once(v)) };
    let before = list.clone();
    if grp != flag(&list[i], "grp") {
        for k in KEYS {
            drop_key(&mut list[i], k);
        }
    }
    set_key(&mut list[i], key, json!(clean(text)));
    if grp {
        set_key(&mut list[i], "grp", json!(true));
    }
    // Bezugspunkt merken, wo er nicht der übliche ist (so bleiben Projekte von vorher gleich)
    let marks: &[(&str, f64, f64)] = match key {
        "x" => &[("ax", at[0], 0.5)],
        "y" => &[("ay", at[1], 0.5)],
        "w" | "h" => &[("ox", at[0], 0.0), ("oy", at[1], 0.0)],
        _ => &[],
    };
    for (k, v, usual) in marks {
        if v != usual {
            set_key(&mut list[i], k, json!(v));
        } else if let Some(f) = list[i][FX].as_object_mut() {
            f.shift_remove(*k);
        }
    }
    if key == "w" || key == "h" {
        let other = if key == "w" { "h" } else { "w" };
        if !grp && list[i]["type"] == "circle" {
            drop_key(&mut list[i], other);
        }
        // Seitenverhältnis nur, solange die andere Seite keine eigene Formel hat
        let keep = keep && get(&list[i], other).is_none();
        if let Some(f) = list[i][FX].as_object_mut() {
            f.shift_remove("keep");
            if keep {
                f.insert("keep".into(), json!(true));
            }
        }
    }
    enforce(list, vars);
    let mut probe = list.clone();
    release(&mut probe, vars);
    if get(&probe[i], key).is_none() {
        *list = before;
        return Err(No::Cannot);
    }
    Ok(())
}

/// Frästiefe als Formel an alle ausgewählten Formen
pub fn bind_depth(list: &mut [Value], sel: &BTreeSet<usize>, vars: &Vars, text: &str) -> Result<(), No> {
    vars.field("depth", text).map_err(No::Calc)?;
    for &i in sel {
        if let Some(s) = list.get_mut(i).filter(|s| !is_copy(s)) {
            set_key(s, "depth", json!(clean(text)));
        }
    }
    enforce(list, vars);
    Ok(())
}

/// Formel an einer Maßzahl (Abstand, Linie; bei einer Größe steht sie an der Form)
pub fn of_dim(list: &[Value], rf: &DimRef) -> Option<String> {
    let s = list.iter().find(|s| s["id"].as_str() == Some(&rf.shape_id))?;
    match rf.kind {
        "line" => entry_fx(entries(s, "lineDims").get(rf.idx)?).map(str::to_string),
        "cons" => entry_fx(entries(s, "cons").get(rf.idx)?).map(str::to_string),
        _ if flag(s, "grp") => None,
        _ => get(s, if entries(s, "dims").get(rf.idx)?["axis"] == "x" { "w" } else { "h" }).map(str::to_string),
    }
}
/// Formel an eine Maßzahl hängen
pub fn bind_dim(list: &mut Vec<Value>, rf: &DimRef, vars: &Vars, text: &str) -> Result<(), No> {
    let Some(i) = list.iter().position(|s| s["id"].as_str() == Some(&rf.shape_id)) else { return Err(No::Cannot) };
    let field = match rf.kind {
        "line" => "lineDims",
        "cons" => "cons",
        _ => {
            let key = if entries(&list[i], "dims").get(rf.idx).is_some_and(|d| d["axis"] == "x") { "w" } else { "h" };
            return bind(list, &[i].into(), vars, [0.0, 0.0], key, text, false);
        }
    };
    let v = vars.field(rf.kind, text).map_err(No::Calc)?;
    if is_copy(&list[i]) {
        return Err(No::Once(v));
    }
    let Some(d) = list[i].get_mut(field).and_then(|a| a.get_mut(rf.idx)) else { return Err(No::Cannot) };
    d[FX] = json!(clean(text));
    enforce(list, vars);
    Ok(())
}
/// Formel einer Maßzahl lösen (dort wurde eine Zahl getippt)
pub fn unbind_dim(list: &mut [Value], rf: &DimRef) {
    let Some(s) = list.iter_mut().find(|s| s["id"].as_str() == Some(&rf.shape_id)) else { return };
    match rf.kind {
        "line" | "cons" => {
            let d = s.get_mut(if rf.kind == "line" { "lineDims" } else { "cons" }).and_then(|a| a.get_mut(rf.idx));
            d.and_then(Value::as_object_mut).map(|o| o.shift_remove(FX));
        }
        _ => {
            let x = entries(s, "dims").get(rf.idx).is_some_and(|d| d["axis"] == "x");
            drop_key(s, if x { "w" } else { "h" });
        }
    }
}

// ------------------------------------------------------------------ Feld im Fenster

const LIVE: egui::Color32 = egui::Color32::from_rgb(0xb4, 0x8c, 0xff);

/// Wird das Feld bearbeitet? Auch noch in dem Bild, in dem ein anderes Feld den Fokus bekommt (sonst ginge das Getippte verloren)
pub fn editing(ui: &egui::Ui, id: egui::Id) -> bool {
    ui.memory(|m| m.has_focus(id)) || ui.data(|d| d.get_temp(id.with("editing"))) == Some(true)
}

/// nach dem Zeichnen des Felds merken (has_focus VOR data_mut fragen: beides zugleich sperrt sich gegenseitig)
pub fn note_editing(ui: &egui::Ui, id: egui::Id, r: &egui::Response) {
    let on = r.has_focus();
    ui.data_mut(|d| d.insert_temp(id.with("editing"), on));
}

/// Textfeld, das beim Anklicken die Formel zeigt. Mit Formel steht der Wert in der Akzentfarbe da (rot: lässt sich nicht
/// ausrechnen), der Hinweis nennt die Formel. `buf` füllt der Aufrufer mit dem Wert, solange das Feld nicht bearbeitet wird
pub fn field(ui: &mut egui::Ui, id: egui::Id, buf: &mut String, fx: Option<&str>, vars: &Vars, tx: &crate::texts::Texts, te: impl FnOnce(&mut String) -> egui::TextEdit<'_>) -> egui::Response {
    let focused = editing(ui, id);
    let err = fx.and_then(|t| vars.eval(t).err());
    // helles Lila: das kräftige der Knöpfe ist als Schrift auf dunklem Grund schlecht zu lesen
    let col = if err.is_some() { theme::DANGER } else { LIVE };
    let mut w = te(buf).id(id);
    if fx.is_some() && !focused {
        w = w.text_color(col);
    }
    let r = ui.add(w);
    note_editing(ui, id, &r);
    let Some(t) = fx else { return r };
    ui.painter().rect_stroke(r.rect, 5, egui::Stroke::new(1.0, col), egui::StrokeKind::Inside);
    if r.gained_focus() {
        *buf = t.to_string();
    }
    let mut tip = format!("= {t}");
    if let Some(e) = err {
        tip = format!("{tip}\n{}", e.text(tx));
    }
    r.on_hover_text(tip)
}

// ------------------------------------------------------------------ für alle übrigen Zahlenfelder

thread_local! {
    /// Werte der Variablen des offenen Projekts (calcnum.rs rechnet damit, dort einmalig)
    static OPEN: RefCell<(Option<Value>, BTreeMap<String, f64>)> = const { RefCell::new((None, BTreeMap::new())) };
}
/// einmal je Bild: Werte des offenen Projekts merken
pub fn note_open(p: &Project) {
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        if o.0.as_ref() != p.data.get(VARS) {
            *o = (p.data.get(VARS).cloned(), Vars::of(p).known());
        }
    });
}
/// Werte des offenen Projekts; bei Zoll keine (die Felder dort stehen in Zoll, die Variablen in mm)
pub fn open_values() -> BTreeMap<String, f64> {
    if crate::unitfld::inch() {
        return BTreeMap::new();
    }
    OPEN.with(|o| o.borrow().1.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn vars(l: &[(&str, &str)]) -> Vars {
        Vars::new(l.iter().map(|(n, e)| Var { name: n.to_string(), expr: e.to_string() }).collect())
    }
    fn list_of(l: &[(&str, &str)]) -> Vec<Var> {
        vars(l).list
    }
    fn rect(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
        json!({ "id": id, "type": "rect", "x": x * 2.0, "y": y * 2.0, "w": w * 2.0, "h": h * 2.0, "millingDepth": -2 })
    }
    fn size(s: &Value) -> [f64; 4] {
        let b = shapes::shape_bounds(s).unwrap();
        KEYS.map(|k| (measured(&b, [0.5, 0.5], k) * 1e6).round() / 1e6)
    }
    fn project(shapes: Vec<Value>) -> Project {
        let mut p = Project::empty();
        *p.shapes_mut() = shapes;
        p
    }
    /// Variablen setzen wie das Fenster
    fn set(ed: &mut Editor, p: &mut Project, l: &[(&str, &str)]) {
        ed.set_vars(p, &list_of(l), None);
    }

    #[test]
    fn variables_use_each_other_and_report_circles() {
        let v = vars(&[("innen", "breite - 2*rand"), ("breite", "100"), ("rand", "breite/20"), ("a", "b+1"), ("b", "a"), ("c", "a*2"), ("k", "1/0"), ("m", "k+1"), ("u", "fehlt")]);
        assert_eq!(v.value("innen"), Some(&Ok(90.0)));
        assert_eq!(v.value("a"), Some(&Err(E::Circle)));
        assert_eq!(v.value("c"), Some(&Err(E::Circle)));
        assert_eq!(v.value("k"), Some(&Err(E::Math)));
        assert_eq!(v.value("m"), Some(&Err(E::Dep("k".into()))));
        assert_eq!(v.value("u"), Some(&Err(E::Unknown("fehlt".into()))));
        assert_eq!(v.eval("=Innen/2 + 1cm"), Ok(55.0));
        assert_eq!(v.eval("k"), Err(E::Dep("k".into())));
        assert!(v.is_formula("breite/2") && v.is_formula("= breite") && v.is_formula("fehlt2+breite"));
        assert!(!v.is_formula("100/2") && !v.is_formula("dicke*2") && !v.is_formula("x=breite") && !v.is_formula("12in"));
        // eine Variable darf sich beim Ändern nicht selbst brauchen
        assert_eq!(put_var(&v.list[..3], "breite", "innen"), Err(E::Circle));
        assert_eq!(put_var(&v.list[..3], "rand", "=7").unwrap()[2].expr, "7");
    }

    /// Feld zeichnen, anklicken, tippen: zeigt den Wert, beim Bearbeiten die Formel (und bleibt nicht hängen)
    #[test]
    fn field_shows_the_formula_while_editing() {
        let v = vars(&[("b", "10")]);
        let tx = crate::texts::Texts::new("en");
        let ctx = egui::Context::default();
        let id = egui::Id::unique("fx-test");
        let mut buf = String::new();
        let mut frame = |focus: bool, text: Option<&str>| {
            let mut i = egui::RawInput::default();
            i.events.extend(text.map(|t| egui::Event::Text(t.into())));
            let _ = ctx.run_ui(i, |ui| {
                if focus {
                    ui.memory_mut(|m| m.request_focus(id));
                }
                if !editing(ui, id) {
                    buf = "20".into();
                }
                field(ui, id, &mut buf, Some("b*2"), &v, &tx, |b| crate::theme::line(b));
            });
            buf.clone()
        };
        assert_eq!(frame(false, None), "20");
        frame(true, None);
        assert_eq!(frame(false, None), "b*2");
        assert!(frame(false, Some("7")).contains('7'));
    }

    #[test]
    fn foreign_files_are_checked() {
        let long = "1+".repeat(300);
        let v = json!([{ "name": "ok", "expr": "1" }, { "name": "9x", "expr": "1" }, { "name": "ok", "expr": "2" }, { "name": "sin", "expr": "2" }, { "name": "lang", "expr": long }, 5, { "name": "n" }]);
        assert_eq!(parse(Some(&v)), list_of(&[("ok", "1")]));
        assert!(parse(Some(&json!("x"))).is_empty());
        // kaputte Formeln an einer Form tun nichts
        let mut l = vec![rect("a", 0.0, 0.0, 10.0, 10.0)];
        l[0][FX] = json!({ "w": 7, "h": "((((", "x": null });
        let before = l.clone();
        assert!(!enforce(&mut l, &vars(&[("b", "1")])));
        assert_eq!(l, before);
    }

    #[test]
    fn shapes_follow_the_variable_and_undo_brings_both_back() {
        let mut p = project(vec![rect("a", 10.0, 20.0, 40.0, 30.0)]);
        let clean_text = p.to_text();
        let mut ed = Editor::new(3);
        set(&mut ed, &mut p, &[("breite", "100"), ("rand", "5")]);
        ed.sel = [0].into();
        assert_eq!(ed.bind(&mut p, [0.0, 0.0], "w", "breite/2 - rand", false), Ok(()));
        assert_eq!(ed.bind(&mut p, [0.5, 0.5], "x", "breite", false), Ok(()));
        assert_eq!(ed.bind_depth(&mut p, "-rand"), Ok(()));
        assert_eq!(size(&p.shapes()[0]), [100.0, 35.0, 45.0, 30.0]);
        assert_eq!(p.shapes()[0]["millingDepth"], -5);
        set(&mut ed, &mut p, &[("breite", "200"), ("rand", "6")]);
        assert_eq!(size(&p.shapes()[0]), [200.0, 35.0, 94.0, 30.0]);
        assert_eq!(p.shapes()[0]["millingDepth"], -6);
        // gespeichert und wieder geöffnet: gleich
        let q = Project::parse(&p.to_text()).ok().unwrap();
        assert_eq!((q.shapes(), Vars::of(&q)), (p.shapes(), Vars::of(&p)));
        // Rückgängig holt Form UND Variable zurück
        assert!(ed.undo(&mut p));
        assert_eq!(Vars::of(&p).eval("breite"), Ok(100.0));
        assert_eq!(size(&p.shapes()[0]), [100.0, 35.0, 45.0, 30.0]);
        assert!(ed.redo(&mut p));
        assert_eq!(Vars::of(&p).eval("breite"), Ok(200.0));
        ed.jump(&mut p, 0);
        let cut = |t: &str| t.split("\"saved\"").next().unwrap().to_string();
        assert_eq!(cut(&p.to_text()), cut(&clean_text));
    }

    #[test]
    fn moving_by_hand_releases_only_what_no_longer_fits() {
        let mut p = project(vec![rect("a", 0.0, 0.0, 40.0, 30.0)]);
        let mut ed = Editor::new(3);
        set(&mut ed, &mut p, &[("b", "50")]);
        ed.sel = [0].into();
        ed.bind(&mut p, [0.0, 0.0], "w", "b", false).unwrap();
        ed.bind(&mut p, [0.5, 0.5], "x", "b*2", false).unwrap();
        // Höhe tippen: Breite und Lage bleiben Formeln
        ed.set_size(&mut p, [0.0, 0.0], None, Some(12.0), false);
        assert_eq!((get(&p.shapes()[0], "w"), get(&p.shapes()[0], "x")), (Some("b"), Some("b*2")));
        // Kopie daneben: die Lage passt nicht mehr, die Breite schon
        assert_eq!(ed.copy(&p), 1);
        ed.paste(&mut p);
        assert_eq!((get(&p.shapes()[1], "w"), get(&p.shapes()[1], "x")), (Some("b"), None));
        // Zahl statt Formel: auch wenn sie gerade gleich ist
        ed.sel = [0].into();
        ed.set_size(&mut p, [0.0, 0.0], Some(50.0), None, false);
        assert_eq!((get(&p.shapes()[0], "w"), get(&p.shapes()[0], "x")), (None, Some("b*2")));
        ed.set_pos(&mut p, [0.5, 0.5], Some(7.0), None);
        assert!(p.shapes()[0].get(FX).is_none());
        assert_eq!(size(&p.shapes()[0])[0], 7.0);
    }

    #[test]
    fn ratio_circles_and_groups() {
        let mut c = json!({ "id": "c", "type": "circle", "x": 100, "y": 100, "w": 20, "h": 20 });
        c["groupId"] = json!("g");
        let mut r = rect("r", 60.0, 50.0, 20.0, 10.0);
        r["groupId"] = json!("g");
        let mut p = project(vec![rect("a", 0.0, 0.0, 40.0, 30.0), c, r, json!({ "id": "k", "type": "circle", "x": 0, "y": 0, "w": 20, "h": 20 })]);
        let mut ed = Editor::new(3);
        set(&mut ed, &mut p, &[("b", "80")]);
        ed.sel = [0].into();
        ed.bind(&mut p, [0.0, 0.0], "w", "b", true).unwrap();
        assert_eq!(size(&p.shapes()[0])[2..], [80.0, 60.0]);
        set(&mut ed, &mut p, &[("b", "20")]);
        assert_eq!(size(&p.shapes()[0])[2..], [20.0, 15.0]);
        // zweite Seite bekommt eine eigene Formel: kein Verhältnis mehr
        ed.sel = [0].into();
        ed.bind(&mut p, [0.0, 0.0], "h", "b*2", true).unwrap();
        assert_eq!(size(&p.shapes()[0])[2..], [20.0, 40.0]);
        // Kreis bleibt rund
        ed.sel = [3].into();
        ed.bind(&mut p, [0.0, 0.0], "h", "b", false).unwrap();
        assert_eq!(size(&p.shapes()[3])[2..], [20.0, 20.0]);
        // Gruppe: gilt für den ganzen Rahmen, jedes Mitglied geht mit
        ed.sel = [1, 2].into();
        // ein Kreis lässt sich nicht nur in eine Richtung strecken: ohne festes Seitenverhältnis bleibt alles, wie es war
        let was = p.shapes().to_vec();
        assert_eq!(ed.bind(&mut p, [0.0, 0.0], "w", "b*3", false), Err(No::Cannot));
        assert_eq!(p.shapes(), was.as_slice());
        ed.bind(&mut p, [0.0, 0.0], "w", "b*3", true).unwrap();
        let g = |p: &Project| measured(&bounds(p.shapes(), &[1, 2]).unwrap(), [0.5, 0.5], "w");
        assert!((g(&p) - 60.0).abs() < 1e-6);
        set(&mut ed, &mut p, &[("b", "10")]);
        assert!((g(&p) - 30.0).abs() < 1e-6);
        assert_eq!(size(&p.shapes()[3])[2..], [10.0, 10.0]);
        // mehrere Teile: nur einmal ausgerechnet, keine Formel
        ed.sel = [0, 3].into();
        assert_eq!(ed.bind(&mut p, [0.0, 0.0], "w", "b*3", false), Err(No::Once(30.0)));
        assert_eq!(ed.bind(&mut p, [0.0, 0.0], "w", "b*0", false), Err(No::Calc(E::Range)));
    }

    #[test]
    fn dimensions_take_formulas() {
        let mut a = rect("a", 0.0, 0.0, 20.0, 20.0);
        a["dims"] = json!([{ "axis": "x", "pos": -10 }]);
        let mut b = rect("b", 50.0, 0.0, 10.0, 10.0);
        b["cons"] = json!([{ "axis": "x", "ref": "a", "rk": "r", "ok": "l", "value": 60.0, "pos": 5 }]);
        let pl = json!({ "id": "p", "type": "polyline", "closed": false, "points": [{ "x": 0, "y": 200 }, { "x": 40, "y": 200 }], "lineDims": [{ "i": 0, "j": 1, "moves": 1, "n": 2, "off": 5 }] });
        let mut p = project(vec![a, b, pl]);
        let mut ed = Editor::new(3);
        let v = list_of(&[("t", "10")]);
        ed.set_vars(&mut p, &v, None);
        let vs = Vars::of(&p);
        let rf = |kind, id: &str| DimRef { kind, shape_id: id.into(), idx: 0 };
        ed.change(&mut p, |l, _, _| {
            bind_dim(l, &rf("size", "a"), &vs, "t*3").unwrap();
            bind_dim(l, &rf("cons", "b"), &vs, "t/2").unwrap();
            bind_dim(l, &rf("line", "p"), &vs, "t*4").unwrap();
        });
        let left = |p: &Project| shapes::shape_bounds(&p.shapes()[1]).unwrap().min_x / 2.0;
        assert!((left(&p) - 35.0).abs() < 1e-6);
        set(&mut ed, &mut p, &[("t", "12")]);
        assert_eq!(size(&p.shapes()[0])[2], 36.0);
        assert!((left(&p) - 42.0).abs() < 1e-6, "{}", left(&p));
        assert!((measure::dim_value(p.shapes(), &rf("line", "p")).unwrap() - 48.0).abs() < 1e-6);
        assert_eq!(of_dim(p.shapes(), &rf("cons", "b")).as_deref(), Some("t/2"));
        assert_eq!(uses(&p, &Vars::of(&p), "t"), 3);
        // Variable gelöscht: Maße bleiben, Formeln fallen weg; Rückgängig holt alles wieder
        ed.set_vars(&mut p, &[], Some("t"));
        assert!(!p.shapes().iter().any(bound) && p.data.get(VARS).is_none());
        assert_eq!(size(&p.shapes()[0])[2], 36.0);
        ed.undo(&mut p);
        assert_eq!(uses(&p, &Vars::of(&p), "t"), 3);
    }

    #[test]
    fn all_beds_follow_and_errors_keep_the_value() {
        let mut p = project(vec![rect("a", 0.0, 0.0, 20.0, 20.0)]);
        p.beds.push(vec![rect("b", 0.0, 0.0, 20.0, 20.0)]);
        for b in p.beds.iter_mut() {
            b[0][FX] = json!({ "w": "t*2" });
        }
        let mut ed = Editor::new(3);
        set(&mut ed, &mut p, &[("t", "30")]);
        assert_eq!((size(&p.beds[0][0])[2], size(&p.beds[1][0])[2]), (60.0, 60.0));
        // Wert außerhalb der Grenzen: alles bleibt, die Formel auch
        set(&mut ed, &mut p, &[("t", "-1")]);
        assert_eq!((size(&p.beds[0][0])[2], get(&p.beds[0][0], "w")), (60.0, Some("t*2")));
        ed.undo(&mut p);
        ed.undo(&mut p);
        assert_eq!((size(&p.beds[0][0])[2], size(&p.beds[1][0])[2]), (20.0, 20.0));
    }
}
