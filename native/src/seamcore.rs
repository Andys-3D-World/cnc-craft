//! GROSSES TEIL IN STÜCKE TEILEN – Rechnungen ohne Oberfläche (Probestück). Was in der App im Fenster bzw. in TypeScript
//! läuft, steht hier nachgebaut: der Auftrag für Rust (splitJobForRust in src/seamSplit.ts mit radius_of aus
//! src-ui/splitjob.rs bzw. den Laser-/Plasma-Werten aus src/splitBeamRust.ts), die Stücke als Formen (piecesFromSummary),
//! an die Bett-Ecke (placeAtCorner), Fingerabdruck (splitFingerprint + tool_info) und die Betten der Stücke (apply_pieces,
//! bd_set_split in src-ui/bedst.rs). Geteilt wird in den Modulen der App (splitpieces.rs, seamsplit.rs, splitbeam.rs).
//! Zwilling: `tests/seam-fixtures.ts` → `tests/fixtures/seam-twins.json`.
use crate::gcode::{Job, Libraries};
use crate::project::{not_shown, Project};
use crate::settings::Settings;
use crate::shapes::{self, Pt};
use crate::texts::Texts;
use crate::{jsmath, linkedcopies, milljob, seamsplit, splitbeam, splitpieces, twosided};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// Welt-Pixel je mm
pub const PX: f64 = 2.0;
/// höchstens so viele Fugen je Richtung (MAX_SEAMS)
pub const MAX_SEAMS: usize = 12;
/// Bearbeitungen, die Laser/Plasma beim Teilen je Form zur Probe abfragen
const BEAM_MODES: [&str; 8] = ["outside", "inside", "on-line", "fill", "face", "pocket", "vcarve", "engrave"];
/// Verbindungen (SEAM_JOINTS)
pub const JOINTS: [&str; 3] = ["puzzle", "finger", "butt"];

fn s_of<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}
fn truthy(v: Option<&Value>) -> bool {
    shapes::truthy(v)
}
/// Number(v) || 0
fn num_or0(v: Option<&Value>) -> f64 {
    let n = twosided::js_to_number(v);
    if n.is_nan() {
        0.0
    } else {
        n + 0.0
    }
}
/// `${v}`
fn tpl(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => jsmath::js_num(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(b)) => b.to_string(),
        Some(x) => twosided::js_string(x),
    }
}
fn obj(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

/// Womit geteilt wird (split_kind): Drehbank wie Fräse, Plotter wie Laser
pub fn kind_of(mode: &str) -> &'static str {
    match mode {
        "laser" | "plotter" => "laser",
        "plasma" => "plasma",
        _ => "mill",
    }
}

/// Neue Fuge mit den Werten ab Werk (defaultSeam)
pub fn default_seam(axis: &str, pos: f64, kind: &str) -> Value {
    let clear = match kind {
        "laser" => 0.05,
        "plasma" => 0.3,
        _ => 0.1,
    };
    json!({ "axis": axis, "pos": pos, "joint": "puzzle", "size": 24, "depth": 12, "count": 0, "spacing": 120, "clearance": clear, "alternate": true })
}
/// Schlüssel der zuletzt benutzten Einstellungen je Maschinen-Art
pub fn store_key(kind: &str) -> &'static str {
    match kind {
        "laser" => "cnc_craft_seam_laser",
        "plasma" => "cnc_craft_seam_plasma",
        _ => "cnc_craft_seam",
    }
}
/// Vorlage für neue Fugen: ab Werk, darüber die gemerkten Einstellungen (template in src-ui/splitpw.rs)
pub fn template(kind: &str, stored: Option<&str>) -> Value {
    let d = default_seam("x", 0.0, kind);
    let extra = stored.filter(|t| !t.is_empty()).and_then(|t| serde_json::from_str::<Value>(t).ok()).filter(|v| v.is_object() || v.is_array());
    let mut m = obj(&d);
    if let Some(Value::Object(e)) = &extra {
        for (k, v) in e {
            m.insert(k.clone(), v.clone());
        }
    }
    m.insert("axis".into(), "x".into());
    m.insert("pos".into(), 0.into());
    seamsplit::clean_seam(&Value::Object(m)).unwrap_or(d)
}
/// zu merkende Felder einer Fuge (remember)
pub fn remember_text(s: &Value) -> String {
    let mut m = Map::new();
    for k in ["joint", "size", "depth", "count", "spacing", "clearance", "alternate"] {
        if let Some(v) = s.get(k) {
            m.insert(k.into(), v.clone());
        }
    }
    linkedcopies::js_json(&Value::Object(m))
}

/// Alles, was das Teilen über die Maschine weiß: Art, Bett, Werkzeuge, Ebenen, Schnitte (wie nach dem Öffnen) und die
/// Formen des aktiven Bettes (Vorderseite, Kennungen der Bibliotheken umgehängt wie state.shapes in der App)
pub struct Kit {
    pub kind: &'static str,
    pub bed: [f64; 2],
    /// Tiefe für Formen ohne eigene (Feld „Tiefe“ der Fräse; das Probestück hat keins: −2 wie beim G-Code)
    pub fallback: f64,
    pub lib: Libraries,
    pub shapes: Vec<Value>,
    /// Stelle jeder Form in `project.shapes()`
    pub at: Vec<usize>,
}

impl Kit {
    pub fn of(project: &Project, settings: &Settings, tx: &Texts) -> Kit {
        let mut lib = Job { project, settings, tx, grbl: None }.libraries();
        let bed = std::mem::take(&mut lib.bed);
        let (mut shapes, mut at) = (Vec::new(), Vec::new());
        for (i, s) in bed.into_iter().enumerate() {
            if !not_shown(&s) {
                shapes.push(s);
                at.push(i);
            }
        }
        Kit { kind: kind_of(project.bed_mode(project.active)), bed: project.bed, fallback: -2.0, lib, shapes, at }
    }
    fn bed_json(&self) -> Value {
        json!({ "w": self.bed[0], "h": self.bed[1] })
    }
    fn beam(&self) -> bool {
        self.kind != "mill"
    }

    // -------------------------------------------------------------- Werkzeuge

    /// getTool(id) || activeTool || tools[0]
    fn tool_for(&self, id: Option<&Value>) -> Option<&Value> {
        let l = &self.lib;
        id.and_then(|i| l.tools.iter().find(|t| t.get("id") == Some(i)))
            .or_else(|| l.tool.and_then(|i| l.tools.get(i)))
            .or_else(|| l.tools.first())
    }
    /// wirksamer Schneid-Radius einer Bearbeitung (radius_of in src-ui/splitjob.rs)
    fn radius_of(&self, mode: &str, tool_id: Option<&Value>, depth: f64) -> f64 {
        let Some(tl) = self.tool_for(tool_id) else { return 1.5 };
        let r = cut_diameter(tl) / 2.0;
        let angle = twosided::js_to_number(tl.get("angle"));
        let cone = ["vbit", "chamfer", "countersink", "drill", "spotdrill"].contains(&s_of(tl, "type").unwrap_or(""));
        if mode == "on-line" && cone && angle > 0.0 && angle < 180.0 {
            let tip = if truthy(tl.get("tipDia")) { twosided::js_to_number(tl.get("tipDia")) } else { 0.0 };
            return r.min(tip / 2.0 + depth.abs() * jsmath::tan(angle / 2.0 * std::f64::consts::PI / 180.0));
        }
        r
    }

    // -------------------------------------------------------------- Laser / Plasma

    /// beamJob in splitBeamRust.ts
    pub fn beam_job(&self, setup: &Value) -> Value {
        let l = &self.lib;
        let lean: Vec<Value> = self
            .shapes
            .iter()
            .map(|s| {
                let Some(o) = s.as_object() else { return s.clone() };
                let mut m: Map<String, Value> = o.iter().filter(|(k, _)| *k != "img").map(|(k, v)| (k.clone(), v.clone())).collect();
                if truthy(o.get("img")) {
                    let mut i = Map::new();
                    if let Some(v) = o["img"].get("overscan") {
                        i.insert("overscan".into(), v.clone());
                    }
                    m.insert("img".into(), Value::Object(i));
                }
                Value::Object(m)
            })
            .collect();
        let mut laser = Map::new();
        for k in ["kerf", "scanOffsets", "avoidCut"] {
            if let Some(v) = l.laser.get(k) {
                laser.insert(k.into(), v.clone());
            }
        }
        crate::gcode::js_roundtrip(json!({
            "kind": self.kind, "shapes": lean, "setup": setup, "layers": l.layers,
            "activeLayer": l.layer.and_then(|i| l.layers.get(i)).cloned().unwrap_or(Value::Null), "laser": laser,
            "cuts": l.cuts, "activeCut": l.cut.and_then(|i| l.cuts.get(i)).cloned().unwrap_or(Value::Null),
            "plasmaAvoid": truthy(l.plasma.get("avoidCut")),
        }))
    }
    /// Rusts Antwort für die Formen (beamsNow); mit `probes` auch für die Probe-Formen jeder Form (beamSplitOptions)
    pub fn beams(&self, setup: &Value, probes: bool) -> Result<Beams, String> {
        let mut job = self.beam_job(setup);
        let mut keys: Vec<String> = Vec::new();
        if probes {
            let mut list = Vec::new();
            for s in &self.shapes {
                if truthy(s.get("keepOut")) {
                    continue;
                }
                for m in modes_with(s_of(s, "millingMode").filter(|m| !m.is_empty()).unwrap_or("outside")) {
                    let p = beam_probe(s, &m);
                    let k = linkedcopies::js_json(&p);
                    if !keys.contains(&k) {
                        keys.push(k);
                        list.push(p);
                    }
                }
            }
            if !list.is_empty() {
                job["probes"] = Value::Array(list);
            }
        }
        let job: splitbeam::Job = serde_json::from_value(job).map_err(|e| e.to_string())?;
        let a = splitbeam::run(&job);
        let beams = a["beams"].as_array().cloned().unwrap_or_default();
        if beams.len() != self.shapes.len() {
            return Err("splitBeam: beams".into());
        }
        let pb = a["probeBeams"].as_array().cloned().unwrap_or_default();
        let probe = keys.into_iter().enumerate().map(|(i, k)| (k, pb.get(i).cloned().unwrap_or(Value::Null))).collect();
        Ok(Beams { shapes: beams, probe, cut_layers: a["cutLayers"].clone(), fingerprint: a["fingerprint"].as_str().unwrap_or("").to_string() })
    }

    // -------------------------------------------------------------- Auftrag

    /// splitJobForRust: die Formen (ohne lange Texte) mit Bahn, Rahmen, Bearbeitungen, Laser/Plasma-Angaben, Flöte und
    /// eine Tabelle der Schneid-Radien
    pub fn job(&self, seams: &Value, setup: &Value) -> Result<Value, String> {
        let beam = self.beam();
        let b = if beam { Some(self.beams(setup, true)?) } else { None };
        let fallback = self.fallback;
        let mut radius: Vec<(String, Value)> = Vec::new();
        let mut add_r = |mode: &str, tool: Option<&Value>, depth: f64| {
            let tool_n = tool.filter(|t| !t.is_null()).cloned().unwrap_or(Value::Null);
            let k = linkedcopies::js_json(&json!([mode, tool_n, depth]));
            if !radius.iter().any(|(x, _)| *x == k) {
                let r = if beam { 0.0 } else { self.radius_of(mode, tool, depth) };
                let id = tool.filter(|t| t.is_string()).cloned().unwrap_or(Value::Null);
                radius.push((k, json!({ "mode": mode, "toolId": id, "depth": depth, "r": r })));
            }
        };
        let mut entries = Vec::new();
        for (i, s) in self.shapes.iter().enumerate() {
            if truthy(s.get("keepOut")) {
                continue;
            }
            let path = shapes::shape_to_paths(s).into_iter().next();
            let bounds = shapes::shape_bounds(s).map(|b| json!({ "minX": b.min_x, "minY": b.min_y, "maxX": b.max_x, "maxY": b.max_y }));
            let ring: Option<Vec<[f64; 2]>> = path.as_ref().filter(|p| p.pts.len() >= 2).map(|p| p.pts.iter().map(|q| [q.x / PX, q.y / PX]).collect());
            let closed = path.as_ref().is_some_and(|p| p.closed) && ring.as_ref().is_some_and(|r| r.len() >= 3);
            let bi = b.as_ref().map(|b| b.shapes[i].clone());
            let mode0 = s_of(s, "millingMode").filter(|m| !m.is_empty()).unwrap_or("outside");
            let depth0 = s.get("millingDepth").and_then(Value::as_f64).filter(|d| d.is_finite()).unwrap_or(fallback);
            let virts: Vec<Map<String, Value>> = if beam {
                let bv = bi.as_ref().unwrap_or(&Value::Null);
                let mode = if closed && bv["cut"] == true {
                    "outside"
                } else if closed && bv["fill"] == true {
                    "fill"
                } else {
                    "on-line"
                };
                let mut v = Map::new();
                v.insert("op".into(), json!(-1));
                v.insert("mode".into(), mode.into());
                v.insert("out".into(), mode0.into());
                if let Some(t) = s.get("toolId") {
                    v.insert("toolId".into(), t.clone());
                }
                v.insert("depth".into(), json!(depth0));
                vec![v]
            } else {
                virtuals(s, fallback)
            };
            add_r(mode0, s.get("toolId"), num_or0(s.get("millingDepth")));
            for v in &virts {
                let (m, t, d) = (v["mode"].as_str().unwrap_or(""), v.get("toolId"), twosided::js_to_number(v.get("depth")));
                add_r(m, t, d);
                let t = t.filter(|t| t.is_string());
                let mut ms: Vec<&str> = Vec::new();
                for x in [v.get("out").and_then(Value::as_str).unwrap_or(m), m, "outside", "inside", "face", "on-line"] {
                    if !ms.contains(&x) {
                        ms.push(x);
                    }
                }
                for x in ms {
                    add_r(x, t, num_or0(v.get("depth")));
                }
            }
            let lean: Map<String, Value> = obj(s).into_iter().filter(|(_, x)| !x.as_str().is_some_and(|t| t.encode_utf16().count() > 10000)).collect();
            let beam_as = b.as_ref().map(|b| {
                let mut out = Map::new();
                let mut ms: Vec<String> = BEAM_MODES.iter().map(|m| m.to_string()).collect();
                for v in &virts {
                    let m = v.get("out").or(v.get("mode")).and_then(Value::as_str).unwrap_or("").to_string();
                    if !ms.contains(&m) {
                        ms.push(m);
                    }
                }
                for m in ms {
                    let k = linkedcopies::js_json(&beam_probe(s, &m));
                    out.insert(m, b.probe.get(&k).cloned().unwrap_or(Value::Null));
                }
                Value::Object(out)
            });
            entries.push(json!({
                "s": lean, "ring": ring, "closed": closed, "bounds": bounds, "beam": bi, "flute": flute(s),
                "virts": virts, "beamAs": beam_as,
            }));
        }
        let radius: Vec<Value> = radius.into_iter().map(|(_, v)| v).collect();
        Ok(crate::gcode::js_roundtrip(json!({ "shapes": entries, "seams": seams, "bed": self.bed_json(), "kind": self.kind, "radius": radius })))
    }

    /// splitDrawing: teilen (splitpieces.rs) und die Verbindungen der Fugen (seamsplit.rs)
    pub fn compute(&self, setup: &Value, seed: &mut u64) -> Result<Split, String> {
        let job = self.job(&setup["seams"], setup)?;
        let job: splitpieces::Job = serde_json::from_value(job).map_err(|e| e.to_string())?;
        let sum = splitpieces::split(&job);
        if !sum["pieces"].is_array() || !sum["issues"].is_array() || !sum["part"].is_array() {
            return Err("split_pieces_check: no answer".into());
        }
        let lay = if sum["part"].as_array().is_some_and(|p| !p.is_empty()) {
            let j = json!({ "part": sum["part"], "seams": setup["seams"], "toolDia": sum["toolDia"], "kind": sum["kind"], "shift": sum["kerfShift"] });
            let j: seamsplit::Job = serde_json::from_value(j).map_err(|e| e.to_string())?;
            seamsplit::seam_layouts(&j)?
        } else {
            json!({ "seams": [] })
        };
        let pieces = self.pieces_from_summary(&sum, seed).ok_or("split_pieces_check: pieces do not fit the drawing")?;
        Ok(Split { seams: lay["seams"].as_array().cloned().unwrap_or_default(), pieces, sum })
    }

    /// fitGrid: kleinste gleichmäßige Aufteilung, bei der jedes Stück aufs Bett passt (None = geht nicht)
    pub fn fit_grid(&self, like: &Value, setup: &Value) -> Option<Value> {
        let job = self.job(&json!([]), setup).ok()?;
        let mut job: splitpieces::Job = serde_json::from_value(job).ok()?;
        splitpieces::fit_grid(&mut job, like).ok().filter(|v| !v.is_null())
    }

    /// piecesFromSummary: ganze Formen als Kopie (neue Kennung), zugeschnittene als neue Polylinien; jede Gruppen-Nummer
    /// wird eine neue Gruppe. None = passt nicht zur Zeichnung
    pub fn pieces_from_summary(&self, sum: &Value, seed: &mut u64) -> Option<Vec<Piece>> {
        let list: Vec<&Value> = self.shapes.iter().filter(|s| !truthy(s.get("keepOut"))).collect();
        let mut gids: Vec<(i64, String)> = Vec::new();
        let mut out = Vec::new();
        for p in sum["pieces"].as_array()? {
            let mut shapes_out = Vec::new();
            for e in p["shapes"].as_array()? {
                let mut gid = |g: &Value, seed: &mut u64| -> Option<Option<String>> {
                    match g {
                        Value::Null => Some(None),
                        Value::Number(n) => {
                            let k = n.as_f64()?.to_bits() as i64;
                            if let Some((_, id)) = gids.iter().find(|(x, _)| *x == k) {
                                return Some(Some(id.clone()));
                            }
                            let id = format!("grp-{}", crate::edit::new_id(seed));
                            gids.push((k, id.clone()));
                            Some(Some(id))
                        }
                        _ => None,
                    }
                };
                let g = e.get("group").unwrap_or(&Value::Null);
                if let Some(c) = e.get("copy") {
                    let o = list.get(c.as_u64()? as usize)?;
                    let mut k = (*o).clone();
                    let m = k.as_object_mut()?;
                    m.insert("id".into(), crate::edit::new_id(seed).into());
                    for f in ["gen", "parentChainId", "groupId"] {
                        m.shift_remove(f);
                    }
                    if let Some(g) = gid(g, seed)? {
                        m.insert("groupId".into(), g.into());
                    }
                    if let Some(cm) = e.get("cropMm").filter(|v| truthy(Some(v))) {
                        m.insert("cropMm".into(), cm.clone());
                    }
                    shapes_out.push(k);
                    continue;
                }
                let pts = e.get("pts")?.as_array()?;
                let mut q = Vec::with_capacity(pts.len());
                for x in pts {
                    let (a, b) = (x.get(0)?.as_f64()?, x.get(1)?.as_f64()?);
                    q.push(Pt { x: a, y: b });
                }
                let mut extra = obj(e.get("props").unwrap_or(&Value::Null));
                if let Some(g) = gid(g, seed)? {
                    extra.insert("groupId".into(), g.into());
                }
                let mode = e.get("mode").and_then(Value::as_str).unwrap_or("outside");
                shapes_out.push(crate::editcmd::create_polyline(seed, &q, truthy(e.get("closed")), mode, extra));
            }
            out.push(Piece {
                name: p["name"].as_str().unwrap_or("").to_string(),
                region: p["region"].clone(),
                extent: p["extent"].clone(),
                fits: p["fits"] == true,
                shapes: shapes_out,
            });
        }
        Some(out)
    }

    /// Werkzeuge gehören zum Fingerabdruck (tool_info); Laser/Plasma: der Fingerabdruck von splitbeam
    pub fn tool_info(&self, setup: &Value) -> Option<String> {
        if self.beam() {
            return self.beams(setup, false).ok().map(|b| b.fingerprint);
        }
        let l = &self.lib;
        let parts: Vec<String> = l.tools.iter().map(|t| format!("{}:{}", tpl(t.get("id")), jsmath::js_num(cut_diameter(t)))).collect();
        let id = l.tool.and_then(|i| l.tools.get(i)).and_then(|t| t.get("id")).filter(|v| !v.is_null()).map(|v| tpl(Some(v))).unwrap_or_default();
        Some(format!("{}|{}", parts.join(","), id))
    }
    /// splitFingerprint mit tool_info – ändert er sich, sind die Stücke veraltet
    pub fn fingerprint(&self, setup: &Value) -> Option<String> {
        let info = self.tool_info(setup)?;
        let lean: Vec<Value> = self
            .shapes
            .iter()
            .map(|s| match s.as_object() {
                Some(o) if truthy(o.get("img")) => Value::Object(o.iter().filter(|(k, _)| *k != "img").map(|(k, v)| (k.clone(), v.clone())).collect()),
                _ => s.clone(),
            })
            .collect();
        let mut what = vec![Value::Array(lean), setup.get("seams").cloned().unwrap_or(Value::Null), Value::String(info)];
        if let Some(c) = setup.get("cutLayers").filter(|c| c.as_array().is_some_and(|a| !a.is_empty())) {
            what.push(c.clone());
        }
        seamsplit::fingerprint(&linkedcopies::js_json(&Value::Array(what))).ok()
    }

    /// Kennungen der Bibliotheken zurück auf die der Datei (die Formen hier sind umgehängt wie nach dem Öffnen in der
    /// App, im Projekt des Probestücks stehen die der Datei – das Umhängen macht jeder G-Code neu)
    pub fn unmap(&self, p: &Project, out: &mut [Value]) {
        let orig = p.shapes();
        let mut back: Vec<(&str, Value, Value)> = Vec::new();
        for (s, &i) in self.shapes.iter().zip(&self.at) {
            let Some(o) = orig.get(i) else { continue };
            for k in ["toolId", "laserLayerId", "plasmaCutId"] {
                if let (Some(a), Some(b)) = (s.get(k), o.get(k)) {
                    if a != b && !back.iter().any(|(kk, x, _)| *kk == k && x == a) {
                        back.push((k, a.clone(), b.clone()));
                    }
                }
            }
            if let (Some(a), Some(b)) = (s.pointer("/cutData/toolId"), o.pointer("/cutData/toolId")) {
                if a != b && !back.iter().any(|(kk, x, _)| *kk == "cutData" && x == a) {
                    back.push(("cutData", a.clone(), b.clone()));
                }
            }
        }
        if back.is_empty() {
            return;
        }
        for s in out {
            for (k, a, b) in &back {
                let slot = if *k == "cutData" { s.pointer_mut("/cutData/toolId") } else { s.get_mut(*k) };
                if let Some(v) = slot.filter(|v| *v == a) {
                    *v = b.clone();
                }
            }
        }
    }

    /// Laser: Schneid-Ebenen zum Anhaken (laserCutLayers)
    pub fn cut_layers(&self, setup: &Value) -> (Vec<Value>, bool) {
        match self.beams(setup, false) {
            Ok(b) if b.cut_layers.is_object() => (b.cut_layers["list"].as_array().cloned().unwrap_or_default(), b.cut_layers["auto"] == true),
            _ => (Vec::new(), true),
        }
    }
}

/// eine Zeile der Probe-Formen (beamProbe)
fn beam_probe(s: &Value, m: &str) -> Value {
    let mut o = Map::new();
    o.insert("type".into(), "polyline".into());
    o.insert("millingMode".into(), m.into());
    o.insert("closed".into(), true.into());
    o.insert("points".into(), json!([]));
    for k in ["laserLayerId", "plasmaCutId", "laserOverride", "source"] {
        if let Some(v) = s.get(k) {
            o.insert(k.into(), v.clone());
        }
    }
    Value::Object(o)
}
/// BEAM_MODES und dazu die eigene Bearbeitung
fn modes_with(own: &str) -> Vec<String> {
    let mut v: Vec<String> = BEAM_MODES.iter().map(|m| m.to_string()).collect();
    if !v.iter().any(|m| m == own) {
        v.push(own.to_string());
    }
    v
}

/// cutDiameter in toolLibrary.ts
pub fn cut_diameter(t: &Value) -> f64 {
    let d = twosided::js_to_number(t.get("diameter"));
    if ["vbit", "chamfer", "countersink", "drill", "spotdrill", "taper", "roundover", "tslot"].contains(&s_of(t, "type").unwrap_or("")) {
        return d;
    }
    let w = t.get("wearOffset").filter(|v| truthy(Some(v))).map(|v| twosided::js_to_number(Some(v))).unwrap_or(0.0);
    (d - w).max(0.01)
}

/// Bearbeitungen einer Form: sie selbst und die weiteren aus shape.ops (virtuals in seamSplit.ts)
fn virtuals(s: &Value, fallback: f64) -> Vec<Map<String, Value>> {
    let m0 = s_of(s, "millingMode").filter(|m| !m.is_empty()).unwrap_or("outside");
    let mut first = Map::new();
    first.insert("op".into(), json!(-1));
    first.insert("mode".into(), m0.into());
    for (k, v) in [("toolId", s.get("toolId"))] {
        if let Some(v) = v {
            first.insert(k.into(), v.clone());
        }
    }
    first.insert("depth".into(), json!(s.get("millingDepth").and_then(Value::as_f64).filter(|d| d.is_finite()).unwrap_or(fallback)));
    for k in ["finishAllow", "millDir"] {
        if let Some(v) = s.get(k) {
            first.insert(k.into(), v.clone());
        }
    }
    let mut out = vec![first];
    let ops = match s.get("ops") {
        Some(Value::Array(a)) if !a.is_empty() => milljob::ops_of(&json!({ "ops": a })).as_array().cloned().unwrap_or_default(),
        _ => vec![],
    };
    let side = if m0 == "outside" {
        1
    } else if ["inside", "pocket", "drill"].contains(&m0) {
        -1
    } else {
        0
    };
    for (i, o) in ops.iter().enumerate() {
        let mut v = Map::new();
        v.insert("op".into(), json!(i));
        v.insert("mode".into(), o.get("kind").cloned().unwrap_or(Value::Null));
        if let Some(t) = o.get("toolId") {
            v.insert("toolId".into(), t.clone());
        }
        v.insert("depth".into(), o.get("depth").cloned().unwrap_or(Value::Null));
        if truthy(o.get("finishAllow")) {
            v.insert("finishAllow".into(), o["finishAllow"].clone());
        }
        if let Some(d) = o.get("millDir") {
            v.insert("millDir".into(), d.clone());
        }
        let mut x = Map::new();
        for k in ["chamferW"] {
            if let Some(v) = o.get(k) {
                x.insert(k.into(), v.clone());
            }
        }
        x.insert("chamferSide".into(), json!(side));
        for k in ["threadD", "threadLeft", "threadPitch", "threadPasses", "threadSpring"] {
            if let Some(v) = o.get(k) {
                x.insert(k.into(), v.clone());
            }
        }
        if o.get("kind").and_then(Value::as_str) == Some("cbore") {
            x.insert("cboreD".into(), o.get("cboreD").cloned().unwrap_or(Value::Null));
        }
        v.insert("extra".into(), Value::Object(x));
        out.push(v);
    }
    out
}

/// fluteFits(s) ? fluteSettings(s) : null
fn flute(s: &Value) -> Value {
    let on_line = s_of(s, "millingMode").filter(|m| !m.is_empty()).unwrap_or("outside") == "on-line";
    let ty = s_of(s, "type").unwrap_or("");
    let fits = on_line
        && (ty == "line" || ty == "arc" || (ty == "polyline" && !truthy(s.get("closed")) && s.get("points").and_then(Value::as_array).is_some_and(|p| p.len() >= 2)));
    if !fits || s.get("flute") != Some(&Value::Bool(true)) {
        return Value::Null;
    }
    let n = |k: &str, d: f64, lo: f64, hi: f64| s.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).map(|v| v.min(hi).max(lo)).unwrap_or(d);
    json!({ "in": n("fluteIn", 20.0, 0.0, 5000.0), "out": n("fluteOut", 20.0, 0.0, 5000.0), "start": n("fluteStart", 0.0, 0.0, 100.0),
        "end": n("fluteEnd", 0.0, 0.0, 100.0), "linear": s_of(s, "fluteEase") == Some("linear") })
}

/// Antwort von splitbeam für Formen und Probe-Formen
pub struct Beams {
    shapes: Vec<Value>,
    probe: HashMap<String, Value>,
    cut_layers: Value,
    fingerprint: String,
}

/// ein Stück: Name, Fläche (mm), Platzbedarf (mm), passt aufs Bett, Formen (Welt-Pixel, an ihrem Platz in der Zeichnung)
#[derive(Clone, Debug)]
pub struct Piece {
    pub name: String,
    pub region: Value,
    pub extent: Value,
    pub fits: bool,
    pub shapes: Vec<Value>,
}

/// Ergebnis des Teilens: Zusammenfassung von splitpieces (bounds, issues, ok, toolDia, kerfShift, cols, rows …),
/// Verbindungen der Fugen (seamsplit) und die Stücke als Formen
pub struct Split {
    pub sum: Value,
    pub seams: Vec<Value>,
    pub pieces: Vec<Piece>,
}
impl Split {
    pub fn ok(&self) -> bool {
        self.sum["ok"] == true
    }
    pub fn bounds(&self) -> Option<[f64; 4]> {
        let b = &self.sum["bounds"];
        let f = |k: &str| b[k].as_f64();
        Some([f("minX")?, f("minY")?, f("maxX")?, f("maxY")?])
    }
    pub fn issues(&self) -> &[Value] {
        self.sum["issues"].as_array().map(|a| a.as_slice()).unwrap_or(&[])
    }
}

/// Stück an die Bett-Ecke (placeAtCorner): Platzbedarf beginnt bei 0, mit 1 mm Abstand, wenn Luft ist
pub fn place_at_corner(p: &mut Piece, bed: [f64; 2]) -> Result<(), String> {
    if p.extent.is_null() {
        return Ok(());
    }
    let by = seamsplit::parts(&json!({ "op": "corner", "extent": p.extent, "bed": { "w": bed[0], "h": bed[1] } }))?;
    let (dx, dy) = (by["dx"].as_f64().ok_or("corner")?, by["dy"].as_f64().ok_or("corner")?);
    for s in &mut p.shapes {
        shapes::translate_shape(s, dx * PX, dy * PX);
        if let Some(c) = s.get("cropMm").filter(|c| truthy(Some(c))).cloned() {
            let f = |k: &str, d: f64| twosided::js_to_number(c.get(k)) + d;
            s["cropMm"] = json!({ "minX": f("minX", dx), "minY": f("minY", dy), "maxX": f("maxX", dx), "maxY": f("maxY", dy) });
        }
    }
    Ok(())
}

/// Fugen gleichmäßig über den Rahmen (gridSeams)
pub fn grid_seams(b: [f64; 4], cols: f64, rows: f64, like: &Value) -> Vec<Value> {
    seamsplit::grid_seams(&json!({ "minX": b[0], "minY": b[1], "maxX": b[2], "maxY": b[3] }), cols, rows, like)
}

/// eine neue Fuge in die Mitte der größten Lücke (act „addx“/„addy“); None = schon MAX_SEAMS in dieser Richtung
pub fn add_seam(seams: &mut Vec<Value>, axis: &str, b: [f64; 4], like: &Value) -> Option<usize> {
    let same: Vec<f64> = seams.iter().filter(|s| s["axis"] == axis).map(|s| twosided::js_to_number(s.get("pos"))).collect();
    if same.len() >= MAX_SEAMS {
        return None;
    }
    let (lo, hi) = if axis == "x" { (b[0], b[2]) } else { (b[1], b[3]) };
    let mut pos = same;
    pos.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let mut marks = vec![lo];
    marks.extend(pos);
    marks.push(hi);
    let (mut at, mut gap) = ((lo + hi) / 2.0, 0.0);
    for i in 1..marks.len() {
        if marks[i] - marks[i - 1] > gap {
            gap = marks[i] - marks[i - 1];
            at = (marks[i] + marks[i - 1]) / 2.0;
        }
    }
    let mut next = obj(like);
    next.insert("axis".into(), axis.into());
    next.insert("pos".into(), json!(jsmath::js_round(at * 10.0) / 10.0));
    seams.push(Value::Object(next));
    Some(seams.len() - 1)
}

/// Hinweis als Text (issue_text_for in src-ui/splitpw.rs); Längen in mm
pub fn issue_text(tx: &Texts, i: &Value, kind: &str) -> String {
    let len_u = |v: f64, d: usize| format!("{} mm", jsmath::to_fixed(v, d));
    let short = |v: f64, d: usize| jsmath::js_num(jsmath::to_fixed(v, d).parse::<f64>().unwrap_or(f64::NAN));
    let opt = |k: &str, f: &dyn Fn(f64) -> String| match i.get(k) {
        None => String::new(),
        Some(v) => f(twosided::js_to_number(Some(v))),
    };
    let nn = |k: &str, d: Value| match i.get(k) {
        None | Some(Value::Null) => d,
        Some(v) => v.clone(),
    };
    let p = [
        ("seam", jsmath::js_num(twosided::js_to_number(Some(&nn("seam", json!(0)))) + 1.0)),
        ("piece", tpl(Some(&nn("piece", json!(""))))),
        ("n", tpl(Some(&nn("n", json!(0))))),
        ("v", opt("v", &|v| len_u(v, 2))),
        ("w", opt("w", &|v| short(v, 1))),
        ("h", opt("h", &|v| short(v, 1))),
        ("x", opt("x", &|v| short(v, 1))),
        ("y", opt("y", &|v| short(v, 1))),
        ("u", "mm".to_string()),
    ];
    let code = tpl(i.get("code"));
    let key = match (kind != "mill", code.as_str()) {
        (true, "knobSmall") => "knobSmallBeam".to_string(),
        (true, "fingerSmall") => "fingerSmallBeam".to_string(),
        _ => code,
    };
    tx.tv(&format!("seam.i.{key}"), &p)
}

// ------------------------------------------------------------------ Betten

/// Aufteilung eines Bettes (bereinigt wie beim Laden); None = keine
pub fn bed_split(p: &Project, i: usize) -> Option<Value> {
    let raw = p.bed_entry(i)?.get("split")?;
    if !raw.get("seams").is_some_and(Value::is_array) {
        return None;
    }
    seamsplit::clean_split(raw)
}
/// das Bett ist ein Stück: {of, name}
pub fn bed_piece(p: &Project, i: usize) -> Option<(String, String)> {
    let pc = p.bed_entry(i)?.get("piece")?;
    Some((pc.get("of")?.as_str()?.to_string(), tpl(pc.get("name"))))
}
/// Betten mit Stücken dieser Aufteilung
pub fn piece_beds(p: &Project, id: &str) -> Vec<usize> {
    (0..p.beds.len()).filter(|&i| bed_piece(p, i).is_some_and(|(of, _)| of == id)).collect()
}
/// Bett mit dieser Aufteilung (das Original); None = nicht mehr da
pub fn split_source(p: &Project, id: &str) -> Option<usize> {
    (0..p.beds.len()).find(|&i| bed_split(p, i).is_some_and(|s| s["id"] == id))
}

/// Aufteilung des aktiven Bettes setzen bzw. entfernen (bd_set_split): entfernt = Stück-Betten werden normale Betten
pub fn set_split(p: &mut Project, split: Option<Value>) {
    let a = p.active;
    let old = p.bed_entry(a).and_then(|b| b.get("split")).filter(|v| truthy(Some(v))).cloned();
    p.set_bed_field(a, "split", split.clone());
    if split.is_none() {
        if let Some(oid) = old.and_then(|o| o.get("id").cloned()) {
            for i in 0..p.beds.len() {
                if p.bed_entry(i).and_then(|b| b.get("piece")).and_then(|pc| pc.get("of")) == Some(&oid) {
                    p.set_bed_field(i, "piece", None);
                }
            }
        }
    }
}

/// Stücke auf ihre Betten (apply_pieces): vorhandenes Stück-Bett gleichen Namens wird neu gefüllt, sonst kommt ein Bett
/// dazu; Stück-Betten dieser Aufteilung, die es nicht mehr gibt, fallen weg (nicht das aktive). Gibt die Zahl der Stücke
/// und die weggefallenen Betten
pub fn apply_pieces(p: &mut Project, id: &str, list: Vec<(String, Vec<Value>)>) -> (usize, Vec<usize>) {
    let a = p.active;
    let own = p.bed_entry(a).and_then(|b| b.get("name")).and_then(Value::as_str).filter(|n| !n.is_empty()).map(|n| cut16(n, 30));
    let prefix = own.map(|n| format!("{n} ")).unwrap_or_default();
    let mode = p.machine_mode(a).to_string();
    let n = list.len();
    let names: Vec<String> = list.iter().map(|(n, _)| n.clone()).collect();
    for (name, mut shapes) in list {
        let found = (0..p.beds.len()).find(|&i| bed_piece(p, i).is_some_and(|(of, nm)| of == id && nm == name));
        let i = match found {
            Some(i) => i,
            None => p.add_bed(),
        };
        // Stücke sind eigene Formen, keine verknüpften Kopien (stripLinks)
        for s in &mut shapes {
            if let Some(o) = s.as_object_mut() {
                o.shift_remove("link");
                o.shift_remove("linkFrame");
            }
        }
        p.set_bed_field(i, "name", Some(format!("{prefix}{name}").into()));
        p.set_bed_field(i, "mode", Some(mode.clone().into()));
        p.set_bed_field(i, "piece", Some(json!({ "of": id, "name": name })));
        p.set_bed_field(i, "done", Some(false.into()));
        p.set_bed_field(i, "twoSided", None);
        // zeigte das Bett gerade seine Rückseite, lägen die neuen Teile sonst beim Speichern auf der Rückseite
        p.set_back_flag(i, false);
        p.beds[i] = shapes;
    }
    let gone: Vec<usize> = (0..p.beds.len()).filter(|&i| i != a && bed_piece(p, i).is_some_and(|(of, nm)| of == id && !names.contains(&nm))).collect();
    gone.iter().rev().for_each(|&i| p.remove_bed(i));
    (n, gone)
}

/// erste n UTF-16-Zeichen (String.slice(0, n))
fn cut16(s: &str, n: usize) -> String {
    let mut len = 0;
    s.chars()
        .take_while(|c| {
            len += c.len_utf16();
            len <= n
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cases() -> Vec<Value> {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/seam-twins.json")).unwrap();
        serde_json::from_str::<Value>(&text).unwrap().as_array().cloned().unwrap()
    }
    /// Zahlen als Kommazahl vergleichen (0 und 0.0, −0 und 0 sind gleich), Felder ohne Reihenfolge
    fn same(a: &Value, b: &Value, at: &str) -> Result<(), String> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) if x.as_f64() == y.as_f64() => Ok(()),
            // LOOSE (gemessen): Kreis-Punkte der Ringe rechnet die App mit Math.cos/sin von node, das Probestück mit libm
            // (jsmath.rs: etwa 1 von 100 Werten eine letzte Stelle daneben). Alles, was daraus folgt, ist trotzdem gleich
            (Value::Number(x), Value::Number(y)) if LOOSE.iter().any(|l| at.contains(l)) => {
                let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
                if (x - y).abs() <= 1e-12 * y.abs().max(1.0) {
                    Ok(())
                } else {
                    Err(format!("{at}: native {x} vs app {y}"))
                }
            }
            (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
                for (i, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{i}]"))?;
                }
                Ok(())
            }
            (Value::Object(x), Value::Object(y)) if x.len() == y.len() => {
                for (k, p) in x {
                    same(p, y.get(k).ok_or(format!("{at}.{k} missing"))?, &format!("{at}.{k}"))?;
                }
                Ok(())
            }
            _ if a == b => Ok(()),
            _ => Err(format!("{at}: native {} vs app {}", short(a), short(b))),
        }
    }
    /// die einzigen Stellen, die nicht Stelle für Stelle gleich sein müssen
    const LOOSE: [&str; 1] = [".ring["];
    fn short(v: &Value) -> String {
        let s = v.to_string();
        if s.len() > 300 {
            format!("{}…", &s[..300])
        } else {
            s
        }
    }
    /// Kennungen nach erstem Auftreten nummerieren (wie numberIds im Erzeuger)
    fn number_ids(pieces: &mut [Piece]) {
        let (mut ids, mut groups): (HashMap<String, String>, HashMap<String, String>) = (HashMap::new(), HashMap::new());
        for p in pieces {
            for s in &mut p.shapes {
                let id = s["id"].as_str().unwrap_or("").to_string();
                let n = ids.len() + 1;
                let v = ids.entry(id).or_insert(format!("#{n}")).clone();
                s["id"] = v.into();
                if let Some(g) = s.get("groupId").and_then(Value::as_str).map(String::from) {
                    let n = groups.len() + 1;
                    let v = groups.entry(g).or_insert(format!("g#{n}")).clone();
                    s["groupId"] = v.into();
                }
            }
        }
    }

    pub(crate) fn setup_case(c: &Value) -> (Project, Settings, Texts) {
        let settings: HashMap<String, String> = c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
        let Ok(project) = Project::parse(&c["project"].to_string()) else { panic!("project") };
        (project, Settings::from_map(settings), Texts::new(c["lang"].as_str().unwrap()))
    }

    #[test]
    fn twin_seam_split_like_the_app() {
        let mut bad = Vec::new();
        let list = cases();
        assert!(list.len() >= 7);
        for c in &list {
            let name = c["name"].as_str().unwrap();
            let (project, settings, tx) = setup_case(c);
            let kit = Kit::of(&project, &settings, &tx);
            let mut seed = 99u64;
            let mut check = |what: &str, mine: &Value, want: &Value| {
                if let Err(e) = same(mine, want, what) {
                    bad.push(format!("{name}: {e}"));
                }
            };
            let tpl = template(kit.kind, settings.get(store_key(kit.kind)).as_deref());
            check("template", &tpl, &c["template"]);
            let stored = bed_split(&project, project.active);
            let mut setup = stored.clone().unwrap_or(json!({ "id": "new", "seams": [] }));
            let first = kit.compute(&setup, &mut seed).unwrap();
            check("first", &json!({ "bounds": first.sum["bounds"], "issues": first.sum["issues"] }), &c["first"]);
            let mut fit = Value::Null;
            if first.bounds().is_some() && stored.is_none() {
                if let Some(g) = kit.fit_grid(&tpl, &setup) {
                    setup["seams"] = g["seams"].clone();
                    fit = g;
                }
            }
            check("fit", &fit, &c["fit"]);
            let mut even = Value::Null;
            if let (Some(e), Some(b)) = (c["grid"].as_array(), first.bounds()) {
                let like = setup["seams"].get(0).cloned().unwrap_or(tpl.clone());
                let g = grid_seams(b, e[0].as_f64().unwrap(), e[1].as_f64().unwrap(), &like);
                setup["seams"] = json!(g);
                even = json!(g);
            }
            check("even", &even, &c["even"]);
            check("setup", &setup, &c["setup"]);
            check("job", &kit.job(&setup["seams"], &setup).unwrap(), &c["job"]);
            let r = kit.compute(&setup, &mut seed).unwrap();
            let pieces: Vec<Value> = r.sum["pieces"].as_array().unwrap().iter().map(|p| json!({ "name": p["name"], "col": p["col"], "row": p["row"], "fits": p["fits"], "extent": p["extent"] })).collect();
            let seams: Vec<Value> = r.seams.iter().map(|l| json!({ "index": l["index"], "line": l["line"], "rho": l["profile"]["rho"] })).collect();
            let s = &r.sum;
            check(
                "result",
                &json!({ "cols": s["cols"], "rows": s["rows"], "ok": s["ok"], "toolDia": s["toolDia"], "kind": s["kind"], "kerfShift": s["kerfShift"],
                    "bounds": s["bounds"], "issues": s["issues"], "pieces": pieces, "seams": seams }),
                &c["result"],
            );
            let mut placed = r.pieces.clone();
            for p in &mut placed {
                place_at_corner(p, kit.bed).unwrap();
            }
            number_ids(&mut placed);
            let pj: Vec<Value> = placed.iter().map(|p| json!({ "name": p.name, "shapes": p.shapes })).collect();
            check("pieces", &json!(pj), &c["pieces"]);
            check("toolInfo", &json!(kit.tool_info(&setup)), &c["toolInfo"]);
            check("fingerprint", &json!(kit.fingerprint(&setup)), &c["fingerprint"]);
            if kit.kind != "mill" {
                check("beamJob", &kit.beam_job(&setup), &c["beamJob"]);
            }
        }
        assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.join("\n"));
    }
}
