//! MASCHINEN-PROFILE UND -ASSISTENT: RECHNUNG WIE IN DER APP (src-ui/mwflow.rs, Tabellen aus core/src/profiles.rs).
//!
//! Gemerkte Maschine je Art (`cnc_craft_machine_profile_<art>`, alte Einzel-Speicherung `cnc_craft_machine_profile`
//! nur, wenn die Art passt) lesen und prüfen wie `load_r`, welche Marken und Modelle im Assistenten passen
//! (`wiz_lists`, `wiz_matches`), die vorgeschlagenen Werte (`wiz_vals`), was „Übernehmen“ speichert (`wiz_apply`) und
//! die Laser-Werte S-Max/M4, die dabei gesetzt werden (`setLaserSettings` in src/laserLayers.ts, Prüfung layercuts.rs).
//! Nichts hier schickt etwas an die Maschine; die Oberfläche ist mwizwin.rs, gespeichert wird nur über natstore.rs.
use crate::jobtext::{js_number, js_string};
use crate::rpanel::jn;
use crate::settings::Settings;
use crate::texts::Texts;
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

pub const KEY: &str = "cnc_craft_machine_profile";
/// Maschinen-Art der App (src/machineMode.ts)
pub const MODE_KEY: &str = "cnc_craft_machine_mode";
/// Reiter des Assistenten (Reihenfolge wie KINDS in mwflow.rs)
pub const KINDS: [&str; 5] = ["laser", "mill", "plasma", "lathe", "plotter"];
pub const ORIGINS: [&str; 4] = ["bottom-left", "bottom-right", "top-left", "top-right"];
pub const K40_BOARDS: [&str; 8] = ["M2", "M3", "B2", "M1", "B1", "M", "B", "A"];
const BAUDS: [f64; 5] = [9600.0, 57600.0, 115200.0, 230400.0, 250000.0];

fn table(v: Result<Value, String>) -> Vec<Value> {
    match v {
        Ok(Value::Array(a)) => a,
        _ => vec![],
    }
}
/// Alle Profile (core/src/profiles.rs, dieselbe Tabelle wie die App)
pub fn profiles() -> &'static [Value] {
    static P: OnceLock<Vec<Value>> = OnceLock::new();
    P.get_or_init(|| table(crate::profiles::profiles()))
}
/// Hersteller-Liste des Assistenten
pub fn brands() -> &'static [Value] {
    static B: OnceLock<Vec<Value>> = OnceLock::new();
    B.get_or_init(|| table(crate::profiles::brands()))
}
fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
/// Wahrheitswert wie in JavaScript
fn truthy(v: Option<&Value>) -> bool {
    crate::gcode::truthy(v)
}
pub fn profile_by_id(id: &str) -> Option<&'static Value> {
    profiles().iter().find(|p| s(p, "id") == id)
}

pub fn brand_name(tx: &Texts, id: &str) -> String {
    match brands().iter().find(|b| s(b, "id") == id) {
        None => id.to_string(),
        Some(b) if truthy(b.get("nameKey")) => tx.t(s(b, "nameKey")),
        Some(b) => if truthy(b.get("name")) { js_string(&b["name"]) } else { id.to_string() },
    }
}
pub fn model_name(tx: &Texts, p: &Value) -> String {
    if truthy(p.get("modelKey")) {
        return tx.t(s(p, "modelKey"));
    }
    if truthy(p.get("model")) { js_string(&p["model"]) } else { js_string(p.get("id").unwrap_or(&Value::Null)) }
}
/// „Marke Modell“ (eigene Maschinen nur mit dem Modell)
pub fn profile_name(tx: &Texts, p: &Value) -> String {
    let model = model_name(tx, p);
    if s(p, "brand") == "custom" {
        return model;
    }
    format!("{} {model}", brand_name(tx, s(p, "brand")))
}

pub fn key_for(mode: &str) -> String {
    format!("{KEY}_{mode}")
}

/// Gemerkte Maschine einer Art, geprüft wie load_r in mwflow.rs (fehlt oder ungültig: None)
pub fn load(st: &Settings, mode: &str) -> Option<Value> {
    let raw = st.get(&key_for(mode)).filter(|r| !r.is_empty()).or_else(|| {
        let old = st.get(KEY).filter(|r| !r.is_empty())?;
        let d: Value = serde_json::from_str(&old).ok()?;
        // JSON.parse(old).kind: bei null wirft die App (dann gar keine Maschine)
        (d.get("kind").and_then(Value::as_str) == Some(mode)).then_some(old)
    })?;
    let d: Value = serde_json::from_str(&raw).ok()?;
    if d.is_null() {
        return None;
    }
    let g = |k: &str| d.get(k);
    let (w, h) = (js_number(g("w")), js_number(g("h")));
    if !(w > 0.0 && h > 0.0) {
        return None;
    }
    let kind = g("kind").and_then(Value::as_str).filter(|k| KINDS.contains(k)).unwrap_or("mill");
    let z = js_number(g("z"));
    let baud = js_number(g("baud"));
    let smax = js_number(g("sMax"));
    let origin = g("origin").and_then(Value::as_str).filter(|o| ORIGINS.contains(o)).unwrap_or("bottom-left");
    let proto = g("protocol").and_then(Value::as_str).filter(|p| ["ruida", "marlin", "k40"].contains(p)).unwrap_or("grbl");
    let text = |k: &str| if truthy(g(k)) { js_string(&d[k]) } else { String::new() };
    let mut m = Map::new();
    m.insert("id".into(), json!(text("id")));
    m.insert("name".into(), json!(text("name")));
    m.insert("kind".into(), json!(kind));
    m.insert("w".into(), jn(w));
    m.insert("h".into(), jn(h));
    if z > 0.0 {
        m.insert("z".into(), jn(z));
    }
    m.insert("baud".into(), if baud > 0.0 { jn(baud) } else { json!(115200) });
    m.insert("sMax".into(), if smax > 0.0 { jn(smax) } else { json!(1000) });
    m.insert("dynamic".into(), json!(g("dynamic") != Some(&Value::Bool(false))));
    m.insert("origin".into(), json!(origin));
    m.insert("protocol".into(), json!(proto));
    if let Some(Value::String(b)) = g("board") {
        m.insert("board".into(), json!(b));
    }
    if let Some(Value::String(n)) = g("net") {
        m.insert("net".into(), json!(n));
    }
    Some(Value::Object(m))
}

fn saved_name(tx: &Texts, sv: &Value) -> String {
    match profile_by_id(s(sv, "id")) {
        Some(p) => profile_name(tx, p),
        None => js_string(sv.get("name").unwrap_or(&Value::Null)),
    }
}
fn saved_size(sv: &Value) -> String {
    let f = |k: &str| crate::jsmath::js_num((js_number(sv.get(k)) * 10.0).round() / 10.0);
    format!("{} × {} mm", f("w"), f("h"))
}

/// Text „Maschine: …“ (refresh_line, ohne HTML; Maße in mm wie beim Probestück)
pub fn line(tx: &Texts, saved: Option<&Value>) -> String {
    let Some(sv) = saved else { return tx.t("mw.none") };
    format!("{} · {}", tx.tv("mw.current", &[("name", saved_name(tx, sv))]), saved_size(sv))
}

/// Nur Name und Größe („OpenBuilds LEAD 1515 · 1500 × 1500 mm“); keine gewählt oder ohne Namen: leer
pub fn plain(tx: &Texts, saved: Option<&Value>) -> String {
    let Some(sv) = saved else { return String::new() };
    let name = saved_name(tx, sv);
    if name.trim().is_empty() || name == "null" { String::new() } else { format!("{name} · {}", saved_size(sv)) }
}

// ------------------------------------------------------------------ Assistent

/// Felder unten im Fenster (Texte wie in den Eingabefeldern)
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fields {
    pub w: String,
    pub h: String,
    pub z: String,
    pub baud: String,
    pub s_max: String,
    pub dynamic: bool,
    pub origin: String,
    pub board: String,
    /// Baudraten zur Auswahl (absteigend, wie die App)
    pub bauds: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct Wiz {
    pub kind: String,
    pub brand: String,
    /// gewähltes Profil (Kennung)
    pub current: String,
    pub filter: String,
    pub welcome: bool,
    pub f: Fields,
}

/// Werte für die Felder (wiz_vals): gespeicherte (von Hand angepasste) Werte, wenn es dieselbe Maschine ist
pub fn vals(st: &Settings, p: &Value) -> Fields {
    let mine = load(st, s(p, "kind"));
    let v = mine.filter(|m| m.get("id") == p.get("id"));
    let pv = |k: &str| p.get(k).cloned().unwrap_or(Value::Null);
    let vv = |k: &str| v.as_ref().and_then(|v| v.get(k)).cloned().unwrap_or(Value::Null);
    let or = |a: Value, b: Value| if truthy(Some(&a)) { a } else { b };
    let baud = or(vv("baud"), pv("baud"));
    let mut bauds = BAUDS.to_vec();
    if let Some(b) = baud.as_f64() {
        if !bauds.contains(&b) {
            bauds.push(b);
        }
    }
    bauds.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let txt = |x: &Value| if x.is_null() { "undefined".to_string() } else { js_string(x) };
    Fields {
        w: txt(&or(vv("w"), pv("w"))),
        h: txt(&or(vv("h"), pv("h"))),
        z: txt(&or(or(vv("z"), pv("z")), json!(0))),
        baud: txt(&baud),
        s_max: txt(&or(vv("sMax"), pv("sMax"))),
        dynamic: if v.is_some() { truthy(Some(&vv("dynamic"))) } else { truthy(Some(&pv("dynamic"))) },
        origin: js_string(&or(vv("origin"), pv("origin"))),
        board: js_string(&or(or(vv("board"), pv("board")), json!("M2"))),
        bauds,
    }
}

impl Wiz {
    /// Fenster öffnen (wiz_start): Maschinen der aktuellen Art, die gemerkte vorgewählt
    pub fn start(st: &Settings, mode: &str, saved: Option<&Value>, welcome: bool) -> Option<Wiz> {
        let of_kind = |p: &&Value| s(p, "kind") == mode;
        let start = saved.and_then(|sv| profile_by_id(s(sv, "id"))).filter(of_kind);
        let brand = start.map(|p| s(p, "brand")).unwrap_or("custom").to_string();
        let current = start
            .or_else(|| profiles().iter().find(|p| s(p, "brand") == brand && s(p, "kind") == mode))
            .or_else(|| profiles().iter().find(of_kind))?;
        let mut w = Wiz { kind: mode.into(), brand, current: s(current, "id").into(), filter: String::new(), welcome, f: Fields::default() };
        w.refresh(st);
        Some(w)
    }

    pub fn current(&self) -> Option<&'static Value> {
        profile_by_id(&self.current)
    }

    fn matches(&self, tx: &Texts, p: &Value) -> bool {
        if s(p, "kind") != self.kind {
            return false;
        }
        if self.filter.is_empty() {
            return true;
        }
        let all = format!("{} {}", brand_name(tx, s(p, "brand")), model_name(tx, p)).to_lowercase();
        self.filter.split(char::is_whitespace).filter(|w| !w.is_empty()).all(|w| all.contains(w))
    }

    /// Listen für die Anzeige; Marke und Modell rücken nach, wenn sie gerade nicht passen (wiz_lists)
    pub fn lists(&mut self, tx: &Texts) -> (Vec<&'static Value>, Vec<&'static Value>) {
        let bl: Vec<&Value> = brands().iter().filter(|b| profiles().iter().any(|p| s(p, "brand") == s(b, "id") && self.matches(tx, p))).collect();
        if !bl.iter().any(|b| s(b, "id") == self.brand) && !bl.is_empty() {
            self.brand = s(bl[0], "id").into();
        }
        let ml: Vec<&Value> = profiles().iter().filter(|p| s(p, "brand") == self.brand && self.matches(tx, p)).collect();
        if !ml.iter().any(|p| s(p, "id") == self.current) && !ml.is_empty() {
            self.current = s(ml[0], "id").into();
        }
        (bl, ml)
    }

    /// Felder neu aus dem gewählten Profil (das Fenster der App zeichnet die Einzelheiten nach jeder Wahl neu)
    pub fn refresh(&mut self, st: &Settings) {
        if let Some(p) = self.current() {
            self.f = vals(st, p);
        }
    }

    /// Reiter gewechselt (wiz_tab): die gemerkte Maschine dieser Art, sonst die erste eigene
    pub fn tab(&mut self, st: &Settings, kind: &str) {
        self.kind = kind.into();
        let sp = load(st, kind).and_then(|m| profile_by_id(s(&m, "id"))).filter(|p| s(p, "kind") == kind);
        let cur = sp
            .or_else(|| profiles().iter().find(|x| s(x, "brand") == "custom" && s(x, "kind") == kind))
            .or_else(|| profiles().iter().find(|x| s(x, "kind") == kind));
        if let Some(p) = cur {
            self.current = s(p, "id").into();
            self.brand = s(p, "brand").into();
        }
    }

    /// Marke gewählt (wiz_brand): ihr erstes passendes Modell
    pub fn brand(&mut self, tx: &Texts, id: &str) {
        self.brand = id.into();
        if let Some(p) = profiles().iter().find(|p| s(p, "brand") == id && self.matches(tx, p)) {
            self.current = s(p, "id").into();
        }
    }

    /// Suchtext (trim, klein)
    pub fn search(&mut self, text: &str) {
        self.filter = text.trim().to_lowercase();
    }

    /// Was „Übernehmen“ speichert (wiz_apply): Felder lesen, Unsinn durch die Werte des Profils ersetzen
    pub fn result(&self, tx: &Texts) -> Option<Value> {
        let p = self.current()?;
        let pv = |k: &str| p.get(k).cloned().unwrap_or(Value::Null);
        // parseFloat(feld) > 0 ? n : Vorgabe
        let numf = |t: &str, def: Value| {
            let n = crate::rpanel::parse_float(t);
            if n > 0.0 { jn(n) } else { def }
        };
        let round = |v: Value| jn(crate::jsmath::js_round(js_number(Some(&v))));
        let kind = s(p, "kind");
        let mut m = Map::new();
        m.insert("id".into(), pv("id"));
        m.insert("name".into(), json!(profile_name(tx, p)));
        m.insert("kind".into(), json!(kind));
        m.insert("w".into(), round(numf(&self.f.w, pv("w"))));
        m.insert("h".into(), round(numf(&self.f.h, pv("h"))));
        if kind != "laser" {
            let z = numf(&self.f.z, if truthy(p.get("z")) { pv("z") } else { json!(0) });
            if truthy(Some(&z)) {
                m.insert("z".into(), z);
            }
        }
        let b = parse_int(&self.f.baud);
        let baud = if b != 0.0 && !b.is_nan() { jn(b) } else { pv("baud") };
        m.insert("baud".into(), baud);
        m.insert("sMax".into(), round(numf(&self.f.s_max, pv("sMax"))));
        m.insert("dynamic".into(), json!(self.f.dynamic));
        m.insert("origin".into(), json!(self.f.origin));
        m.insert("protocol".into(), if truthy(p.get("protocol")) { pv("protocol") } else { json!("grbl") });
        // K40: Auswahl im Fenster, sonst das Board des Profils
        let board = if s(p, "protocol") == "k40" && !self.f.board.is_empty() { json!(self.f.board) } else { pv("board") };
        if !board.is_null() {
            m.insert("board".into(), board);
        }
        if let Some(n) = p.get("net") {
            m.insert("net".into(), n.clone());
        }
        Some(Value::Object(m))
    }
}

/// parseInt(t, 10)
fn parse_int(t: &str) -> f64 {
    let t = t.trim_start();
    let (sign, rest) = match t.as_bytes().first() {
        Some(b'-') => (-1.0, &t[1..]),
        Some(b'+') => (1.0, &t[1..]),
        _ => (1.0, t),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    sign * digits.parse::<f64>().unwrap_or(f64::NAN)
}

/// Text unter dem Haken „$$ schreiben“ (write_hint)
pub fn write_hint(tx: &Texts, kind: &str, s_max: &str) -> String {
    if kind == "laser" {
        tx.tv("mw.writeLaser", &[("s", s_max.to_string())])
    } else {
        tx.t("mw.writeMill")
    }
}

pub fn origin_key(o: &str) -> &'static str {
    match o {
        "top-left" => "rp.originTL",
        "top-right" => "rp.originTR",
        "bottom-left" => "rp.originBL",
        _ => "rp.originBR",
    }
}
pub fn k40_label(b: &str) -> String {
    match b {
        "M2" => "M2 Nano".into(),
        "M3" => "M3 Nano".into(),
        _ => b.into(),
    }
}

// ------------------------------------------------------------------ Laser-Werte (src/laserLayers.ts)

fn layer_cuts(job: Value) -> Value {
    let rt = crate::gcode::js_roundtrip;
    serde_json::from_value::<crate::layercuts::Job>(rt(job)).map(|j| rt(crate::layercuts::run(&j))).unwrap_or(Value::Null)
}
fn assign(mut base: Value, add: Value) -> Value {
    if let (Some(b), Value::Object(a)) = (base.as_object_mut(), add) {
        for (k, v) in a {
            b.insert(k, v);
        }
    }
    base
}

/// setLaserSettings({sMax, dynamic}) nach dem Start (initLaserLayers): Schlüssel und Texte, die die App danach im
/// localStorage hat (save(): Ebenen, gewählte Ebene, Einstellungen). Ohne gültige Ebenen legt die App die drei ab Werk an
/// und vergisst die gespeicherten Einstellungen – genauso hier.
pub fn laser_writes(st: &Settings, tx: &Texts, s_max: &Value, dynamic: &Value) -> Vec<(&'static str, String)> {
    laser_set_writes(st, tx, json!({ "sMax": s_max, "dynamic": dynamic }))
}
/// dasselbe für beliebige Felder (setLaserSettings(patch): Schnittbreite und Versatz der Testkarte, tcardread.rs)
pub fn laser_set_writes(st: &Settings, tx: &Texts, patch: Value) -> Vec<(&'static str, String)> {
    let stored = |k: &str| st.json(k).map(crate::gcode::js_roundtrip);
    let mut layers = match stored("cnc_craft_laser_layers") {
        Some(raw @ Value::Array(_)) => match layer_cuts(json!({ "op": "laser", "raw": raw })) {
            Value::Array(a) => a,
            _ => vec![],
        },
        _ => vec![],
    };
    let reset = layers.is_empty();
    if reset {
        let names = [tx.raw("laser.defEngrave"), tx.raw("laser.defMark"), tx.raw("laser.defCut")];
        if let Value::Array(a) = layer_cuts(json!({ "op": "laserDefaults", "names": names })) {
            layers = a;
        }
    }
    let want = st.get("cnc_craft_active_laser_layer");
    let id = |x: &Value| x.get("id").and_then(Value::as_str).map(str::to_string);
    let active = want
        .as_deref()
        .and_then(|w| layers.iter().find(|x| id(x).as_deref() == Some(w)))
        .or_else(|| layers.iter().find(|x| id(x).as_deref() == Some("L1")))
        .or(layers.first())
        .and_then(id);
    let mut settings = json!({ "sMax": 1000, "dynamic": true, "avoidCut": false, "optimizeOrder": true, "shareCuts": false, "cornerPower": false,
        "cornerAccel": 1000, "cornerMin": 20, "kerf": 0, "scanOffsets": [] });
    if !reset {
        if let Some(s) = stored("cnc_craft_laser_settings") {
            settings = assign(settings, layer_cuts(json!({ "op": "laserSet", "s": s, "load": true })));
        }
    }
    settings = assign(settings, layer_cuts(json!({ "op": "laserSet", "s": patch })));
    let mut out = vec![("cnc_craft_laser_layers", Value::Array(layers).to_string())];
    if let Some(a) = active {
        out.push(("cnc_craft_active_laser_layer", a));
    }
    out.push(("cnc_craft_laser_settings", settings.to_string()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn st(pairs: &[(&str, &str)]) -> Settings {
        Settings::from_map(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>())
    }

    #[test]
    fn the_tables_of_the_app() {
        assert_eq!((brands().len(), profiles().len()), (18, 66));
        for k in KINDS {
            assert!(profiles().iter().any(|p| s(p, "kind") == k), "{k}");
        }
    }

    #[test]
    fn saved_machine_is_checked_like_load_r() {
        let tx = Texts::new("en");
        assert_eq!(load(&st(&[]), "laser"), None);
        let a = st(&[("cnc_craft_machine_profile_laser", r#"{"id":"x","w":"400","h":300.5,"z":0,"baud":0,"sMax":-1,"dynamic":0,"origin":"middle","protocol":"usb","board":7,"net":"1.2.3.4:23","extra":1}"#)]);
        let m = load(&a, "laser").unwrap();
        assert_eq!(m.to_string(), r#"{"id":"x","name":"","kind":"mill","w":400,"h":300.5,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","protocol":"grbl","net":"1.2.3.4:23"}"#);
        // alte Einzel-Speicherung nur bei passender Art; Größe 0 = keine Maschine
        let old = st(&[("cnc_craft_machine_profile", r#"{"kind":"mill","w":10,"h":20,"dynamic":false}"#)]);
        assert!(load(&old, "laser").is_none());
        assert_eq!(load(&old, "mill").unwrap()["dynamic"], false);
        assert!(load(&st(&[("cnc_craft_machine_profile_mill", r#"{"w":0,"h":20}"#)]), "mill").is_none());
        assert!(load(&st(&[("cnc_craft_machine_profile_mill", "null")]), "mill").is_none());
        assert_eq!(line(&tx, None), tx.t("mw.none"));
        let sv = json!({"id": "custom-mill", "name": "x", "w": 300.04, "h": 200});
        assert_eq!(line(&tx, Some(&sv)), format!("{} · 300 × 200 mm", tx.tv("mw.current", &[("name", tx.t("mw.m.customMill"))])));
    }

    #[test]
    fn wizard_lists_follow_the_kind_and_the_search() {
        let tx = Texts::new("en");
        let empty = st(&[]);
        let mut w = Wiz::start(&empty, "laser", None, false).unwrap();
        assert_eq!((w.brand.as_str(), w.current.as_str()), ("custom", "custom-laser"));
        assert_eq!((w.f.w.as_str(), w.f.h.as_str(), w.f.s_max.as_str(), w.f.dynamic, w.f.baud.as_str()), ("400", "400", "1000", true, "115200"));
        assert_eq!(w.f.bauds, vec![250000.0, 230400.0, 115200.0, 57600.0, 9600.0]);
        let (b, m) = w.lists(&tx);
        assert!(b.iter().all(|b| profiles().iter().any(|p| s(p, "brand") == s(b, "id") && s(p, "kind") == "laser")));
        assert!(m.iter().all(|p| s(p, "kind") == "laser" && s(p, "brand") == "custom"));
        // Suche: Marke rückt nach
        w.search("  XTOOL ");
        let (_, m) = w.lists(&tx);
        assert_eq!(w.brand, "xtool");
        assert!(!m.is_empty() && m.iter().all(|p| s(p, "brand") == "xtool"));
        w.search("nothing-like-this");
        let (b, m) = w.lists(&tx);
        assert!(b.is_empty() && m.is_empty());
        w.search("");
        w.tab(&empty, "plotter");
        assert_eq!(w.current().map(|p| s(p, "kind")), Some("plotter"));
        // gemerkte Maschine: ihr Profil vorgewählt, ihre Werte vorgeschlagen
        let mine = st(&[("cnc_craft_machine_profile_mill", r#"{"id":"proxxon-ff500","kind":"mill","w":280,"h":90,"z":200,"baud":250000}"#)]);
        let saved = load(&mine, "mill");
        let w = Wiz::start(&mine, "mill", saved.as_ref(), false).unwrap();
        assert_eq!((w.brand.as_str(), w.current.as_str(), w.f.w.as_str(), w.f.z.as_str(), w.f.baud.as_str()), ("proxxon", "proxxon-ff500", "280", "200", "250000"));
    }

    #[test]
    fn apply_takes_the_fields_and_falls_back_to_the_profile() {
        let tx = Texts::new("de");
        let mut w = Wiz::start(&st(&[]), "mill", None, false).unwrap();
        w.f.w = "512.6".into();
        w.f.h = "abc".into();
        w.f.z = "0".into();
        w.f.baud = "250000".into();
        w.f.origin = "top-right".into();
        let r = w.result(&tx).unwrap();
        assert_eq!(
            r.to_string(),
            format!(r#"{{"id":"custom-mill","name":"{}","kind":"mill","w":513,"h":300,"z":50,"baud":250000,"sMax":1000,"dynamic":false,"origin":"top-right","protocol":"grbl"}}"#, tx.t("mw.m.customMill"))
        );
        // was übernommen wurde, liest load() genauso wieder
        let back = st(&[("cnc_craft_machine_profile_mill", &r.to_string())]);
        let l = load(&back, "mill").unwrap();
        assert_eq!((l["w"].clone(), l["z"].clone(), l["origin"].clone()), (json!(513), json!(50), json!("top-right")));
        assert_eq!(parse_int(" 12x"), 12.0);
        assert!(parse_int("x").is_nan());
    }

    /// Zwilling: was die App nach „Übernehmen“ an Laser-Werten speichert, Tabellen und Namen (tests/machine-fixtures.ts)
    #[test]
    fn twins_of_the_app() {
        let f: Value = serde_json::from_str(include_str!("../tests/fixtures/machine-twins.json")).unwrap();
        assert_eq!(f["tables"]["profiles"].as_array().unwrap().as_slice(), profiles());
        assert_eq!(f["tables"]["brands"].as_array().unwrap().as_slice(), brands());
        let cases = f["cases"].as_array().unwrap();
        assert!(cases.len() >= 5);
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let map: HashMap<String, String> = c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
            let st = Settings::from_map(map);
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let p = profile_by_id(c["profile"].as_str().unwrap()).unwrap();
            let s_max = c.get("sMax").cloned().unwrap_or_else(|| p["sMax"].clone());
            let dynamic = c.get("dynamic").cloned().unwrap_or_else(|| p["dynamic"].clone());
            let got: HashMap<&str, String> = laser_writes(&st, &tx, &s_max, &dynamic).into_iter().collect();
            for (k, want) in c["after"].as_object().unwrap() {
                // gespeicherte Texte vergleichen (nicht gesetzte Schlüssel: der alte Wert bleibt)
                let have = got.get(k.as_str()).cloned().or_else(|| st.get(k));
                assert_eq!(have.as_deref(), want.as_str(), "{name}: {k}");
            }
            let names: Vec<String> = profiles().iter().map(|p| profile_name(&tx, p)).collect();
            let want: Vec<&str> = c["names"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
            assert_eq!(names, want, "{name}");
        }
    }
}
