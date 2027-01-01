//! FENSTER „3D-KÖRPER“ (Auswahl hochziehen) im Probestück – wie src-ui/body.rs + src-ui/bodyh.rs:
//! Geschlossene Formen auswählen → ein neuer Schritt in der Zeitleiste. Jeder Schritt nimmt die Fläche dazu (Aufbauen)
//! oder weg (Ausschneiden), ab einer Höhe um eine Höhe (negativ = nach unten), mit Fase oder Rundung oben.
//! Vorschlag: der erste Schritt baut die Platte in Materialdicke auf, jeder weitere schneidet 5 mm von der Oberkante aus.
//! Die Schritte hängen an der ersten Profil-Form (`feat3d`) – sie werden mit dem Projekt gespeichert und folgen der Skizze.
//! Gerechnet wird mit den Modulen der App (unverändert eingebunden): Fläche solid::region_of, Körper solid::run (body),
//! Rauminhalt/Oberkante/Fräsplan body3d::run, STL shellout::stl. Nur Zeichnung und Datei – an die Maschine geht nichts.
use crate::meshview::{Item, MeshView, T};
use crate::texts::Texts;
use crate::theme::{MUTED, WARNING};
use crate::{body3d, shapes, shellout, solid, App};
use eframe::egui::{self, vec2};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

const MM_TO_PX: f64 = 2.0;
/// Farbe des Körpers (shellMeshes: body)
const BODY: [f32; 3] = [0.86, 0.55, 0.22];

fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::String(s) => s.trim().parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}
fn truthy(v: Option<&Value>) -> bool {
    shapes::truthy(v)
}
/// `String(+v.toFixed(n))`
fn fixed(v: f64, n: usize) -> String {
    crate::jsmath::js_num(round_to(v, n))
}
/// `+v.toFixed(n)`
fn round_to(v: f64, n: usize) -> f64 {
    crate::jsmath::to_fixed(v, n).parse().unwrap_or(f64::NAN)
}

/// Von–bis in mm (unten zuerst); Höhe h nach oben oder (h < 0) nach unten
pub fn z_range(z0: f64, h: f64) -> (f64, f64) {
    if h >= 0.0 {
        (z0, z0 + h)
    } else {
        (z0 + h, z0)
    }
}

/// Stelle eines Schritts: Besitzer-Form (Stelle in der Liste) und Stelle in seinem feat3d
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub owner: usize,
    pub k: usize,
}

fn feat<'a>(shapes: &'a [Value], e: Entry) -> Option<&'a Value> {
    shapes.get(e.owner)?.get("feat3d")?.as_array()?.get(e.k)
}
fn feat_mut(shapes: &mut [Value], e: Entry) -> Option<&mut serde_json::Map<String, Value>> {
    shapes.get_mut(e.owner)?.get_mut("feat3d")?.as_array_mut()?.get_mut(e.k)?.as_object_mut()
}

/// Alle Schritte der Zeichnung in ihrer Reihenfolge (nach seq, sonst wie gefunden)
pub fn all_features(shapes: &[Value]) -> Vec<Entry> {
    let mut out = vec![];
    for (i, s) in shapes.iter().enumerate() {
        if let Some(fs) = s.get("feat3d").and_then(Value::as_array) {
            for k in 0..fs.len() {
                out.push(Entry { owner: i, k });
            }
        }
    }
    let seq = |e: &Entry| feat(shapes, *e).map_or(f64::NAN, |f| num(f.get("seq").unwrap_or(&Value::Null)));
    // Array.sort mit (a, b) => a.seq - b.seq: NaN zählt als „gleich“, die Sortierung ist stabil
    out.sort_by(|a, b| seq(a).partial_cmp(&seq(b)).unwrap_or(std::cmp::Ordering::Equal));
    out
}
fn active(shapes: &[Value], all: &[Entry]) -> Vec<Entry> {
    all.iter().copied().filter(|e| !feat(shapes, *e).is_some_and(|f| truthy(f.get("off")))).collect()
}

/// Schritt → Auftrag für Rust {op, z0, z1, region, edge?} und die Zahl fehlender Profil-Formen (eval_feat in bodyh.rs)
pub fn eval_feat(shapes: &[Value], f: &Value) -> (Value, f64) {
    let ids: Vec<Value> = f.get("profile").and_then(Value::as_array).cloned().unwrap_or_default();
    // einmal durch die Zeichnung statt einmal je Form des Profils; zählt wie vorher die erste mit der Kennung
    let want = crate::editcmd::id_set(&ids);
    let mut at: std::collections::HashMap<&Value, &Value> = std::collections::HashMap::new();
    for s in shapes {
        if let Some(id) = s.get("id").filter(|id| want.contains(id)) {
            at.entry(id).or_insert(s);
        }
    }
    let found: Vec<Value> = ids
        .iter()
        .filter_map(|id| at.get(id).copied())
        .filter(|s| shapes::is_closed_shape(s))
        .cloned()
        .collect();
    let (z0, z1) = z_range(num(f.get("z0").unwrap_or(&Value::Null)), num(f.get("h").unwrap_or(&Value::Null)));
    let region = if found.is_empty() { json!([]) } else { solid::region_of(&found).map(|r| json!(r)).unwrap_or(json!([])) };
    let mut o = json!({ "op": f.get("op").cloned().unwrap_or(Value::Null), "z0": z0, "z1": z1, "region": region });
    if let Some(e) = f.get("edge").filter(|e| truthy(Some(e)) && num(e.get("size").unwrap_or(&Value::Null)) > 0.0) {
        o["edge"] = e.clone();
    }
    (o, ids.len() as f64 - found.len() as f64)
}

/// Aufträge aller eingeschalteten Schritte
pub fn active_feats(shapes: &[Value]) -> Vec<Value> {
    active(shapes, &all_features(shapes)).iter().filter_map(|e| feat(shapes, *e)).map(|f| eval_feat(shapes, f).0).collect()
}

/// Rauminhalt, Oberkante und Fräsplan (body3d_check)
pub fn summary(feats: &[Value]) -> Value {
    match serde_json::from_value::<body3d::Job>(json!({ "feats": feats })) {
        Ok(j) => body3d::run(&j),
        Err(e) => json!({ "error": e.to_string() }),
    }
}

/// Dreiecke des Körpers (bodyShells → solid_check op body), 9 Zahlen je Dreieck
pub fn shells(feats: &[Value]) -> Vec<f64> {
    let Ok(job) = serde_json::from_value::<solid::Job>(json!({ "op": "body", "feats": feats })) else { return vec![] };
    let r = solid::run(&job);
    r.as_array().map(|a| a.iter().flat_map(|s| s["tris"].as_array().cloned().unwrap_or_default()).map(|v| num(&v)).collect()).unwrap_or_default()
}

/// Neuer Schritt aus der Auswahl (add_from_selection): erster = Aufbauen in Materialdicke, sonst Ausschneiden 5 mm ab
/// Oberkante. Ok(Meldung) oder Err(Meldung)
pub fn add_from_selection(shapes: &mut [Value], sel: &BTreeSet<usize>, nid: &mut dyn FnMut() -> String, stock_thick: f64, tx: &Texts) -> Result<String, String> {
    let picked: Vec<usize> = sel.iter().copied().filter(|&i| shapes.get(i).is_some_and(shapes::is_closed_shape)).collect();
    if picked.is_empty() {
        return Err(tx.t("body.selectClosed"));
    }
    let all = all_features(shapes);
    let top = num(&summary(&active_feats(shapes))["top"]);
    let thick = if stock_thick > 0.0 { stock_thick } else { 10.0 };
    let join = !(!all.is_empty() && top > 0.0);
    let seq = if all.is_empty() {
        0.0
    } else {
        let mut m = f64::NEG_INFINITY;
        for e in &all {
            let v = feat(shapes, *e).map_or(f64::NAN, |f| num(f.get("seq").unwrap_or(&Value::Null)));
            m = if v.is_nan() || m.is_nan() { f64::NAN } else { m.max(v) };
        }
        m
    };
    let profile: Vec<Value> = picked.iter().map(|&i| shapes[i].get("id").cloned().unwrap_or(Value::Null)).collect();
    let f = json!({
        "id": format!("f-{}", nid()),
        "seq": seq + 1.0,
        "op": if join { "join" } else { "cut" },
        "z0": if join { 0.0 } else { top },
        "h": if join { thick } else { -(5f64.min(top)) },
        "profile": profile,
    });
    if let Some(o) = shapes[picked[0]].as_object_mut() {
        let mut list = o.get("feat3d").and_then(Value::as_array).cloned().unwrap_or_default();
        list.push(crate::gcode::js_roundtrip(f));
        o.insert("feat3d".into(), Value::Array(list));
    }
    Ok(tx.tv(if join { "body.addedJoin" } else { "body.addedCut" }, &[("n", picked.len().to_string())]))
}

/// Formen, die zu keinem Schritt mehr gehören, werden wieder normal gefräst (release_sketch)
pub fn release_sketch(shapes: &mut [Value]) {
    let mut used: HashSet<String> = HashSet::new();
    for e in all_features(shapes) {
        let p = feat(shapes, e).and_then(|f| f.get("profile")).cloned().unwrap_or(Value::Null);
        match p {
            Value::Array(a) => used.extend(a.iter().map(|v| v.to_string())),
            v => {
                used.insert(v.to_string());
            }
        }
    }
    for s in shapes.iter_mut() {
        let id = s.get("id").map(|v| v.to_string()).unwrap_or_default();
        // Teile für den Laser tragen denselben Merker, gehören aber zu keinem Körper
        if truthy(s.get("noMill")) && !used.contains(&id) && !crate::laserstep::flag(s) {
            if let Some(o) = s.as_object_mut() {
                o.remove("noMill");
            }
        }
    }
}

/// Kopierte oder eingefügte Formen: Ihre Schritte zeigen auf die neuen Kennungen (`map`: alt → neu), nicht mehr auf die
/// Vorlage. Was nicht mitkam, fällt aus dem Schritt; ein Schritt ohne Form fällt weg
pub fn rebind(copies: &mut [Value], map: &dyn Fn(&str) -> Option<String>, nid: &mut dyn FnMut() -> String) {
    for s in copies.iter_mut() {
        let Some(list) = s.get("feat3d").and_then(Value::as_array) else { continue };
        let new: Vec<Value> = list
            .iter()
            .filter_map(|f| {
                let ids: Vec<Value> = f.get("profile")?.as_array()?.iter().filter_map(|id| map(id.as_str()?)).map(Value::from).collect();
                let mut f = f.clone();
                f["id"] = format!("f-{}", nid()).into();
                f["profile"] = Value::Array(ids);
                (!f["profile"].as_array()?.is_empty()).then_some(f)
            })
            .collect();
        let Some(o) = s.as_object_mut() else { continue };
        if new.is_empty() {
            o.shift_remove("feat3d");
        } else {
            o.insert("feat3d".into(), Value::Array(new));
        }
    }
}

/// Schritt löschen (del in bodyh.rs)
pub fn delete(shapes: &mut [Value], e: Entry) {
    if let Some(o) = shapes.get_mut(e.owner).and_then(Value::as_object_mut) {
        let mut keep = o.get("feat3d").and_then(Value::as_array).cloned().unwrap_or_default();
        if e.k < keep.len() {
            keep.remove(e.k);
        }
        if keep.is_empty() {
            o.remove("feat3d");
        } else {
            o.insert("feat3d".into(), Value::Array(keep));
        }
    }
    release_sketch(shapes);
}

/// Fräsformen aus dem Körper (make_mill_shapes): Oberkante auf Z 0, vorherige Fräsformen (from3d) werden ersetzt, die
/// Skizzen-Formen werden „nicht fräsen“ (noMill). Gibt die Meldungen zurück; leer + false = nichts zu fräsen
pub fn make_mill_shapes(shapes: &mut Vec<Value>, sel: &mut BTreeSet<usize>, nid: &mut dyn FnMut() -> String, tools: &[Value], stock_thick: f64, tx: &Texts) -> (bool, Vec<String>) {
    let entries = active(shapes, &all_features(shapes));
    let feats: Vec<Value> = entries.iter().filter_map(|e| feat(shapes, *e)).map(|f| eval_feat(shapes, f).0).collect();
    let plan = summary(&feats)["plan"].clone();
    let ops: Vec<Value> = plan.get("ops").and_then(Value::as_array).cloned().unwrap_or_default();
    if ops.is_empty() {
        return (false, vec![tx.t("body.millNone")]);
    }
    let gid = format!("grp-3d-{}", nid());
    // Fasen: V-Fräser aus der Bibliothek (der erste passende)
    let vbit = tools.iter().find(|t| {
        let ty = t.get("type").and_then(Value::as_str).unwrap_or("");
        let a = num(t.get("angle").unwrap_or(&Value::Null));
        crate::libdata::CONE_TYPES.contains(&ty) && a > 0.0 && a < 180.0 && ty != "drill" && ty != "spotdrill"
    });
    let mut made: Vec<Value> = vec![];
    for o in &ops {
        let ring: Vec<crate::shapes::Pt> = o["ring"].as_array().map(|r| r.iter().map(|p| crate::shapes::Pt { x: num(&p[0]) * MM_TO_PX, y: num(&p[1]) * MM_TO_PX }).collect()).unwrap_or_default();
        let mode = o["mode"].as_str().unwrap_or("");
        let mut seed = 1;
        let mut s = crate::edit::polyline(&mut seed, &ring, true, mode);
        let m = s.as_object_mut().expect("polyline");
        m.insert("id".into(), json!(nid()));
        m.insert("groupId".into(), json!(gid));
        if mode == "chamfer" {
            let w = o.get("width").cloned().unwrap_or(Value::Null);
            let wv = if truthy(Some(&w)) { num(&w) } else { 1.0 };
            m.insert("millingDepth".into(), json!(-round_to(wv, 4)));
            m.insert("from3d".into(), json!(true));
            if !w.is_null() {
                m.insert("chamferW".into(), w);
            }
            if let Some(sd) = o.get("side") {
                m.insert("chamferSide".into(), sd.clone());
            }
            if let Some(v) = vbit {
                m.insert("toolId".into(), v.get("id").cloned().unwrap_or(Value::Null));
            }
        } else {
            m.insert("millingDepth".into(), json!(-round_to(num(&o["depth"]), 4)));
            m.insert("from3d".into(), json!(true));
        }
        made.push(crate::gcode::js_roundtrip(s));
    }
    let mut by_key: HashMap<String, Value> = HashMap::new();
    for (i, o) in ops.iter().enumerate() {
        if let Some(k) = o.get("key").filter(|k| truthy(Some(k))) {
            by_key.insert(k.to_string(), made[i]["id"].clone());
        }
    }
    for (i, o) in ops.iter().enumerate() {
        if let Some(id) = o.get("islandOf").filter(|k| truthy(Some(k))).and_then(|k| by_key.get(&k.to_string())) {
            made[i]["islandFor"] = json!([id]);
        }
    }
    let sketch: HashSet<String> = entries
        .iter()
        .filter_map(|e| feat(shapes, *e))
        .flat_map(|f| f.get("profile").and_then(Value::as_array).cloned().unwrap_or_default())
        .map(|v| v.to_string())
        .collect();
    shapes.retain(|s| !truthy(s.get("from3d")));
    let start = shapes.len();
    let n = made.len();
    shapes.extend(made);
    for s in shapes.iter_mut() {
        if sketch.contains(&s.get("id").map(|v| v.to_string()).unwrap_or_default()) {
            if let Some(o) = s.as_object_mut() {
                o.insert("noMill".into(), json!(true));
            }
        }
    }
    *sel = (start..start + n).collect();
    let height = num(&plan["height"]);
    let h = crate::jsmath::js_num(round_to(height, 2));
    let mut msgs = vec![tx.tv("body.millDone", &[("n", n.to_string()), ("h", h.clone())])];
    let thick = if stock_thick.is_nan() { 0.0 } else { stock_thick };
    if thick > 0.0 && (thick - height).abs() > 0.01 {
        msgs.push(tx.tv("body.millThick", &[("h", h.clone()), ("t", crate::jsmath::js_num(thick))]));
    }
    let count = |k: &str| plan.get(k).filter(|v| truthy(Some(v))).map(|v| crate::jsmath::js_num(num(v)));
    for (k, key) in [("inner", "body.millInner"), ("raised", "body.millRaisedOk")] {
        if let Some(v) = count(k) {
            msgs.push(tx.tv(key, &[("n", v)]));
        }
    }
    let chamfers = ops.iter().filter(|o| o["mode"] == "chamfer").count();
    if chamfers > 0 {
        let name = vbit.and_then(|v| v.get("name")).filter(|v| truthy(Some(v))).map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())).unwrap_or_default();
        let key = if vbit.is_some() { "body.millChamfer" } else { "body.millChamferNoTool" };
        msgs.push(tx.tv(key, &[("n", chamfers.to_string()), ("tool", name)]));
    }
    for (k, key) in [("rounds", "body.millRounds"), ("edgeLow", "body.millEdgeLow")] {
        if let Some(v) = count(k) {
            msgs.push(tx.tv(key, &[("n", v)]));
        }
    }
    (true, msgs)
}

/// eine Zeile der Liste (rows in bodyh.rs list())
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub on: bool,
    pub op: String,
    pub z0: String,
    pub h: String,
    pub edge: String,
    pub esize: String,
    pub hint: String,
}

pub fn rows(shapes: &[Value], tx: &Texts) -> Vec<(Entry, Row)> {
    all_features(shapes)
        .into_iter()
        .filter_map(|e| {
            let f = feat(shapes, e)?;
            let (ev, missing) = eval_feat(shapes, f);
            let n = f.get("profile").and_then(Value::as_array).map_or(0.0, |a| a.len() as f64);
            let mut hint = tx.tv("body.profile", &[("n", crate::jsmath::js_num(n - missing))]);
            if missing != 0.0 && !missing.is_nan() {
                hint += &format!(" · ⚠ {}", tx.tv("body.missing", &[("n", crate::jsmath::js_num(missing))]));
            }
            if ev["region"].as_array().is_none_or(|a| a.is_empty()) {
                hint += &format!(" · ⚠ {}", tx.t("body.noArea"));
            }
            let edge = f.get("edge").filter(|e| truthy(Some(e)));
            let kind = edge.and_then(|e| e.get("kind")).and_then(Value::as_str).unwrap_or("").to_string();
            let size = edge.and_then(|e| e.get("size")).filter(|v| truthy(Some(v))).map_or(1.0, num);
            Some((
                e,
                Row {
                    on: !truthy(f.get("off")),
                    op: f.get("op").and_then(Value::as_str).unwrap_or("").to_string(),
                    z0: fixed(num(f.get("z0").unwrap_or(&Value::Null)), 3),
                    h: fixed(num(f.get("h").unwrap_or(&Value::Null)), 3),
                    edge: kind,
                    esize: fixed(size, 3),
                    hint,
                },
            ))
        })
        .collect()
}

/// Zahl aus einem Feld übernehmen (num in bodyh.rs): `parseFloat(text.replace(",", "."))`, Höhe nie 0
pub fn set_num(shapes: &mut [Value], e: Entry, key: &str, text: &str) -> bool {
    let v = crate::rpanel::parse_float(&text.replacen(',', ".", 1));
    if !v.is_finite() || (key == "h" && v == 0.0) {
        return false;
    }
    match feat_mut(shapes, e) {
        Some(f) => {
            f.insert(key.into(), crate::picture::jn(v));
            true
        }
        None => false,
    }
}

/// Kante setzen oder entfernen (edge in bodyh.rs)
pub fn set_edge(shapes: &mut [Value], e: Entry, kind: &str, size_text: &str) {
    let size = crate::rpanel::parse_float(&size_text.replacen(',', ".", 1));
    if let Some(f) = feat_mut(shapes, e) {
        if kind.is_empty() {
            f.remove("edge");
        } else {
            f.insert("edge".into(), json!({ "kind": kind, "size": crate::picture::jn(if size.is_finite() && size > 0.0 { size } else { 1.0 }) }));
        }
    }
}

/// Zeile unter der Vorschau
pub fn info(tris: &[f64], feats: &[Value], tx: &Texts) -> String {
    match shellout::bounds(tris) {
        Some(b) => {
            let v = num(&summary(feats)["volume"]);
            let d = |a: usize, c: usize| crate::jsmath::to_fixed(b[a] - b[c], 1);
            tx.tv("body.info", &[("w", d(3, 0)), ("d", d(4, 1)), ("h", d(5, 2)), ("v", crate::jsmath::to_fixed(v / 1000.0, 1))])
        }
        None => tx.t("body.empty"),
    }
}

pub fn tris_of(flat: &[f64]) -> Vec<T> {
    flat.chunks_exact(9).map(|c| [[c[0], c[1], c[2]], [c[3], c[4], c[5]], [c[6], c[7], c[8]]]).collect()
}

/// Fenster-Zustand
pub struct BodyWin {
    view: MeshView,
    tris: Vec<f64>,
    mesh: Vec<T>,
    info: String,
    /// Texte der Felder (Schritt-Kennung → z0, h, Kantengröße), solange getippt wird
    edits: HashMap<(usize, usize, u8), String>,
    /// Formen vor der Änderung, die gerade getippt wird: Verlässt man das Feld, wird sie ein Rückgängig-Schritt
    before: Option<Vec<Value>>,
}

impl App {
    fn body_stock_thick(&self) -> f64 {
        let st = crate::settings::Settings::load();
        let mode = self.project.bed_mode(self.project.active).to_string();
        crate::costwin::stock(&st, &mode, self.project.active, self.project.bed).2
    }

    /// Befehl „Auswahl hochziehen“ (extrude) bzw. „3D-Körper“ (body3d): add = die Auswahl gleich als Schritt anlegen
    pub(crate) fn body_open(&mut self, add: bool) {
        let closed_sel = self.ed.sel.iter().any(|&i| self.project.shapes().get(i).is_some_and(shapes::is_closed_shape));
        let has = !all_features(self.project.shapes()).is_empty();
        let before = self.project.shapes().to_vec();
        if add {
            let thick = self.body_stock_thick();
            let sel = self.ed.sel.clone();
            let mut seed = self.ed.seed;
            let r = add_from_selection(self.project.shapes_mut(), &sel, &mut || crate::edit::new_id(&mut seed), thick, &self.tx);
            self.ed.seed = seed;
            match r {
                Ok(m) => {
                    self.ed.record_since(&mut self.project, before.clone());
                    self.log(m);
                }
                Err(m) => {
                    self.log(m);
                    if !has {
                        return;
                    }
                }
            }
        } else if !has && !closed_sel {
            self.log(self.tx.t("body.none"));
            return;
        }
        let mut w = BodyWin { view: MeshView::default(), tris: vec![], mesh: vec![], info: String::new(), edits: HashMap::new(), before: None };
        self.body_rebuild(&mut w);
        self.st.models.body = Some(w);
    }

    /// Getipptes als einen Schritt festhalten. Wurde inzwischen ein anderes Bett oder Projekt gezeigt, gehört es nicht dorthin
    fn body_step(&mut self, w: &mut BodyWin) {
        let Some(before) = w.before.take() else { return };
        let ids = |l: &[Value]| l.iter().map(|s| s.get("id").cloned()).collect::<Vec<_>>();
        if ids(&before) == ids(self.project.shapes()) {
            self.ed.record_since(&mut self.project, before);
        }
    }

    fn body_rebuild(&self, w: &mut BodyWin) {
        let feats = active_feats(self.project.shapes());
        w.tris = shells(&feats);
        w.mesh = tris_of(&w.tris);
        w.info = info(&w.tris, &feats, &self.tx);
    }

    pub(crate) fn body_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.st.models.body.take() else { return };
        let tx = &self.tx;
        let mill = self.project.bed_mode(self.project.active) == "mill";
        // die Flächen der Körper nur neu rechnen, wenn sich die Zeichnung geändert hat
        let list = crate::latest::memo("body", &self.ed.key(&self.project), &tx.lang, || rows(self.project.shapes(), tx));
        let add_ok = self.ed.sel.iter().any(|&i| self.project.shapes().get(i).is_some_and(shapes::is_closed_shape));
        let mut open = true;
        let (mut changed, mut close, mut add, mut do_mill, mut save) = (false, false, false, false, false);
        let mut del: Option<Entry> = None;
        let mut edits: Vec<Box<dyn FnOnce(&mut [Value])>> = vec![];
        crate::theme::window(crate::imgwin::no_icons(&tx.t("body.title"))).id(egui::Id::unique("body-win")).open(&mut open).collapsible(false).default_width(900.0).show(ctx, |ui| {
            ui.label(egui::RichText::new(tx.t("body.desc")).color(MUTED).small());
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(380.0 + crate::theme::BAR);
                    crate::theme::roll_area(ui, "body-list", crate::theme::tall(ctx, 380.0, 120.0)).show(ui, |ui| {
                        for (no, (e, r)) in list.iter().enumerate() {
                            let e = *e;
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_width(350.0);
                                ui.horizontal(|ui| {
                                    let mut on = r.on;
                                    if crate::controls::check(ui, &mut on, "").on_hover_text(tx.t("body.onTip")).changed() {
                                        edits.push(Box::new(move |s| {
                                            if let Some(f) = feat_mut(s, e) {
                                                if on {
                                                    f.remove("off");
                                                } else {
                                                    f.insert("off".into(), json!(true));
                                                }
                                            }
                                        }));
                                    }
                                    ui.label(egui::RichText::new(format!("{}.", no + 1)).strong());
                                    let mut op = r.op.clone();
                                    crate::controls::combo(("body-op", e.owner, e.k)).selected_text(tx.t(&format!("body.op.{}", if op == "cut" { "cut" } else { "join" }))).show_ui(ui, |ui| {
                                        for k in ["join", "cut"] {
                                            ui.selectable_value(&mut op, k.to_string(), tx.t(&format!("body.op.{k}")));
                                        }
                                    });
                                    if op != r.op {
                                        edits.push(Box::new(move |s| {
                                            if let Some(f) = feat_mut(s, e) {
                                                f.insert("op".into(), json!(op));
                                            }
                                        }));
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button("✕").on_hover_text(tx.t("body.delete")).clicked() {
                                            del = Some(e);
                                        }
                                    });
                                });
                                ui.horizontal(|ui| {
                                    for (slot, key, label, val) in [(0u8, "z0", "body.from", &r.z0), (1, "h", "body.h", &r.h)] {
                                        ui.label(tx.t(label));
                                        let t = w.edits.entry((e.owner, e.k, slot)).or_insert_with(|| val.clone());
                                        let resp = ui.add(crate::theme::line(t).desired_width(64.0));
                                        if resp.changed() {
                                            let text = t.clone();
                                            edits.push(Box::new(move |s| {
                                                set_num(s, e, key, &text);
                                            }));
                                        }
                                        if resp.lost_focus() {
                                            w.edits.remove(&(e.owner, e.k, slot));
                                        }
                                        ui.label(egui::RichText::new("mm").color(MUTED));
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(tx.t("body.edge")).on_hover_text(tx.t("body.edgeTip"));
                                    let mut kind = r.edge.clone();
                                    let name = |k: &str| tx.t(if k.is_empty() { "body.edge.none" } else if k == "round" { "body.edge.round" } else { "body.edge.chamfer" });
                                    crate::controls::combo(("body-edge", e.owner, e.k)).selected_text(name(&kind)).show_ui(ui, |ui| {
                                        for k in ["", "chamfer", "round"] {
                                            ui.selectable_value(&mut kind, k.to_string(), name(k));
                                        }
                                    });
                                    let t = w.edits.entry((e.owner, e.k, 2)).or_insert_with(|| r.esize.clone());
                                    let mut size_changed = false;
                                    if !kind.is_empty() {
                                        let resp = ui.add(crate::theme::line(t).desired_width(54.0));
                                        size_changed = resp.changed();
                                        ui.label(egui::RichText::new("mm").color(MUTED));
                                    }
                                    if kind != r.edge || size_changed {
                                        let size = t.clone();
                                        edits.push(Box::new(move |s| set_edge(s, e, &kind, &size)));
                                    }
                                });
                                ui.label(egui::RichText::new(&r.hint).color(if r.hint.contains('⚠') { WARNING } else { MUTED }).small());
                            });
                        }
                    });
                    if ui.add_enabled(add_ok, egui::Button::new(format!("+ {}", tx.t("body.add")))).clicked() {
                        add = true;
                    }
                    ui.label(egui::RichText::new(tx.t("body.hint")).color(MUTED).small());
                });
                ui.vertical(|ui| {
                    let items = [Item { tris: &w.mesh, color: BODY, look: None }];
                    w.view.ui(ui, crate::theme::fit(ctx, vec2(480.0, 400.0), vec2(460.0, 260.0)), &items, &[]);
                    ui.label(egui::RichText::new(&w.info).color(MUTED));
                });
            });
            let none = w.tris.is_empty();
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &tx.t("body.save"), !none, |ui| {
                if crate::pagelook::button(ui, &tx.t("body.mill"), false, false, !none && mill).on_hover_text(tx.t("body.millTip")).clicked() {
                    do_mill = true;
                }
            });
            if c {
                close = true;
            }
            if k {
                save = true;
            }
        });
        if !edits.is_empty() {
            if w.before.is_none() {
                w.before = Some(self.project.shapes().to_vec());
            }
            let s = self.project.shapes_mut();
            for f in edits {
                f(s);
            }
            changed = true;
        }
        if !ctx.egui_wants_keyboard_input() || del.is_some() || add || do_mill || close || !open {
            self.body_step(&mut w);
        }
        if let Some(e) = del {
            let before = self.project.shapes().to_vec();
            delete(self.project.shapes_mut(), e);
            self.ed.record_since(&mut self.project, before);
            w.edits.clear();
            changed = true;
        }
        if add {
            let thick = self.body_stock_thick();
            let before = self.project.shapes().to_vec();
            let sel = self.ed.sel.clone();
            let mut seed = self.ed.seed;
            let r = add_from_selection(self.project.shapes_mut(), &sel, &mut || crate::edit::new_id(&mut seed), thick, &self.tx);
            self.ed.seed = seed;
            match r {
                Ok(m) => {
                    self.ed.record_since(&mut self.project, before);
                    self.log(m);
                    changed = true;
                }
                Err(m) => self.log(m),
            }
        }
        if do_mill {
            let before = self.project.shapes().to_vec();
            let tools = crate::gcode::Job { project: &self.project, settings: &crate::settings::Settings::load(), tx: &self.tx, grbl: None }.tools_mill();
            let thick = self.body_stock_thick();
            let mut sel = self.ed.sel.clone();
            let mut seed = self.ed.seed;
            let (_, msgs) = make_mill_shapes(self.project.shapes_mut(), &mut sel, &mut || crate::edit::new_id(&mut seed), &tools, thick, &self.tx);
            self.ed.seed = seed;
            self.ed.sel = sel;
            self.ed.record_since(&mut self.project, before);
            for m in msgs {
                self.log(m);
            }
            w.edits.clear();
            self.refresh(false);
        }
        if save {
            self.body_save(&w);
        }
        if changed {
            self.body_rebuild(&mut w);
            self.refresh(false);
        }
        if close || !open {
            return;
        }
        self.st.models.body = Some(w);
    }

    fn body_save(&mut self, w: &BodyWin) {
        if w.tris.is_empty() {
            return;
        }
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("body.saveTitle")).add_filter("STL", &["stl"]).set_file_name("cnc-craft-body.stl").save_file() else { return };
        // wie stl() in bodyh.rs: der Körper wird für die Datei noch einmal gerechnet
        let data = shellout::stl(&shells(&active_feats(self.project.shapes())), "CNC Craft STL");
        match std::fs::write(&p, &data) {
            Ok(()) => self.log(self.tx.tv("stl.saved", &[("n", ((data.len() - 84) / 50).to_string()), ("p", p.display().to_string())])),
            Err(e) => self.log(format!("{} {e}", self.tx.t("log.error"))),
        }
    }
}

/// ZWILLINGE gegen die App (tests/fixtures/body-twins.json, geschrieben von native/tests/body-fixtures.ts)
#[cfg(test)]
mod twins {
    use super::*;
    use base64::Engine;

    #[test]
    fn body_like_the_app() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/body-twins.json")).expect("recorded results in native/tests/fixtures");
        let all: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(all.len() >= 7);
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let mut shapes: Vec<Value> = c["shapes"].as_array().unwrap().clone();
            let tools: Vec<Value> = c["tools"].as_array().unwrap().clone();
            let thick = c["thick"].as_f64().unwrap();
            let mut n = 0;
            let mut nid = || {
                n += 1;
                format!("n{n}")
            };
            let mut log: Vec<String> = vec![];
            let mut sel: BTreeSet<usize> = BTreeSet::new();
            let ix = |v: &Value| v.as_u64().unwrap() as usize;
            for st in c["steps"].as_array().unwrap() {
                let ent = all_features(&shapes);
                if let Some(ids) = st.get("add").and_then(Value::as_array) {
                    let pick: BTreeSet<usize> = shapes.iter().enumerate().filter(|(_, s)| ids.contains(&s["id"])).map(|(i, _)| i).collect();
                    match add_from_selection(&mut shapes, &pick, &mut nid, thick, &tx) {
                        Ok(m) | Err(m) => log.push(m),
                    }
                }
                if let Some(a) = st.get("num").and_then(Value::as_array) {
                    if let Some(e) = ent.get(ix(&a[0])) {
                        set_num(&mut shapes, *e, a[1].as_str().unwrap(), a[2].as_str().unwrap());
                    }
                }
                if let Some(a) = st.get("edge").and_then(Value::as_array) {
                    if let Some(e) = ent.get(ix(&a[0])) {
                        set_edge(&mut shapes, *e, a[1].as_str().unwrap(), a[2].as_str().unwrap());
                    }
                }
                if let Some(a) = st.get("on").and_then(Value::as_array) {
                    if let Some(f) = ent.get(ix(&a[0])).and_then(|e| feat_mut(&mut shapes, *e)) {
                        if a[1] == true {
                            f.remove("off");
                        } else {
                            f.insert("off".into(), json!(true));
                        }
                    }
                }
                if let Some(a) = st.get("op").and_then(Value::as_array) {
                    if let Some(f) = ent.get(ix(&a[0])).and_then(|e| feat_mut(&mut shapes, *e)) {
                        f.insert("op".into(), a[1].clone());
                    }
                }
                if let Some(i) = st.get("del") {
                    if let Some(e) = ent.get(ix(i)) {
                        delete(&mut shapes, *e);
                    }
                }
                if st.get("mill") == Some(&json!(true)) {
                    let (_, m) = make_mill_shapes(&mut shapes, &mut sel, &mut nid, &tools, thick, &tx);
                    log.extend(m);
                }
            }
            assert_eq!(Value::Array(shapes.clone()), c["out"], "{name}: shapes");
            let want_sel: Vec<Value> = sel.iter().map(|&i| shapes[i]["id"].clone()).collect();
            assert_eq!(Value::Array(want_sel), c["sel"], "{name}: selection");
            assert_eq!(json!(log), c["log"], "{name}: log");
            let r: Vec<Value> = rows(&shapes, &tx)
                .into_iter()
                .map(|(_, r)| json!({ "on": r.on, "op": r.op, "z0": r.z0, "h": r.h, "edge": r.edge, "esize": r.esize, "hint": r.hint }))
                .collect();
            assert_eq!(Value::Array(r), c["rows"], "{name}: rows");
            let feats = active_feats(&shapes);
            let tris = shells(&feats);
            assert_eq!(info(&tris, &feats, &tx), c["info"].as_str().unwrap(), "{name}: info");
            let stl = (!tris.is_empty()).then(|| base64::engine::general_purpose::STANDARD.encode(shellout::stl(&tris, "CNC Craft STL")));
            assert_eq!(json!(stl), c["stl"], "{name}: stl");
        }
    }

    /// Teile für den Laser tragen auch „nicht fräsen“ und behalten es, wenn ein Körper seine Skizze freigibt
    #[test]
    fn laser_parts_stay_laser_parts() {
        let mut l = vec![json!({ "id": "sketch", "noMill": true }), json!({ "id": "laser", "noMill": true, "laserPart": true })];
        release_sketch(&mut l);
        assert_eq!(l, [json!({ "id": "sketch" }), json!({ "id": "laser", "noMill": true, "laserPart": true })]);
    }

    #[test]
    fn z_range_up_and_down() {
        assert_eq!(z_range(0.0, 10.0), (0.0, 10.0));
        assert_eq!(z_range(10.0, -4.0), (6.0, 10.0));
    }
}
