//! 3D-FRÄSEN EINES MODELLS – die Rechnung des Fensters ohne Oberfläche, Schritt für Schritt wie src-ui/c3dh.rs (flach):
//! Startwerte aus dem Modell (cam3d_open), gemerkte Werte (`cnc_craft_cam3d`, dieselbe Einstellung wie die App), Eingaben mit
//! ihren Grenzen, Warnungen (zu dick, Schneidenlänge, Hinterschnitt, zwei Seiten), der Auftrag an `cam3d.rs` samt
//! Restbearbeitung (rest) und – von beiden Seiten – die Seite aus `twoside3d.rs` mit Haltestegen und Passstift-Löchern.
//! Der G-Code kommt wie beim Relief aus `core/src/gcode3d.rs` (reliefcam::gcode).
//! Dazu wie in der App: nur gewählte Flächen (Dreiecks-Nummern aus dem 3D-Bild, facepick.rs), Gravieren der gewählten
//! Formen der Zeichnung auf die geschlichtete Fläche (cam3dmore.rs) und die Drehachse (rundum / mehrere Seiten: modelrot.rs).
//! Neu gegenüber der App: das fertige Teil mit Haltestegen aus der Platte schneiden (cam3dcut.rs).
//! Ein Relief (reliefwin.rs) öffnet dasselbe Fenster (`relief_defaults`): eigene Lage und Materialdicke, nur im Rechteck,
//! eigene Warnungen, kein Fräsen von beiden Seiten.
//! Zwillings-Tests: `tests/fixtures/model-cam-twins.json` (native/tests/model-cam-fixtures.ts), fürs Relief in reliefcam.rs.
use crate::gcode::{js_roundtrip, truthy};
use crate::gcodesim::mx;
use crate::jobtext::{js_number, js_string};
use crate::jsmath::{js_num, to_fixed};
use crate::relief::HeightField;
use crate::reliefcam::{self as rc, Cam};
use crate::texts::Texts;
use crate::twoside3d::{self, Two};
use crate::{cam3d, gcode3d};
use serde_json::{json, Map, Value};

/// Zahlenfelder des Fensters: Schlüssel, Text, Schritt, Einheit (wie in cam3dw.rs)
pub const NUMS: [(&str, &str, f64, &str); 33] = [
    ("x0", "c3d.posX", 0.1, "mm"),
    ("y0", "c3d.posY", 0.1, "mm"),
    ("sizeX", "c3d.sizeX", 0.1, "mm"),
    ("sizeY", "c3d.sizeY", 0.1, "mm"),
    ("height", "c3d.height", 0.1, "mm"),
    ("thick", "c3d.thick", 0.1, "mm"),
    ("roughDown", "c3d.stepDown", 0.1, "mm"),
    ("roughOver", "c3d.stepOver", 0.1, "mm"),
    ("allow", "c3d.allow", 0.05, "mm"),
    ("finishOver", "c3d.stepOver", 0.05, "mm"),
    ("tol", "c3d.tol", 0.005, "mm"),
    ("finishDown", "c3d.stepDown", 0.1, "mm"),
    ("angle", "c3d.angle", 5.0, "°"),
    ("under", "c3d.twoUnder", 0.1, "mm"),
    ("part", "c3d.twoPart", 0.1, "mm"),
    ("tabW", "c3d.twoTabW", 0.5, "mm"),
    ("tabH", "c3d.twoTabH", 0.5, "mm"),
    ("pinDia", "c3d.twoPin", 0.1, "mm"),
    ("pinDepth", "c3d.twoPinDepth", 0.5, "mm"),
    ("slopeMin", "c3d.slopeMin", 5.0, "°"),
    ("slopeMax", "c3d.slopeMax", 5.0, "°"),
    ("rlen", "r3d.len", 0.1, "mm"),
    ("rcore", "r3d.core", 0.1, "mm"),
    ("rsides", "r3d.sides", 1.0, ""),
    ("fang", "c3d.facesAngle", 1.0, "°"),
    ("fmore", "c3d.facesMore", 0.5, "mm"),
    ("engraveDepth", "c3d.engraveDepth", 0.05, "mm"),
    ("engraveDown", "c3d.stepDown", 0.05, "mm"),
    ("cutDown", "c3d.stepDown", 0.1, "mm"),
    ("cutThrough", "nat.cut3.through", 0.1, "mm"),
    ("cutTabs", "nat.cut3.tabs", 1.0, ""),
    ("cutTabW", "nat.cut3.tabW", 0.5, "mm"),
    ("cutTabH", "nat.cut3.tabH", 0.5, "mm"),
];

/// Fräser, mit denen sich ein Teil senkrecht ausschneiden lässt
pub const CUT_TYPES: [&str; 2] = ["endmill", "bullnose"];
/// höchstens so viele Stege je Umriss
const MAX_TABS: f64 = 24.0;

/// `+v.toFixed(2)`
fn fix2(v: f64) -> f64 {
    to_fixed(v, 2).parse().unwrap_or(f64::NAN)
}
fn jv(v: f64) -> Value {
    crate::picture::jn(v)
}

/// Was ein Relief mitbringt (`relief` in cam3d_open)
#[derive(Clone, Debug)]
pub struct Relief {
    /// volles Höhenfeld für die Detail-Warnung
    field: HeightField,
    /// kleine Dreiecke fürs Bild (mit Seitenwänden und Boden)
    pub preview: Vec<f32>,
    /// Lage, Außenkante und Art, wie sie gespeichert waren – die gehören zum nächsten STL (keep_saved)
    saved: Map<String, Value>,
    /// letzte Rechnung der Detail-Warnung
    loss: Option<(String, f64, f64)>,
}

/// Werte des Fensters wie das Objekt `o` der App (Reihenfolge wie in cam3d_open)
#[derive(Clone, Debug)]
pub struct MCam {
    pub o: Map<String, Value>,
    /// Dreiecke des Modells (in Blickrichtung), Ausdehnung
    pub pos: Vec<f64>,
    pub lo: [f64; 3],
    pub hi: [f64; 3],
    pub span: [f64; 3],
    /// verdeckte Dreiecke (einmal gesucht – die Fläche folgt der Größe)
    pub uc: Option<Vec<u32>>,
    /// Drehachse eingeschaltet (cnc_craft_rotary „on“): nur dann zählt `rmode`
    pub rot_on: bool,
    /// Some = das Fenster gehört zu einem Relief
    pub relief: Option<Relief>,
}

impl MCam {
    pub fn n(&self, k: &str) -> f64 {
        js_number(self.o.get(k))
    }
    pub fn b(&self, k: &str) -> bool {
        truthy(self.o.get(k))
    }
    pub fn s(&self, k: &str) -> String {
        self.o.get(k).map(js_string).unwrap_or_default()
    }
    pub fn v(&self, k: &str) -> Value {
        self.o.get(k).cloned().unwrap_or(Value::Null)
    }
    pub fn set(&mut self, k: &str, v: Value) {
        self.o.insert(k.into(), v);
    }
    /// „Rundum“/„mehrere Seiten“ nur mit eingeschalteter Drehachse (rot in c3dh.rs)
    pub fn rot(&self) -> String {
        if self.rot_on {
            self.s("rmode")
        } else {
            "flat".into()
        }
    }
    pub fn flat(&self) -> bool {
        self.rot() == "flat"
    }
    /// gemerkt wird das ganze Objekt (save_ in c3dh.rs)
    pub fn stored_text(&self) -> String {
        let mut o = self.o.clone();
        if let Some(r) = &self.relief {
            o.extend(r.saved.clone());
        }
        js_roundtrip(Value::Object(o)).to_string()
    }
    fn tool<'a>(&self, tools: &'a [Value], k: &str) -> Option<&'a Value> {
        let id = self.v(k);
        rc::tool(tools, &id)
    }
    fn at(&self) -> [f64; 5] {
        ["x0", "y0", "sizeX", "sizeY", "height"].map(|k| self.n(k))
    }
    /// Vorschlag: Modell mittig im Material, Trennhöhe in seiner Mitte
    fn two_defaults(&mut self) {
        let (h, t) = (self.n("height"), self.n("thick"));
        let under = mx(0.0, (t - h) / 2.0);
        self.set("under", jv(fix2(under)));
        self.set("part", jv(fix2(under + h / 2.0)));
    }
    /// Werte vom Werkzeug (tool_defaults)
    pub fn tool_defaults(&mut self, tools: &[Value], rough: bool) {
        if rough {
            if let Some(r) = self.tool(tools, "roughTool").cloned() {
                let z = js_number(r.get("stepZ"));
                self.set("roughDown", jv(fix2(if z == 0.0 || z.is_nan() { 1.0 } else { z })));
                self.set("roughOver", jv(fix2(rc::step_dia(&r) * 0.4)));
            }
        } else if let Some(f) = self.tool(tools, "finishTool").cloned() {
            let k = if rc::is_ball_tip(&f) { 0.1 } else { 0.4 };
            self.set("finishOver", jv(fix2(rc::step_dia(&f) * k)));
            let z = js_number(f.get("stepZ"));
            self.set("finishDown", jv(fix2(if z == 0.0 || z.is_nan() { 1.0 } else { z })));
        }
    }
    /// Zustellung vom Fräser zum Ausschneiden
    pub fn cut_defaults(&mut self, tools: &[Value]) {
        if let Some(t) = self.cut_tool(tools).cloned() {
            let z = js_number(t.get("stepZ"));
            self.set("cutDown", jv(fix2(if z > 0.0 { z } else { 1.0 })));
        }
    }
    /// Fräser zum Ausschneiden (nur gerade Fräser)
    pub fn cut_tool<'a>(&self, tools: &'a [Value]) -> Option<&'a Value> {
        self.tool(tools, "cutTool").filter(|t| t.get("type").and_then(Value::as_str).is_some_and(|k| CUT_TYPES.contains(&k)))
    }
}

/// Startwerte (cam3d_open, ohne Relief): Maße vom Modell, Werkzeuge, gemerkte Werte, Werkzeug-Werte, zwei Seiten
pub fn defaults(pos: &[f32], tools: &[Value], stored: Option<&Value>) -> MCam {
    let (lo, hi) = rc::extent(pos);
    let span = [0, 1, 2].map(|a| mx(0.01, hi[a] - lo[a]));
    let ty = |x: &Value| x.get("type").and_then(Value::as_str).unwrap_or("").to_string();
    let pick = |types: &[&str]| -> Value {
        let id = tools.iter().find(|x| types.contains(&ty(x).as_str())).and_then(|x| x.get("id").cloned()).unwrap_or(Value::Null);
        if truthy(Some(&id)) {
            return id;
        }
        let id0 = tools.first().and_then(|x| x.get("id").cloned()).unwrap_or(Value::Null);
        if truthy(Some(&id0)) {
            id0
        } else {
            json!("")
        }
    };
    let raxis = if span[0] >= span[1] && span[0] >= span[2] {
        0
    } else if span[1] >= span[2] {
        1
    } else {
        2
    };
    let mut o = Map::new();
    for (k, v) in [
        ("x0", json!(10)),
        ("y0", json!(10)),
        ("sizeX", jv(fix2(span[0]))),
        ("sizeY", jv(fix2(span[1]))),
        ("height", jv(fix2(span[2]))),
        ("thick", jv((span[2] + 2.0).ceil())),
        ("keep", json!(true)),
        ("margin", json!(true)),
        ("rough", json!(true)),
        ("roughTool", pick(&["endmill", "bullnose", "facemill"])),
        ("roughDown", json!(0)),
        ("roughOver", json!(0)),
        ("allow", json!(0.5)),
        ("finish", json!(true)),
        ("finishTool", pick(&["ball", "taper"])),
        ("finishOver", json!(0)),
        ("dir", json!("x")),
        ("tol", json!(0.02)),
        ("finishDown", json!(0)),
        ("rmode", json!("flat")),
        ("raxis", json!(raxis)),
        ("rlen", jv(fix2(span[raxis]))),
        ("rcore", json!(6)),
        ("rsides", json!(2)),
        ("rdir", json!("x")),
        ("angle", json!(45)),
        ("curved", json!(false)),
        ("flats", json!(false)),
        ("facesOn", json!(false)),
        ("fang", json!(12)),
        ("fmore", json!(0)),
        ("two", json!(false)),
        ("side", json!("front")),
        ("flip", json!("lr")),
        ("under", json!(0)),
        ("part", json!(0)),
        ("tabs", json!("2")),
        ("tabW", json!(8)),
        ("tabH", json!(3)),
        ("pinDia", json!(0)),
        ("pinDepth", json!(8)),
        ("adaptive", json!(false)),
        ("roughRest", json!("")),
        ("slopeMin", json!(0)),
        ("slopeMax", json!(90)),
        ("finishRest", json!("")),
        ("engrave", json!(false)),
        ("engraveTool", pick(&["vbit", "taper", "chamfer", "ball"])),
        ("engraveDepth", json!(0.5)),
        ("engraveDown", json!(0.25)),
        ("cut", json!(false)),
        ("cutTool", pick(&CUT_TYPES)),
        ("cutDown", json!(1)),
        ("cutThrough", json!(0.2)),
        ("cutInner", json!(true)),
        ("cutTabs", json!(4)),
        ("cutTabW", json!(6)),
        ("cutTabH", json!(2)),
    ] {
        o.insert(k.into(), v);
    }
    // Werte vom letzten Mal (ohne die Maße – die gehören zum Modell)
    if let Some(Value::Object(sv)) = stored {
        for k in [
            "x0", "y0", "keep", "margin", "rough", "allow", "finish", "dir", "tol", "rmode", "rcore", "rsides", "rdir", "angle", "curved", "flats", "fang", "fmore", "flip", "tabs",
            "tabW", "tabH", "pinDia", "pinDepth", "adaptive", "slopeMin", "slopeMax", "engrave", "engraveDepth", "engraveDown",
            // ob ausgeschnitten wird, merkt sich das Fenster bewusst nicht: durch das Material geht es nur, wenn man es will
            "cutThrough", "cutInner", "cutTabs", "cutTabW", "cutTabH",
        ] {
            if let Some(v) = sv.get(k) {
                o.insert(k.into(), v.clone());
            }
        }
        if !["flat", "wrap", "index"].iter().any(|m| o.get("rmode").and_then(Value::as_str) == Some(*m)) {
            o.insert("rmode".into(), json!("flat"));
        }
        let rs = js_number(o.get("rsides"));
        if !(2.0..=12.0).contains(&rs) {
            o.insert("rsides".into(), json!(2));
        }
        for k in ["roughTool", "finishTool", "roughRest", "finishRest", "engraveTool", "cutTool"] {
            if let Some(v) = sv.get(k).filter(|v| rc::tool(tools, v).is_some()) {
                o.insert(k.into(), v.clone());
            }
        }
    }
    let mut m = MCam { o, pos: pos.iter().map(|v| *v as f64).collect(), lo, hi, span, uc: None, rot_on: false, relief: None };
    m.tool_defaults(tools, true);
    m.tool_defaults(tools, false);
    m.cut_defaults(tools);
    m.two_defaults();
    m
}

/// Startwerte für ein Relief: wie beim Modell, dazu eigene Lage (nur bei Konturen) und Dicke, nur im Rechteck fräsen
pub fn relief_defaults(p: rc::Preset, preview: Vec<f32>, tools: &[Value], stored: Option<&Value>) -> MCam {
    let mut m = defaults(&p.pos, tools, stored);
    let saved = ["x0", "y0", "margin", "rmode"].iter().map(|k| (k.to_string(), m.v(k))).collect();
    m.set("thick", jv(p.thick));
    m.set("margin", json!(false));
    m.set("rmode", json!("flat"));
    for (k, v) in [("x0", p.x0), ("y0", p.y0)] {
        if let Some(v) = v {
            m.set(k, jv(v));
        }
    }
    m.two_defaults();
    m.relief = Some(Relief { field: p.field, preview, saved, loss: None });
    m
}

/// Untergrenze eines Zahlenfelds (num in c3dh.rs)
pub fn min_of(k: &str) -> f64 {
    match k {
        "x0" | "y0" => -1e6,
        "angle" => -360.0,
        "allow" | "rcore" | "fang" | "fmore" | "under" | "pinDia" | "pinDepth" | "slopeMin" | "slopeMax" | "cutThrough" | "cutTabs" => 0.0,
        "cutTabW" | "cutTabH" => 0.5,
        "rsides" => 2.0,
        _ => 0.001,
    }
}

/// Eingabe in ein Zahlenfeld: true = übernommen; false = verworfen (das Feld zeigt den alten Wert)
pub fn input(m: &mut MCam, k: &str, v: f64) -> bool {
    let v = if k == "rsides" || k == "cutTabs" { crate::jsmath::js_round(v) } else { v };
    if !v.is_finite() || v < min_of(k) || (k == "rsides" && v > 12.0) || (k == "cutTabs" && v > MAX_TABS) || ((k == "slopeMin" || k == "slopeMax") && v > 90.0) {
        return false;
    }
    let old = m.n(k);
    m.set(k, jv(v));
    if k == "height" || k == "thick" {
        m.two_defaults();
    }
    // Seitenverhältnis halten
    if m.b("keep") && (k == "sizeX" || k == "sizeY") {
        let f = v / old;
        let other = if k == "sizeX" { "sizeY" } else { "sizeX" };
        let nv = fix2(m.n(other) * f);
        m.set(other, jv(nv));
    }
    true
}

/// von beiden Seiten eingestellt (flach, kein Relief)?
pub fn two(m: &MCam, tools: &[Value]) -> Option<Two> {
    if !m.b("two") || !m.flat() || m.relief.is_some() {
        return None;
    }
    let mut reach: f64 = 0.0;
    if m.b("margin") {
        for (on, id) in [("rough", "roughTool"), ("finish", "finishTool")] {
            if let Some(t) = m.tool(tools, id).filter(|_| m.b(on)) {
                reach = reach.max(rc::cut_diameter(t));
            }
        }
    }
    Some(Two {
        back: m.s("side") == "back",
        lr: m.s("flip") != "fb",
        thick: m.n("thick"),
        under: m.n("under"),
        part: m.n("part"),
        overlap: 0.5,
        tabs: m.n("tabs") as u32,
        tab_w: m.n("tabW"),
        tab_h: m.n("tabH"),
        reach,
    })
}

fn pins_on(m: &MCam, t: &Two) -> bool {
    !t.back && m.n("pinDia") > 0.0
}

/// Löcher für die Passstifte: nur vorne; Fräser = der zum Schruppen. None = so nicht möglich
fn pin_paths(m: &MCam, t: &Two, tools: &[Value]) -> Option<Vec<Vec<[f64; 3]>>> {
    let tl = m.tool(tools, "roughTool").filter(|_| m.b("rough"))?;
    let d = rc::cut_diameter(tl);
    let bottom = -t.thick - mx(0.0, m.n("pinDepth"));
    let p = twoside3d::pins(m.at(), t.lr, t.reach, m.n("pinDia"));
    p.iter().map(|c| twoside3d::pin_hole(*c, m.n("pinDia"), d, m.n("roughDown"), bottom)).collect()
}

/// was der Auftrag von beiden Seiten so nicht kann (Text)
pub fn two_error(m: &MCam, tools: &[Value], tx: &Texts) -> Option<String> {
    let t = two(m, tools)?;
    if let Err(e) = twoside3d::check(m.at(), &t) {
        return Some(tx.t(&format!("c3d.twoErr.{e}")));
    }
    if pins_on(m, &t) && pin_paths(m, &t, tools).is_none() {
        return Some(tx.tv("c3d.twoErr.pin", &[("d", m.s("pinDia"))]));
    }
    None
}

/// Hinweis unter „von beiden Seiten“
pub fn two_hint(m: &MCam, tools: &[Value], tx: &Texts) -> String {
    let Some(t) = two(m, tools) else { return String::new() };
    let line = |p: [f64; 2]| format!("X {} Y {}", to_fixed(p[0], 1), to_fixed(p[1], 1));
    let p = twoside3d::pins(m.at(), t.lr, t.reach, m.n("pinDia"));
    if t.back {
        tx.t(if t.lr { "c3d.twoHintLr" } else { "c3d.twoHintFb" })
    } else if pins_on(m, &t) {
        tx.tv("c3d.twoHintPins", &[("a", line(p[0])), ("b", line(p[1]))])
    } else {
        tx.t("c3d.twoHintFront")
    }
}

/// das Modell so, wie es für diese Seite im Material liegt
pub fn side(m: &MCam, tools: &[Value]) -> Option<twoside3d::Side> {
    let t = two(m, tools)?;
    twoside3d::side(&m.pos, m.at(), &t).ok()
}

/// Warnungen (warnings in c3dh.rs); mit Drehachse die aus modelrot.rs (`rot` = Einstellung und Modell auf der Achse)
pub fn warnings(m: &mut MCam, tools: &[Value], tx: &Texts, rot: Option<(&crate::modelrot::RotSet, f64)>) -> Vec<String> {
    if !m.flat() {
        return match rot {
            Some((rs, max_r)) => crate::modelrot::warnings(m, rs, max_r, tx),
            None => vec![],
        };
    }
    let mut w = vec![];
    if m.n("height") > m.n("thick") + 1e-6 {
        w.push(tx.t("c3d.warnThick"));
    }
    if let Some(e) = two_error(m, tools, tx) {
        w.push(e);
    }
    let mut used: Vec<Value> = vec![];
    for (on, id) in [("rough", "roughTool"), ("finish", "finishTool")] {
        let v = if m.b(on) { m.v(id) } else { json!("") };
        if truthy(Some(&v)) && !used.contains(&v) {
            used.push(v);
        }
    }
    // tiefste Stelle unter der Oberseite; von beiden Seiten geht jede nur bis kurz hinter die Trennhöhe
    let deep = two(m, tools).map_or(m.n("height"), |t| t.overlap + if t.back { t.thick - t.part } else { t.part });
    for id in &used {
        if let Some(t) = rc::tool(tools, id) {
            let fl = js_number(t.get("fluteLen"));
            if fl > 0.0 && fl < m.n("height") {
                let s = |k: &str| t.get(k).map(js_string).unwrap_or_else(|| "undefined".into());
                w.push(tx.tv("c3d.warnFlute", &[("name", s("name")), ("l", s("fluteLen")), ("h", m.s("height"))]));
            }
            // schneidet derselbe Fräser auch aus, zählt die größere Tiefe (unten)
            if !(cut_on(m, tools) && m.v("cutTool") == *id) {
                w.extend(crate::stickout::warning(t, deep, tx));
            }
        }
    }
    if let Some(t) = m.cut_tool(tools).filter(|_| cut_on(m, tools)) {
        let (d, fl) = (cut_depth(m), js_number(t.get("fluteLen")));
        if fl > 0.0 && fl < d {
            w.push(tx.tv("nat.cut3.flute", &[("name", t.get("name").map(js_string).unwrap_or_default()), ("l", js_num(fl)), ("d", js_num(d))]));
        }
        w.extend(crate::stickout::warning(t, d, tx));
        if m.n("cutTabs") == 0.0 {
            w.push(tx.t("nat.cut3.noTabs"));
        }
    }
    if m.relief.is_some() {
        // ein Höhenfeld hat keinen Hinterschnitt, dafür Stufen und verlorene Details
        let ft = m.tool(tools, "finishTool").filter(|_| m.b("finish")).cloned();
        let size = ["sizeX", "sizeY", "height"].map(|k| m.n(k));
        if let Some(r) = m.relief.as_mut() {
            w.extend(rc::relief_warnings(ft.as_ref(), size, &r.field, &mut r.loss, tx));
        }
    } else if two(m, tools).is_none() {
        // Hinterschnitt: von oben nicht erreichbar, bleibt stehen
        let k = crate::undercut::scale_of(&m.pos, [m.n("sizeX"), m.n("sizeY"), m.n("height")]);
        if m.uc.is_none() {
            m.uc = Some(crate::undercut::hidden(&m.pos, k));
        }
        let a = m.uc.as_ref().map_or(0.0, |idx| crate::undercut::area_of(&m.pos, idx, k));
        if a > 1.0 {
            w.push(tx.tv("c3d.warnUndercut", &[("a", to_fixed(a, 0))]));
        }
    }
    w
}

/// Arbeit (op in job() von c3dh.rs, flach) als Auftrag für den Rechenkern (op in computePaths3d). None = aus
pub(crate) fn op(m: &MCam, tools: &[Value], rough: bool) -> Option<Map<String, Value>> {
    let (on, id, down, over) = if rough { ("rough", "roughTool", "roughDown", "roughOver") } else { ("finish", "finishTool", "finishDown", "finishOver") };
    let tl = m.tool(tools, id).filter(|_| m.b(on))?;
    let flat = m.flat();
    let mut more = Map::new();
    if flat && rough && m.b("flats") {
        more.insert("flats".into(), json!(true));
    }
    if flat && rough && m.b("adaptive") {
        more.insert("adaptive".into(), json!(true));
    }
    if let Some(r) = m.tool(tools, if rough { "roughRest" } else { "finishRest" }).filter(|_| flat) {
        more.insert("rest".into(), Value::Object(rc::cutter_shape(r)));
    }
    if flat && !rough {
        let (lo, hi) = (m.n("slopeMin"), m.n("slopeMax"));
        if lo > 0.0 || hi < 90.0 {
            more.insert("slopeMin".into(), jv(lo));
            more.insert("slopeMax".into(), jv(hi));
        }
        if m.b("curved") {
            more.insert("curved".into(), json!(true));
        }
        if m.s("dir") == "angle" {
            more.insert("angle".into(), jv(m.n("angle")));
        }
    }
    let mut o = rc::cutter_shape(tl);
    o.insert("stepDown".into(), m.v(down));
    o.insert("stepOver".into(), m.v(over));
    o.insert("allowance".into(), if rough { jv(mx(0.0, m.n("allow"))) } else { json!(0) });
    // Winkel, Höhenlinien und die Arten aus cam3dmore.rs gibt es nur beim flachen Fräsen
    let only_flat = ["angle", "z", "spiral", "radial", "scallop", "pencil"].contains(&m.s("dir").as_str());
    o.insert("dir".into(), if !flat && only_flat { json!("x") } else { m.v("dir") });
    o.insert("tolerance".into(), m.v("tol"));
    o.extend(more);
    Some(o)
}

/// Gravieren eingeschaltet und hier möglich (flach, nicht von beiden Seiten)?
pub fn engrave_on(m: &MCam, tools: &[Value]) -> bool {
    m.b("engrave") && m.flat() && two(m, tools).is_none()
}

/// Ausschneiden eingeschaltet und hier möglich (flach, nicht von beiden Seiten – dort halten die Stege auf der Trennhöhe)?
pub fn cut_on(m: &MCam, tools: &[Value]) -> bool {
    m.b("cut") && m.flat() && two(m, tools).is_none()
}
/// Tiefe beim Ausschneiden: durch das Material und ein Stück weiter
pub fn cut_depth(m: &MCam) -> f64 {
    fix2(m.n("thick").max(m.n("height")) + m.n("cutThrough"))
}

/// Linien zum Gravieren: gewählte Formen der Zeichnung in mm (Zeichnung: 2 Pixel je mm, Y wie auf dem Bett);
/// geschlossene Formen wieder bis zum Anfang (engrave_lines in c3dh.rs)
pub fn engrave_lines(shapes: &[&Value]) -> Vec<Vec<[f64; 2]>> {
    let mut out = Vec::new();
    for sh in shapes {
        for p in crate::shapes::shape_to_paths(&js_roundtrip((*sh).clone())) {
            let mut l: Vec<[f64; 2]> = p.pts.iter().filter(|q| q.x.is_finite() && q.y.is_finite()).map(|q| [q.x / 2.0, q.y / 2.0]).collect();
            if p.closed && l.len() > 2 {
                l.push(l[0]);
            }
            if l.len() >= 2 {
                out.push(l);
            }
        }
    }
    out
}

/// Werte des Auftrags, die nicht im Fenster stehen: gewählte Flächen (Dreiecks-Nummern, sortiert) und Linien zum Gravieren
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Picks {
    pub faces: Vec<u32>,
    pub lines: Vec<Vec<[f64; 2]>>,
}

/// `more` des Auftrags (job() in c3dh.rs): gewählte Flächen, Gravieren
fn job_more(m: &MCam, tools: &[Value], pk: &Picks) -> Map<String, Value> {
    let mut more = Map::new();
    if m.flat() && m.b("facesOn") {
        more.insert("faces".into(), json!(pk.faces));
        more.insert("facesMore".into(), jv(m.n("fmore")));
    }
    if let Some(et) = m.tool(tools, "engraveTool").filter(|_| engrave_on(m, tools)) {
        let mut e = rc::cutter_shape(et);
        e.insert("depth".into(), m.v("engraveDepth"));
        e.insert("stepDown".into(), m.v("engraveDown"));
        e.insert("tolerance".into(), m.v("tol"));
        e.insert("paths".into(), json!(pk.lines.iter().map(|l| l.iter().map(|p| json!([jv(p[0]), jv(p[1])])).collect::<Vec<_>>()).collect::<Vec<_>>()));
        more.insert("engrave".into(), Value::Object(e));
    }
    if let Some(t) = m.cut_tool(tools).filter(|_| cut_on(m, tools)) {
        // Gefälle beim Eintauchen: was der Fräser beim Eintauchen verträgt, höchstens seine Rampe (sonst 15°)
        let f = |k: &str, d: f64| t.get(k).and_then(Value::as_f64).filter(|v| *v > 0.0).unwrap_or(d);
        let plunge = f("plungeFeed", crate::photocalc::DEFAULT_PLUNGE) / f("feedrate", 600.0).max(10.0);
        let slope = plunge.min(f("rampAngle", 15.0).min(45.0).to_radians().tan()).clamp(0.02, 0.5);
        more.insert(
            "cutout".into(),
            json!({
                "diameter": jv(rc::cut_diameter(t)), "stepDown": m.v("cutDown"), "depth": jv(cut_depth(m)), "thick": jv(m.n("thick").max(m.n("height"))),
                "tabs": jv(m.n("cutTabs")), "tabW": m.v("cutTabW"), "tabH": m.v("cutTabH"), "inner": m.b("cutInner"), "slope": jv(slope),
            }),
        );
    }
    more
}

/// Gravieren und Drehachse für den G-Code
pub fn extra(m: &MCam, tools: &[Value], rotary: &'static str) -> rc::Extra {
    let engrave = m.tool(tools, "engraveTool").filter(|_| engrave_on(m, tools)).map(|_| (m.v("engraveTool"), m.n("engraveDepth"), m.n("engraveDown")));
    let cut = m.cut_tool(tools).filter(|_| cut_on(m, tools)).map(|_| (m.v("cutTool"), cut_depth(m), m.n("cutDown")));
    rc::Extra { engrave, cut, rotary }
}

/// Auftrag an `cam3d.rs` wie computePaths3d ihn schickt; mit zwei Seiten die Werte der Seite
pub fn cam_job(m: &MCam, tools: &[Value], side: Option<&twoside3d::Side>) -> Value {
    cam_job_with(m, tools, side, &Picks::default())
}

/// dasselbe mit gewählten Flächen und Linien zum Gravieren
pub fn cam_job_with(m: &MCam, tools: &[Value], side: Option<&twoside3d::Side>, pk: &Picks) -> Value {
    let opv = |r: bool| op(m, tools, r).map(Value::Object).unwrap_or(Value::Null);
    let (place, stock_top, floor, bounds) = match side {
        Some(s) => {
            let p = s.place;
            (json!({ "x0": jv(p[0]), "y0": jv(p[1]), "sizeX": jv(p[2]), "sizeY": jv(p[3]), "height": jv(p[4]) }), jv(s.stock_top), jv(s.floor), json!(s.bounds.map(jv)))
        }
        None => (
            json!({ "x0": m.v("x0"), "y0": m.v("y0"), "sizeX": m.v("sizeX"), "sizeY": m.v("sizeY"), "height": m.v("height") }),
            json!(0),
            Value::Null,
            Value::Null,
        ),
    };
    let mut j = json!({ "place": place, "margin": m.v("margin"), "rough": opv(true), "finish": opv(false), "stockTop": stock_top, "floor": floor, "bounds": bounds });
    if let Some(o) = j.as_object_mut() {
        o.extend(job_more(m, tools, pk));
    }
    js_roundtrip(j)
}

/// Prüfung vor dem Rechnen (compute in c3dh.rs): Some(Text) = nicht rechnen; Some("") = nur die Warnungen zeigen.
/// Mit Drehachse prüft das Fenster danach die Warnungen (modelrot::blocking)
#[cfg(test)]
pub fn refuse(m: &MCam, tools: &[Value], tx: &Texts) -> Option<String> {
    refuse_with(m, tools, tx, &Picks::default())
}
pub fn refuse_with(m: &MCam, tools: &[Value], tx: &Texts, pk: &Picks) -> Option<String> {
    if tools.is_empty() {
        return Some(tx.t("c3d.noTools"));
    }
    let (rough, finish) = (op(m, tools, true).is_some(), op(m, tools, false).is_some());
    let cut = cut_on(m, tools);
    if !rough && !finish && !cut {
        return Some(tx.t("c3d.noOp"));
    }
    if !m.flat() {
        return None;
    }
    if cut && m.cut_tool(tools).is_none() {
        return Some(tx.t("nat.cut3.noTool"));
    }
    if cut && m.n("cutTabs") > 0.0 && m.n("cutTabH") >= m.n("thick") {
        return Some(tx.t("nat.cut3.tabHigh"));
    }
    if two_error(m, tools, tx).is_some() {
        return Some(String::new());
    }
    if finish && m.s("dir") == "z" && !rough {
        return Some(tx.t("c3d.zRough"));
    }
    if m.b("facesOn") && pk.faces.is_empty() {
        return Some(tx.t("c3d.noFaces"));
    }
    let (lo, hi) = (m.n("slopeMin"), m.n("slopeMax"));
    if finish && (lo > 0.0 || hi < 90.0) && lo >= hi {
        return Some(tx.t("c3d.slopeBad"));
    }
    if engrave_on(m, tools) {
        if pk.lines.is_empty() {
            return Some(tx.t("c3d.engraveNone"));
        }
        // Gravieren beginnt an der fertigen Fläche: Schlichten überall vorher
        let full = finish && m.s("dir") != "pencil" && !m.b("curved") && !m.b("facesOn") && m.tool(tools, "finishRest").is_none() && !(lo > 0.0 || hi < 90.0);
        if !full {
            return Some(tx.t("c3d.engraveNeedsFinish"));
        }
    }
    None
}

/// Name des Auftrags, bei zwei Seiten mit der Seite dahinter
pub fn job_name(m: &MCam, tools: &[Value], name: &str, tx: &Texts) -> String {
    match two(m, tools) {
        Some(t) => format!("{name} - {}", tx.t(if t.back { "c3d.twoBack" } else { "c3d.twoFront" })),
        None => name.to_string(),
    }
}

/// Dateiname beim Speichern (ohne Post-Prozessor-Endung): `name-3d.gcode`, bei zwei Seiten `-3d-1` / `-3d-2`
pub fn file_name(m: &MCam, tools: &[Value], name: &str) -> String {
    let part = match two(m, tools) {
        Some(t) if t.back => "-2",
        Some(_) => "-1",
        None => "",
    };
    format!("{}-3d{part}.gcode", crate::reliefwin::strip_ext(name))
}

/// Was der Rechenkern bekommt: Dreiecke (bei zwei Seiten die Seite) und der Auftrag
#[cfg(test)]
pub fn compute_input(m: &MCam, tools: &[Value]) -> Result<(Vec<f32>, cam3d::Job, Option<twoside3d::Side>), String> {
    compute_input_with(m, tools, &Picks::default())
}
pub fn compute_input_with(m: &MCam, tools: &[Value], pk: &Picks) -> Result<(Vec<f32>, cam3d::Job, Option<twoside3d::Side>), String> {
    let s = side(m, tools);
    let pos: Vec<f32> = match &s {
        Some(s) => s.tris.iter().flatten().flatten().map(|v| *v as f32).collect(),
        None => m.pos.iter().map(|v| *v as f32).collect(),
    };
    let job: cam3d::Job = serde_json::from_value(cam_job_with(m, tools, s.as_ref(), pk)).map_err(|e| e.to_string())?;
    Ok((pos, job, s))
}

/// Umriss des Modells von oben als Formen für die Zeichnung, an derselben Stelle auf dem Bett (2 Pixel je mm)
pub fn outline_shapes(rings: &[cam3d::Ring], seed: &mut u64) -> Vec<Value> {
    let mut out: Vec<Value> = rings
        .iter()
        .map(|r| {
            let pts: Vec<crate::shapes::Pt> = r.pts.iter().map(|p| crate::shapes::Pt { x: p[0] * 2.0, y: p[1] * 2.0 }).collect();
            crate::edit::polyline(seed, &pts, true, if r.inner { "inside" } else { "outside" })
        })
        .collect();
    crate::import::assign_parts(&mut out, seed);
    out
}

/// Nach dem Rechnen: bei zwei Seiten Höhen auf die Material-Oberkante, vorneweg die Löcher für die Passstifte
pub fn finish_paths(m: &MCam, tools: &[Value], side: Option<&twoside3d::Side>, paths: &[cam3d::Path]) -> Vec<gcode3d::Path> {
    let mut gp = rc::to_gcode_paths(paths);
    let (Some(s), Some(t)) = (side, two(m, tools)) else { return gp };
    let mut all = vec![];
    if pins_on(m, &t) {
        for (k, pts) in pin_paths(m, &t, tools).unwrap_or_default().iter().enumerate() {
            all.push(gcode3d::Path { kind: 0, layer: 20_000 + k as u32, top: 0.0, a: f64::NAN, pts: pts.iter().flatten().map(|v| *v as f32).collect() });
        }
    }
    let dz = s.stock_top;
    for p in gp.iter_mut() {
        for z in p.pts.iter_mut().skip(2).step_by(3) {
            *z = (*z as f64 - dz) as f32;
        }
        p.top -= dz;
    }
    all.extend(gp);
    all
}

/// Werte für den G-Code (reliefcam::gcode rechnet mit `Cam`)
pub fn as_cam(m: &MCam) -> Cam {
    Cam {
        rough: m.b("rough"),
        rough_tool: m.v("roughTool"),
        rough_down: m.n("roughDown"),
        allow: m.n("allow"),
        finish: m.b("finish"),
        finish_tool: m.v("finishTool"),
        finish_down: m.n("finishDown"),
    }
}

/// kleinste/größte Höhe der Bahnen (für Tests)
#[cfg(test)]
fn z_range(p: &[gcode3d::Path]) -> (f64, f64) {
    let mut r = (f64::INFINITY, f64::NEG_INFINITY);
    for q in p {
        for z in q.pts.iter().skip(2).step_by(3) {
            r = (r.0.min(*z as f64), r.1.max(*z as f64));
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> Vec<Value> {
        vec![
            json!({ "id": "a1", "name": "Flat 6 mm", "type": "endmill", "diameter": 6, "flutes": 2, "stepZ": 2, "feedrate": 1500, "rpm": 16000, "plungeFeed": 400, "fluteLen": 4 }),
            json!({ "id": "b3", "name": "Ball 3 mm", "type": "ball", "diameter": 3, "flutes": 2, "stepZ": 0.8, "feedrate": 1200, "rpm": 18000 }),
        ]
    }
    fn cube() -> Vec<f32> {
        crate::modelcore::tests::cube(0.0, 0.0, 0.0, 30.0, 20.0, 8.0).into_iter().flatten().collect()
    }

    #[test]
    fn cut_out_comes_last_and_leaves_tabs() {
        use std::sync::atomic::AtomicBool;
        let mut ts = tools();
        ts[0]["fluteLen"] = json!(22);
        let tx = Texts::new("en");
        let mut m = defaults(&cube(), &ts, Some(&json!({ "cut": true, "cutTabs": 2 })));
        // ob ausgeschnitten wird, wird nicht gemerkt; die Werte schon
        assert!(!m.b("cut") && m.n("cutTabs") == 2.0 && m.n("cutDown") == 2.0 && m.n("thick") == 10.0);
        let no = cam_job(&m, &ts, None);
        assert!(no.get("cutout").is_none());
        m.set("cut", json!(true));
        let (pos, job, _) = compute_input(&m, &ts).unwrap();
        let paths = cam3d::compute(&rc::model(&pos).unwrap(), &job, &AtomicBool::new(false), &|_, _| {}).unwrap();
        assert_eq!(paths.iter().filter(|p| p.kind == 3).count(), 1);
        assert_eq!(paths.last().unwrap().kind, 3);
        let gp = finish_paths(&m, &ts, None, &paths);
        let cut: Vec<gcode3d::Path> = gp.into_iter().filter(|p| p.kind == 3).collect();
        assert_eq!(z_range(&cut), (-10.2f32 as f64, 0.0));
        let change = |n: usize, _: bool, _: bool| format!("M0 T{n} ");
        let g = rc::GcCtx { table: false, foreign: false, spindle: "M3", own: None, mill_spindle: None, change: &change };
        let gp = finish_paths(&m, &ts, None, &paths);
        let text = rc::gcode_ex(&gp, &as_cam(&m), &ts, "cube", &g, &tx, &extra(&m, &ts, "")).unwrap();
        let tail = text.split("(Cut the part out, 10.2 mm deep)").nth(1).expect("cut section");
        // nach dem Schlichten (Kugel) wieder der Schaftfräser
        assert!(text.matches("M0 T1").count() == 1 && text.matches("M0 T2").count() == 1, "{text}");
        // sanft von der Oberfläche aus, unten Stege 2 mm hoch, nirgends tiefer als 10,2
        assert!(tail.contains("G1 Z0.000") && tail.contains("Z-8.000") && tail.contains("Z-10.200"), "{tail}");
        let s = rc::stats_ex(&gp, &as_cam(&m), &ts, &extra(&m, &ts, ""));
        m.set("cut", json!(false));
        let less: Vec<gcode3d::Path> = finish_paths(&m, &ts, None, &paths).into_iter().filter(|p| p.kind != 3).collect();
        assert!(s[2] > rc::stats_ex(&less, &as_cam(&m), &ts, &extra(&m, &ts, ""))[2]);
        // Warnungen: ohne Stege, Überstand zu kurz (einmal, mit der großen Tiefe); falscher Fräser wird abgelehnt
        m.set("cut", json!(true));
        m.set("cutTabs", json!(0));
        ts[0]["stickout"] = json!(5);
        let w = warnings(&mut m, &ts, &tx, None);
        assert!(w.contains(&tx.t("nat.cut3.noTabs")) && w.iter().filter(|x| x.contains("10.2 mm")).count() == 1, "{w:?}");
        m.set("cutTool", json!("b3"));
        assert_eq!(refuse(&m, &ts, &tx), Some(tx.t("nat.cut3.noTool")));
        // von beiden Seiten halten die Stege auf der Trennhöhe: dort gibt es das nicht
        m.set("two", json!(true));
        assert!(!cut_on(&m, &ts));
    }

    #[test]
    fn outline_goes_to_its_place_in_the_drawing() {
        let m = defaults(&cube(), &tools(), None);
        let pos: Vec<f32> = m.pos.iter().map(|v| *v as f32).collect();
        let pl = cam3d::Place { x0: 10.0, y0: 10.0, size_x: 30.0, size_y: 20.0, height: 8.0 };
        let r = cam3d::outline(&rc::model(&pos).unwrap(), &pl, &std::sync::atomic::AtomicBool::new(false)).unwrap();
        let s = outline_shapes(&r, &mut 1);
        let n = |k: &str| js_number(s[0].get(k));
        assert_eq!((s.len(), &s[0]["millingMode"]), (1, &json!("outside")));
        for (k, v) in [("x", 20.0), ("y", 20.0), ("w", 60.0), ("h", 40.0)] {
            assert!((n(k) - v).abs() < 0.1, "{k} {}", s[0]);
        }
    }

    #[test]
    fn defaults_and_two_sides() {
        let t = tools();
        let tx = Texts::new("en");
        let mut m = defaults(&cube(), &t, None);
        assert_eq!((m.n("sizeX"), m.n("sizeY"), m.n("height"), m.n("thick")), (30.0, 20.0, 8.0, 10.0));
        assert_eq!((m.n("roughDown"), m.n("roughOver"), m.n("finishOver"), m.n("finishDown")), (2.0, 2.4, 0.3, 0.8));
        assert_eq!((m.n("under"), m.n("part")), (1.0, 5.0));
        // Schneidenlänge 4 < Höhe 8
        let w = warnings(&mut m, &t, &tx, None);
        assert!(w.iter().any(|l| l.contains("Flat 6 mm")), "{w:?}");
        assert!(refuse(&m, &t, &tx).is_none());
        // Höhe ändern: zwei Seiten neu vorgeschlagen, Seitenverhältnis bleibt
        assert!(input(&mut m, "sizeX", 60.0));
        assert_eq!(m.n("sizeY"), 40.0);
        assert!(!input(&mut m, "slopeMax", 91.0));
        // von beiden Seiten: Rückseite gedreht, Höhen auf die Material-Oberkante
        m.set("two", json!(true));
        m.set("pinDia", json!(6));
        let (_, job, s) = compute_input(&m, &t).unwrap();
        let s = s.unwrap();
        assert!(job.floor.unwrap() < 0.0);
        let fake = vec![cam3d::Path { kind: 1, layer: 0, top: 0.0, pts: vec![[5.0, 5.0, -1.0], [6.0, 5.0, -2.0]] }];
        let p = finish_paths(&m, &t, Some(&s), &fake);
        // Stift-Löcher vorneweg (Ø6 mit dem 6-mm-Fräser geht nicht → keine)
        assert_eq!(two_error(&m, &t, &tx), Some(tx.tv("c3d.twoErr.pin", &[("d", "6".into())])));
        m.set("pinDia", json!(10));
        assert_eq!(two_error(&m, &t, &tx), None);
        let p2 = finish_paths(&m, &t, Some(&s), &fake);
        assert_eq!(p2.len(), 3);
        assert_eq!(p2[0].layer, 20_000);
        assert_eq!(z_range(&p[..]).1, -1.0 - s.stock_top);
        assert_eq!(job_name(&m, &t, "a.stl", &tx), "a.stl - Front");
        assert_eq!(file_name(&m, &t, "a.stl"), "a-3d-1.gcode");
        m.set("side", json!("back"));
        assert_eq!(file_name(&m, &t, "a.stl"), "a-3d-2.gcode");
    }
}

/// ZWILLINGE: Auftrag, Programm und Dateiname gegen die App (tests/fixtures/model-cam-twins.json, geschrieben von
/// native/tests/model-cam-fixtures.ts mit dem Code der App)
#[cfg(test)]
mod twins {
    use super::*;
    use crate::gcode::{ActivePost, Job};
    use crate::project::Project;
    use crate::settings::Settings;

    #[test]
    fn model_cam_like_the_app() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/model-cam-twins.json")).expect("recorded results in native/tests/fixtures");
        let all: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(all.len() >= 9);
        let mut bad: Vec<String> = vec![];
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let st = Settings::from_map(c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect());
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let project = Project::empty();
            let job = Job { project: &project, settings: &st, tx: &tx, grbl: None };
            let tools = job.tools_now();
            assert_eq!(js_roundtrip(json!(tools)), c["tools"], "{name}: tools");
            let m = MCam { o: c["o"].as_object().unwrap().clone(), pos: vec![], lo: [0.0; 3], hi: [0.0; 3], span: [0.0; 3], uc: None, rot_on: false, relief: None };
            let side = c.get("side").map(|s| {
                let n = |v: &Value| v.as_f64().unwrap();
                let a: Vec<f64> = s["place"].as_array().unwrap().iter().map(n).collect();
                let b: Vec<f64> = s["bounds"].as_array().unwrap().iter().map(n).collect();
                twoside3d::Side { tris: vec![], place: [a[0], a[1], a[2], a[3], a[4]], stock_top: n(&s["stockTop"]), floor: n(&s["floor"]), bounds: [b[0], b[1], b[2], b[3]], tabs: 0 }
            });
            let pk = Picks {
                faces: c.get("faces").and_then(Value::as_array).map(|a| a.iter().map(|v| v.as_u64().unwrap() as u32).collect()).unwrap_or_default(),
                lines: c
                    .get("lines")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(|l| l.as_array().unwrap().iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]).collect()).collect())
                    .unwrap_or_default(),
            };
            let cj = cam_job_with(&m, &tools, side.as_ref(), &pk);
            if cj != c["camJob"] {
                bad.push(format!("{name}: job differs: {cj} / app {}", c["camJob"]));
            }
            if serde_json::from_value::<cam3d::Job>(cj).is_err() {
                bad.push(format!("{name}: cam3d does not read the job"));
            }
            let paths: Vec<cam3d::Path> = c["paths"]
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
            let gp = finish_paths(&m, &tools, side.as_ref(), &paths);
            let file = c["file"].as_str().unwrap();
            let change = |n: usize, t: bool, f: bool| job.tool_change(n, t, f);
            let spindle = if st.get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
            let g = rc::GcCtx { table: false, foreign: false, spindle, own: None, mill_spindle: None, change: &change };
            let cam = as_cam(&m);
            let ex = extra(&m, &tools, "");
            let gc = rc::gcode_ex(&gp, &cam, &tools, &job_name(&m, &tools, file, &tx), &g, &tx, &ex).unwrap();
            if gc != c["gcode"].as_str().unwrap() {
                let at = gc.lines().zip(c["gcode"].as_str().unwrap().lines()).position(|(a, b)| a != b);
                bad.push(format!("{name}: G-code differs at line {at:?}"));
            }
            let s = rc::stats_ex(&gp, &cam, &tools, &ex);
            if js_roundtrip(json!(s)) != json!([c["stats"]["rough"], c["stats"]["finish"], c["stats"]["minutes"]]) {
                bad.push(format!("{name}: stats {s:?} / app {}", c["stats"]));
            }
            let post = ActivePost::of(&st, true);
            if post.file_name(&file_name(&m, &tools, file)) != c["fileName"].as_str().unwrap() {
                bad.push(format!("{name}: file name"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
