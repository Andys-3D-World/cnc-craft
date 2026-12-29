//! FRÄS-AUFTRAG – baut aus der Zeichnung den Auftrag für millgcode.rs (früher millJob in src/camJob.ts).
//!
//! Das Fenster schickt die Formen, die Werkzeug-Bibliothek (mit dem gewählten Werkzeug), die Einstellungen und die
//! Texte der Sprache. Hier: weitere Bearbeitungen als eigene Formen (ops.ts), je Form Werkzeug, Restmaterial-Werkzeug,
//! eigene Schnittwerte (cutdata.rs), Haltestege, An-/Wegfahren, Zwiebelhaut (onionskin.rs), Trochoidal, Flöte, Gewinde,
//! Planfräsen, Fase, Startpunkt/Richtung von Hand – und alles wie bisher zum Auftrag. Was Rust nicht fräsen kann, gibt
//! keinen Auftrag, sondern { no: Grund } (cam.ts zeigt dann eine Meldung).
//!
//! Zahlen, die im Fenster nicht endlich waren (NaN, Unendlich), kommen als { "$nf": "NaN" } an – JSON kennt sie nicht,
//! und das Fenster prüfte sie selbst (Formen mit solchen Werten geben keinen Auftrag).

use crate::cutdata;
use crate::inputs;
use crate::jobtext::{ascii, fill, js_number, js_string};
use crate::jsmath::{self, js_num, js_round};
use crate::onionskin;
use crate::shapes;
use serde_json::{json, Map, Value};

use crate::millgcode::JOB_VERSION;
use crate::roundbit;
use crate::tslot;
const PX: f64 = 2.0;

const MODES: [&str; 13] = [
    "outside", "inside", "on-line", "pocket", "drill", "face", "chamfer", "thread", "cbore", "vcarve", "vplug", "roundover", "tslot",
];
const OP_KINDS: [&str; 12] = [
    "outside", "inside", "pocket", "on-line", "vcarve", "drill", "chamfer", "roundover", "tslot", "thread", "face", "cbore",
];
/// Werkzeugarten, die nicht für Konturen mit Fräser-Versatz und Taschen taugen (Hinweis gcw.toolType in cam.ts)
const NO_CONTOUR: [&str; 8] = ["vbit", "drill", "spotdrill", "reamer", "countersink", "threadmill", "taper", "roundover"];
/// CONE_TYPES (toolLibrary.ts)
/// Schleppmesser (dragknife.rs)
pub(crate) const KNIFE: &str = "dragknife";
pub(crate) const CONE_TYPES: [&str; 5] = ["vbit", "chamfer", "countersink", "drill", "spotdrill"];
const DEFAULT_PLUNGE: f64 = 300.0;
const LEAD_DEFAULT_LEN: f64 = 3.0;
const LEAD_MIN: f64 = 0.1;
const LEAD_MAX: f64 = 50.0;

pub(crate) fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.as_object().and_then(|o| o.get(k))
}
pub(crate) fn s_of<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    get(v, k).and_then(|x| x.as_str())
}
pub(crate) fn is(v: &Value, k: &str, want: &str) -> bool {
    s_of(v, k) == Some(want)
}

// ---------------------------------------------------------------------
// Werte wie in JavaScript (mit den nicht endlichen Zahlen des Fensters)
// ---------------------------------------------------------------------

/// { "$nf": "NaN" | "Infinity" | "-Infinity" } = eine nicht endliche Zahl aus dem Fenster
pub(crate) fn nf(v: &Value) -> Option<f64> {
    let o = v.as_object()?;
    if o.len() != 1 {
        return None;
    }
    match o.get("$nf")?.as_str()? {
        "NaN" => Some(f64::NAN),
        "Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}
/// typeof v === "number"
pub(crate) fn numv(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    v.as_f64().or_else(|| nf(v))
}
/// Number(v)
pub(crate) fn jn(v: Option<&Value>) -> f64 {
    match v.and_then(nf) {
        Some(f) => f,
        None => js_number(v),
    }
}
/// !!v
pub(crate) fn tr(v: Option<&Value>) -> bool {
    match v {
        Some(x) => match nf(x) {
            Some(f) => !f.is_nan() && f != 0.0,
            None => shapes::truthy(Some(x)),
        },
        None => false,
    }
}
/// String(v)
pub(crate) fn js(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(x) => match nf(x) {
            Some(f) => js_num(f),
            None => js_string(x),
        },
    }
}
/// Number(v) || d
fn or(v: Option<&Value>, d: f64) -> f64 {
    let x = jn(v);
    if x == 0.0 || x.is_nan() {
        d
    } else {
        x
    }
}
/// v || d (Wert selbst)
fn or_raw(v: Option<&Value>, d: f64, ok: &mut bool) -> Value {
    if tr(v) {
        raw(v.unwrap(), ok)
    } else {
        json!(d)
    }
}
/// Math.max/Math.min mit NaN wie in JavaScript
pub(crate) fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a.is_sign_positive() {
            a
        } else {
            b
        }
    } else {
        a.max(b)
    }
}
pub(crate) fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a.is_sign_negative() {
            a
        } else {
            b
        }
    } else {
        a.min(b)
    }
}
fn has_nf(v: &Value) -> bool {
    match v {
        Value::Object(o) => nf(v).is_some() || o.values().any(has_nf),
        Value::Array(a) => a.iter().any(has_nf),
        _ => false,
    }
}
/// Wert unverändert in den Auftrag; eine nicht endliche Zahl darin = kein Auftrag
fn raw(v: &Value, ok: &mut bool) -> Value {
    if has_nf(v) {
        *ok = false;
        return Value::Null;
    }
    v.clone()
}
/// Zahl in den Auftrag; keine endliche Zahl = kein Auftrag (JSON überträgt sie nicht)
fn n(v: f64, ok: &mut bool) -> Value {
    if !v.is_finite() {
        *ok = false;
    }
    json!(v)
}
/// Wie JSON.parse(JSON.stringify(v)) im Fenster: nicht endliche Zahlen werden null
pub(crate) fn json_clone(v: &Value) -> Value {
    if nf(v).is_some() {
        return Value::Null;
    }
    match v {
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), json_clone(x))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(json_clone).collect()),
        x => x.clone(),
    }
}
fn set(m: &mut Map<String, Value>, k: &str, v: Option<Value>) {
    match v {
        Some(v) => {
            m.insert(k.into(), v);
        }
        None => {
            m.shift_remove(k);
        }
    }
}

// ---------------------------------------------------------------------
// Felder der Form
// ---------------------------------------------------------------------

/// s.millingMode || "outside"
pub(crate) fn mode_of(s: &Value) -> Value {
    match get(s, "millingMode") {
        Some(m) if tr(Some(m)) => m.clone(),
        _ => json!("outside"),
    }
}
/// cutDirOf (cutSetting.ts)
fn cut_dir_of(s: &Value) -> Option<&str> {
    s_of(s, "cutDir").filter(|d| matches!(*d, "cw" | "ccw" | "forward" | "reverse"))
}
/// cutStartOf (cutSetting.ts)
fn cut_start_of(s: &Value) -> Option<f64> {
    get(s, "cutStart")
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
}
fn has_cut_setting(s: &Value) -> bool {
    cut_dir_of(s).is_some() || cut_start_of(s).is_some()
}
/// overridesMillDir (cutSetting.ts): gesetzte Richtung widerspricht Gleich-/Gegenlauf
fn overrides_mill_dir(s: &Value) -> bool {
    let dir = cut_dir_of(s);
    let md = s_of(s, "millDir");
    if !matches!(dir, Some("cw" | "ccw")) || !matches!(md, Some("climb" | "conventional")) {
        return false;
    }
    let inside = is(s, "millingMode", "inside");
    if !inside && !is(s, "millingMode", "outside") {
        return false;
    }
    ((dir == Some("ccw")) == inside) != (md == Some("climb"))
}
/// chamferSide (ops.ts): +1 außen, −1 innen, 0 auf der Linie
fn chamfer_side(s: &Value) -> f64 {
    match mode_of(s).as_str() {
        Some("outside") => 1.0,
        Some("inside" | "pocket" | "drill") => -1.0,
        _ => 0.0,
    }
}

/// Fräsen neben einer offenen Linie: `lineSide` "left" / "right" (in Zeichenrichtung) bei „auf der Linie“. Die Bahn liegt
/// um den halben Fräser-Ø daneben, so bleibt die Linie die Kante der Nut. None = wie bisher (keine Seite, geschlossene
/// Form, kein Ø, Startpunkt von Hand, oder die Parallele zerfällt in mehrere Stücke)
fn side_path(s: &Value, mode: &str, ty: &str, tool: Option<&Value>, cut_set: bool) -> Option<Vec<crate::offsetopen::P>> {
    use crate::offsetopen::{offset_open_path, P};
    let sign = match s_of(s, "lineSide") {
        Some("left") => 1.0,
        Some("right") => -1.0,
        _ => return None,
    };
    if mode != "on-line" || cut_set {
        return None;
    }
    let num = |v: Option<&Value>| jn(v);
    let pts: Vec<P> = match ty {
        "polyline" if !tr(get(s, "closed")) => get(s, "points")?.as_array()?.iter().map(|p| P { x: num(get(p, "x")), y: num(get(p, "y")) }).collect(),
        "line" => {
            let (x, y, w, h) = (num(get(s, "x")), num(get(s, "y")), num(get(s, "w")), num(get(s, "h")));
            vec![P { x, y }, P { x: x + w, y: y + h }]
        }
        _ => return None,
    };
    if pts.len() < 2 || pts.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return None;
    }
    let d = tool.map(|t| jn(get(t, "diameter"))).filter(|d| d.is_finite() && *d > 0.0)?;
    // Punkte in Zeichen-Pixeln (2 je mm)
    let mut out = offset_open_path(&pts, sign * d, 0.02);
    (out.len() == 1 && out[0].len() >= 2).then(|| out.remove(0))
}

/// Eine weitere Bearbeitung (extraOps in ops.ts, bereinigt)
struct Op {
    kind: String,
    tool_id: Option<Value>,
    depth: f64,
    chamfer_w: f64,
    finish_allow: f64,
    mill_dir: Option<&'static str>,
    thread: Option<[Value; 5]>,
    cbore_d: Option<f64>,
    /// T-Nut: wo der Fräser hinein- und hinauskommt
    slot_in: Option<&'static str>,
}
fn num_or(v: Option<&Value>, d: f64) -> f64 {
    let x = jn(v);
    if x.is_finite() {
        x
    } else {
        d
    }
}
fn extra_ops(s: &Value) -> Vec<Op> {
    let Some(list) = get(s, "ops").and_then(|v| v.as_array()) else {
        return vec![];
    };
    list.iter()
        .filter(|o| tr(Some(o)) && s_of(o, "kind").is_some_and(|k| OP_KINDS.contains(&k)))
        .take(20)
        .map(|o| {
            let kind = s_of(o, "kind").unwrap().to_string();
            let thread = (kind == "thread").then(|| {
                [
                    json!(js_max(0.0, js_min(500.0, num_or(get(o, "threadD"), 0.0)))),
                    json!(get(o, "threadLeft") == Some(&Value::Bool(true))),
                    json!(js_max(0.0, js_min(10.0, num_or(get(o, "threadPitch"), 0.0)))),
                    json!(js_max(1.0, js_min(10.0, js_round(num_or(get(o, "threadPasses"), 1.0))))),
                    json!(get(o, "threadSpring") == Some(&Value::Bool(true))),
                ]
            });
            let cbore_d = (kind == "cbore").then(|| js_max(0.5, js_min(200.0, num_or(get(o, "cboreD"), 11.0))));
            Op {
                tool_id: get(o, "toolId").filter(|v| v.is_string()).cloned(),
                depth: js_min(0.0, num_or(get(o, "depth"), -1.0)),
                chamfer_w: js_max(0.05, num_or(get(o, "chamferW"), 1.0)),
                finish_allow: js_max(0.0, num_or(get(o, "finishAllow"), 0.0)),
                mill_dir: match s_of(o, "millDir") {
                    Some("climb") => Some("climb"),
                    Some("conventional") => Some("conventional"),
                    _ => None,
                },
                thread,
                cbore_d,
                slot_in: (kind == tslot::KIND).then(|| tslot::Way::read(get(o, "slotIn"))),
                kind,
            }
        })
        .collect()
}

/// Die weiteren Bearbeitungen einer Form für die Fenster: [{ kind, depth, … }]
pub fn ops_of(s: &Value) -> Value {
    let one = |o: Op| {
        let mut m = Map::new();
        m.insert("kind".into(), json!(o.kind));
        set(&mut m, "toolId", o.tool_id);
        m.insert("depth".into(), json!(o.depth));
        m.insert("chamferW".into(), json!(o.chamfer_w));
        m.insert("finishAllow".into(), json!(o.finish_allow));
        set(&mut m, "millDir", o.mill_dir.map(|d| json!(d)));
        if let Some(t) = o.thread {
            for (k, v) in ["threadD", "threadLeft", "threadPitch", "threadPasses", "threadSpring"].iter().zip(t) {
                m.insert((*k).into(), v);
            }
        }
        set(&mut m, "cboreD", o.cbore_d.map(|d| json!(d)));
        set(&mut m, "slotIn", o.slot_in.map(|w| json!(w)));
        Value::Object(m)
    };
    Value::Array(extra_ops(s).into_iter().map(one).collect())
}

/// Die Form plus je weiterer Bearbeitung eine Kopie (expandOps in ops.ts); dazu je Eintrag die Nummer des Originals
pub(crate) fn expand_ops(shapes_in: &[Value]) -> (Vec<Value>, Vec<Option<usize>>) {
    let (mut all, mut bases) = (vec![], vec![]);
    for s in shapes_in {
        let at = all.len();
        all.push(s.clone());
        bases.push(None);
        if tr(get(s, "opOf")) || tr(get(s, "restOf")) {
            continue;
        }
        for (i, o) in extra_ops(s).into_iter().enumerate() {
            let mut m = s.as_object().cloned().unwrap_or_default();
            m.shift_remove("opOf");
            set(&mut m, "id", Some(json!(format!("{}#op{}", js(get(s, "id")), i + 1))));
            set(&mut m, "millingMode", Some(json!(o.kind)));
            set(&mut m, "toolId", o.tool_id.clone());
            set(&mut m, "millingDepth", Some(json!(o.depth)));
            set(&mut m, "finishAllow", (o.finish_allow != 0.0).then(|| json!(o.finish_allow)));
            set(&mut m, "millDir", o.mill_dir.map(|d| json!(d)));
            set(&mut m, "chamferW", Some(json!(o.chamfer_w)));
            set(&mut m, "chamferSide", Some(json!(chamfer_side(s))));
            let t = o.thread.clone();
            for (k, key) in ["threadD", "threadLeft", "threadPitch", "threadPasses", "threadSpring"]
                .iter()
                .enumerate()
            {
                set(&mut m, key, t.as_ref().map(|t| t[k].clone()));
            }
            set(&mut m, "slotIn", o.slot_in.map(|w| json!(w)));
            set(&mut m, "restToolId", None);
            set(&mut m, "vClearToolId", None);
            set(&mut m, "parentChainId", None);
            set(&mut m, "ops", None);
            if let Some(d) = o.cbore_d {
                set(&mut m, "cbore", Some(json!(true)));
                set(&mut m, "cboreD", Some(json!(d)));
                if is(s, "type", "circle") {
                    set(&mut m, "millingMode", Some(json!("pocket")));
                    set(&mut m, "w", Some(json!((d / 2.0) * PX)));
                    set(&mut m, "h", Some(json!((d / 2.0) * PX)));
                }
            }
            all.push(Value::Object(m));
            bases.push(Some(at));
        }
    }
    (all, bases)
}

/// EIGENE ZUSTELLUNG einer Form (`stepCut` = { d, ty, z?, over? }): (Zustellung in mm, Bahnabstand als Anteil vom Ø).
/// Sie gilt nur für einen Fräser gleicher Art und Dicke wie beim Eintippen – ein anderer (dünnerer) könnte daran brechen.
/// Nie tiefer als die Schneide lang ist; Bahnabstand höchstens so groß, dass nichts stehen bleibt.
pub(crate) fn step_cut(s: &Value, tool: Option<&Value>, mode: &str) -> (Option<f64>, Option<f64>) {
    let Some(c) = get(s, "stepCut").filter(|c| c.is_object()) else { return (None, None) };
    let d = tool.map_or(3.0, |t| jn(get(t, "diameter")));
    let ty = tool.map_or("", type_of);
    if !((jn(get(c, "d")) - d).abs() < 1e-3) || s_of(c, "ty").unwrap_or("") != ty {
        return (None, None);
    }
    let pos = |k: &str| numv(get(c, k)).filter(|v| v.is_finite() && *v > 0.0);
    // Zustellungen von Hand: danach gilt die letzte
    let last = c.get("list").and_then(|l| l.as_array()).and_then(|l| numv(l.last())).filter(|v| v.is_finite() && *v > 0.0);
    let down = last.or(pos("z")).map(|z| safe_down(z, tool));
    let over = match mode {
        "pocket" => pos("over").map(|p| js_max(5.0, js_min(STEP_OVER_POCKET, p)) / 100.0),
        "face" => pos("over").map(|p| js_max(5.0, js_min(STEP_OVER_FACE, p)) / 100.0),
        _ => None,
    };
    (down, over)
}
/// Zustellung in vernünftigen Grenzen: nie tiefer als die Schneide lang ist
fn safe_down(z: f64, tool: Option<&Value>) -> f64 {
    let fl = tool.map_or(0.0, |t| numv(get(t, "fluteLen")).unwrap_or(0.0));
    let z = js_max(0.05, js_min(100.0, z));
    if fl > 0.0 && !CONE_TYPES.contains(&tool.map_or("", type_of)) { js_min(z, fl) } else { z }
}
/// so viele Zustellungen von Hand nimmt eine Form höchstens
pub(crate) const STEP_LIST_MAX: usize = 40;
/// Bearbeitungen, bei denen die Tiefe je Durchgang von Hand geht
pub(crate) fn takes_list(mode: &str) -> bool {
    matches!(mode, "outside" | "inside" | "on-line" | "pocket" | "face")
}
/// ZUSTELLUNGEN VON HAND (`stepCut.list`, mm der Reihe nach, die letzte wiederholt sich): leer, wenn die Form keine hat,
/// der Fräser ein anderer ist oder ein Wert nicht stimmt
pub(crate) fn step_list(s: &Value, tool: Option<&Value>, mode: &str) -> Vec<f64> {
    let Some(l) = get(s, "stepCut").and_then(|c| c.get("list")).and_then(|l| l.as_array()).filter(|l| (2..=STEP_LIST_MAX).contains(&l.len()) && takes_list(mode)) else { return vec![] };
    if step_cut(s, tool, mode).0.is_none() {
        return vec![];
    }
    let v: Vec<f64> = l.iter().filter_map(|x| numv(Some(x))).filter(|v| v.is_finite() && *v > 0.0).map(|v| safe_down(v, tool)).collect();
    if v.len() == l.len() { v } else { vec![] }
}
/// größter Bahnabstand in % vom Ø: darüber bleiben in den Ecken einer Tasche Stege stehen (Ecke 90°: 2r ≥ √2·Abstand)
pub(crate) const STEP_OVER_POCKET: f64 = 70.0;
pub(crate) const STEP_OVER_FACE: f64 = 90.0;

/// „Hin und her“ geht nur an offenen Linien auf der Linie
pub(crate) fn both_ways_fits(s: &Value) -> bool {
    if !is(s, "millingMode", "on-line") {
        return false;
    }
    match s_of(s, "type") {
        Some("line" | "arc") => true,
        Some("polyline") => !tr(get(s, "closed")) && get(s, "points").and_then(|p| p.as_array()).is_some_and(|p| p.len() >= 2),
        _ => false,
    }
}

/// Nur was die Zwiebelhaut-Regeln ansehen (slim in onionSkin.ts) – wie über JSON aus dem Fenster
pub(crate) fn slim(s: &Value, op_of: Option<&Value>) -> Value {
    let Some(o) = s.as_object() else { return json_clone(s) };
    let mut m = Map::new();
    for k in ["type", "closed", "millingMode", "millingDepth", "skinH", "skinCut", "skinFeed"] {
        if let Some(v) = o.get(k) {
            m.insert(k.into(), json_clone(v));
        }
    }
    if let Some(p) = o.get("points") {
        m.insert(
            "points".into(),
            json_clone(
                &p.as_array()
                    .map(|a| json!(a.iter().take(3).collect::<Vec<_>>()))
                    .unwrap_or(p.clone()),
            ),
        );
    }
    if let Some(ops) = o.get("ops") {
        let v = match ops.as_array() {
            Some(a) => json!(a
                .iter()
                .map(|x| match (x.as_object(), get(x, "depth").and_then(nf)) {
                    (Some(xo), Some(_)) => {
                        let mut c = json_clone(&Value::Object(xo.clone()));
                        c["depth"] = json!("NaN");
                        c
                    }
                    _ => json_clone(x),
                })
                .collect::<Vec<_>>()),
            None => json_clone(ops),
        };
        m.insert("ops".into(), v);
    }
    if let Some(r) = o.get("restOf") {
        m.insert("restOf".into(), json!(tr(Some(r))));
    }
    match op_of {
        Some(b) => {
            m.insert("opOf".into(), slim(b, None));
        }
        None => {
            if let Some(v) = o.get("opOf") {
                m.insert("opOf".into(), json_clone(v));
            }
        }
    }
    Value::Object(m)
}

/// Bahnen der Form wie shapeToPaths im Fenster (Kreise und Bögen mit dessen Winkelfunktionen)
pub(crate) fn paths_of(s: &Value) -> Vec<shapes::Path> {
    jsmath::with_window(|| shapes::shape_to_paths(s))
}

// ---------------------------------------------------------------------
// Werkzeuge
// ---------------------------------------------------------------------

pub(crate) struct Lib<'a> {
    /// getTools(), dahinter das gewählte Werkzeug, wenn es nicht in der Liste steht
    pub(crate) list: &'a [Value],
    pub(crate) len: usize,
    pub(crate) active: Option<usize>,
}
impl Lib<'_> {
    /// getTool: erstes Werkzeug mit dieser Kennung
    pub(crate) fn get(&self, id: Option<&Value>) -> Option<usize> {
        if !tr(id) {
            return None;
        }
        self.list[..self.len].iter().position(|t| get(t, "id") == id)
    }
    /// toolForShape: eigenes Werkzeug, sonst das gewählte, sonst das erste
    pub(crate) fn for_shape(&self, s: &Value) -> Option<usize> {
        self.get(get(s, "toolId")).or(self.active).or((self.len > 0).then_some(0))
    }
    pub(crate) fn t(&self, i: usize) -> &Value {
        &self.list[i]
    }
    /// toolNumber: Platz in der Liste + 1 (nach Kennung), 0 = keiner
    fn number(&self, i: usize) -> usize {
        let id = get(&self.list[i], "id");
        self.list[..self.len].iter().position(|t| get(t, "id") == id).map_or(0, |p| p + 1)
    }
    /// Restmaterial-Werkzeug der Form, wenn es passt (kleiner als das eigene, Tasche oder innen)
    pub(crate) fn rest(&self, s: &Value) -> Option<usize> {
        let m = mode_of(s);
        if !matches!(m.as_str(), Some("pocket" | "inside")) {
            return None;
        }
        let (r, own) = (self.get(get(s, "restToolId"))?, self.for_shape(s)?);
        let (rt, ot) = (self.t(r), self.t(own));
        let smaller = matches!((numv(get(rt, "diameter")), numv(get(ot, "diameter"))), (Some(a), Some(b)) if a < b);
        // ein Schleppmesser räumt nichts aus
        let knife = type_of(rt) == KNIFE || type_of(ot) == KNIFE;
        (get(rt, "id") != get(ot, "id") && smaller && !knife).then_some(r)
    }
    /// V-Carve mit flachem Boden (Issue #30): Werkzeug, das den Boden vorher ausräumt – nur bei V-Carve und nur ein Fräser
    /// mit flacher Stirn (Schaft-, Torus-, Planfräser; ohne Art zählt er als Schaftfräser), nicht das eigene Werkzeug
    pub(crate) fn v_clear(&self, s: &Value) -> Option<usize> {
        if mode_of(s).as_str() != Some("vcarve") {
            return None;
        }
        let (c, own) = (self.get(get(s, "vClearToolId"))?, self.for_shape(s)?);
        let flat = matches!(type_of(self.t(c)), "" | "endmill" | "bullnose" | "facemill");
        let sized = numv(get(self.t(c), "diameter")).is_some_and(|d| d > 0.0);
        (get(self.t(c), "id") != get(self.t(own), "id") && flat && sized).then_some(c)
    }
}
pub(crate) fn type_of(t: &Value) -> &str {
    s_of(t, "type").unwrap_or("")
}
/// cutDiameter (toolLibrary.ts)
fn cut_diameter(t: &Value, ok: &mut bool) -> Value {
    let ty = type_of(t);
    if CONE_TYPES.contains(&ty) || matches!(ty, "taper" | "roundover" | "tslot") {
        return get(t, "diameter").map_or(Value::Null, |v| raw(v, ok));
    }
    let wear = if tr(get(t, "wearOffset")) { jn(get(t, "wearOffset")) } else { 0.0 };
    n(js_max(0.01, jn(get(t, "diameter")) - wear), ok)
}

/// routerDial (toolLibrary.ts, inputs.rs): Stufe am Wählrad der Oberfräse – null ohne Tabelle
fn router_dial(st: &Value, rpm: Option<&Value>) -> Value {
    let txt = |k: &str| match get(st, k) {
        None | Some(Value::Null) => String::new(),
        v => js(v),
    };
    let Some(rpm) = rpm.and_then(|v| v.as_f64()) else {
        return Value::Null;
    };
    match inputs::dial_table(&txt("router"), &txt("dial")) {
        Some(t) if rpm > 0.0 => inputs::dial_for(rpm, &t),
        _ => Value::Null,
    }
}

/// Der Auftrag (millJob in camJob.ts). Antwort { job, toolIdx } oder { no: Grund }; toolIdx = Werkzeuge des Auftrags
/// als Platz in `lib` (für jobTools im Fenster)
pub fn run(a: &Value) -> Result<Value, String> {
    let nul = Value::Null;
    let empty: Vec<Value> = vec![];
    let input: &[Value] = get(a, "shapes").and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&empty);
    let lib_list: &[Value] = get(a, "lib").and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&empty);
    let lib = Lib {
        list: lib_list,
        len: get(a, "libLen")
            .and_then(|v| v.as_u64())
            .map_or(lib_list.len(), |l| (l as usize).min(lib_list.len())),
        active: get(a, "active")
            .and_then(|v| v.as_u64())
            .map(|i| i as usize)
            .filter(|i| *i < lib_list.len()),
    };
    let st = get(a, "toolSettings").unwrap_or(&nul);
    let foreign = tr(get(a, "foreign"));
    let txt = |k: &str| s_of(a, k).unwrap_or("").to_string();
    let changes: Vec<String> = get(a, "changes")
        .and_then(|v| v.as_array())
        .map(|l| l.iter().map(|c| js(Some(c))).collect())
        .unwrap_or_default();
    let change = |num: usize| changes.get(num).cloned().unwrap_or_default();
    let mut ok = true;

    // Bilder gibt es nur beim Laser: weglassen und zählen
    let images = numv(get(a, "images")).unwrap_or(0.0) + input.iter().filter(|s| is(s, "type", "image")).count() as f64;
    let shapes_in: Vec<Value> = input.iter().filter(|s| !is(s, "type", "image")).cloned().collect();
    if shapes_in.iter().any(|s| tr(get(s, "restOf")) || tr(get(s, "opOf"))) {
        return Ok(json!({ "no": "shapes that are already copies" }));
    }
    let (all, bases) = expand_ops(&shapes_in);
    let rest_ignored = shapes_in
        .iter()
        .filter(|s| lib.get(get(s, "restToolId")).is_some() && lib.rest(s).is_none())
        .count();
    let stock_under = get(a, "stockUnder").filter(|v| v.is_object());

    let mut tools: Vec<usize> = vec![];
    let mut out: Vec<Value> = vec![];
    for (i, s) in all.iter().enumerate() {
        let base = bases[i].map(|b| &all[b]);
        // Restmaterial (restToolFor in cam.ts): kleineres Werkzeug für Taschen und Innenkonturen
        let rest = lib.rest(s);
        if let Some(r) = rest {
            if !tools.contains(&r) {
                tools.push(r);
            }
        }
        // V-Carve mit flachem Boden: der Schaftfräser kommt vor dem Stichel
        let v_clear = lib.v_clear(s);
        if let Some(c) = v_clear {
            if !tools.contains(&c) {
                tools.push(c);
            }
        }
        let mode_v = mode_of(s);
        let mode = mode_v.as_str().unwrap_or("\u{1}");
        if !MODES.contains(&mode) {
            return Ok(json!({ "no": format!("mode {}", js(Some(&mode_v))) }));
        }
        let ty = s_of(s, "type").unwrap_or("\u{1}");
        if !matches!(ty, "polyline" | "circle" | "line" | "arc") {
            return Ok(json!({ "no": format!("shape {}", js(get(s, "type"))) }));
        }
        if ty == "polyline" && !get(s, "points").and_then(|p| p.as_array()).is_some_and(|p| !p.is_empty()) {
            return Ok(json!({ "no": "polyline without points" }));
        }
        // Startpunkt/Richtung von Hand: Kreis, Bogen und Linie als Linienzug (Punkte von hier)
        let cut_set = has_cut_setting(s) && matches!(mode, "on-line" | "outside" | "inside" | "chamfer" | "roundover" | "tslot");
        let cut_points = if cut_set && ty != "polyline" {
            let mut copy = json_clone(s);
            jsmath::with_window(|| shapes::convert_to_polyline(&mut copy));
            let pts: Vec<Value> = get(&copy, "points")
                .and_then(|p| p.as_array())
                .map(|l| {
                    l.iter()
                        .map(|p| json!([raw(get(p, "x").unwrap_or(&nul), &mut ok), raw(get(p, "y").unwrap_or(&nul), &mut ok)]))
                        .collect()
                })
                .unwrap_or_default();
            json!({ "pts": pts, "closed": tr(get(&copy, "closed")) })
        } else {
            Value::Null
        };
        // Zwiebelhaut (onionskin.rs): nur der Schnitt, der sie bekommt
        let facts = onionskin::call(&[json!("facts"), json!([slim(s, base)])]);
        let f = facts.get(0).filter(|f| {
            matches!(s_of(f, "role"), Some("skin" | "plain" | "ignored"))
                && get(f, "fits").is_some_and(|v| v.is_boolean())
                && get(f, "settings").is_some_and(|x| {
                    x.is_null()
                        || (numv(get(x, "h")).is_some_and(f64::is_finite)
                            && get(x, "cut").is_some_and(|v| v.is_boolean())
                            && numv(get(x, "feed")).is_some_and(f64::is_finite))
                })
        });
        let Some(f) = f else {
            return Err("onion skin: no usable answer from Rust".into());
        };
        let role = s_of(f, "role").unwrap_or("");
        // wer tiefer anfängt, lässt keine Haut stehen (die Dicke zählt von der Unterseite aus)
        let deep = matches!(get(s, "millStart"), Some(Value::String(p)) if p == "pocket") || numv(get(s, "millStart")).is_some_and(|d| d > 0.0);
        let role = if deep && role == "skin" { "ignored" } else { role };
        let skin = if role == "skin" { f["settings"].clone() } else { Value::Null };
        let under = if skin.is_null() {
            None
        } else {
            stock_under.and_then(|m| get(m, &js(get(s, "id"))))
        };
        // Trochoidal (trochoid.ts) und Flöte (fluting.ts): Einstellungen, wenn sie an dieser Form wirken
        let sided = matches!(mode, "outside" | "inside");
        let closed_shape = ty == "circle" || (ty == "polyline" && tr(get(s, "closed")));
        let clamp = |k: &str, d: f64, lo: f64, hi: f64| match get(s, k).and_then(|v| v.as_f64()) {
            Some(v) => js_max(lo, js_min(hi, v)),
            None => d,
        };
        let tro = if sided
            && (ty == "circle" || (ty == "polyline" && get(s, "closed") == Some(&Value::Bool(true))))
            && get(s, "tro") == Some(&Value::Bool(true))
        {
            json!({ "w": clamp("troW", 160.0, 120.0, 200.0), "step": clamp("troStep", 10.0, 2.0, 40.0), "down": clamp("troDown", 0.0, 0.0, 200.0) })
        } else {
            Value::Null
        };
        let flute_fits = mode == "on-line"
            && (ty == "line"
                || ty == "arc"
                || (ty == "polyline"
                    && !tr(get(s, "closed"))
                    && get(s, "points").and_then(|p| p.as_array()).is_some_and(|p| p.len() >= 2)));
        let flute = if flute_fits && get(s, "flute") == Some(&Value::Bool(true)) {
            json!({ "in": clamp("fluteIn", 20.0, 0.0, 5000.0), "out": clamp("fluteOut", 20.0, 0.0, 5000.0),
                "start": clamp("fluteStart", 0.0, 0.0, 100.0), "end": clamp("fluteEnd", 0.0, 0.0, 100.0),
                "linear": is(s, "fluteEase", "linear") })
        } else {
            Value::Null
        };
        // An-/Wegfahren (leadOptions in millLead.ts)
        let lead_in = get(s, "leadIn") == Some(&Value::Bool(true));
        let lead_out = get(s, "leadOut") == Some(&Value::Bool(true));
        let lead = if sided && closed_shape && (lead_in || lead_out) {
            let l = jn(get(s, "leadLen"));
            json!({ "in": lead_in, "out": lead_out, "type": if is(s, "leadType", "line") { "line" } else { "arc" },
                "len": if l.is_finite() && l > 0.0 { js_max(LEAD_MIN, js_min(LEAD_MAX, l)) } else { LEAD_DEFAULT_LEN } })
        } else {
            Value::Null
        };
        let allow = jn(get(s, "finishAllow"));
        let tool = lib.for_shape(s);
        if let Some(t) = tool {
            if !tools.contains(&t) {
                tools.push(t);
            }
        }
        let bx = if ty == "arc" {
            jsmath::with_window(|| shapes::shape_bounds(s))
        } else {
            None
        };
        // Planfräsen: Fläche der Form in mm (Rahmen um alle Punkte der Bahn)
        let face = if mode == "face" {
            let fp: Vec<(f64, f64)> = paths_of(s)
                .iter()
                .flat_map(|q| q.pts.iter().map(|p| (p.x / 2.0, p.y / 2.0)).collect::<Vec<_>>())
                .collect();
            if fp.is_empty() {
                Value::Null
            } else {
                let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
                for (x, y) in &fp {
                    x0 = js_min(x0, *x);
                    y0 = js_min(y0, *y);
                    x1 = js_max(x1, *x);
                    y1 = js_max(y1, *y);
                }
                json!([n(x0, &mut ok), n(y0, &mut ok), n(x1 - x0, &mut ok), n(y1 - y0, &mut ok)])
            }
        } else {
            Value::Null
        };
        // Fase, runde Kante oder Flöte an einem Bogen, T-Nut an Bogen und Kreis: die Bahn als Punkte in mm
        let paths = if (matches!(mode, "chamfer" | "roundover" | "tslot") || !flute.is_null()) && ty == "arc" || mode == "tslot" && ty == "circle" {
            json!(paths_of(s)
                .iter()
                .map(|q| json!({ "pts": q.pts.iter().map(|p| json!([n(p.x / 2.0, &mut ok), n(p.y / 2.0, &mut ok)])).collect::<Vec<_>>(), "closed": q.closed }))
                .collect::<Vec<_>>())
        } else {
            Value::Null
        };
        // Gewinde: Länge wie millThread in cam.ts (ohne Tiefe an der Form 0)
        let depth_v = numv(get(s, "millingDepth"));
        if mode == "thread" && depth_v.is_some_and(|d| !d.is_finite()) {
            return Ok(json!({ "no": "thread without a length" }));
        }
        let thread = if mode == "thread" {
            json!({ "len": n(depth_v.unwrap_or(0.0).abs(), &mut ok), "d": n(or(get(s, "threadD"), 0.0), &mut ok),
                "pitch": n(or(get(s, "threadPitch"), 0.0), &mut ok), "left": tr(get(s, "threadLeft")),
                "passes": n(or(get(s, "threadPasses"), 1.0), &mut ok), "spring": tr(get(s, "threadSpring")) })
        } else {
            Value::Null
        };
        // eigene Schnittwerte (cutdata.rs): null = die des Werkzeugs
        let cut_raw = get(s, "cutData").filter(|v| !v.is_null());
        let cut = match cut_raw {
            None => Value::Null,
            Some(r) => {
                let job: cutdata::Job = serde_json::from_value(json!({ "op": "resolve", "raw": json_clone(r),
                    "tool": tool.map_or(Value::Null, |t| json_clone(lib.t(t))), "st": json_clone(st) }))
                .map_err(|e| format!("resolveCut: {e}"))?;
                let c = cutdata::run(&job);
                if !(c.is_null()
                    || c.as_object()
                        .is_some_and(|o| o.values().all(|v| !v.is_number() || v.as_f64().is_some_and(f64::is_finite))))
                {
                    return Err("resolveCut: no answer from Rust".into());
                }
                c
            }
        };
        // Material-Profil für ein anderes Werkzeug: cam.ts nimmt die Werkzeug-Werte und sagt es
        let cut_off = if cut.is_null() && base.is_none() {
            get(s, "cutData")
                .and_then(|r| cutdata::clean_cut_data(&json_clone(r)))
                .map_or(Value::Null, |c| json!(js(get(&c, "label"))))
        } else {
            Value::Null
        };
        // Gewinde in ein Loch, das nur als Kontur „Innen“ gefräst wird: Werkzeug jener Kontur
        let first_tool = if mode == "thread" && base.is_some_and(|b| is(b, "millingMode", "inside")) {
            lib.for_shape(base.unwrap())
        } else {
            None
        };
        // Stege: Kreis nur außen/innen; Linienzug nur geschlossen außen/innen
        let manual = is(s, "tabMode", "manual");
        let tab = if sided && closed_shape {
            let (len, h) = (or(get(s, "tabLen"), 0.0), or(get(s, "tabH"), 0.0));
            let tab_n = js_round(or(get(s, "tabN"), 0.0));
            let has = len > 0.0
                && h > 0.0
                && if manual {
                    get(s, "tabPts").and_then(|p| p.as_array()).is_some_and(|p| !p.is_empty())
                } else {
                    tab_n > 0.0
                };
            if has {
                let pts: Vec<Value> = if manual {
                    get(s, "tabPts")
                        .and_then(|p| p.as_array())
                        .map(|l| l.iter().map(|f| n(jn(Some(f)), &mut ok)).collect())
                        .unwrap_or_default()
                } else {
                    vec![]
                };
                json!({ "len": n(len, &mut ok), "h": n(h, &mut ok), "manual": manual, "n": n(tab_n, &mut ok), "pts": pts })
            } else {
                Value::Null
            }
        } else {
            Value::Null
        };

        let pos_of = |t: usize| tools.iter().position(|x| *x == t);
        // Fräsen neben der Linie (offene Linie „auf der Linie“ mit Seite): die Bahn liegt um den Fräserradius versetzt
        let beside = side_path(s, mode, ty, tool.map(|t| lib.t(t)), cut_set);
        let ty = if beside.is_some() { "polyline" } else { ty };
        let mut o = Map::new();
        o.insert("type".into(), json!(ty));
        for k in ["x", "y", "w", "h"] {
            if let Some(v) = get(s, k) {
                o.insert(k.into(), raw(v, &mut ok));
            }
        }
        let points: Vec<Value> = if let Some(b) = &beside {
            b.iter().map(|p| json!([p.x, p.y])).collect()
        } else if ty == "polyline" {
            let mut l = vec![];
            for p in get(s, "points").and_then(|p| p.as_array()).unwrap() {
                if p.is_null() {
                    return Err("a point of a polyline is missing".into());
                }
                l.push(json!([
                    raw(get(p, "x").unwrap_or(&nul), &mut ok),
                    raw(get(p, "y").unwrap_or(&nul), &mut ok)
                ]));
            }
            l
        } else {
            vec![]
        };
        o.insert("points".into(), json!(points));
        o.insert(
            "closed".into(),
            json!(if ty == "polyline" { tr(get(s, "closed")) } else { ty == "circle" }),
        );
        o.insert("mode".into(), json!(mode));
        if mode == tslot::KIND {
            o.insert("slotIn".into(), json!(tslot::Way::read(get(s, "slotIn"))));
        }
        let depth = match depth_v.filter(|d| d.is_finite()) {
            Some(d) => d,
            None => numv(get(a, "fallbackDepth")).unwrap_or(f64::NAN),
        };
        o.insert("depth".into(), n(depth, &mut ok));
        o.insert(
            "millDir".into(),
            json!(s_of(s, "millDir").filter(|d| matches!(*d, "climb" | "conventional")).unwrap_or("")),
        );
        o.insert(
            "cut".into(),
            if cut.is_null() {
                Value::Null
            } else {
                json!({ "feedrate": cut["feedrate"], "rpm": cut["rpm"], "stepZ": cut["stepZ"], "plungeFeed": cut["plungeFeed"],
                    "label": ascii(&js(get(&cut, "label"))) })
            },
        );
        o.insert("tab".into(), tab);
        o.insert(
            "parentChainId".into(),
            if tr(get(s, "parentChainId")) {
                json!(js(get(s, "parentChainId")))
            } else {
                Value::Null
            },
        );
        o.insert("tool".into(), tool.and_then(pos_of).map_or(Value::Null, |p| json!(p)));
        o.insert("lead".into(), lead);
        o.insert("face".into(), face);
        o.insert("paths".into(), paths);
        o.insert("thread".into(), thread);
        o.insert("cutDir".into(), json!(if cut_set { cut_dir_of(s).unwrap_or("") } else { "" }));
        o.insert(
            "cutStart".into(),
            if cut_set {
                cut_start_of(s).map_or(Value::Null, |v| json!(v))
            } else {
                Value::Null
            },
        );
        o.insert("cutPoints".into(), cut_points);
        o.insert("skin".into(), skin);
        o.insert("flute".into(), flute);
        o.insert("tro".into(), tro);
        o.insert(
            "stockUnder".into(),
            under
                .and_then(|v| v.as_f64())
                .filter(|v| v.is_finite())
                .map_or(Value::Null, |v| json!(v)),
        );
        o.insert("cutOff".into(), cut_off);
        o.insert(
            "cutWarn".into(),
            json!(if !has_cut_setting(s) {
                ""
            } else if !cut_set {
                "ignored"
            } else if overrides_mill_dir(s) {
                "millDir"
            } else {
                ""
            }),
        );
        o.insert("skinIgnored".into(), json!(role == "ignored"));
        o.insert(
            "threadFirst".into(),
            match first_tool {
                Some(t) => json!([
                    cut_diameter(lib.t(t), &mut ok),
                    get(lib.t(t), "diameter").map_or(Value::Null, |v| raw(v, &mut ok))
                ]),
                None => Value::Null,
            },
        );
        o.insert("restTool".into(), rest.and_then(pos_of).map_or(Value::Null, |p| json!(p)));
        if let Some(p) = v_clear.and_then(pos_of) {
            o.insert("vClearTool".into(), json!(p));
        }
        let v_start = if mode == "vplug" {
            match get(s, "vStart") {
                None | Some(Value::Null) => 0.0,
                v => js_max(0.0, jn(v)),
            }
        } else {
            0.0
        };
        o.insert("vStart".into(), n(v_start, &mut ok));
        // V-Carve auf der Mittellinie (vcarveline.rs): nur dazuschreiben, wenn es eingeschaltet ist
        if mode == "vcarve" && get(s, "vCenter") == Some(&Value::Bool(true)) {
            o.insert("vCenter".into(), json!(true));
        }
        // Starthöhe (startheight.rs): nur dazuschreiben, wenn die Form eine hat
        match get(s, "millStart") {
            Some(Value::String(p)) if p == "pocket" => {
                o.insert("startAuto".into(), json!(true));
            }
            v => {
                if let Some(d) = numv(v).filter(|d| *d > 0.0 && d.is_finite()) {
                    o.insert("start".into(), json!(js_min(d, 500.0)));
                }
            }
        }
        // eigene Zustellung und eigener Bahnabstand, hin und her: nur dazuschreiben, wenn die Form sie hat
        let (down, over) = step_cut(s, tool.map(|t| lib.t(t)), mode);
        if let Some(v) = down {
            o.insert("stepDown".into(), n(v, &mut ok));
        }
        let by_hand = step_list(s, tool.map(|t| lib.t(t)), mode);
        if !by_hand.is_empty() {
            o.insert("stepList".into(), json!(by_hand));
        }
        if let Some(v) = over {
            o.insert("stepOver".into(), n(v, &mut ok));
        }
        if let Some(n) = get(s, "partOff").and_then(Value::as_f64).filter(|n| *n > 0.0) {
            o.insert("partOff".into(), json!(n));
        }
        if tr(get(s, "cutBoth")) && both_ways_fits(s) && !cut_set && o["flute"].is_null() {
            o.insert("bothWays".into(), json!(true));
        }
        o.insert("base".into(), bases[i].map_or(Value::Null, |b| json!(b)));
        let cbore = if tr(get(s, "cbore")) {
            let d = jn(get(s, "cboreD"));
            let hole = match base {
                Some(b) if is(b, "type", "circle") => (2.0 * jn(get(b, "w")).abs()) / 2.0,
                _ => 0.0,
            };
            json!([n(d, &mut ok), n(hole, &mut ok)])
        } else {
            Value::Null
        };
        o.insert("cbore".into(), cbore);
        o.insert(
            "pinMark".into(),
            if tr(get(s, "pin")) {
                json!(format!("(--- {} ---)", ascii(&fill(&txt("pinText"), &[("n", js(get(s, "pin")))]))))
            } else {
                Value::Null
            },
        );
        o.insert("chamferW".into(), n(or(get(s, "chamferW"), 0.0), &mut ok));
        o.insert("chamferSide".into(), n(or(get(s, "chamferSide"), 0.0), &mut ok));
        o.insert(
            "id".into(),
            json!(match get(s, "id") {
                None | Some(Value::Null) => String::new(),
                v => js(v),
            }),
        );
        o.insert("noIsland".into(), json!(tr(get(s, "noIsland"))));
        o.insert(
            "islandFor".into(),
            get(s, "islandFor")
                .and_then(|v| v.as_array())
                .map_or(Value::Null, |l| json!(l.iter().map(|v| js(Some(v))).collect::<Vec<_>>())),
        );
        // V-Carve: Schlichtgang in der Tiefe (letzter Gang auf die volle Tiefe, millgcode.rs `v_passes`)
        let fa = if (mode == "pocket" || mode == "vcarve" || (sided && closed_shape)) && allow.is_finite() && allow > 0.0 {
            js_min(allow, 5.0)
        } else {
            0.0
        };
        o.insert("finishAllow".into(), json!(fa));
        // eigener Vorschub für den Schlichtgang (nur mit Aufmaß, sonst bleibt der Auftrag wie bisher)
        let ff = jn(get(s, "finishFeed"));
        if fa > 0.0 && mode != "vcarve" && ff.is_finite() && ff > 0.0 {
            o.insert("finishFeed".into(), json!(js_min(ff, 100000.0)));
        }
        if ty == "arc" {
            for k in ["midX", "midY"] {
                if let Some(v) = get(s, k) {
                    o.insert(k.into(), raw(v, &mut ok));
                }
            }
            o.insert(
                "bounds".into(),
                bx.map_or(Value::Null, |b| {
                    json!([n(b.min_x, &mut ok), n(b.min_y, &mut ok), n(b.max_x, &mut ok), n(b.max_y, &mut ok)])
                }),
            );
        }
        out.push(Value::Object(o));
    }

    // An-/Wegfahren: die Bahnen aller Formen in mm – daran muss die Anfahrbahn vorbeikommen
    let mut lead_others = vec![];
    if out.iter().any(|o| tr(get(o, "lead")) || tr(get(o, "tro"))) {
        for (i, s) in all.iter().enumerate() {
            if bases[i].is_some() {
                continue;
            }
            for p in paths_of(s) {
                let pts: Vec<Value> = p
                    .pts
                    .iter()
                    .map(|q| json!([n(q.x / 2.0, &mut ok), n(q.y / 2.0, &mut ok)]))
                    .collect();
                lead_others.push(json!({ "pts": pts, "closed": p.closed, "owner": i }));
            }
        }
    }

    // ohne Werkzeug in der Bibliothek ("Standard", 12000 U/min): Wählrad-Stufe und Werkzeugwechsel-Zeile
    let dial_text = |d: &Value| ascii(&fill(&txt("dialText"), &[("pos", js(get(d, "pos"))), ("rpm", js(get(d, "rpm")))]));
    let no_dial = if foreign {
        Value::Null
    } else {
        router_dial(st, Some(&json!(12000)))
    };
    let no_tool = json!({
        "change": change(0),
        "dial": if no_dial.is_null() { Value::Null } else { json!(dial_text(&no_dial)) },
        "dialOut": if tr(get(&no_dial, "out")) { raw(&no_dial["out"], &mut ok) } else { Value::Null },
        "dialRpm": if no_dial.is_null() { json!(0) } else { raw(&no_dial["rpm"], &mut ok) },
    });
    let type_names = get(a, "typeNames").unwrap_or(&nul);
    let tan = |x: f64| jsmath::with_window(|| jsmath::tan(x));
    let mut tools_out = vec![];
    for &ti in &tools {
        let t = lib.t(ti);
        let ty = type_of(t);
        // der Abrundfräser verhält sich wie ein Kegel (kein schräges Eintauchen, nicht trochoidal), hat aber keinen Winkel
        let round = roundbit::RoundBit::of(t);
        let cone = CONE_TYPES.contains(&ty) || ty == roundbit::KIND;
        let dial = if foreign { Value::Null } else { router_dial(st, get(t, "rpm")) };
        let ra = if cone {
            0.0
        } else {
            match get(t, "rampAngle") {
                None | Some(Value::Null) => 0.0,
                v => jn(v),
            }
        };
        let ramp_tan = if ra > 0.0 {
            tan((js_min(45.0, ra) * std::f64::consts::PI) / 180.0)
        } else {
            0.0
        };
        let chamfer_tan = tan(((jn(get(t, "angle")) / 2.0) * std::f64::consts::PI) / 180.0);
        let pf = match get(t, "plungeFeed") {
            None | Some(Value::Null) => json!(DEFAULT_PLUNGE),
            Some(v) => raw(v, &mut ok),
        };
        let mut m = Map::new();
        // `gcName`: Name für den Kommentar, wenn die Steuerung den der Oberfläche nicht lesen kann (shipnames.rs)
        m.insert("name".into(), json!(ascii(&js(get(t, "gcName").or(get(t, "name"))))));
        m.insert("rawName".into(), json!(js(get(t, "name"))));
        m.insert(
            "dialOut".into(),
            if tr(get(&dial, "out")) {
                raw(&dial["out"], &mut ok)
            } else {
                Value::Null
            },
        );
        m.insert("dialRpm".into(), if dial.is_null() { json!(0) } else { raw(&dial["rpm"], &mut ok) });
        m.insert("spot".into(), json!(ty == "spotdrill"));
        // Schleppmesser: Abstand der Klinge, Tiefe beim Drehen – die Spindel bleibt damit aus
        if ty == KNIFE {
            let v = |k: &str, d: f64, hi: f64| get(t, k).and_then(Value::as_f64).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(d).min(hi);
            m.insert("knife".into(), json!({ "off": v("knifeOff", 1.0, 30.0), "lift": v("knifeLift", 0.3, 5.0) }));
        }
        m.insert(
            "typeText".into(),
            if NO_CONTOUR.contains(&ty) {
                json!(js(get(type_names, ty)))
            } else {
                Value::Null
            },
        );
        m.insert("threadSingle".into(), json!(tr(get(t, "threadSingle"))));
        m.insert("fluteLen".into(), n(or(get(t, "fluteLen"), 0.0), &mut ok));
        m.insert("diameter".into(), cut_diameter(t, &mut ok));
        let rd = get(t, "diameter").map(|v| raw(v, &mut ok));
        set(&mut m, "rawDiameter", rd);
        m.insert("libIndex".into(), if ti < lib.len { json!(ti) } else { json!(-1) });
        for k in ["stepZ", "feedrate", "rpm"] {
            let v = get(t, k).map(|v| raw(v, &mut ok));
            set(&mut m, k, v);
        }
        m.insert("plungeFeed".into(), pf);
        m.insert("rampTan".into(), n(ramp_tan, &mut ok));
        m.insert("dial".into(), if dial.is_null() { Value::Null } else { json!(dial_text(&dial)) });
        m.insert("change".into(), json!(change(lib.number(ti))));
        m.insert("reamer".into(), json!(ty == "reamer"));
        m.insert("noTro".into(), json!(cone || matches!(ty, "reamer" | "threadmill" | "taper" | "tslot")));
        m.insert("cone".into(), json!(cone));
        m.insert("angle".into(), if ty == roundbit::KIND { json!(0) } else { n(or(get(t, "angle"), 0.0), &mut ok) });
        if let Some(b) = round {
            m.insert("round".into(), json!({ "tip": b.tip, "r": b.cr, "h": b.h }));
        }
        if let Some(b) = tslot::Bit::of(t) {
            m.insert("slot".into(), json!({ "head": b.head, "neck": b.neck, "h": b.h, "reach": b.reach, "cuts": b.cuts }));
        }
        m.insert("tipDia".into(), or_raw(get(t, "tipDia"), 0.0, &mut ok));
        m.insert(
            "chamferTan".into(),
            json!(if chamfer_tan == 0.0 || chamfer_tan.is_nan() {
                0.0
            } else {
                chamfer_tan
            }),
        );
        if !chamfer_tan.is_nan() && !chamfer_tan.is_finite() {
            ok = false;
        }
        m.insert(
            "threadPitch".into(),
            if ty == "threadmill" {
                if tr(get(t, "threadSingle")) {
                    json!(0)
                } else {
                    or_raw(get(t, "pitch"), 1.0, &mut ok)
                }
            } else {
                Value::Null
            },
        );
        tools_out.push(Value::Object(m));
    }

    let fa = get(a, "feedAdapt").unwrap_or(&nul);
    let probe = get(a, "probe").unwrap_or(&nul);
    let is_one = |v: Option<&Value>| v.and_then(|x| x.as_f64()) == Some(1.0);
    let drift = if is_one(get(probe, "drOn")) && !foreign {
        json!({ "everyMin": get(probe, "drMin").map_or(Value::Null, |v| raw(v, &mut ok)),
            "marker": format!("M0 ({})", ascii(&txt("remeasure"))),
            "noSpot": !is_one(get(probe, "tcMode")) && !tr(get(probe, "tcPos")) })
    } else {
        Value::Null
    };
    let mut job = json!({
        "version": JOB_VERSION,
        "images": n(images, &mut ok),
        "toolTable": tr(get(a, "toolTable")),
        "noTool": no_tool,
        "tools": tools_out,
        "spindle": get(a, "spindle").cloned().unwrap_or(Value::Null),
        "texts": get(a, "texts").cloned().unwrap_or(Value::Null),
        "shapes": out,
        "pocketStrategy": get(a, "pocketStrategy").map_or(Value::Null, |v| raw(v, &mut ok)),
        "feedAdapt": if tr(get(fa, "on")) { get(fa, "minPct").map_or(Value::Null, |v| raw(v, &mut ok)) } else { Value::Null },
        "drift": drift,
        "helixTan": n(tan((3.0 * std::f64::consts::PI) / 180.0), &mut ok),
        "leadOthers": lead_others,
        "warnTexts": get(a, "warnTexts").cloned().unwrap_or(Value::Null),
        "restIgnored": rest_ignored,
    });
    if !ok {
        return Ok(json!({ "no": "a value is not a number" }));
    }
    // Reihenfolge der Werkzeuge von Hand (Nummern in lib, null = „Standard“): Nummern im Auftrag
    if let Some(list) = get(a, "toolOrder").and_then(Value::as_array).filter(|l| !l.is_empty()) {
        let order: Vec<Value> = list
            .iter()
            .filter_map(|v| match v.as_u64() {
                Some(t) => tools.iter().position(|x| *x == t as usize).map(|p| json!(p)),
                None => Some(Value::Null),
            })
            .collect();
        job["toolOrder"] = json!(order);
    }
    // Ebene für Ebene statt Teil für Teil (nur wenn eingeschaltet, sonst sieht der Auftrag aus wie immer)
    if tr(get(a, "byLevel")) {
        job["byLevel"] = json!(true);
    }
    Ok(json!({ "job": job, "toolIdx": tools }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a direction set by hand against climb/conventional milling is reported (climb: outside clockwise, inside counterclockwise)
    #[test]
    fn direction_by_hand_against_climb_milling() {
        let s = |mode: &str, mill: &str, dir: &str| json!({ "millingMode": mode, "millDir": mill, "cutDir": dir });
        assert!(overrides_mill_dir(&s("outside", "climb", "ccw")));
        assert!(!overrides_mill_dir(&s("outside", "climb", "cw")));
        assert!(!overrides_mill_dir(&s("outside", "", "ccw")));
        assert!(!overrides_mill_dir(&s("on-line", "climb", "ccw")));
        assert!(!overrides_mill_dir(&s("inside", "climb", "ccw")));
        assert!(overrides_mill_dir(&s("inside", "climb", "cw")));
    }

    fn lib() -> Value {
        json!([
            { "id": "t1", "name": "3 mm Fräser", "type": "endmill", "diameter": 3, "stepZ": 1, "feedrate": 800, "rpm": 18000, "rampAngle": 3 },
            { "id": "t2", "name": "V 60°", "type": "vbit", "diameter": 6, "angle": 60, "tipDia": 0.2, "stepZ": 0.5, "feedrate": 600, "rpm": 16000 }
        ])
    }
    fn args(shapes: Value) -> Value {
        json!({ "shapes": shapes, "lib": lib(), "libLen": 2, "active": 0, "fallbackDepth": -3, "pocketStrategy": "offset",
            "toolSettings": { "router": "none" }, "changes": ["M0 ", "M0 ", "M0 "], "spindle": "M3", "texts": {}, "warnTexts": {},
            "typeNames": { "vbit": "V-Fräser" }, "dialText": "Stufe {pos} ({rpm})", "pinText": "Stift {n}", "remeasure": "messen" })
    }

    /// milling beside an open line: half the cutter (3 mm → 1.5 mm = 3 px) to the left or right in drawing direction;
    /// without a side, on a closed shape or with a hand-set start point nothing changes
    #[test]
    fn line_side_puts_the_path_beside_the_line() {
        let one = |extra: Value| {
            let mut s = json!({ "id": "l", "type": "line", "x": 20, "y": 20, "w": 80, "h": 0, "millingMode": "on-line", "toolId": "t1" });
            s.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            run(&args(json!([s]))).unwrap()["job"]["shapes"][0].clone()
        };
        let left = one(json!({ "lineSide": "left" }));
        assert_eq!((left["type"].as_str(), left["points"].clone()), (Some("polyline"), json!([[20.0, 23.0], [100.0, 23.0]])));
        let right = one(json!({ "lineSide": "right" }));
        assert_eq!(right["points"], json!([[20.0, 17.0], [100.0, 17.0]]));
        assert_eq!(one(json!({})), one(json!({ "lineSide": "middle" })));
        assert_eq!(one(json!({}))["type"], "line");
        // a polyline with a corner stays one path at the same distance
        let mut p = json!({ "id": "p", "type": "polyline", "closed": false, "millingMode": "on-line", "toolId": "t1", "lineSide": "left",
            "points": [{ "x": 0, "y": 0 }, { "x": 40, "y": 0 }, { "x": 40, "y": 40 }] });
        let pts = run(&args(json!([p.clone()]))).unwrap()["job"]["shapes"][0]["points"].clone();
        assert_eq!(pts[0], json!([0.0, 3.0]));
        assert_eq!(pts.as_array().unwrap().last().unwrap(), &json!([37.0, 40.0]));
        // closed: no side
        p["closed"] = json!(true);
        p["millingMode"] = json!("outside");
        let closed = run(&args(json!([p]))).unwrap()["job"]["shapes"][0]["points"].clone();
        assert_eq!(closed, json!([[0, 0], [40, 0], [40, 40]]));
    }

    #[test]
    fn circle_with_a_chamfer_op_becomes_two_shapes() {
        let r = run(&args(
            json!([{ "id": "c", "type": "circle", "x": 20, "y": 20, "w": 10, "h": 10, "millingMode": "inside",
            "ops": [{ "kind": "chamfer", "toolId": "t2", "chamferW": 0.5 }] }]),
        ))
        .unwrap();
        let job = &r["job"];
        assert_eq!(job["shapes"].as_array().unwrap().len(), 2);
        assert_eq!(job["shapes"][1]["mode"], "chamfer");
        assert_eq!(job["shapes"][1]["base"], 0);
        assert_eq!(job["shapes"][1]["chamferSide"], -1.0);
        assert_eq!(job["tools"].as_array().unwrap().len(), 2);
        assert_eq!(job["tools"][1]["typeText"], "V-Fräser");
        assert_eq!(r["toolIdx"], json!([0, 1]));
    }

    /// Auftrag mit einem Fräser und einem Abrundfräser dahinter; `ops` bekommt „Kante abrunden“
    fn round_args(shape: Value, bit: Value) -> Value {
        let mut s = shape;
        s["ops"] = json!([{ "kind": "roundover", "toolId": "r" }]);
        let mut a = args(json!([s]));
        let mut b = json!({ "id": "r", "name": "R", "type": "roundover", "shankDia": 6, "stepZ": 10, "feedrate": 800, "rpm": 12000, "plunge": 300 });
        b.as_object_mut().unwrap().extend(bit.as_object().unwrap().clone());
        a["lib"].as_array_mut().unwrap().push(b);
        a["libLen"] = json!(3);
        a["changes"] = json!(["M0 ", "M0 ", "M0 ", "M0 "]);
        a["texts"] = json!({ "gc.roundover": "round {n} R{r}" });
        a
    }
    /// Teil des Abrundfräsers im G-Code
    fn round_part(a: Value) -> String {
        let g = gcode(a);
        let at = g.find("round 1 R").unwrap_or_else(|| g.find("round ").unwrap_or_else(|| panic!("no rounding:\n{g}")));
        g[at..].split("M5").next().unwrap().to_string()
    }
    /// Schnittwege des Abrundfräsers, ohne Eintauchen
    fn round_cuts(a: Value) -> Vec<([f64; 3], [f64; 3])> {
        moves(&round_part(a)).into_iter().filter(|m| !m.0 && (m.1[0] != m.2[0] || m.1[1] != m.2[1])).map(|m| (m.1, m.2)).collect()
    }

    /// Issue #37: „Kante abrunden“ – die Tiefe kommt vom Fräser, die flache Spitze läuft an der Wand entlang
    #[test]
    fn round_edge_depth_and_distance_come_from_the_bit() {
        // Quadrat 40 × 40 mm (80 px) außen, Ø 12 R3: Spitze Ø 6 → Mitte 3 mm neben der Wand, 3 mm tief
        let sq = json!({ "id": "q", "type": "polyline", "closed": true, "x": 20, "y": 20, "w": 80, "h": 80, "points": [{ "x": 20, "y": 20 }, { "x": 100, "y": 20 }, { "x": 100, "y": 100 }, { "x": 20, "y": 100 }], "millingMode": "outside", "millingDepth": -10, "toolId": "t1" });
        let r = run(&round_args(sq.clone(), json!({ "diameter": 12, "cornerR": 3, "tipDia": 0 }))).unwrap();
        let t = r["job"]["tools"].as_array().unwrap().last().unwrap().clone();
        assert_eq!((t["round"].clone(), t["cone"].clone(), t["angle"].clone()), (json!({ "tip": 3.0, "r": 3.0, "h": 3.0 }), json!(true), json!(0)));
        assert!(r["job"]["tools"][0].get("round").is_none(), "other bits stay as they were");
        let cuts = round_cuts(round_args(sq, json!({ "diameter": 12, "cornerR": 3, "tipDia": 0 })));
        assert!(!cuts.is_empty() && cuts.iter().all(|c| c.0[2] == -3.0 && c.1[2] == -3.0), "{cuts:?}");
        let (x0, x1) = cuts.iter().flat_map(|c| [c.0[0], c.1[0]]).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        assert!((x1 - x0 - 46.0).abs() < 0.03, "{x0} {x1}");
    }

    #[test]
    fn round_edge_of_a_hole_stays_inside_and_a_pointed_bit_runs_on_the_edge() {
        // Loch Ø 30 mm: die Mitte läuft auf Ø 24 (Spitze Ø 6)
        let c = json!({ "id": "c", "type": "circle", "x": 60, "y": 60, "w": 30, "h": 30, "millingMode": "inside", "millingDepth": -10, "toolId": "t1" });
        let part = |bit: Value| {
            round_part(round_args(c.clone(), bit)).lines().find(|l| l.starts_with("G2") || l.starts_with("G3")).expect("circle").to_string()
        };
        assert!(part(json!({ "diameter": 12, "cornerR": 3, "tipDia": 0 })).ends_with("J-12.000"), "{}", part(json!({ "diameter": 12, "cornerR": 3, "tipDia": 0 })));
        // spitz: genau auf der Kante
        assert!(part(json!({ "diameter": 12, "cornerR": 6, "tipDia": 0 })).ends_with("J-15.000"));
    }

    /// Höhe von der Packung eingetragen: so tief fährt der Fräser, nicht so tief wie der Radius
    #[test]
    fn round_edge_goes_as_deep_as_the_height_on_the_package() {
        let sq = json!({ "id": "q", "type": "polyline", "closed": true, "x": 20, "y": 20, "w": 80, "h": 80, "points": [{ "x": 20, "y": 20 }, { "x": 100, "y": 20 }, { "x": 100, "y": 100 }, { "x": 20, "y": 100 }], "millingMode": "outside", "millingDepth": -10, "toolId": "t1" });
        for (h, z) in [(json!(4), -4.0), (json!(0), -6.35)] {
            let cuts = round_cuts(round_args(sq.clone(), json!({ "diameter": 12.7, "cornerR": 6.35, "roundH": h, "tipDia": 0 })));
            assert!(!cuts.is_empty() && cuts.iter().all(|c| c.0[2] == z && c.1[2] == z), "{h} {cuts:?}");
        }
    }

    /// Die Prüfung beim Laden („Zur Maschine“) meldet nichts – an Quadrat, Loch, offener Linie und Bogen, flach und spitz
    #[test]
    fn round_edge_gives_clean_gcode() {
        let shapes = [
            json!({ "id": "q", "type": "polyline", "closed": true, "x": 20, "y": 20, "w": 80, "h": 80, "points": [{ "x": 20, "y": 20 }, { "x": 100, "y": 20 }, { "x": 100, "y": 100 }, { "x": 20, "y": 100 }], "millingMode": "outside", "millingDepth": -10, "toolId": "t1" }),
            json!({ "id": "c", "type": "circle", "x": 60, "y": 60, "w": 30, "h": 30, "millingMode": "inside", "millingDepth": -10, "toolId": "t1" }),
            json!({ "id": "l", "type": "line", "x": 20, "y": 20, "w": 80, "h": 30, "millingMode": "on-line", "millingDepth": -2, "toolId": "t1" }),
            json!({ "id": "a", "type": "arc", "x": 60, "y": 60, "w": 30, "h": 30, "midX": 69, "midY": 81, "millingMode": "on-line", "millingDepth": -2, "toolId": "t1" }),
        ];
        let o: crate::gcodelint::LintOptions = serde_json::from_value(json!({ "kind": "mill" })).unwrap();
        for s in shapes {
            for bit in [json!({ "diameter": 12, "cornerR": 3, "tipDia": 0 }), json!({ "diameter": 12, "cornerR": 6.6, "tipDia": 0 }), json!({ "diameter": 12.7, "cornerR": 6.35, "roundH": 4, "tipDia": 0 })] {
                for dir in ["", "climb", "conventional"] {
                    let mut a = round_args(s.clone(), bit.clone());
                    a["shapes"][0]["ops"][0]["millDir"] = json!(dir);
                    let out = generated(&run(&a).unwrap());
                    let found = crate::gcodelint::lint_gcode(&out.gcode, &o);
                    assert!(found.as_array().is_some_and(Vec::is_empty) && out.warnings.is_empty(), "{s} {bit} {dir}: {found:?} {:?}\n{}", out.warnings.iter().map(|w| &w.key).collect::<Vec<_>>(), out.gcode);
                    let m = moves(&out.gcode);
                    assert!(out.gcode.contains("round ") && m.iter().any(|m| !m.0 && m.1[2] < 0.0 && m.2[2] < 0.0), "{s}");
                }
            }
        }
    }

    /// Auftrag mit einem 3-mm-Fräser, V-Stichel und einem T-Nut-Fräser: Kopf Ø 10 × 4, Hals Ø 5, bis 12 mm tief
    fn slot_args(shapes: Value, cuts: bool) -> Value {
        let mut a = args(shapes);
        a["lib"].as_array_mut().unwrap().push(json!({ "id": "k", "name": "K", "type": "tslot", "diameter": 10, "neckDia": 5, "headH": 4, "fluteLen": 12, "neckCuts": cuts, "shankDia": 6, "stepZ": 2, "feedrate": 700, "rpm": 14000, "plungeFeed": 200, "wearOffset": 0.5 }));
        a["lib"].as_array_mut().unwrap().push(json!({ "id": "e5", "name": "E5", "type": "endmill", "diameter": 5, "stepZ": 2, "feedrate": 700, "rpm": 14000 }));
        a["libLen"] = json!(4);
        a["changes"] = json!(["M0 ", "M0 ", "M0 ", "M0 ", "M0 "]);
        a["texts"] = json!({ "gc.tslot": "slot {n} D{d}", "gc.shape": "shape {n} {mode}" });
        a
    }
    fn slot_line(depth: f64, extra: Value) -> Value {
        let mut s = json!({ "id": "s", "type": "line", "x": 40, "y": 60, "w": 80, "h": 0, "millingMode": "tslot", "millingDepth": depth, "toolId": "k" });
        s.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        s
    }
    fn slot_part(g: &str) -> String {
        g[g.find("slot 1 D").unwrap_or_else(|| panic!("no slot:\n{g}"))..].split("M5").next().unwrap().to_string()
    }

    /// The head never rises inside the material: it comes up at the hole it made, or beside the part. One pass at full depth
    #[test]
    fn tslot_goes_up_only_where_it_came_down_or_beside_the_part() {
        // 40 mm lang, Kopfradius 5: neben der Kante 5 + 2 mm davor
        for (way, first, last, len) in [("hole", 0.0, 0.0, 80.0), ("edge", -7.0, -7.0, 94.0), ("through", -7.0, 47.0, 54.0)] {
            let g = gcode(slot_args(json!([slot_line(-8.0, json!({ "slotIn": way }))]), true));
            let m = moves(&slot_part(&g));
            let x0 = 20.0;
            let down: Vec<_> = m.iter().filter(|m| m.2[2] < m.1[2] && m.2[2] < 0.0).collect();
            let up: Vec<_> = m.iter().filter(|m| m.2[2] > m.1[2] && m.1[2] < 0.0).collect();
            assert_eq!((down.len(), up.len()), (1, 1), "{way}\n{g}");
            assert!(!down[0].0 && down[0].2[2] == -8.0, "{way}: {down:?}");
            assert!((down[0].1[0] - x0 - first).abs() < 1e-6 && (up[0].1[0] - x0 - last).abs() < 1e-6, "{way}: {down:?} {up:?}");
            let cuts: Vec<_> = m.iter().filter(|m| m.1[0] != m.2[0] || m.1[1] != m.2[1]).filter(|m| m.1[2] < 0.0).collect();
            assert!(cuts.iter().all(|c| !c.0 && c.1[2] == -8.0 && c.2[2] == -8.0), "{way}: {cuts:?}");
            assert!((cuts.iter().map(|c| (c.2[0] - c.1[0]).abs()).sum::<f64>() - len).abs() < 1e-6, "{way}");
        }
    }

    /// Kreis und Bogen als Punkte, geschlossene Form endet am Loch; die Prüfung beim Laden meldet nichts
    #[test]
    fn tslot_gives_clean_gcode_on_every_shape() {
        let o: crate::gcodelint::LintOptions = serde_json::from_value(json!({ "kind": "mill" })).unwrap();
        let base = json!({ "millingMode": "tslot", "millingDepth": -8, "toolId": "k" });
        for s in [
            json!({ "id": "q", "type": "polyline", "x": 40, "y": 40, "w": 80, "h": 80, "closed": true, "points": [{ "x": 40, "y": 40 }, { "x": 120, "y": 40 }, { "x": 120, "y": 120 }, { "x": 40, "y": 120 }] }),
            json!({ "id": "p", "type": "polyline", "x": 40, "y": 40, "w": 80, "h": 80, "closed": false, "points": [{ "x": 40, "y": 40 }, { "x": 120, "y": 40 }, { "x": 120, "y": 120 }] }),
            json!({ "id": "c", "type": "circle", "x": 80, "y": 80, "w": 40, "h": 40 }),
            json!({ "id": "a", "type": "arc", "x": 80, "y": 80, "w": 40, "h": 40, "midX": 92, "midY": 108 }),
            slot_line(-8.0, json!({})),
        ] {
            let mut s = s;
            s.as_object_mut().unwrap().extend(base.as_object().unwrap().clone());
            let out = generated(&run(&slot_args(json!([s.clone()]), true)).unwrap());
            let found = crate::gcodelint::lint_gcode(&out.gcode, &o);
            assert!(found.as_array().is_some_and(Vec::is_empty) && out.warnings.is_empty(), "{s}: {found:?} {:?}\n{}", out.warnings.iter().map(|w| &w.key).collect::<Vec<_>>(), out.gcode);
            let m = moves(&slot_part(&out.gcode));
            let down = m.iter().find(|m| m.2[2] == -8.0).unwrap_or_else(|| panic!("{s}\n{}", out.gcode));
            let up = m.iter().rev().find(|m| m.1[2] == -8.0 && m.2[2] > 0.0).unwrap_or_else(|| panic!("{s}\n{}", out.gcode));
            assert!((down.1[0] - up.1[0]).hypot(down.1[1] - up.1[1]) < 1e-6, "{s}: {down:?} {up:?}");
            assert_eq!(m.iter().filter(|m| m.2[2] < m.1[2] && m.2[2] < 0.0).count(), 1, "{s}");
        }
        // Kreis Ø 40: einmal herum
        let c = json!({ "id": "c", "type": "circle", "x": 80, "y": 80, "w": 40, "h": 40, "millingMode": "tslot", "millingDepth": -8, "toolId": "k" });
        let len: f64 = moves(&slot_part(&gcode(slot_args(json!([c]), true)))).iter().filter(|m| m.1[2] == -8.0 && m.2[2] == -8.0).map(|m| (m.2[0] - m.1[0]).hypot(m.2[1] - m.1[1])).sum();
        assert!((len - std::f64::consts::PI * 40.0).abs() < 0.2, "{len}");
    }

    /// Halsnut, T-Nut, Ausschneiden – auch wenn derselbe Fräser die Halsnut macht und das Teil ausschneidet
    #[test]
    fn tslot_comes_after_the_groove_and_before_cutting_out() {
        let plate = json!({ "id": "q", "type": "polyline", "x": 0, "y": 0, "w": 200, "h": 120, "closed": true, "points": [{ "x": 0, "y": 0 }, { "x": 200, "y": 0 }, { "x": 200, "y": 120 }, { "x": 0, "y": 120 }], "millingMode": "outside", "millingDepth": -12, "toolId": "e5" });
        let line = json!({ "id": "s", "type": "line", "x": 40, "y": 60, "w": 80, "h": 0, "millingMode": "on-line", "millingDepth": -5, "toolId": "e5", "ops": [{ "kind": "tslot", "toolId": "k", "depth": -8, "slotIn": "through" }] });
        let out = generated(&run(&slot_args(json!([plate.clone(), line.clone()]), false)).unwrap());
        let at = |t: &str| out.gcode.find(t).unwrap_or_else(|| panic!("{t}\n{}", out.gcode));
        assert!(at("on-line") < at("slot ") && at("slot ") < at("outside"), "{}", out.gcode);
        // der Hals (5) schneidet nicht, seine Nut (5 breit, 5 tief) ist aber schon da: kein Hinweis
        assert!(out.warnings.is_empty(), "{:?}", out.warnings.iter().map(|w| &w.key).collect::<Vec<_>>());
        // ohne T-Nut bleibt es bei einem Werkzeug ohne Wechsel
        let mut plain = line;
        plain.as_object_mut().unwrap().remove("ops");
        assert_eq!(gcode(slot_args(json!([plate, plain]), false)).matches("M0 ").count(), 0);
    }

    #[test]
    fn tslot_says_what_does_not_work() {
        let keys = |shapes: Value, cuts: bool| {
            let out = generated(&run(&slot_args(shapes, cuts)).unwrap());
            let deep = moves(&out.gcode).iter().any(|m| m.2[2] < 0.0);
            (out.warnings.iter().map(|w| w.key.clone()).collect::<Vec<_>>(), deep)
        };
        let k = |s: &str| vec![s.to_string()];
        // Kopf 4 hoch: 4,5 tief käme er oben heraus; mehr als 12 geht der Schaft nicht hinein
        assert_eq!(keys(json!([slot_line(-4.5, json!({}))]), true), (k("gcw.slotShallow"), false));
        assert_eq!(keys(json!([slot_line(-12.5, json!({}))]), true), (k("gcw.slotDeep"), false));
        assert_eq!(keys(json!([slot_line(-5.0, json!({}))]), true), (vec![], true));
        // falscher Fräser und falsche Bearbeitung: nichts wird gefräst
        assert_eq!(keys(json!([slot_line(-8.0, json!({ "toolId": "t1" }))]), true), (k("gcw.slotTool"), false));
        for mode in ["on-line", "pocket", "outside", "inside", "drill", "face"] {
            let sq = json!({ "id": "q", "type": "polyline", "x": 40, "y": 40, "w": 80, "h": 80, "closed": true, "points": [{ "x": 40, "y": 40 }, { "x": 120, "y": 40 }, { "x": 120, "y": 120 }, { "x": 40, "y": 120 }], "millingMode": mode, "millingDepth": -8, "toolId": "k" });
            assert_eq!(keys(json!([sq]), true), (k("gcw.slotOnly"), false), "{mode}");
        }
        // glatter Hals: es fehlen Loch und Nut – gefräst wird trotzdem, vielleicht sind sie schon im Material
        assert_eq!(keys(json!([slot_line(-8.0, json!({}))]), false), (vec!["gcw.slotPlunge".into(), "gcw.slotPre".into()], true));
        // Loch Ø 10 und Nut in derselben Zeichnung: gut
        let hole = json!({ "id": "h", "type": "circle", "x": 40, "y": 60, "w": 10, "h": 10, "millingMode": "pocket", "millingDepth": -8, "toolId": "e5" });
        let groove = json!({ "id": "g", "type": "line", "x": 40, "y": 60, "w": 80, "h": 0, "millingMode": "on-line", "millingDepth": -4, "toolId": "e5" });
        assert_eq!(keys(json!([hole, groove, slot_line(-8.0, json!({}))]), false), (vec![], true));
    }

    /// der Verschleiß gilt nicht für den Kopf, und andere Fräser bekommen keine neue Angabe
    #[test]
    fn tslot_tool_and_shape_in_the_job() {
        let r = run(&slot_args(json!([slot_line(-8.0, json!({})), { "id": "l", "type": "line", "x": 0, "y": 0, "w": 9, "h": 9, "millingMode": "on-line", "millingDepth": -1, "toolId": "t1", "slotIn": "edge" }]), true)).unwrap();
        let t = r["job"]["tools"].as_array().unwrap();
        assert_eq!((t[0]["slot"].clone(), t[0]["diameter"].clone(), t[0]["noTro"].clone()), (json!({ "head": 10.0, "neck": 5.0, "h": 4.0, "reach": 12.0, "cuts": true }), json!(10), json!(true)));
        assert!(t[1].get("slot").is_none());
        let s = r["job"]["shapes"].as_array().unwrap();
        assert_eq!((s[0]["slotIn"].clone(), s[1].get("slotIn")), (json!("hole"), None));
    }

    #[test]
    fn round_edge_needs_a_round_over_bit() {
        let mut s = json!({ "id": "c", "type": "circle", "x": 60, "y": 60, "w": 30, "h": 30, "millingMode": "inside", "millingDepth": -5, "toolId": "t1" });
        s["ops"] = json!([{ "kind": "roundover", "toolId": "t2" }]);
        let out = generated(&run(&args(json!([s]))).unwrap());
        assert!(out.warnings.iter().any(|w| w.key == "gcw.roundTool"), "{:?}", out.warnings.iter().map(|w| &w.key).collect::<Vec<_>>());
        // und umgekehrt: Ausschneiden mit dem Abrundfräser warnt wie beim V-Fräser
        let mut a = round_args(json!({ "id": "q", "type": "polyline", "closed": true, "x": 20, "y": 20, "w": 80, "h": 80, "points": [{ "x": 20, "y": 20 }, { "x": 100, "y": 20 }, { "x": 100, "y": 100 }, { "x": 20, "y": 100 }], "millingMode": "outside", "millingDepth": -3, "toolId": "r" }), json!({ "diameter": 12, "cornerR": 3 }));
        a["shapes"][0].as_object_mut().unwrap().remove("ops");
        let out = generated(&run(&a).unwrap());
        assert!(out.warnings.iter().any(|w| w.key == "gcw.toolType"), "{:?}", out.warnings.iter().map(|w| &w.key).collect::<Vec<_>>());
    }

    /// G-Code eines Auftrags (leere Texte: nur die Befehle zählen)
    fn gcode(a: Value) -> String {
        generated(&run(&a).unwrap()).gcode
    }
    fn generated(r: &Value) -> crate::millgcode::Output {
        // ganze Zahlen ohne Komma, wie über JSON aus dem Fenster
        fn ints(v: &mut Value) {
            match v {
                Value::Array(l) => l.iter_mut().for_each(ints),
                Value::Object(o) => o.values_mut().for_each(ints),
                Value::Number(n) => {
                    if let Some(f) = n.as_f64().filter(|f| n.is_f64() && f.fract() == 0.0) {
                        *v = json!(f as i64);
                    }
                }
                _ => {}
            }
        }
        let mut job = r["job"].clone();
        ints(&mut job);
        let job: crate::millgcode::Job = serde_json::from_value(job).unwrap();
        crate::millgcode::generate_full(&job).unwrap()
    }
    /// Wege: (Eilgang?, von, nach) – und dabei: im Eilgang nie seitlich unter der sicheren Höhe
    fn moves(g: &str) -> Vec<(bool, [f64; 3], [f64; 3])> {
        let (mut at, mut rapid, mut out) = ([0.0, 0.0, 5.0f64], true, vec![]);
        for l in g.lines() {
            let l = l.split('(').next().unwrap();
            let mut to = at;
            for w in l.split_whitespace() {
                let v = w[1..].parse::<f64>().unwrap_or(0.0);
                match &w[..1] {
                    "G" if v <= 3.0 => rapid = v == 0.0,
                    "X" => to[0] = v,
                    "Y" => to[1] = v,
                    "Z" => to[2] = v,
                    _ => {}
                }
            }
            if to != at {
                assert!(!rapid || to[0] == at[0] && to[1] == at[1] || at[2] >= 5.0 && to[2] >= 5.0, "rapid in the material: {l}");
                out.push((rapid, at, to));
                at = to;
            }
        }
        out
    }
    /// fünf waagrechte Linien untereinander, 100 mm lang, alle 10 mm
    fn grid(extra: Value) -> Value {
        json!((0..5)
            .map(|i| {
                let mut s = json!({ "id": format!("l{i}"), "type": "line", "x": 0, "y": i * 20, "w": 200, "h": 0, "millingMode": "on-line", "millingDepth": -3 });
                for (k, v) in extra.as_object().unwrap() {
                    s[k] = v.clone();
                }
                s
            })
            .collect::<Vec<_>>())
    }
    /// Leerfahrten in mm, ohne das Parken am Ende
    fn rapid_mm(m: &[(bool, [f64; 3], [f64; 3])]) -> f64 {
        m[..m.len() - 1].iter().filter(|x| x.0).map(|x| (x.2[0] - x.1[0]).hypot(x.2[1] - x.1[1])).sum()
    }

    #[test]
    fn open_lines_back_and_forth() {
        let one_way = moves(&gcode(args(grid(json!({})))));
        let both = moves(&gcode(args(grid(json!({ "cutBoth": true })))));
        // three passes of 1 mm per line: back to the same side each time, or straight back at the next depth
        assert!(rapid_mm(&one_way) > 1000.0, "{}", rapid_mm(&one_way));
        assert!(rapid_mm(&both) < 60.0, "{}", rapid_mm(&both));
        // the same lines at the same final depth, both directions
        for (list, dirs) in [(&one_way, 1), (&both, 2)] {
            let mut seen = std::collections::BTreeSet::new();
            let mut signs = std::collections::BTreeSet::new();
            for (_, a, b) in list.iter().filter(|m| !m.0 && m.1[2] == -3.0 && m.2[2] == -3.0 && (m.2[0] - m.1[0]).abs() > 99.0) {
                seen.insert(a[1] as i64);
                signs.insert(b[0] > a[0]);
            }
            assert_eq!(seen.into_iter().collect::<Vec<_>>(), [0, 10, 20, 30, 40]);
            assert_eq!(signs.len(), dirs);
        }
        // never down more than one pass at a time
        assert!(both.iter().filter(|m| !m.0).all(|m| m.1[2] - m.2[2] <= 1.0 + 1e-9 || m.1[2] >= 0.0));
        // an even number of passes ends where the line began: the next line starts on that side
        let two = moves(&gcode(args(grid(json!({ "cutBoth": true, "millingDepth": -2 })))));
        assert!(rapid_mm(&two) < 60.0, "{}", rapid_mm(&two));
    }

    #[test]
    fn back_and_forth_for_arcs_and_polylines_only_where_it_fits() {
        let arc = |both: bool| json!([{ "id": "a", "type": "arc", "x": 0, "y": 0, "w": 100, "h": 0, "midX": 50, "midY": 50, "millingMode": "on-line", "millingDepth": -3, "cutBoth": both }]);
        let g = gcode(args(arc(true)));
        let cmds: Vec<&str> = g.lines().filter(|l| l.starts_with("G2 ") || l.starts_with("G3 ")).collect();
        assert_eq!(cmds.len(), 3);
        assert!(cmds[0][..2] != cmds[1][..2] && cmds[0] == cmds[2], "{cmds:?}");
        moves(&g);
        let poly = |extra: Value| {
            let mut s = json!({ "id": "p", "type": "polyline", "x": 0, "y": 0, "w": 100, "h": 100, "closed": false, "points": [{"x":0,"y":0},{"x":100,"y":0},{"x":100,"y":100}], "millingMode": "on-line", "millingDepth": -3 });
            for (k, v) in extra.as_object().unwrap() {
                s[k] = v.clone();
            }
            gcode(args(json!([s])))
        };
        let plain = poly(json!({}));
        assert!(rapid_mm(&moves(&poly(json!({ "cutBoth": true })))) < 1.0);
        // closed, with a side, or with a direction set by hand: exactly as without the option
        for e in [json!({ "closed": true }), json!({ "millingMode": "outside" }), json!({ "cutDir": "reverse" })] {
            let mut with = e.clone();
            with["cutBoth"] = json!(true);
            assert_eq!(poly(e), poly(with));
        }
        assert_eq!(plain, poly(json!({ "cutBoth": false })));
    }

    /// Schleppmesser: die Spindel geht in seinem Abschnitt nie an, auch nicht mit Material-Profil oder Drehzahl
    #[test]
    fn drag_knife_never_turns_the_spindle_on() {
        let shapes = json!([
            { "id": "a", "type": "polyline", "x": 0, "y": 0, "w": 80, "h": 80, "closed": true, "points": [{"x":0,"y":0},{"x":80,"y":0},{"x":80,"y":80},{"x":0,"y":80}], "toolId": "k", "millingMode": "outside", "millingDepth": -2 },
            { "id": "b", "type": "circle", "x": 200, "y": 60, "w": 40, "h": 40, "toolId": "k", "millingMode": "on-line", "millingDepth": -2, "cutData": { "toolId": "k", "toolType": "dragknife", "toolDia": 0.6, "feedrate": 500, "rpm": 9000, "stepZ": 1, "plungeFeed": 100 } },
            { "id": "c", "type": "circle", "x": 300, "y": 60, "w": 20, "h": 20, "toolId": "k", "millingMode": "pocket", "millingDepth": -2 },
            { "id": "d", "type": "arc", "x": 400, "y": 0, "w": 100, "h": 0, "midX": 450, "midY": 50, "toolId": "k", "millingMode": "on-line", "millingDepth": -1 },
            { "id": "e", "type": "circle", "x": 60, "y": 260, "w": 40, "h": 40, "toolId": "t1", "millingMode": "pocket", "millingDepth": -2, "restToolId": "k" }]);
        let with = |order: Value| {
            let mut a = args(shapes.clone());
            a["lib"].as_array_mut().unwrap().push(json!({ "id": "k", "name": "Messer", "type": "dragknife", "diameter": 0.6, "knifeOff": 2, "knifeLift": 0.3, "stepZ": 1, "feedrate": 800, "rpm": 18000, "plungeFeed": 200 }));
            a["libLen"] = json!(3);
            a["changes"] = json!(["M0 ", "M0 ", "M0 ", "M0 "]);
            a["toolOrder"] = order;
            a
        };
        for order in [json!([2, 0]), json!([0, 2])] {
            let r = run(&with(order.clone())).unwrap();
            let o = generated(&r);
            assert_eq!(o.section_tools.len(), 2);
            let g = &o.gcode;
            moves(g);
            let cut = g.find("M0 ").unwrap();
            let (knife, mill) = if order[0] == 2 { (&g[..cut], &g[cut..]) } else { (&g[cut..], &g[..cut]) };
            let on = |s: &str| s.lines().filter(|l| ["M3", "M4", "M03", "M04"].iter().any(|m| l.split('(').next().unwrap().split_whitespace().any(|w| w == *m))).count();
            assert_eq!((on(knife), on(mill)), (0, 1), "{g}");
            assert!(knife.contains("M5 "));
            // only contours: the pocket is left out and reported; no clearing of rest material
            assert!(o.warnings.iter().any(|w| w.text.contains("gcw.knifeMode")) && o.warnings.iter().any(|w| w.text.contains("gcw.knife")));
            assert!(!g.contains("gc.rest"));
            // the square: corners turned 0.3 mm deep, two passes, the axis leads by 2 mm
            let m = moves(knife);
            assert!(m.iter().any(|x| !x.0 && x.2 == [42.0, 0.0, -2.0]) && m.iter().any(|x| !x.0 && x.1[2] == -2.0 && x.2[2] == -0.3));
            assert!(m.iter().any(|x| !x.0 && x.2[2] == -1.0) && m.iter().all(|x| x.2[2] >= -2.0));
        }
    }

    #[test]
    fn own_step_down_and_stepover() {
        let rect = |extra: Value| {
            let mut s = json!({ "id": "r", "type": "polyline", "x": 0, "y": 0, "w": 80, "h": 80, "closed": true, "points": [{"x":0,"y":0},{"x":80,"y":0},{"x":80,"y":80},{"x":0,"y":80}], "millingMode": "pocket", "millingDepth": -3 });
            for (k, v) in extra.as_object().unwrap() {
                s[k] = v.clone();
            }
            gcode(args(json!([s])))
        };
        let depths = |g: &str| moves(g).iter().filter(|m| !m.0 && m.2[2] < 0.0).map(|m| (m.2[2] * 1000.0) as i64).filter(|z| z % 500 == 0).collect::<std::collections::BTreeSet<_>>();
        let mm = |g: &str| moves(g).iter().filter(|m| !m.0).map(|m| (m.2[0] - m.1[0]).hypot(m.2[1] - m.1[1])).sum::<f64>();
        let plain = rect(json!({}));
        let own = |z: f64, over: f64| json!({ "stepCut": { "d": 3, "ty": "endmill", "z": z, "over": over } });
        assert!(depths(&rect(own(0.5, 0.0))).contains(&-500) && !depths(&rect(own(3.0, 0.0))).contains(&-1000));
        // half the stepover: about twice the way; more than 70 % is cut to 70 %
        assert!(mm(&rect(own(1.0, 20.0))) > 1.6 * mm(&plain));
        assert_eq!(rect(own(1.0, 70.0)), rect(own(1.0, 95.0)));
        assert_eq!(rect(own(1.0, 40.0)), plain);
        // typed in for another tool: the tool's own values
        for c in [json!({ "d": 6, "ty": "endmill", "z": 3 }), json!({ "d": 3, "ty": "vbit", "z": 3 }), json!({ "d": 3, "ty": "endmill", "z": -1 }), json!(7)] {
            assert_eq!(rect(json!({ "stepCut": c })), plain);
        }
        // never deeper than the cutting edge is long
        let t = json!({ "type": "endmill", "diameter": 3, "fluteLen": 2 });
        assert_eq!(step_cut(&json!({ "stepCut": { "d": 3, "ty": "endmill", "z": 5 } }), Some(&t), "outside"), (Some(2.0), None));
        // depths by hand: one after the other, the last one goes on to the full depth
        let levels = |g: &str| {
            let mut v: Vec<i64> = vec![];
            for m in moves(g).iter().filter(|m| !m.0 && m.2[2] < 0.0 && m.1[2] == m.2[2]) {
                let z = (m.2[2] * 1000.0).round() as i64;
                if v.last() != Some(&z) {
                    v.push(z);
                }
            }
            v
        };
        let list = |l: Value, mode: &str| rect(json!({ "millingMode": mode, "stepCut": { "d": 3, "ty": "endmill", "list": l } }));
        for mode in ["outside", "inside", "on-line", "pocket", "face"] {
            assert_eq!(levels(&list(json!([0.3, 2]), mode)), [-300, -2300, -3000], "{mode}");
            // one value, a wrong one or another cutter: like a plain step
            assert_eq!(list(json!([1]), mode), rect(json!({ "millingMode": mode, "stepCut": { "d": 3, "ty": "endmill", "z": 1 } })), "{mode}");
            assert_eq!(list(json!([0.3, "x", 1]), mode), list(json!([1]), mode), "{mode}");
            assert_eq!(rect(json!({ "millingMode": mode, "stepCut": { "d": 6, "ty": "endmill", "list": [0.3, 2] } })), rect(json!({ "millingMode": mode })), "{mode}");
        }
        assert_eq!(step_list(&json!({ "stepCut": { "d": 3, "ty": "endmill", "list": [0.5, 5] } }), Some(&t), "pocket"), [0.5, 2.0]);
        assert_eq!(step_list(&json!({ "stepCut": { "d": 3, "ty": "endmill", "list": [0.5, 5] } }), Some(&t), "vcarve"), Vec::<f64>::new());
        // onion skin: the list ends on the skin, the last pass goes through
        let skin = rect(json!({ "millingMode": "outside", "skinH": 0.4, "skinCut": true, "stepCut": { "d": 3, "ty": "endmill", "list": [0.3, 2] } }));
        assert_eq!(levels(&skin), [-300, -2300, -2600, -3000]);
        // facing takes its stepover too
        let face = |c: Value| rect(json!({ "millingMode": "face", "millingDepth": -1, "stepCut": c }));
        assert!(mm(&face(json!({ "d": 3, "ty": "endmill", "over": 30 }))) > 1.6 * mm(&face(Value::Null)));
    }

    #[test]
    fn tool_order_by_hand_in_the_program() {
        let a = |order: Value| {
            let mut a = args(json!([
                { "id": "o", "type": "circle", "x": 60, "y": 60, "w": 40, "h": 40, "millingMode": "outside", "toolId": "t1" },
                { "id": "v", "type": "line", "x": 0, "y": 0, "w": 50, "h": 0, "millingMode": "on-line", "toolId": "t2" }]));
            a["toolOrder"] = order;
            a
        };
        let tools = |a: Value| {
            let r = run(&a).unwrap();
            generated(&r).section_tools.iter().map(|t| r["toolIdx"][t.unwrap()].as_u64().unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(tools(a(json!([]))), [1, 0]);
        assert_eq!(tools(a(json!([0, 1]))), [0, 1]);
        assert_eq!(tools(a(json!([0]))), [0, 1]);
        assert_eq!(tools(a(json!([9, 1]))), [1, 0]);
        assert_eq!(gcode(a(json!([]))), gcode(a(json!([1, 0]))));
    }

    #[test]
    fn ops_for_the_windows_are_cleaned() {
        let o = ops_of(&json!({ "ops": [{ "kind": "cbore", "depth": 5, "cboreD": -3 }, { "kind": "weld" }, null,
            { "kind": "thread", "depth": -4, "toolId": 5, "millDir": "climb", "threadPasses": 2.4, "threadLeft": 1 }] }));
        assert_eq!(
            o,
            json!([{ "kind": "cbore", "depth": 0.0, "chamferW": 1.0, "finishAllow": 0.0, "cboreD": 0.5 },
                { "kind": "thread", "depth": -4.0, "chamferW": 1.0, "finishAllow": 0.0, "millDir": "climb", "threadD": 0.0,
                  "threadLeft": false, "threadPitch": 0.0, "threadPasses": 2.0, "threadSpring": false }])
        );
        assert_eq!(ops_of(&json!({ "ops": "x" })), json!([]));
    }

    /// Stufenbohrung: runde Tasche in eigener Größe um das Loch, andere Formen bleiben, wie sie sind
    #[test]
    fn counterbore_becomes_a_round_pocket() {
        let hole = json!({ "id": "h", "type": "circle", "x": 40, "y": 60, "w": 6.6, "h": 6.6, "millingMode": "drill",
            "ops": [{ "kind": "cbore", "toolId": "e", "depth": -6.4, "cboreD": 11 }] });
        let (all, bases) = expand_ops(&[hole.clone(), json!({ "id": "p", "type": "polyline", "ops": [{ "kind": "cbore", "depth": -5 }] })]);
        assert_eq!(all[0], hole);
        assert_eq!(bases, [None, Some(0), None, Some(2)]);
        let b = &all[1];
        assert_eq!((&b["id"], &b["millingMode"], &b["w"], &b["millingDepth"], &b["toolId"], &b["cbore"]), (&json!("h#op1"), &json!("pocket"), &json!(11.0), &json!(-6.4), &json!("e"), &json!(true)));
        assert_eq!((&all[3]["millingMode"], &all[3]["cbore"]), (&json!("cbore"), &json!(true)));
        let (chamfer, _) = expand_ops(&[json!({ "type": "circle", "ops": [{ "kind": "chamfer", "depth": -1 }] })]);
        assert!(chamfer[1].get("cbore").is_none());
    }

    #[test]
    fn not_a_number_gives_no_job() {
        let r = run(&args(
            json!([{ "id": "p", "type": "polyline", "closed": true, "x": { "$nf": "NaN" }, "y": 0, "w": 1, "h": 1,
            "points": [{ "x": 0, "y": 0 }, { "x": 2, "y": 0 }, { "x": 2, "y": 2 }] }]),
        ))
        .unwrap();
        assert_eq!(r["no"], "a value is not a number");
        let r = run(&args(
            json!([{ "id": "t", "type": "circle", "x": 0, "y": 0, "w": 5, "h": 5, "millingMode": "thread",
            "millingDepth": { "$nf": "NaN" } }]),
        ))
        .unwrap();
        assert_eq!(r["no"], "thread without a length");
    }

    /// Wege: (Eilgang?, von, nach) – und dabei: im Eilgang nie unter der Oberfläche zur Seite
    fn moves_3d(g: &str) -> Vec<(bool, [f64; 3], [f64; 3])> {
        let (mut at, mut rapid, mut out) = ([0.0, 0.0, 5.0f64], true, vec![]);
        for l in g.lines() {
            let mut to = at;
            for w in l.split('(').next().unwrap().split_whitespace() {
                let v = w[1..].parse::<f64>().unwrap_or(0.0);
                match &w[..1] {
                    "G" if v <= 3.0 => rapid = v == 0.0,
                    "X" => to[0] = v,
                    "Y" => to[1] = v,
                    "Z" => to[2] = v,
                    _ => {}
                }
            }
            if to != at {
                assert!(!rapid || to[0] == at[0] && to[1] == at[1] || at[2] >= 1.0 && to[2] >= 1.0, "rapid in the material: {l}");
                out.push((rapid, at, to));
                at = to;
            }
        }
        out
    }

    /// tiefster Punkt der Fräsbahnen im Quadrat lo..hi (mm, X und Y); 0 = dort wird nichts gefräst
    fn deepest(g: &str, lo: f64, hi: f64) -> f64 {
        let (mut at, mut rapid, mut low) = ([0.0, 0.0, 5.0f64], true, 0.0f64);
        for l in g.lines() {
            let l = l.split('(').next().unwrap();
            let mut to = at;
            for w in l.split_whitespace() {
                let v = w[1..].parse::<f64>().unwrap_or(0.0);
                match &w[..1] {
                    "G" if v <= 3.0 => rapid = v == 0.0,
                    "X" => to[0] = v,
                    "Y" => to[1] = v,
                    "Z" => to[2] = v,
                    _ => {}
                }
            }
            if !rapid {
                for i in 0..=200 {
                    let p: Vec<f64> = (0..3).map(|k| at[k] + (to[k] - at[k]) * i as f64 / 200.0).collect();
                    if p[..2].iter().all(|&q| q > lo && q < hi) {
                        low = low.min(p[2]);
                    }
                }
            }
            at = to;
        }
        low
    }
    /// Quadrat lo..hi (mm) mit Werkzeug, Art und Tiefe
    fn sq(id: &str, lo: f64, hi: f64, tool: &str, mode: &str, depth: f64) -> Value {
        let (a, b) = (lo * 2.0, hi * 2.0);
        json!({ "id": id, "type": "polyline", "x": a, "y": a, "w": b - a, "h": b - a, "closed": true, "toolId": tool, "millingMode": mode, "millingDepth": depth,
            "points": [{"x":a,"y":a},{"x":b,"y":a},{"x":b,"y":b},{"x":a,"y":b}] })
    }

    /// Issue #26: V-Carve auf der Mittellinie – X, Y und Z zugleich, ohne Haken derselbe G-Code wie immer
    #[test]
    fn v_carve_along_the_centre_line() {
        let with = |mut s: Value, on: bool| {
            s["vCenter"] = json!(on);
            s
        };
        let job = |l: Value| generated(&run(&args(l)).unwrap());
        let rings = job(json!([sq("o", 0.0, 10.0, "t2", "vcarve", -20.0)]));
        assert_eq!(rings.gcode, job(json!([with(sq("o", 0.0, 10.0, "t2", "vcarve", -20.0), false)])).gcode);
        let r = job(json!([with(sq("o", 0.0, 10.0, "t2", "vcarve", -20.0), true)]));
        let m = moves_3d(&r.gcode);
        // Tiefe = Abstand zum Rand, abzüglich halber Spitze; der Stichel (6 mm) begrenzt auf 5,02 mm
        assert!((deepest(&r.gcode, -1.0, 11.0) + 2.9 / 30f64.to_radians().tan()).abs() < 0.002);
        assert!(m.iter().any(|(rapid, a, b)| !rapid && a[0] != b[0] && a[1] != b[1] && a[2] != b[2]));
        // in jeder Ecke bis zur Oberfläche (Spitze 0,2 mm: 0,1 mm vom Rand)
        for c in [[0.1, 0.1], [9.9, 0.1], [9.9, 9.9], [0.1, 9.9]] {
            assert!(m.iter().any(|(_, _, b)| (b[0] - c[0]).abs() < 0.01 && (b[1] - c[1]).abs() < 0.01 && b[2].abs() < 0.02), "corner {c:?}");
        }
        let cut = |g: &str| moves_3d(g).iter().filter(|m| !m.0).map(|(_, a, b)| (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt()).sum::<f64>();
        assert!(cut(&r.gcode) < cut(&rings.gcode) * 0.5, "{} {}", cut(&r.gcode), cut(&rings.gcode));
        // nie schneller nach unten in frisches Material als der Eintauch-Vorschub; die Prüfung findet nichts
        let o: crate::gcodelint::LintOptions = serde_json::from_value(json!({ "kind": "mill", "bedW": 100, "bedH": 100 })).unwrap();
        for g in [&r.gcode, &gcode(args(json!([with(sq("o", 0.0, 40.0, "t2", "vcarve", -1.2), true), with(sq("i", 15.0, 25.0, "t2", "vcarve", 0.0), true)])))] {
            assert_eq!(crate::gcodelint::lint_gcode(g, &o), json!([]), "{g}");
        }
    }

    /// Issue #22 mit Mittellinie: die Insel zählt auch dann, wenn nur die äußere Form den Haken hat
    #[test]
    fn centre_line_respects_islands() {
        for depth in [-3.0, 0.0] {
            let mut outer = sq("o", 0.0, 40.0, "t2", "vcarve", -3.0);
            outer["vCenter"] = json!(true);
            let mut inner = sq("i", 15.0, 25.0, "t2", "vcarve", depth);
            if depth != 0.0 {
                inner["vCenter"] = json!(true);
            }
            let g = gcode(args(json!([outer, inner])));
            assert_eq!(deepest(&g, 15.1, 24.9), 0.0, "{depth}");
            assert!((deepest(&g, 0.0, 14.0) + 3.0).abs() < 1e-6);
            assert!(g.lines().any(|l| l.starts_with("G1 X") && l.contains(" Z")));
        }
    }

    /// Issue #22: das Innere eines Buchstabens bleibt stehen, auch wenn seine Tiefe 0 oder kleiner ist
    #[test]
    fn inner_shape_of_a_v_carve_stays_as_an_island() {
        let two = |tool: &str, depth: f64| gcode(args(json!([sq("o", 0.0, 40.0, "t2", "vcarve", -3.0), sq("i", 15.0, 25.0, tool, "vcarve", depth)])));
        let same = two("t2", -3.0);
        assert!(deepest(&same, 0.0, 14.0) < -1.0);
        assert_eq!(deepest(&same, 15.1, 24.9), 0.0);
        for other in [two("t2", 0.0), two("t2", -1.0), two("t1", 0.0)] {
            assert_eq!(other, same);
        }
        // ein Buchstabe auf der Insel wird gefräst, seine eigene Insel (Tiefe 0) nicht
        let deep = gcode(args(json!([sq("o", 0.0, 60.0, "t2", "vcarve", -2.0), sq("i", 10.0, 50.0, "t2", "vcarve", 0.0), sq("a", 15.0, 45.0, "t2", "vcarve", -3.0), sq("b", 25.0, 35.0, "t2", "vcarve", 0.0)])));
        assert_eq!(deepest(&deep, 25.1, 34.9), 0.0);
        assert!(deepest(&deep, 15.0, 24.0) < -2.0 && deepest(&deep, 10.1, 14.9) == 0.0 && deepest(&deep, 0.0, 9.0) < -1.0);
        // tiefer als außen: bleibt ein eigener Schnitt, dafür ein Hinweis
        let own = generated(&run(&args(json!([sq("o", 0.0, 40.0, "t2", "vcarve", -1.0), sq("i", 15.0, 25.0, "t2", "vcarve", -3.0)]))).unwrap());
        assert!(deepest(&own.gcode, 15.1, 24.9) < -2.0 && own.warnings.iter().any(|w| w.text.contains("gcw.vNested")));
        let plain = generated(&run(&args(json!([sq("o", 0.0, 10.0, "t2", "vcarve", -1.0), sq("i", 15.0, 25.0, "t2", "vcarve", -3.0)]))).unwrap());
        assert!(!plain.warnings.iter().any(|w| w.text.contains("gcw.vNested")));
    }
    #[test]
    fn inner_shape_of_a_pocket_stays_as_an_island() {
        let two = |tool: &str, depth: f64| gcode(args(json!([sq("o", 0.0, 40.0, "t1", "pocket", -2.0), sq("i", 12.0, 28.0, tool, "pocket", depth)])));
        for g in [two("t1", -2.0), two("t1", 0.0), two("t2", -2.0)] {
            assert!(deepest(&g, 0.0, 11.0) == -2.0 && deepest(&g, 12.0, 28.0) == 0.0, "{g}");
            // kein Werkzeugwechsel nur für die Insel
            assert!(!g.contains("M0"));
        }
        // andere Tiefe = Stufe: wird wie bisher gefräst
        assert_eq!(deepest(&two("t1", -4.0), 12.0, 28.0), -4.0);
        assert_eq!(deepest(&two("t1", -1.0), 12.0, 28.0), -1.0);
        // eine Tasche auf der Insel ist wieder eine Tasche
        let g = gcode(args(json!([sq("o", 0.0, 60.0, "t1", "pocket", -2.0), sq("i", 10.0, 50.0, "t1", "pocket", -2.0), sq("a", 20.0, 40.0, "t1", "pocket", -2.0)])));
        assert!(deepest(&g, 20.0, 40.0) == -2.0 && deepest(&g, 10.0, 19.9) == 0.0);
        // steht dazwischen eine andere Form, bleibt die innere Tasche
        let g = gcode(args(json!([sq("o", 0.0, 60.0, "t1", "pocket", -2.0), sq("i", 10.0, 50.0, "t1", "on-line", -1.0), sq("a", 20.0, 40.0, "t1", "pocket", -2.0)])));
        assert_eq!(deepest(&g, 20.0, 40.0), -2.0);
    }

    #[test]
    fn unknown_mode_and_copies_are_refused() {
        assert_eq!(
            run(&args(json!([{ "type": "circle", "millingMode": "laser" }]))).unwrap()["no"],
            "mode laser"
        );
        assert_eq!(
            run(&args(json!([{ "type": "rect", "millingMode": "outside" }]))).unwrap()["no"],
            "shape rect"
        );
        assert_eq!(
            run(&args(json!([{ "type": "circle", "opOf": {} }]))).unwrap()["no"],
            "shapes that are already copies"
        );
    }
}
