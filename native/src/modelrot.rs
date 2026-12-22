//! 3D-FRÄSEN EINES MODELLS MIT DREHACHSE – die Rechnung ohne Oberfläche, Schritt für Schritt wie src-ui/c3dh.rs:
//! - Warnungen (runder Rohling, Modell zu dick, Kern, mehrere Seiten nur mit A, Steuerung passt nicht),
//! - Modell auf die Achse legen (rotary3d.rs mesh_for_rotary, Achse und Länge aus dem Fenster),
//! - RUNDUM (compute_wrap): je Werkzeug ein Höhenfeld (cam3d.rs rotary_field) mit Punktabstand und Winkelzahl wie dort,
//!   daraus die Bahnen (rotary3d.rs, Auftrag „wrap“), G-Code (gcode3d „wrap“) und die Umrechnung Y → A (gcodefinish.rs,
//!   Schritt „Drehachse“ wie applyRotary(…, "internal")); das letzte Höhenfeld zeigt das Ergebnis auf dem Zylinder,
//! - MEHRERE SEITEN (compute_index): Modell je Seite gedreht (rotate_x), je Seite ein normaler Auftrag an cam3d.rs von oben,
//!   Höhen auf die Oberkante des runden Rohteils, A je Seite; G-Code „index“, Achse entlang Y: X/Y auf die Maschine drehen.
//! Zwillings-Test: tests/fixtures/model-rot-twins.json (native/tests/model-rot-fixtures.ts).
use crate::gcode::js_roundtrip;
use crate::gcodesim::{mn, mx};
use crate::jobtext::{js_number, js_string};
use crate::jsmath::{js_round, to_fixed};
use crate::modelcam::{self as mc, MCam};
use crate::reliefcam::{self as rc, GcCtx};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::{cam3d, gcode3d, gcodefinish, rotary3d};
use serde_json::{json, Value};
use std::f64::consts::PI;

/// Einstellung der Drehachse, wie das Fenster sie braucht (rotary in rotary.ts)
#[derive(Clone, Debug)]
pub struct RotSet {
    pub on: bool,
    pub axis: String,
    pub diameter: f64,
    /// Durchmesser so, wie er gespeichert ist (für den Text)
    pub dia_text: String,
    pub shape: String,
    pub along: String,
    pub reverse: bool,
    /// rotaryCheck().block (Fräse)
    pub block: Option<String>,
    /// Schritt „Drehachse“ für gcode_finish (rotaryStep(…, "internal"))
    pub step: Value,
}

impl RotSet {
    pub fn load(st: &Settings, tx: &Texts) -> RotSet {
        let v = crate::rpjob::rotary_load(st);
        let s = |k: &str| v.get(k).map(js_string).unwrap_or_default();
        let r = crate::gcodesteps::Rotary::load(st);
        let mut step = r.step(false, tx);
        step["options"]["input"] = json!("internal");
        RotSet {
            on: v.get("on") == Some(&json!(true)),
            axis: s("axis"),
            diameter: js_number(v.get("diameter")),
            dia_text: s("diameter"),
            shape: s("shape"),
            along: s("along"),
            reverse: v.get("reverse") == Some(&json!(true)),
            block: r.check(false, None, tx).0,
            step,
        }
    }
    pub fn r(&self) -> f64 {
        self.diameter / 2.0
    }
}

/// Hinweis unter der Drehachsen-Auswahl (rhint in c3dh.rs)
pub fn hint(m: &MCam, rs: &RotSet, tx: &Texts) -> String {
    match m.s("rmode").as_str() {
        "flat" => String::new(),
        md => {
            let mut s = tx.t(if md == "wrap" { "r3d.hintWrap" } else { "r3d.hintIndex" });
            if rs.along == "y" {
                s += &format!(" {}", tx.t("r3d.hintAlongY"));
            }
            s
        }
    }
}

/// Warnungen mit Drehachse (warnings in c3dh.rs); max_r = größter Abstand des Modells von der Achse
pub fn warnings(m: &MCam, rs: &RotSet, max_r: f64, tx: &Texts) -> Vec<String> {
    if rs.shape != "round" {
        let nm = tx.t(&format!("rot.shape.{}", rs.shape));
        return vec![tx.tv("r3d.needRound", &[("name", nm)])];
    }
    let mut w = vec![];
    let r = rs.r();
    if max_r > r + 1e-6 {
        w.push(tx.tv("r3d.warnBig", &[("d", to_fixed(max_r * 2.0, 1)), ("s", rs.dia_text.clone())]));
    }
    if m.n("rcore") / 2.0 >= r {
        w.push(tx.t("r3d.warnCore"));
    }
    if m.rot() == "index" && rs.axis != "a" {
        w.push(tx.t("r3d.needA"));
    }
    if let Some(b) = &rs.block {
        w.push(b.clone());
    }
    w
}

/// Warnungen, bei denen nicht gerechnet wird (compute_inner): eckiger Rohling, A fehlt, Kern zu dick, Steuerung passt nicht
pub fn blocking(m: &MCam, rs: &RotSet) -> bool {
    rs.shape != "round" || (m.rot() == "index" && rs.axis != "a") || m.n("rcore") / 2.0 >= rs.r() || rs.block.is_some()
}

/// Schlüssel für das Modell auf der Achse (rm_key): neu, wenn Achse oder Länge sich ändert
pub fn mesh_key(m: &MCam) -> String {
    format!("{}|{}", m.s("raxis"), m.s("rlen"))
}

/// Modell auf der Drehachse: Dreiecke, größter Radius, Maßstab
pub fn mesh(m: &MCam) -> (Vec<f32>, f64, f64) {
    let pos: Vec<f32> = m.pos.iter().map(|v| *v as f32).collect();
    rotary3d::mesh_for_rotary(&pos, js_number(m.o.get("raxis")), mx(0.1, m.n("rlen")))
}

/// Auftrag für ein Höhenfeld (spec in compute_wrap) mit seinen Maßen
#[derive(Clone, Debug)]
pub struct Field {
    pub spec: Value,
    pub x0: f64,
    pub dx: f64,
    pub nx: f64,
    pub nt: f64,
}

impl Field {
    pub fn job(&self) -> Result<cam3d::RotaryJob, String> {
        serde_json::from_value(self.spec.clone()).map_err(|e| e.to_string())
    }
    fn head(&self) -> serde_json::Map<String, Value> {
        let mut o = serde_json::Map::new();
        for (k, v) in [("x0", self.x0), ("dx", self.dx), ("nx", self.nx), ("nt", self.nt)] {
            o.insert(k.into(), json!(v));
        }
        o
    }
}

/// das Feld für ein Werkzeug: Punktabstand ¼ Radius (0,1 … 0,5 mm), Zeilen nach dem Bahnabstand, höchstens 4 Mio. Punkte
fn field(m: &MCam, tool: &Value, line_gap: Option<f64>, allowance: f64, r: f64, core: f64) -> Field {
    let c = 2.0 * PI * r;
    let d = if tool.get("type").and_then(Value::as_str) == Some("taper") { rc::step_dia(tool) } else { rc::cut_diameter(tool) };
    let rr = d / 2.0;
    let rlen = m.n("rlen");
    let mut dx = mn(0.5, mx(0.1, rr / 4.0));
    let mut nt = mx(36.0, (c / mx(0.05, line_gap.unwrap_or(dx))).ceil());
    let mut nx = (rlen / dx).ceil() + 1.0;
    while nx * nt > 4e6 {
        if line_gap.is_none() {
            nt = (nt * 0.8).ceil();
        }
        dx *= 1.25;
        nx = (rlen / dx).ceil() + 1.0;
    }
    dx = rlen / (nx - 1.0);
    let mut spec = rc::cutter_shape(tool);
    for (k, v) in [("allowance", allowance), ("x0", 0.0), ("dx", dx), ("nx", nx), ("nt", nt), ("core", core)] {
        spec.insert(k.into(), json!(v));
    }
    Field { spec: js_roundtrip(Value::Object(spec)), x0: 0.0, dx, nx, nt }
}

/// Rundum: die Höhenfelder für Schruppen und Schlichten (was eingeschaltet ist)
pub fn wrap_fields(m: &MCam, tools: &[Value], rs: &RotSet) -> (Option<Field>, Option<Field>) {
    let r = rs.r();
    let core = mx(0.0, m.n("rcore") / 2.0);
    let rough = mc::op(m, tools, true).and_then(|_| rc::tool(tools, &m.v("roughTool")).cloned()).map(|t| {
        let gap = mn(m.n("roughOver"), 0.9 * rc::cut_diameter(&t) / 2.0);
        field(m, &t, Some(gap), mx(0.0, m.n("allow")), r, core)
    });
    let finish = mc::op(m, tools, false).and_then(|_| rc::tool(tools, &m.v("finishTool")).cloned()).map(|t| {
        let gap = if m.s("rdir") == "x" { Some(m.n("finishOver")) } else { None };
        field(m, &t, gap, 0.0, r, core)
    });
    (rough, finish)
}

/// Auftrag „wrap“ an rotary3d.rs (Kopf wie in compute_wrap)
pub fn wrap_head(m: &MCam, rs: &RotSet, rough: Option<&Field>, finish: Option<&Field>) -> Value {
    let core = mx(0.0, m.n("rcore") / 2.0);
    let mut head = serde_json::Map::new();
    head.insert("kind".into(), json!("wrap"));
    head.insert("r".into(), json!(rs.r()));
    if let Some(f) = rough {
        let mut o = f.head();
        o.insert("stepDown".into(), m.v("roughDown"));
        o.insert("core".into(), json!(core));
        o.insert("tol".into(), json!(0.01));
        head.insert("rough".into(), Value::Object(o));
    }
    if let Some(f) = finish {
        let mut o = f.head();
        o.insert("dir".into(), m.v("rdir"));
        o.insert("stepOver".into(), m.v("finishOver"));
        o.insert("tol".into(), m.v("tol"));
        o.insert("levelStep".into(), if rough.is_some() { json!(0) } else { m.v("finishDown") });
        head.insert("finish".into(), Value::Object(o));
    }
    js_roundtrip(Value::Object(head))
}

/// Antwort von rotary3d.rs (run_raw) in Bahnen (pathsFromRaw)
fn paths_from_raw(b: &[u8]) -> Result<Vec<gcode3d::Path>, String> {
    let n = u32::from_le_bytes(b.get(..4).ok_or("rotary3d_run: broken answer")?.try_into().map_err(|_| "rotary3d_run: broken answer")?) as usize;
    if n % 4 != 0 || 4 + n > b.len() || (b.len() - 4 - n) % 4 != 0 {
        return Err("rotary3d_run: broken answer".into());
    }
    let head: Value = serde_json::from_slice(&b[4..4 + n]).map_err(|e| e.to_string())?;
    let data: Vec<f32> = b[4 + n..].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let mut at = 0;
    let mut out = vec![];
    for p in head["paths"].as_array().ok_or("rotary3d_run: broken paths")? {
        let k = p["n"].as_u64().unwrap_or(0) as usize;
        let pts = data.get(at..at + k).ok_or("rotary3d_run: broken paths")?.to_vec();
        at += k;
        out.push(gcode3d::Path { kind: p["kind"].as_f64().unwrap_or(0.0) as u32, layer: p["layer"].as_f64().unwrap_or(0.0) as u32, top: p["top"].as_f64().unwrap_or(0.0), a: f64::NAN, pts });
    }
    if at != data.len() {
        return Err("rotary3d_run: broken paths".into());
    }
    Ok(out)
}

/// Rundum: Bahnen aus den Höhenfeldern (erst Schruppen, dann Schlichten)
pub fn wrap_paths(head: &Value, data: &[f32]) -> Result<Vec<gcode3d::Path>, String> {
    let h: rotary3d::Head = serde_json::from_value(head.clone()).map_err(|e| e.to_string())?;
    paths_from_raw(&rotary3d::run_raw(&h, data)?)
}

/// Rundum: G-Code der Bahnen (intern, Achse entlang X), dann Y → A wie applyRotary(…, "internal"). Err = Meldung
pub fn wrap_gcode(paths: &[gcode3d::Path], m: &MCam, tools: &[Value], rs: &RotSet, name: &str, g: &GcCtx, tx: &Texts) -> Result<String, String> {
    let flat = rc::gcode_ex(paths, &mc::as_cam(m), tools, name, g, tx, &mc::extra(m, tools, "wrap"))?;
    let steps: gcodefinish::Steps = serde_json::from_value(js_roundtrip(json!({ "rotary": rs.step }))).map_err(|e| e.to_string())?;
    let r = gcodefinish::finish(flat, &steps);
    match r["gcode"].as_str() {
        Some(g) => Ok(g.to_string()),
        None => {
            let e = &r["rotaryError"];
            Err(match e["error"].as_str() {
                Some(k) => tx.tv(&format!("rot.err.{k}"), &[("n", js_string(&e["line"]))]),
                None => tx.tv("gcw.rustNo", &[("why", "gcode_finish".into())]),
            })
        }
    }
}

/// Fräsergebnis rundum: Höhenraster auf der Abwicklung aus dem letzten Höhenfeld (Vorschau „preview“)
pub fn wrap_preview(f: &Field, h: &[f32], r: f64) -> crate::carvesim::CarveResult {
    let rf = rotary3d::RField { x0: f.x0, dx: f.dx, nx: f.nx as usize, nt: f.nt as usize, h };
    let (p, hh) = rotary3d::field_preview(&rf, r);
    crate::carvesim::CarveResult { nx: p.nx as usize, ny: p.ny as usize, x0: p.x0, y0: p.y0, cell: p.cell, h: hh, min_z: p.min_z, moves: p.moves as usize }
}

/// Mehrere Seiten: Winkel der Seiten (Array.from({ length: n }) – NaN und negative Werte ergeben 0 Seiten)
pub fn index_degs(m: &MCam) -> (f64, Vec<f64>) {
    let n = js_round(m.n("rsides"));
    let nn = if n > 0.0 { n.min(1e6) as usize } else { 0 };
    (n, (0..nn).map(|k| (k as f64 * 360.0) / n).collect())
}

/// eine Seite: Nummer, Winkel, gedrehtes Modell, Oberkante und der Auftrag an cam3d.rs
#[derive(Clone, Debug)]
pub struct Side {
    pub k: usize,
    pub deg: f64,
    pub tris: Vec<f32>,
    pub top: f64,
    pub job: Value,
}

/// Mehrere Seiten: je Seite das gedrehte Modell und sein Auftrag; Seiten, auf denen das Modell nicht über den Kern reicht, fehlen
pub fn index_sides(m: &MCam, tools: &[Value], rs: &RotSet, base: &[f32]) -> Vec<Side> {
    let r = rs.r();
    let core = mx(0.0, m.n("rcore") / 2.0);
    let (_, degs) = index_degs(m);
    let mut out = vec![];
    for (k, &a) in degs.iter().enumerate() {
        let p = rotary3d::rotate_x(base, a);
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut i = 0;
        while i < p.len() {
            for q in 0..3 {
                let v = p.get(i + q).map_or(f64::NAN, |v| *v as f64);
                lo[q] = mn(lo[q], v);
                hi[q] = mx(hi[q], v);
            }
            i += 3;
        }
        let top = hi[2];
        if top <= core {
            continue;
        }
        let mut j = mc::cam_job(m, tools, None);
        let place = json!({ "x0": lo[0], "y0": lo[1], "sizeX": hi[0] - lo[0], "sizeY": hi[1] - lo[1], "height": top - lo[2] });
        j["margin"] = json!(true);
        j["place"] = place;
        j["stockTop"] = json!(mx(0.0, r - top));
        j["floor"] = json!(mn(-0.01, core - top));
        j["bounds"] = json!([0.0, -r, m.n("rlen"), r]);
        out.push(Side { k, deg: a, tris: p, top, job: js_roundtrip(j) });
    }
    out
}

/// Bahnen einer Seite: Höhen von der Modell-Oberkante auf Z 0 = Oberkante des runden Rohteils, A = Winkel der Seite
pub fn index_paths(s: &Side, rs: &RotSet, paths: &[cam3d::Path]) -> Vec<gcode3d::Path> {
    let dz = s.top - rs.r();
    let a = if rs.reverse && s.deg != 0.0 && !s.deg.is_nan() { -s.deg } else { s.deg };
    let mut out = rc::to_gcode_paths(paths);
    for p in out.iter_mut() {
        for z in p.pts.iter_mut().skip(2).step_by(3) {
            *z = (*z as f64 + dz) as f32;
        }
        p.top += dz;
        p.a = a;
    }
    out
}

/// alle Seiten: erst alles Schruppen, dann alles Schlichten
pub fn index_merge(per_side: Vec<Vec<gcode3d::Path>>) -> Vec<gcode3d::Path> {
    let (mut rough, mut fin) = (vec![], vec![]);
    for p in per_side.into_iter().flatten() {
        if p.kind == 0 {
            rough.push(p)
        } else {
            fin.push(p)
        }
    }
    rough.extend(fin);
    rough
}

/// Mehrere Seiten: G-Code „index“; Achse entlang Y: X/Y um 90° auf die Maschine drehen
pub fn index_gcode(paths: &[gcode3d::Path], m: &MCam, tools: &[Value], rs: &RotSet, name: &str, g: &GcCtx, tx: &Texts) -> Result<String, String> {
    let gc = rc::gcode_ex(paths, &mc::as_cam(m), tools, name, g, tx, &mc::extra(m, tools, "index"))?;
    if rs.along == "y" {
        let lines: Vec<String> = gc.split('\n').map(String::from).collect();
        return Ok(crate::rotarywrap::remap_axes(&lines, true).join("\n"));
    }
    Ok(gc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> Vec<Value> {
        vec![
            json!({ "id": "a1", "name": "Flat 6 mm", "type": "endmill", "diameter": 6, "flutes": 2, "stepZ": 2, "feedrate": 1500, "rpm": 16000 }),
            json!({ "id": "b3", "name": "Ball 3 mm", "type": "ball", "diameter": 3, "flutes": 2, "stepZ": 0.8, "feedrate": 1200, "rpm": 18000 }),
        ]
    }
    fn rs(st: &str) -> RotSet {
        let s = Settings::from_map([("cnc_craft_rotary".to_string(), st.to_string())].into_iter().collect());
        RotSet::load(&s, &Texts::new("en"))
    }

    #[test]
    fn warnings_and_fields() {
        let t = tools();
        let tx = Texts::new("en");
        let pos: Vec<f32> = crate::modelcore::tests::cube(0.0, 0.0, 0.0, 60.0, 20.0, 16.0).into_iter().flatten().collect();
        let mut m = mc::defaults(&pos, &t, None);
        m.rot_on = true;
        m.set("rmode", json!("index"));
        let r = rs(r#"{"on":true,"diameter":20,"axis":"y"}"#);
        let (_, max_r, _) = mesh(&m);
        let w = warnings(&m, &r, max_r, &tx);
        // Modell dicker als der Stab, Kern ok, mehrere Seiten ohne A
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(blocking(&m, &r));
        let r = rs(r#"{"on":true,"diameter":40,"axis":"a"}"#);
        assert!(!blocking(&m, &r));
        assert_eq!(r.step["options"]["input"], json!("internal"));
        let sq = rs(r#"{"on":true,"diameter":40,"axis":"a","shape":"rect"}"#);
        assert_eq!(warnings(&m, &sq, max_r, &tx).len(), 1);
        // zwei Seiten bei 0° und 180°, je mit eigenem Auftrag
        let (base, _, _) = mesh(&m);
        let sides = index_sides(&m, &t, &r, &base);
        assert_eq!(sides.len(), 2);
        assert_eq!(sides[1].deg, 180.0);
        assert_eq!(sides[0].job["margin"], json!(true));
        assert!(serde_json::from_value::<cam3d::Job>(sides[0].job.clone()).is_ok());
        // rundum: Felder für beide Werkzeuge, ganze Zahlen für nx/nt
        m.set("rmode", json!("wrap"));
        let (a, b) = wrap_fields(&m, &t, &r);
        let (a, b) = (a.unwrap(), b.unwrap());
        assert!(a.job().is_ok() && b.job().is_ok());
        // grobes Werkzeug 6 mm: dx = min(0.5, r/4) = 0.5
        assert_eq!(a.nx, (60.0f64 / 0.5).ceil() + 1.0);
        let h = wrap_head(&m, &r, Some(&a), Some(&b));
        assert!(serde_json::from_value::<rotary3d::Head>(h).is_ok());
    }
}

/// ZWILLINGE: Höhenfelder, Bahnen-Auftrag und G-Code rundum / von mehreren Seiten gegen die App
/// (tests/fixtures/model-rot-twins.json, geschrieben von native/tests/model-rot-fixtures.ts mit dem Code der App)
#[cfg(test)]
mod twins {
    use super::*;
    use crate::gcode::Job;
    use crate::project::Project;

    /// Höhenfeld wie der Ersatz für cam3d_rotary im Fixture-Skript
    fn fake_field(f: &Field, r: f64, k: usize) -> Vec<f32> {
        let n = (f.nx * f.nt) as usize;
        (0..n).map(|i| (r - 1.5 - ((i * 7 + k * 3) % 11) as f64 * 0.25) as f32).collect()
    }

    #[test]
    fn model_rot_like_the_app() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/model-rot-twins.json")).expect("recorded results in native/tests/fixtures");
        let all: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(all.len() >= 4);
        let mut bad: Vec<String> = vec![];
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let st = Settings::from_map(c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect());
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let project = Project::empty();
            let job = Job { project: &project, settings: &st, tx: &tx, grbl: None };
            let tools = job.tools_now();
            let pos: Vec<f32> = c["pos"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect();
            let mut m = mc::defaults(&pos, &tools, None);
            m.o = c["o"].as_object().unwrap().clone();
            m.rot_on = true;
            let rs = RotSet::load(&st, &tx);
            let file = c["file"].as_str().unwrap();
            let change = |n: usize, t: bool, f: bool| job.tool_change(n, t, f);
            let g = GcCtx { table: false, foreign: false, spindle: "M3", own: None, mill_spindle: None, change: &change };
            let (mesh_tris, max_r, _) = mesh(&m);
            if js_roundtrip(json!(max_r)) != c["maxR"] {
                bad.push(format!("{name}: maxR {max_r} / app {}", c["maxR"]));
            }
            let gc = if m.rot() == "wrap" {
                let (a, b) = wrap_fields(&m, &tools, &rs);
                let specs: Vec<Value> = [&a, &b].iter().filter_map(|f| f.as_ref().map(|f| f.spec.clone())).collect();
                if json!(specs) != c["specs"] {
                    bad.push(format!("{name}: field jobs {specs:?} / app {}", c["specs"]));
                }
                let mut data = vec![];
                let mut k = 0;
                for f in [&a, &b].into_iter().flatten() {
                    data.extend(fake_field(f, rs.r(), k));
                    k += 1;
                }
                let head = wrap_head(&m, &rs, a.as_ref(), b.as_ref());
                if head != c["head"] {
                    bad.push(format!("{name}: head {head} / app {}", c["head"]));
                }
                let paths = wrap_paths(&head, &data).unwrap();
                if paths.len() as u64 != c["n"].as_u64().unwrap() {
                    bad.push(format!("{name}: {} paths / app {}", paths.len(), c["n"]));
                }
                wrap_gcode(&paths, &m, &tools, &rs, file, &g, &tx)
            } else {
                let sides = index_sides(&m, &tools, &rs, &mesh_tris);
                let jobs: Vec<Value> = sides.iter().map(|s| s.job.clone()).collect();
                if json!(jobs) != c["jobs"] {
                    bad.push(format!("{name}: side jobs differ\n{}\napp {}", json!(jobs), c["jobs"]));
                }
                let fake = c["sidePaths"].as_array().unwrap();
                let per: Vec<Vec<gcode3d::Path>> = sides
                    .iter()
                    .zip(fake)
                    .map(|(s, list)| {
                        let p: Vec<cam3d::Path> = list
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|q| cam3d::Path {
                                kind: q["kind"].as_u64().unwrap() as u32,
                                layer: q["layer"].as_u64().unwrap() as u32,
                                top: q["top"].as_f64().unwrap(),
                                pts: q["pts"].as_array().unwrap().chunks(3).map(|p| [0, 1, 2].map(|k| p[k].as_f64().unwrap())).collect(),
                            })
                            .collect();
                        index_paths(s, &rs, &p)
                    })
                    .collect();
                index_gcode(&index_merge(per), &m, &tools, &rs, file, &g, &tx)
            };
            match (gc, c["gcode"].as_str()) {
                (Ok(a), Some(b)) if a != b => {
                    let at = a.lines().zip(b.lines()).position(|(x, y)| x != y);
                    bad.push(format!("{name}: G-code differs at line {at:?}: {:?} / app {:?}", at.and_then(|i| a.lines().nth(i)), at.and_then(|i| b.lines().nth(i))));
                }
                (Err(e), Some(_)) => bad.push(format!("{name}: no G-code ({e})")),
                (Ok(_), None) => bad.push(format!("{name}: G-code, app refused {}", c["error"])),
                (Err(e), None) => {
                    if json!(e) != c["error"] {
                        bad.push(format!("{name}: error {e} / app {}", c["error"]));
                    }
                }
                _ => {}
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
