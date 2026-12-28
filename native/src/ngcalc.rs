//! KNOTENGRAPH im Probestück – der lebende Graph ohne Oberfläche, wie src/nodes/graph.ts, nodeDefs.ts, nodeRust.ts,
//! nodeUtil.ts und graphStore.ts der App. Was es an Knoten gibt, die Regeln der Leitungen und jeden einzelnen Knoten
//! rechnen dieselben Rust-Teile wie in der App (core/src/nodedefs.rs, noderules.rs, core/src/nodegraph.rs);
//! hier stehen nur die Teile, die in der App das Fenster macht: Reihenfolge abarbeiten, Ergebnisse merken, Kopien legen,
//! Text in Umriss-Schriften, Verschachteln, Rückgängig und das Speichern. Nichts geht an die Maschine.
use crate::shapes::{group_bounds, rotate_shape, translate_shape};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const KEY: &str = "cnc_craft_nodegraph";
pub const TPL_KEY: &str = "cnc_craft_nodegraph_tpl";
pub const GRAPH_FILE_FORMAT: &str = "cnc-craft-nodegraph";
/// Reihenfolge der Gruppen in der Knoten-Liste (NODE_CATS)
pub const CATS: [&str; 6] = ["source", "gen", "shape", "image", "number", "output"];
/// längster Text in einer Text-Einstellung (MAX_TEXT in ngw.rs)
pub const MAX_TEXT: usize = 400;

// ------------------------------------------------------------------ Knoten-Tabelle (registerAllNodes)

#[derive(Clone, Debug, Deserialize)]
pub struct PortDef {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Opt {
    pub value: String,
    pub key: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ParamDef {
    pub key: String,
    pub kind: String,
    #[serde(default)]
    pub def: Value,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    #[serde(default)]
    pub options: Vec<Opt>,
    #[serde(default)]
    pub more: String,
    #[serde(default)]
    pub port: bool,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NodeDef {
    #[serde(rename = "type")]
    pub kind: String,
    pub cat: String,
    pub inputs: Vec<PortDef>,
    pub outputs: Vec<PortDef>,
    pub params: Vec<ParamDef>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RecipeInfo {
    pub id: String,
}

#[derive(Deserialize)]
struct Table {
    defs: Vec<NodeDef>,
    recipes: Vec<RecipeInfo>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| serde_json::from_value(crate::nodedefs::run(&json!({}))).unwrap_or(Table { defs: vec![], recipes: vec![] }))
}
pub fn defs() -> &'static [NodeDef] {
    &table().defs
}
pub fn def(kind: &str) -> Option<&'static NodeDef> {
    defs().iter().find(|d| d.kind == kind)
}
/// mitgelieferte Vorlagen (ohne den Startpunkt)
pub fn recipes() -> &'static [RecipeInfo] {
    &table().recipes
}

impl NodeDef {
    /// alle Eingänge: feste + Zahlen-Eingänge der Einstellungen
    pub fn all_inputs(&self) -> Vec<(String, String)> {
        self.inputs.iter().map(|p| (p.name.clone(), p.kind.clone())).chain(self.params.iter().filter(|p| p.port).map(|p| (p.key.clone(), "number".to_string()))).collect()
    }
}

// ------------------------------------------------------------------ der Graph

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GNode {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub params: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GLink {
    pub from: String,
    pub out: String,
    pub to: String,
    pub inp: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Graph {
    pub nodes: Vec<GNode>,
    pub links: Vec<GLink>,
}

impl Graph {
    pub fn node(&self, id: &str) -> Option<&GNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn node_mut(&mut self, id: &str) -> Option<&mut GNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }
    /// der Graph ohne Einstellungen (leanGraph)
    fn lean(&self) -> Value {
        json!({ "nodes": self.nodes.iter().map(|n| json!({ "id": n.id, "type": n.kind })).collect::<Vec<_>>(), "links": self.links })
    }
}

/// newNodeId: "n" + 7 Zeichen
pub fn new_node_id(seed: &mut u64) -> String {
    format!("n{}", &crate::edit::new_id(seed)[..7])
}

fn ask(op: &str, mut args: Value) -> Result<Value, String> {
    args["op"] = json!(op);
    crate::noderules::run(&args)
}

/// Regel, die Leitungen ändert: bei ok gelten die neuen
fn wire(g: &mut Graph, op: &str, mut args: Value) -> (bool, Option<String>) {
    args["g"] = g.lean();
    let Ok(r) = ask(op, args) else { return (false, None) };
    let ok = r["ok"] == true;
    if ok {
        if let Ok(l) = serde_json::from_value(r["links"].clone()) {
            g.links = l;
        }
    }
    (ok, r["moved"].as_str().map(String::from))
}

/// Leitung setzen (ersetzt eine alte am selben Eingang). false = Typ passt nicht oder Kreis
pub fn connect(g: &mut Graph, from: &str, out: &str, to: &str, inp: &str) -> bool {
    wire(g, "connect", json!({ "from": from, "out": out, "to": to, "inp": inp })).0
}
/// erster freier passender Eingang von `to`
pub fn fitting_input(g: &Graph, from: &str, out: &str, to: &str) -> Option<String> {
    ask("fitting", json!({ "g": g.lean(), "from": from, "out": out, "to": to })).ok().and_then(|v| v["inp"].as_str().map(String::from))
}
/// neuen Knoten (schon in g.nodes) hinter einen vorhandenen hängen; None = passt nicht, sonst Some(moved)
pub fn attach_after(g: &mut Graph, after: &str, id: &str, kind: &str) -> Option<Option<String>> {
    let (ok, moved) = wire(g, "after", json!({ "id": after, "node": { "id": id, "type": kind } }));
    ok.then_some(moved)
}
/// neuen Knoten vor einen vorhandenen hängen
pub fn attach_before(g: &mut Graph, before: &str, id: &str, kind: &str) -> bool {
    wire(g, "before", json!({ "id": before, "node": { "id": id, "type": kind } })).0
}
/// Eingänge, an denen noch eine Leitung fehlt
pub fn missing_inputs(g: &Graph, n: &GNode) -> Vec<String> {
    ask("missing", json!({ "g": g.lean(), "node": { "id": n.id, "type": n.kind } }))
        .ok()
        .and_then(|v| v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()))
        .unwrap_or_default()
}
/// mitgelieferte Vorlage als neuer Graph; "start" = Quelle → Ausgabe
pub fn recipe_graph(id: &str, seed: &mut u64) -> Graph {
    let ids: Vec<String> = (0..12).map(|_| new_node_id(seed)).collect();
    ask("recipe", json!({ "id": id, "ids": ids })).ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

/// neuer Knoten mit Standard-Einstellungen (createNode)
pub fn create_node(kind: &str, x: f64, y: f64, seed: &mut u64) -> Option<GNode> {
    let d = def(kind)?;
    let params = d.params.iter().filter(|p| p.kind != "button").map(|p| (p.key.clone(), p.def.clone())).collect();
    Some(GNode { id: new_node_id(seed), kind: kind.into(), x, y, params })
}
pub fn remove_node(g: &mut Graph, id: &str) {
    g.nodes.retain(|n| n.id != id);
    g.links.retain(|l| l.from != id && l.to != id);
}

/// Gespeicherten Graphen prüfen (sanitizeGraph): unbekannte Knoten und kaputte Leitungen fallen weg; übernommene Formen
/// (kind "data") gehen nicht durch die Prüfung, sie kommen danach aus der Datei zurück
pub fn sanitize(x: &Value) -> Graph {
    let list: Vec<Value> = x.get("nodes").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let data = |kind: &str| -> Vec<String> { def(kind).map(|d| d.params.iter().filter(|p| p.kind == "data").map(|p| p.key.clone()).collect()).unwrap_or_default() };
    let nodes: Vec<Value> = list
        .iter()
        .enumerate()
        .map(|(from, n)| {
            let kind = n.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let big: Vec<String> = data(kind).into_iter().filter(|k| n["params"].get(k).is_some_and(|v| v.is_object() || v.is_array())).collect();
            if big.is_empty() {
                n.clone()
            } else {
                let mut c = n.clone();
                for k in big {
                    c["params"][&k] = json!({ "from": from });
                }
                c
            }
        })
        .collect();
    let links = x.get("links").cloned().unwrap_or(Value::Null);
    let mut g: Graph = ask("sanitize", json!({ "x": { "nodes": nodes, "links": links } })).ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    for n in &mut g.nodes {
        for k in data(&n.kind) {
            if let Some(from) = n.params.get(&k).and_then(|v| v.get("from")).and_then(|v| v.as_u64()) {
                let v = list.get(from as usize).and_then(|o| o["params"].get(&k)).cloned().unwrap_or(Value::Null);
                n.params.insert(k, v);
            }
        }
    }
    g
}

// ------------------------------------------------------------------ Rückgängig (GraphHistory)

pub struct History {
    undo: Vec<Graph>,
    redo: Vec<Graph>,
    last_tag: String,
    last_at: f64,
    max: usize,
}

impl Default for History {
    fn default() -> Self {
        History { undo: vec![], redo: vec![], last_tag: String::new(), last_at: 0.0, max: 60 }
    }
}

impl History {
    /// VOR einer Änderung; gleicher tag kurz hintereinander (1,2 s) zählt nur einmal
    pub fn mark(&mut self, g: &Graph, tag: &str, now_ms: f64) {
        if !tag.is_empty() && tag == self.last_tag && now_ms - self.last_at < 1200.0 {
            self.last_at = now_ms;
            return;
        }
        self.last_tag = tag.into();
        self.last_at = now_ms;
        self.undo.push(g.clone());
        if self.undo.len() > self.max {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self, g: &mut Graph) -> bool {
        let Some(s) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(g, s));
        self.last_tag.clear();
        true
    }
    pub fn redo(&mut self, g: &mut Graph) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(g, s));
        self.last_tag.clear();
        true
    }
}

// ------------------------------------------------------------------ Rechnen (evaluate)

#[derive(Clone, Debug, PartialEq)]
pub struct NodeResult {
    pub key: String,
    pub out: Map<String, Value>,
    /// Hinweis am Knoten: Schlüssel + Werte
    pub warn: Option<(String, Value)>,
    pub error: Option<String>,
    pub ms: f64,
}

/// Was die Fenster-Knoten vom Programm wissen müssen
pub struct EvalEnv<'a> {
    /// Kennungen der Laser-Ebenen
    pub layers: Vec<String>,
    /// Formen des aktiven Bettes (Quelle „live“)
    pub bed: &'a [Value],
    /// Verschachteln: Bett, Platte, Abstand je Form
    pub nest: &'a crate::nestwin::Env<'a>,
    /// auf die Liste der Systemschriften warten (Tests, „Aufs Bett“); sonst rechnet der Text-Knoten, sobald sie da ist
    pub wait: bool,
}

/// Kurzer Schlüssel aus einem langen Text (FNV-1a, zwei Varianten wie hash in graph.ts)
pub fn hash(s: &str) -> String {
    let (mut a, mut b): (u32, u32) = (0x811c9dc5, 0x01000193 ^ s.encode_utf16().count() as u32);
    for c in s.encode_utf16() {
        a = (a ^ c as u32).wrapping_mul(0x01000193);
        b = (b ^ c as u32).wrapping_mul(0x5bd1e995);
    }
    format!("{}{}", radix36(a), radix36(b))
}
fn radix36(mut v: u32) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if v == 0 {
        return "0".into();
    }
    let mut out = vec![];
    while v > 0 {
        out.push(D[(v % 36) as usize]);
        v /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

#[derive(Deserialize)]
struct StepIn {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    from: Option<String>,
    out: Option<String>,
}
#[derive(Deserialize)]
struct Step {
    node: usize,
    inputs: Vec<StepIn>,
    ports: Vec<String>,
}

/// Leerer Wert je Typ (offener Eingang); Zahl: kein Wert
fn empty(kind: &str) -> Option<Value> {
    match kind {
        "shapes" => Some(json!([])),
        "image" => Some(Value::Null),
        _ => None,
    }
}

fn truthy(v: Option<&Value>) -> bool {
    crate::shapes::truthy(v)
}
fn finite(v: Option<&Value>) -> Option<f64> {
    v.and_then(|x| x.as_f64()).filter(|x| x.is_finite())
}

/// Quelle „live“: aktuelle Formen auf dem Bett mit den IDs der Kopie (fehlende: die Kopie)
pub fn live_shapes(p: &Map<String, Value>, bed: &[Value]) -> Vec<Value> {
    let saved = p.get("shapes").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    saved.into_iter().map(|s| bed.iter().find(|b| b.get("id").is_some() && b.get("id") == s.get("id")).cloned().unwrap_or(s)).collect()
}

/// Kopien mit neuen IDs; Gruppen bleiben zusammen, bekommen aber eigene Kennungen (fresh in nodeUtil.ts)
pub fn fresh(list: &[Value], seed: &mut u64) -> Vec<Value> {
    let mut gmap: Vec<(Value, String)> = vec![];
    list.iter()
        .map(|s| {
            let mut c = s.clone();
            if let Some(o) = c.as_object_mut() {
                o.insert("id".into(), json!(crate::edit::new_id(seed)));
                o.remove("gen");
                o.remove("link");
                o.remove("linkFrame");
                if let Some(g) = o.get("groupId").filter(|g| truthy(Some(g))).cloned() {
                    let id = match gmap.iter().find(|(k, _)| *k == g) {
                        Some((_, id)) => id.clone(),
                        None => {
                            let id = format!("grp-{}", crate::edit::new_id(seed));
                            gmap.push((g, id.clone()));
                            id
                        }
                    };
                    o.insert("groupId".into(), json!(id));
                }
            }
            c
        })
        .collect()
}

/// Linke untere Ecke auf den Nullpunkt schieben (toOrigin)
pub fn to_origin(mut list: Vec<Value>) -> Vec<Value> {
    if let Some(b) = group_bounds(&list) {
        for s in &mut list {
            translate_shape(s, -b.min_x, -b.min_y);
        }
    }
    list
}

/// Bilddaten herausnehmen (lang) und danach wieder einsetzen (pictures in nodeRust.ts)
#[derive(Default)]
struct Pictures {
    src: Vec<Value>,
}
impl Pictures {
    fn lean_one(&mut self, v: &Value) -> Value {
        match v {
            Value::Array(a) => Value::Array(a.iter().map(|x| self.lean_one(x)).collect()),
            Value::Object(o) if o.get("type").and_then(|t| t.as_str()) == Some("image") && truthy(o.get("img").and_then(|i| i.get("src"))) => {
                let mut c = v.clone();
                self.src.push(c["img"]["src"].take());
                c["img"]["src"] = json!(format!("img:{}", self.src.len() - 1));
                c
            }
            _ => v.clone(),
        }
    }
    fn lean(&mut self, o: &Map<String, Value>) -> Map<String, Value> {
        o.iter().map(|(k, v)| (k.clone(), self.lean_one(v))).collect()
    }
    fn restore(&self, v: &mut Value) {
        let one = |s: &mut Value| {
            if s.get("type").and_then(|t| t.as_str()) == Some("image") {
                if let Some(n) = s["img"]["src"].as_str().and_then(|t| t.strip_prefix("img:")).and_then(|t| t.parse::<usize>().ok()) {
                    s["img"]["src"] = self.src.get(n).cloned().unwrap_or(json!(""));
                }
            }
        };
        match v {
            Value::Array(a) => a.iter_mut().for_each(one),
            v => one(v),
        }
    }
}

type Out = Result<(Map<String, Value>, Option<(String, Value)>), String>;

/// Kopien-Knoten: wohin jede Kopie kommt (copied in nodeRust.ts)
fn copied(c: &Value, inp: &Map<String, Value>, seed: &mut u64) -> Vec<Value> {
    let list = |k: &str| inp.get(k).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut out = if c["path"] == true { fresh(&list("path"), seed) } else { vec![] };
    for st in c["steps"].as_array().into_iter().flatten() {
        for mut s in fresh(&list("shapes"), seed) {
            if let Some(by) = st["by"].as_array() {
                translate_shape(&mut s, by[0].as_f64().unwrap_or(0.0), by[1].as_f64().unwrap_or(0.0));
            }
            if let Some(t) = st["turn"].as_array() {
                let f = |i: usize| t.get(i).and_then(|v| v.as_f64()).unwrap_or(0.0);
                rotate_shape(&mut s, f(0), f(1), f(2));
            }
            out.push(s);
        }
    }
    out
}

/// Einen Knoten in Rust rechnen (runInRust)
fn run_in_rust(d: &NodeDef, node_id: &str, inp: &Map<String, Value>, p: &Map<String, Value>, layers: &[String], seed: &mut u64) -> Out {
    let mut pic = Pictures::default();
    let mut params = pic.lean(p);
    // Formen-Bibliothek: die Pfad-Daten der gewählten Vorlage (wie node_graph_node in src-wasm/lib.rs)
    if d.kind == "libShape" {
        let sd = crate::shapelib::shapes().into_iter().find(|s| params.get("shape").and_then(|v| v.as_str()) == Some(s.id)).map(|s| s.d);
        params.insert("libD".into(), json!(sd));
    }
    let shapes_in: Vec<&str> = d.inputs.iter().filter(|q| q.kind == "shapes").map(|q| q.name.as_str()).collect();
    let a = json!({ "kind": d.kind, "nodeId": node_id, "inputs": pic.lean(inp), "shapesIn": shapes_in, "params": params, "layers": layers });
    let r = if matches!(d.kind.as_str(), "rect" | "polygon" | "star" | "frame" | "transform") {
        crate::jsmath::with_window(|| crate::nodegraph::node(&a))
    } else {
        crate::nodegraph::node(&a)
    }?;
    let mut out: Map<String, Value> = match (r.get("copies"), r.get("out")) {
        (Some(c), _) => Map::from_iter([("shapes".to_string(), json!(copied(c, inp, seed)))]),
        (None, Some(Value::Object(o))) => o.clone(),
        _ => return Err(r["error"].as_str().unwrap_or("Rust gave no answer").to_string()),
    };
    let warn = r.get("warn").filter(|w| !w.is_null()).map(|w| (w["key"].as_str().unwrap_or("").to_string(), w["vars"].clone()));
    let mut res = Map::new();
    for o in &d.outputs {
        let mut v = out.remove(&o.name).unwrap_or(Value::Null);
        pic.restore(&mut v);
        if o.kind == "number" {
            // Number(v): Text aus Rust ("Infinity", "NaN") ist keine endliche Zahl → kein Wert (JSON null wie in der App)
            v = match &v {
                Value::Number(_) => v.clone(),
                Value::String(s) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()).map(|x| json!(x)).unwrap_or(Value::Null),
                Value::Bool(b) => json!(if *b { 1 } else { 0 }),
                Value::Null if !v.is_null() => json!(0),
                _ => Value::Null,
            };
        }
        res.insert(o.name.clone(), v);
    }
    Ok((res, warn))
}

/// Text in Umriss-Schriften (das Fenster in der App); Einzellinie rechnet Rust
fn run_text(d: &NodeDef, node_id: &str, inp: &Map<String, Value>, p: &Map<String, Value>, layers: &[String], wait: bool, seed: &mut u64) -> Result<Out, ()> {
    let text = match p.get("text") {
        Some(Value::String(s)) => s.clone(),
        None | Some(Value::Null) => String::new(),
        Some(v) => crate::jobtext::js_string(v),
    };
    if text.trim().is_empty() {
        return Ok(Ok((Map::from_iter([("shapes".to_string(), json!([]))]), Some(("ng.w.noText".into(), Value::Null)))));
    }
    let font = p.get("font").and_then(|v| v.as_str()).unwrap_or("");
    if font == crate::textshape::SINGLE_LINE_FONT && !text.chars().any(crate::fontlib::is_cjk) {
        return Ok(run_in_rust(d, node_id, inp, p, layers, seed));
    }
    // mitgelieferte, eigene und Systemschriften (fontlib::resolve_text); unbekannt = Ersatzschrift mit Hinweis. Chinesische
    // Zeichen gibt es nicht als Einzellinie, die kommen hier als Umriss
    let font = if font.trim().is_empty() { crate::textshape::FALLBACK_FONT.to_string() } else { font.to_string() };
    let num = |k: &str, def: f64| finite(p.get(k)).or_else(|| p.get(k).and_then(|v| v.as_str()).and_then(|s| s.trim().parse::<f64>().ok())).unwrap_or(def);
    let params = crate::textshape::TextParams { text, font, height_mm: num("size", 20.0).max(0.5), bold: truthy(p.get("bold")), letter_spacing: num("spacing", 0.0), ..Default::default() };
    match crate::fontlib::trace(&params, wait) {
        Ok((t, missing)) => {
            let shapes = to_origin(crate::textshape::text_shapes(&params, &t, 0.0, 0.0, None, seed));
            Ok(Ok((Map::from_iter([("shapes".to_string(), json!(shapes))]), missing.then(|| ("text.fontMissingShort".to_string(), Value::Null)))))
        }
        Err(crate::fontlib::Fail::Pending) => Err(()),
        Err(e) => Ok(Err(format!("{e:?}"))),
    }
}

/// Verschachteln (das Fenster in der App: nestShapes mit ignoreBed)
fn run_nest(inp: &Map<String, Value>, p: &Map<String, Value>, env: &crate::nestwin::Env, seed: &mut u64) -> Out {
    let mut list = fresh(inp.get("shapes").and_then(|v| v.as_array()).map(|a| a.as_slice()).unwrap_or(&[]), seed);
    if list.is_empty() {
        return Ok((Map::from_iter([("shapes".to_string(), json!([]))]), None));
    }
    let num = |k: &str| finite(p.get(k)).or_else(|| p.get(k).and_then(|v| v.as_str()).and_then(|s| s.trim().parse::<f64>().ok())).unwrap_or(0.0);
    let o = crate::nestwin::Opts {
        gap: num("gap").max(0.0),
        margin: num("margin").max(0.0),
        rotate: p.get("rotate").map(crate::jobtext::js_string).unwrap_or_default(),
        holes: truthy(p.get("holes")),
        anchor: "bl".into(),
        dir: "right".into(),
        ..Default::default()
    };
    let only: Vec<usize> = (0..list.len()).collect();
    let gap = o.gap;
    let r = crate::nestwin::nest_shapes(&mut list, &only, &o, gap, None, true, env);
    let warn = (r.failed > 0).then(|| ("ng.w.nestFailed".to_string(), json!({ "n": r.failed })));
    Ok((Map::from_iter([("shapes".to_string(), json!(list))]), warn))
}

/// Den ganzen Graphen rechnen (evaluate in graph.ts). cache wird weitergegeben (Knoten-ID → Ergebnis); ein Fehler
/// in einem Knoten hält den Rest nicht auf. Ergebnis: (Ergebnisse, wartet noch auf eine Schrift)
pub fn evaluate(g: &Graph, cache: &mut HashMap<String, NodeResult>, env: &EvalEnv, seed: &mut u64) -> (HashMap<String, NodeResult>, bool) {
    let mut res: HashMap<String, NodeResult> = HashMap::new();
    let mut pending = false;
    let plan: Vec<Step> = ask("plan", json!({ "g": g.lean() })).ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    for step in plan {
        let Some(n) = g.nodes.get(step.node) else { continue };
        let Some(d) = def(&n.kind) else { continue };
        let mut inp = Map::new();
        let mut keys: Vec<String> = vec![];
        for p in &step.inputs {
            let src = p.from.as_ref().and_then(|f| res.get(f));
            let v = match src {
                Some(s) if s.error.is_none() => s.out.get(p.out.as_deref().unwrap_or("")).filter(|v| !v.is_null()).cloned().or_else(|| empty(&p.kind)),
                _ => empty(&p.kind),
            };
            if let Some(v) = v {
                inp.insert(p.name.clone(), v);
            }
            keys.push(match src {
                Some(s) => format!("{}.{}:{}", p.from.as_deref().unwrap_or(""), p.out.as_deref().unwrap_or(""), s.key),
                None => "-".into(),
            });
        }
        // Zahlen-Eingänge ersetzen die Einstellung
        let mut params = n.params.clone();
        for k in &step.ports {
            if let Some(x) = finite(inp.get(k)) {
                params.insert(k.clone(), json!(x));
            }
        }
        let live = n.kind == "source" && truthy(params.get("live"));
        let source_key = if live { json!(live_shapes(&params, env.bed)).to_string() } else { String::new() };
        let key = hash(&json!([n.kind, params, keys, source_key]).to_string());
        if let Some(old) = cache.get(&n.id).filter(|o| o.key == key) {
            res.insert(n.id.clone(), old.clone());
            continue;
        }
        let t0 = std::time::Instant::now();
        let r: Out = match n.kind.as_str() {
            "output" => Ok((Map::from_iter([("shapes".to_string(), inp.get("shapes").cloned().unwrap_or(Value::Null)), ("image".to_string(), inp.get("image").cloned().unwrap_or(Value::Null))]), None)),
            "nest" => run_nest(&inp, &params, env.nest, seed),
            "text" => match run_text(d, &n.id, &inp, &params, &env.layers, env.wait, seed) {
                Ok(r) => r,
                Err(()) => {
                    pending = true;
                    continue;
                }
            },
            "source" if live => {
                let mut p2 = params.clone();
                p2.insert("shapes".into(), json!(live_shapes(&params, env.bed)));
                run_in_rust(d, &n.id, &inp, &p2, &env.layers, seed)
            }
            _ => run_in_rust(d, &n.id, &inp, &params, &env.layers, seed),
        };
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        res.insert(
            n.id.clone(),
            match r {
                Ok((out, warn)) => NodeResult { key, out, warn, error: None, ms },
                Err(e) => NodeResult { key, out: Map::new(), warn: None, error: Some(e), ms },
            },
        );
    }
    cache.clear();
    cache.extend(res.iter().map(|(k, v)| (k.clone(), v.clone())));
    (res, pending)
}

/// „Aufs Bett“: Formen je Ausgabe-Knoten (placeOutputs) – (Knoten, Formen, Bett-Nummer je Form)
pub fn place_outputs(g: &Graph, res: &HashMap<String, NodeResult>, seed: &mut u64) -> Vec<(String, Vec<Value>, Vec<i64>)> {
    let mut placed = vec![];
    for o in g.nodes.iter().filter(|n| n.kind == "output") {
        let Some(r) = res.get(&o.id).filter(|r| r.error.is_none()) else { continue };
        let mut pic = Pictures::default();
        let n = 1 + r.out.get("shapes").and_then(|v| v.as_array()).map_or(0, |a| a.len());
        let ids: Vec<String> = (0..2 * n).map(|_| crate::edit::new_id(seed)).collect();
        let Ok(p) = crate::nodegraph::put(&json!({ "out": pic.lean(&r.out), "nodeId": o.id, "ids": ids })) else { continue };
        if let (Some(sh), Some(beds)) = (p["shapes"].as_array(), p["beds"].as_array()) {
            let mut sh = Value::Array(sh.clone());
            pic.restore(&mut sh);
            placed.push((o.id.clone(), sh.as_array().cloned().unwrap_or_default(), beds.iter().map(|b| b.as_i64().unwrap_or(0)).collect()));
        }
    }
    placed
}

// ------------------------------------------------------------------ Speichern (graphStore.ts)

/// Ist das nur der leere Startpunkt?
pub fn is_default(g: &Graph) -> bool {
    g.nodes.len() <= 2 && g.nodes.iter().all(|n| (n.kind == "source" && n.params.get("shapes").and_then(|v| v.as_array()).is_none_or(|a| a.is_empty())) || n.kind == "output")
}

/// Kopie ohne übernommene Formen (für Vorlagen)
pub fn recipe_of(g: &Graph) -> Graph {
    let mut c = g.clone();
    for n in c.nodes.iter_mut().filter(|n| n.kind == "source") {
        n.params.insert("shapes".into(), json!([]));
    }
    c
}

/// eigene Vorlagen: (Name, Graph)
pub fn own_recipes(raw: Option<&str>) -> Vec<(String, Graph)> {
    let Some(list) = raw.and_then(|r| serde_json::from_str::<Value>(r).ok()).and_then(|v| v.as_array().cloned()) else { return vec![] };
    list.iter().filter_map(|r| Some((cut(r.get("name")?.as_str()?, 80), sanitize(&r["graph"])))).collect()
}

/// gleicher Name ersetzt die alte Vorlage; sortiert wie localeCompare (ohne Groß/klein)
pub fn save_recipe(list: &mut Vec<(String, Graph)>, name: &str, g: &Graph) {
    let name = cut(name, 80);
    list.retain(|r| r.0 != name);
    list.push((name, recipe_of(g)));
    list.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then(a.0.cmp(&b.0)));
}
pub fn recipes_text(list: &[(String, Graph)]) -> String {
    json!(list.iter().map(|(n, g)| json!({ "name": n, "graph": g })).collect::<Vec<_>>()).to_string()
}

/// Vorlagen-Datei (*.cncgraph)
pub fn recipe_file_text(name: &str, g: &Graph) -> String {
    serde_json::to_string_pretty(&json!({ "format": GRAPH_FILE_FORMAT, "version": 1, "name": cut(name, 80), "graph": recipe_of(g) })).unwrap_or_default()
}
pub fn parse_recipe_file(text: &str) -> Option<(String, Graph)> {
    let d: Value = serde_json::from_str(text).ok()?;
    if d.get("format").and_then(|v| v.as_str()) != Some(GRAPH_FILE_FORMAT) || !truthy(d.get("graph")) {
        return None;
    }
    let g = sanitize(&d["graph"]);
    if g.nodes.is_empty() {
        return None;
    }
    Some((d.get("name").and_then(|v| v.as_str()).map(|s| cut(s, 80)).unwrap_or_default(), g))
}

/// Text auf n UTF-16-Zeichen kürzen (slice(0, n))
pub fn cut(s: &str, n: usize) -> String {
    let mut left = n;
    s.chars()
        .take_while(|c| {
            let ok = c.len_utf16() <= left;
            left = if ok { left - c.len_utf16() } else { 0 };
            ok
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_eval(g: &Graph) -> HashMap<String, NodeResult> {
        let clear = |_: &[&Value]| 0.0;
        let nest = crate::nestwin::Env { bed: [400.0, 300.0], plate: None, clearance: &clear };
        let env = EvalEnv { layers: vec![], bed: &[], nest: &nest, wait: true };
        let mut seed = 7;
        evaluate(g, &mut HashMap::new(), &env, &mut seed).0
    }

    #[test]
    fn table_rules_and_history() {
        assert!(defs().len() > 30 && def("rect").is_some() && recipes().iter().any(|r| r.id == "coasters"));
        let mut seed = 3;
        let mut g = recipe_graph("start", &mut seed);
        assert_eq!(g.nodes.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(), ["source", "output"]);
        assert!(is_default(&g));
        let r = create_node("rect", 0.0, 0.0, &mut seed).unwrap();
        assert_eq!(r.params.get("w"), Some(&json!(def("rect").unwrap().params[0].def)));
        let mut h = History::default();
        h.mark(&g, "", 0.0);
        g.nodes.push(r.clone());
        let out = g.nodes[1].id.clone();
        assert!(connect(&mut g, &r.id, "shapes", &out, "shapes"));
        assert!(!connect(&mut g.clone(), &out, "shapes", &r.id, "shapes"));
        h.mark(&g, "p:x", 100.0);
        h.mark(&g, "p:x", 500.0);
        assert!(h.undo(&mut g) && h.undo(&mut g));
        assert_eq!(g.nodes.len(), 2);
        assert!(!h.can_undo() && h.redo(&mut g));
        assert_eq!((hash("").as_str(), hash("Grüße ✓").as_str()), ("ztntfp9zloz", "1023qwx1spe5pk"));
        let s = sanitize(&json!({ "nodes": [{ "id": "a", "type": "source", "x": 1, "y": 2, "params": { "shapes": [{ "id": "q", "type": "circle", "x": 0, "y": 0, "w": 4, "h": 4 }] } }, { "id": "b", "type": "nope", "x": 0, "y": 0, "params": {} }], "links": [] }));
        assert_eq!(s.nodes.len(), 1);
        assert_eq!(s.nodes[0].params["shapes"][0]["id"], "q");
        let file = recipe_file_text("Mein Ablauf", &s);
        let (name, back) = parse_recipe_file(&file).unwrap();
        assert_eq!((name.as_str(), back.nodes[0].params["shapes"].as_array().map(|a| a.len())), ("Mein Ablauf", Some(0)));
    }

    #[test]
    fn coasters_give_six_circles() {
        let mut seed = 5;
        let g = recipe_graph("coasters", &mut seed);
        let res = env_eval(&g);
        let out = g.nodes.iter().find(|n| n.kind == "output").unwrap();
        assert_eq!(res[&out.id].out["shapes"].as_array().map(|a| a.len()), Some(6));
        let placed = place_outputs(&g, &res, &mut seed);
        assert_eq!(placed[0].1.len(), 6);
        assert!(placed[0].1.iter().all(|s| s["ngOut"] == json!(out.id)));
    }

    /// Text-Knoten: auch Systemschriften (und eigene Dateien, derselbe Weg in fontlib::resolve); fehlt eine, steht es da
    #[test]
    fn text_node_takes_other_fonts() {
        let mut seed = 9;
        let mut run = |font: &str| {
            let mut n = create_node("text", 0.0, 0.0, &mut seed).unwrap();
            n.params.insert("font".into(), json!(font));
            let id = n.id.clone();
            // beim Speichern und Laden bleibt der Name stehen
            let g = sanitize(&json!({ "nodes": [n], "links": [] }));
            assert_eq!(g.nodes[0].params["font"], json!(font));
            env_eval(&g).remove(&id).unwrap()
        };
        let plain = run("Open Sans");
        assert!(plain.warn.is_none() && !plain.out["shapes"].as_array().unwrap().is_empty());
        assert_eq!(run("No Such Font 123").warn.unwrap().0, "text.fontMissingShort");
        // eine Schrift vom System, wenn es eine lesbare gibt
        let sys = crate::fontlib::system_wait();
        if let Some(f) = sys.families.iter().take(40).find(|f| crate::fontlib::resolve(f, false, false, true).is_ok_and(|g| !g.missing)) {
            assert!(run(f).warn.is_none(), "{f}");
        }
    }

    /// Kennungen (id, groupId) der Reihe nach nummerieren, Zahlen als f64 (Schlüssel sortiert gelesen)
    fn canon(v: &Value, ids: &mut Vec<String>) -> Value {
        match v {
            Value::Number(n) => json!(n.as_f64().unwrap()),
            Value::Array(a) => Value::Array(a.iter().map(|x| canon(x, ids)).collect()),
            Value::Object(m) => {
                let mut keys: Vec<&String> = m.keys().collect();
                keys.sort();
                let mut o = Map::new();
                for k in keys {
                    let x = &m[k];
                    let c = match (k.as_str(), x.as_str()) {
                        ("id" | "groupId", Some(s)) => {
                            let i = ids.iter().position(|q| q == s).unwrap_or_else(|| {
                                ids.push(s.to_string());
                                ids.len() - 1
                            });
                            json!(format!("#{i}"))
                        }
                        _ => canon(x, ids),
                    };
                    o.insert(k.clone(), c);
                }
                Value::Object(o)
            }
            _ => v.clone(),
        }
    }

    /// Eine Vorlagen-Datei, wie 0.4.8 sie geschrieben hat (jede Knoten-Art von damals): alles bleibt und rechnet ohne Fehler
    #[test]
    fn template_file_of_0_4_8_still_works() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/nodegraph-0.4.8.cncgraph")).unwrap();
        let raw: Value = serde_json::from_str(&text).unwrap();
        let (name, g) = parse_recipe_file(&text).unwrap();
        let old = raw["graph"]["nodes"].as_array().unwrap();
        assert_eq!((name.as_str(), g.nodes.len(), g.links.len()), ("Alles aus 0.4.8", old.len(), raw["graph"]["links"].as_array().unwrap().len()));
        for o in old {
            let n = g.node(o["id"].as_str().unwrap()).unwrap();
            assert_eq!(n.kind, o["type"].as_str().unwrap());
            for (k, v) in o["params"].as_object().unwrap() {
                let same = match (v.as_f64(), n.params[k].as_f64()) {
                    (Some(a), Some(b)) => a == b,
                    _ => &n.params[k] == v,
                };
                assert!(same, "{}.{k}", n.kind);
            }
        }
        let res = env_eval(&g);
        for n in &g.nodes {
            assert!(res[&n.id].error.is_none(), "{}: {:?}", n.kind, res[&n.id].error);
        }
        assert!(parse_recipe_file("kaputt").is_none() && parse_recipe_file(r#"{"format":"anders","graph":{}}"#).is_none());
    }

    /// Jeder Knoten (Ergebnis, Hinweis, Fehler) und „Aufs Bett“ genau wie graph.ts/nodeRust.ts der App
    /// (native/tests/ng-fixtures.ts); nur die Kennungen werden nummeriert (sie sind in beiden zufällig)
    #[test]
    fn same_graph_results_as_the_app() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ng-twins.json")).expect("recorded results in native/tests/fixtures");
        let all: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(all.len() >= 12);
        let mut bad = vec![];
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let g: Graph = serde_json::from_value(c["graph"].clone()).unwrap();
            let bed = c["bed"].as_array().cloned().unwrap_or_default();
            let clear = |_: &[&Value]| 0.0;
            let nest = crate::nestwin::Env { bed: [400.0, 300.0], plate: None, clearance: &clear };
            let layers: Vec<String> = c["layers"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
            let env = EvalEnv { layers, bed: &bed, nest: &nest, wait: true };
            let mut seed = 11;
            let (res, _) = evaluate(&g, &mut HashMap::new(), &env, &mut seed);
            let mut mine = Map::new();
            for n in &g.nodes {
                if let Some(r) = res.get(&n.id) {
                    let warn = r.warn.as_ref().map(|(k, v)| json!({ "key": k, "vars": v })).unwrap_or(Value::Null);
                    mine.insert(n.id.clone(), json!({ "error": r.error, "warn": warn, "out": r.out }));
                }
            }
            let placed: Vec<Value> = place_outputs(&g, &res, &mut seed).into_iter().map(|(id, s, b)| json!([id, s, b])).collect();
            let (mut a, mut b) = (vec![], vec![]);
            let mine = canon(&json!({ "results": mine, "placed": placed }), &mut a);
            let want = canon(&json!({ "results": c["results"], "placed": c["placed"] }), &mut b);
            if let Some(d) = crate::ornament::exact_diff(&mine, &want, "") {
                bad.push(format!("{name}: {d}"));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), all.len(), bad.join("\n"));
    }
}
