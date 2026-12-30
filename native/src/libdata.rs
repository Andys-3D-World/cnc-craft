//! BIBLIOTHEKEN WIE IN DER APP – Daten und Abläufe ohne Oberfläche (die Seite: libtab.rs).
//!
//! Fräswerkzeuge (toolLibrary.ts), Laser-Ebenen (laserLayers.ts), Plasma-Schnitte (plasmaCuts.ts) und Drehmeißel
//! (lathe/latheJob.ts): laden wie die App beim Start (gespeicherte Liste, sonst die ab Werk), anlegen, ändern, kopieren,
//! löschen, verschieben, Standard wählen, Einstellungen – jede Prüfung rechnen dieselben Rust-Teile wie in der App
//! (cutdata.rs, layercuts.rs, latheset.rs, unverändert eingebunden). Sicherung (libbak.rs der App): Datei zusammenstellen,
//! lesen (auch nackte Listen und Fusion-360-Bibliotheken) und übernehmen (hinzufügen oder ersetzen).
//! Gespeichert wird nur in der Datei des Probestücks (natstore.rs) unter denselben Schlüsseln wie in der App.
use crate::natstore::Store;
use crate::settings::Settings;
use crate::shipnames::{Name, Part};
use crate::texts::Texts;
use crate::{cutdata, fusiontools, latheset, layercuts};
use serde_json::{json, Map, Number, Value};

pub const LIB_FORMAT: &str = "cnc-craft-library";

/// Die vier Bibliotheken in der Reihenfolge der App (ALL_KINDS)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Tools,
    Laser,
    Plasma,
    Lathe,
}
pub const KINDS: [Kind; 4] = [Kind::Tools, Kind::Laser, Kind::Plasma, Kind::Lathe];

impl Kind {
    /// Name in der Sicherungsdatei und in den Texten (lib.io.n.tools …)
    pub fn id(self) -> &'static str {
        match self {
            Kind::Tools => "tools",
            Kind::Laser => "laser",
            Kind::Plasma => "plasma",
            Kind::Lathe => "lathe",
        }
    }
    /// Liste in der Sicherungsdatei
    fn list_key(self) -> &'static str {
        match self {
            Kind::Laser => "layers",
            Kind::Plasma => "cuts",
            _ => "tools",
        }
    }
    /// Maschinen-Modus der Bibliothek
    pub fn mode(self) -> &'static str {
        match self {
            Kind::Tools => "mill",
            Kind::Laser => "laser",
            Kind::Plasma => "plasma",
            Kind::Lathe => "lathe",
        }
    }
    /// Bibliothek zum Maschinen-Modus (Plotter hat keine: Fräse wie in der App)
    pub fn of_mode(mode: &str) -> Kind {
        match mode {
            "laser" => Kind::Laser,
            "plasma" => Kind::Plasma,
            "lathe" => Kind::Lathe,
            _ => Kind::Tools,
        }
    }
    /// Schlüssel im localStorage der App: Liste, gewählter Eintrag, Einstellungen
    pub fn keys(self) -> (&'static str, Option<&'static str>, Option<&'static str>) {
        match self {
            Kind::Tools => ("cnc_craft_tool_library", Some("cnc_craft_active_tool_id"), Some("cnc_craft_tool_settings")),
            Kind::Laser => ("cnc_craft_laser_layers", Some("cnc_craft_active_laser_layer"), Some("cnc_craft_laser_settings")),
            Kind::Plasma => ("cnc_craft_plasma_cuts", Some("cnc_craft_active_plasma_cut"), Some("cnc_craft_plasma_settings")),
            Kind::Lathe => ("cnc_craft_lathe_tools", None, None),
        }
    }
    fn id_prefix(self) -> &'static str {
        match self {
            Kind::Tools => "t",
            Kind::Laser => "L",
            Kind::Plasma => "P",
            Kind::Lathe => "l",
        }
    }
}

/// Weitere Schlüssel, die die Bibliothek schreibt (Fräs-Profile kommen mit der Sicherung)
pub const KEY_PROFILES: &str = "cnc_craft_mill_profiles";
pub const KEY_MATERIALS: &str = "cnc_craft_materials";

/// Farben wie in LightBurn (LAYER_COLORS in laserLayers.ts)
pub const LAYER_COLORS: [&str; 12] = ["#ff4040", "#3d8bff", "#2ecc71", "#ffb020", "#c06bff", "#00d0e0", "#ff6ec7", "#a0d911", "#ff8a3d", "#8a8fff", "#e0e0e0", "#b08960"];
/// Farben der Werkzeuge nach Nummer (TOOL_COLORS in toolLibrary.ts)
pub const TOOL_COLORS: [&str; 8] = ["#ff9f43", "#c084fc", "#f472b6", "#a3e635", "#e2b882", "#94a3b8", "#818cf8", "#fda4af"];
pub const TOOL_TYPES: [&str; 15] = ["endmill", "ball", "bullnose", "vbit", "chamfer", "roundover", "tslot", "countersink", "drill", "spotdrill", "reamer", "facemill", "threadmill", "taper", "dragknife"];
/// noch keinem Material zugeordnet (ein Schleppmesser fräst nicht und zählt nicht mit)
pub fn no_mats(t: &Value) -> bool {
    !is_knife(t) && crate::toolmats::clean(t.get("mats")).is_empty()
}
/// Schleppmesser: wird gezogen, die Spindel bleibt aus
pub fn is_knife(t: &Value) -> bool {
    text(t, "type") == "dragknife"
}
pub const CONE_TYPES: [&str; 5] = ["vbit", "chamfer", "countersink", "drill", "spotdrill"];
pub const COATINGS: [&str; 8] = ["none", "tin", "tialn", "altin", "alcrn", "crn", "zrn", "dlc"];
pub const RIGIDITIES: [&str; 4] = ["weak", "light", "normal", "stiff"];
pub const ROUTER_MODELS: [&str; 4] = ["none", "makita", "dewalt", "own"];
pub const DEFAULT_PLUNGE: f64 = 300.0;
pub const DEFAULT_RAMP: f64 = 3.0;

// ------------------------------------------------------------------ JavaScript-Werte

/// JSON.parse(JSON.stringify(v)): ganze Kommazahlen werden ganze Zahlen, -0 wird 0
pub fn js_json(v: Value) -> Value {
    match v {
        Value::Number(n) if n.is_f64() => {
            let f = n.as_f64().unwrap_or(0.0);
            if f == 0.0 {
                json!(0)
            } else if f.fract() == 0.0 && f.abs() < 9.0e15 {
                if f < 0.0 {
                    Value::Number(Number::from(f as i64))
                } else {
                    Value::Number(Number::from(f as u64))
                }
            } else {
                Value::Number(n)
            }
        }
        Value::Array(a) => Value::Array(a.into_iter().map(js_json).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, js_json(v))).collect()),
        other => other,
    }
}
fn cut_data(job: Value) -> Value {
    serde_json::from_value::<cutdata::Job>(js_json(job)).map(|j| js_json(cutdata::run(&j))).unwrap_or(Value::Null)
}
fn layer_cuts(job: Value) -> Value {
    serde_json::from_value::<layercuts::Job>(js_json(job)).map(|j| js_json(layercuts::run(&j))).unwrap_or(Value::Null)
}
fn arr(v: Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a,
        _ => vec![],
    }
}
pub fn id_of(v: &Value) -> &str {
    v.get("id").and_then(Value::as_str).unwrap_or("")
}
pub fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}
pub fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
/// Wahrheitswert wie in JavaScript
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
fn is_obj(v: &Value) -> bool {
    v.is_object()
}
/// `{...a, ...b}`
fn spread(a: &Value, b: &Value) -> Value {
    let mut m = a.as_object().cloned().unwrap_or_default();
    if let Some(o) = b.as_object() {
        for (k, v) in o {
            m.insert(k.clone(), v.clone());
        }
    }
    Value::Object(m)
}
/// `String(Math.round(v * 100) / 100)` (fmt in toolLibrary.ts)
pub fn fmt(v: f64) -> String {
    crate::jsmath::js_num(crate::jsmath::js_round(v * 100.0) / 100.0)
}

/// Werte der Bibliothek (nur Daten, wie im Speicher der App)
#[derive(Clone, Debug, PartialEq)]
pub struct Lib {
    pub items: Vec<Value>,
    pub active: Option<String>,
    /// Einstellungen (Werkzeug-, Laser-, Plasma-Einstellungen); Drehbank: Null
    pub settings: Value,
}

impl Lib {
    pub fn get(&self, id: &str) -> Option<&Value> {
        self.items.iter().find(|x| id_of(x) == id)
    }
    pub fn pos(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|x| id_of(x) == id)
    }
    /// gewählter Eintrag; fehlt er: der erste
    pub fn active_id(&self) -> Option<String> {
        self.active.clone().filter(|a| self.get(a).is_some()).or_else(|| self.items.first().map(|x| id_of(x).to_string()))
    }
}

/// Alle vier Bibliotheken
#[derive(Clone, Debug)]
pub struct Libs {
    pub tools: Lib,
    pub laser: Lib,
    pub plasma: Lib,
    pub lathe: Lib,
    /// Materialien des Rechners (eingebaut mit Änderungen + eigene)
    pub materials: Vec<Value>,
    /// Fräs-Profile (nur für die Sicherung)
    pub profiles: Vec<Value>,
    /// Rechner, der zuletzt geändert hat (Werkstatt-Sync der App)
    device: String,
    /// Zeit für Zeitstempel; None = jetzt (Tests setzen eine feste)
    clock: Option<f64>,
    /// fortlaufend für neue Kennungen
    next: u64,
    /// Sprache, in der mitgelieferte Namen gezeigt werden (shipnames.rs)
    lang: String,
}

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}
fn base36(mut n: u64) -> String {
    let d = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut s = Vec::new();
    loop {
        s.push(d[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Ergebnis „Datei lesen“
#[derive(Clone, Debug, PartialEq)]
pub struct LibFile {
    pub data: Value,
    /// Einträge aus einer Fusion-Bibliothek, die keine passenden Fräser waren
    pub fusion_skipped: usize,
    /// Werkzeugliste aus Vectric: so viele Einträge sind übersprungen (None = andere Datei)
    pub vectric: Option<usize>,
}

/// Werkzeuge der weiteren Bearbeitungen einer Form (ops, milljob.rs)
pub fn op_tools(s: &Value) -> impl Iterator<Item = &str> {
    s.get("ops").and_then(Value::as_array).into_iter().flatten().filter_map(|o| o.get("toolId")?.as_str())
}

impl Libs {
    /// Wie die App beim Start (initToolLibrary, initLaserLayers, initPlasmaCuts, initLathe)
    pub fn load(st: &Settings, tx: &Texts) -> Self {
        let device = st.get("cnc_craft_sync_device").map(|d| d.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).take(24).collect::<String>()).filter(|d| !d.is_empty()).unwrap_or_else(|| "native".into());
        let mut me = Libs {
            tools: Lib { items: vec![], active: None, settings: Value::Null },
            laser: Lib { items: vec![], active: None, settings: Value::Null },
            plasma: Lib { items: vec![], active: None, settings: Value::Null },
            lathe: Lib { items: vec![], active: None, settings: Value::Null },
            materials: vec![],
            profiles: vec![],
            device,
            clock: None,
            next: now_ms() as u64 % 1_000_000_000,
            lang: tx.lang.clone(),
        };
        let raw = |k: &str| st.json(k).map(js_json);
        // Fräse: Materialien, Einstellungen (ohne Prüfung übernommen wie Object.assign), Liste, gewähltes Werkzeug
        me.materials = arr(cut_data(json!({ "op": "materials", "data": raw(KEY_MATERIALS).filter(is_obj).unwrap_or(json!({})) })));
        let mut ts = json!({ "minRpm": 0, "maxRpm": 24000, "maxFeed": 3000, "spindleW": 0, "material": "softwood", "rigid": "normal", "router": "none", "dial": "" });
        if let Some(s) = raw("cnc_craft_tool_settings").filter(is_obj) {
            ts = spread(&ts, &s);
        }
        me.tools.settings = ts;
        if let Some(l @ Value::Array(_)) = raw("cnc_craft_tool_library") {
            let items = arr(cut_data(json!({ "op": "tools", "raw": l })));
            me.tools.items = me.fresh_x(Kind::Tools, items);
        }
        if me.tools.items.is_empty() {
            me.tools.items = arr(cut_data(json!({ "op": "defaultTools", "names": [tx.raw("lib.default1"), tx.raw("lib.default2")], "ramp": DEFAULT_RAMP })));
        }
        me.tools.active = Self::pick(&me.tools.items, st.get("cnc_craft_active_tool_id"), None);
        // Laser: fehlt die Liste, speichert die App sie mit den Einstellungen ab Werk (die gespeicherten gelten dann nicht)
        let mut ls = json!({ "sMax": 1000, "dynamic": true, "avoidCut": false, "optimizeOrder": true, "shareCuts": false, "cornerPower": false, "cornerAccel": 1000, "cornerMin": 20, "kerf": 0, "scanOffsets": [] });
        if let Some(l @ Value::Array(_)) = raw("cnc_craft_laser_layers") {
            let items = arr(layer_cuts(json!({ "op": "laser", "raw": l })));
            me.laser.items = me.fresh_x(Kind::Laser, items);
        }
        let laser_reset = me.laser.items.is_empty();
        if laser_reset {
            me.laser.items = arr(layer_cuts(json!({ "op": "laserDefaults", "names": [tx.raw("laser.defEngrave"), tx.raw("laser.defMark"), tx.raw("laser.defCut")] })));
        }
        me.laser.active = Self::pick(&me.laser.items, st.get("cnc_craft_active_laser_layer"), Some("L1"));
        if !laser_reset {
            if let Some(s) = raw("cnc_craft_laser_settings") {
                ls = spread(&ls, &layer_cuts(json!({ "op": "laserSet", "s": s, "load": true })));
            }
        }
        me.laser.settings = ls;
        // Plasma
        let mut ps = json!({ "safeZ": 10, "useZ": true, "probe": false, "probeOffset": 0, "probeDist": 100, "overcut": 1, "thc": "none", "thcOut": "M8", "antiDive": 5, "smallHole": 25, "holeSpeed": 60, "avoidCut": true, "optimizeOrder": true, "shareCuts": false, "spotMax": 0, "spotTime": 100, "probeSkip": 0, "spread": false });
        if let Some(l @ Value::Array(_)) = raw("cnc_craft_plasma_cuts") {
            let items = arr(layer_cuts(json!({ "op": "plasma", "raw": l })));
            me.plasma.items = me.fresh_x(Kind::Plasma, items);
        }
        let plasma_reset = me.plasma.items.is_empty();
        if plasma_reset {
            me.plasma.items = arr(layer_cuts(json!({ "op": "plasmaDefaults", "names": [tx.raw("plasma.def2"), tx.raw("plasma.def4"), tx.raw("plasma.def6")] })));
        }
        me.plasma.active = Self::pick(&me.plasma.items, st.get("cnc_craft_active_plasma_cut"), None);
        if !plasma_reset {
            if let Some(s) = raw("cnc_craft_plasma_settings") {
                ps = spread(&ps, &layer_cuts(json!({ "op": "plasmaSet", "s": s })));
            }
        }
        me.plasma.settings = ps;
        // Drehbank: Rust räumt auf, nichts übrig → die ab Werk
        me.lathe.items = js_json(json!(latheset::clean_tools(&raw("cnc_craft_lathe_tools").unwrap_or(Value::Null)))).as_array().cloned().unwrap_or_default();
        // mitgelieferte Namen in der heutigen Sprache (gespeichert sind sie in der von damals)
        for k in KINDS {
            crate::shipnames::follow_all(k, &mut me.lib_mut(k).items, &tx.lang);
        }
        // Fräs-Profile
        me.profiles = arr(cut_data(json!({ "op": "profiles", "raw": raw(KEY_PROFILES).unwrap_or(json!([])) })));
        me
    }

    /// Feste Uhr und Kennungen (Tests)
    #[cfg(test)]
    pub fn fixed(mut self, clock: f64) -> Self {
        self.clock = Some(clock);
        self.next = 0;
        self
    }

    fn pick(items: &[Value], want: Option<String>, second: Option<&str>) -> Option<String> {
        let find = |id: &str| items.iter().find(|x| id_of(x) == id).map(|x| id_of(x).to_string());
        want.as_deref().and_then(find).or_else(|| second.and_then(find)).or_else(|| items.first().map(|x| id_of(x).to_string()))
    }

    pub fn lib(&self, k: Kind) -> &Lib {
        match k {
            Kind::Tools => &self.tools,
            Kind::Laser => &self.laser,
            Kind::Plasma => &self.plasma,
            Kind::Lathe => &self.lathe,
        }
    }
    fn lib_mut(&mut self, k: Kind) -> &mut Lib {
        match k {
            Kind::Tools => &mut self.tools,
            Kind::Laser => &mut self.laser,
            Kind::Plasma => &mut self.plasma,
            Kind::Lathe => &mut self.lathe,
        }
    }

    // -------------------------------------------------------------- Kennungen, Zeitstempel, Prüfen

    /// neue Kennung, die es in der Liste noch nicht gibt
    fn new_id(&mut self, k: Kind) -> String {
        loop {
            self.next += 1;
            let id = format!("{}{}", k.id_prefix(), base36(self.next * 7919 + 13));
            if self.lib(k).get(&id).is_none() {
                return id;
            }
        }
    }
    /// leere Kennung ("x?" aus Rust) → eine neue (cleanListInRust)
    fn fresh_x(&mut self, k: Kind, l: Vec<Value>) -> Vec<Value> {
        let mut out = Vec::with_capacity(l.len());
        for mut e in l {
            if id_of(&e) == "x?" {
                self.next += 1;
                e["id"] = json!(format!("x{}", base36(self.next)));
            }
            out.push(e);
        }
        let _ = k;
        out
    }
    /// stamp(): letzte Änderung und Rechner
    fn stamp(&self, mut x: Value) -> Value {
        x["updated"] = json!(self.clock.unwrap_or_else(now_ms));
        x["device"] = json!(self.device);
        js_json(x)
    }
    /// sanitize eines Eintrags (eine Liste mit einem Eintrag, wie in der App)
    pub fn sanitize(k: Kind, x: &Value) -> Option<Value> {
        let job = match k {
            Kind::Tools => cut_data(json!({ "op": "tools", "raw": [x] })),
            Kind::Laser => layer_cuts(json!({ "op": "laser", "raw": [x] })),
            Kind::Plasma => layer_cuts(json!({ "op": "plasma", "raw": [x] })),
            Kind::Lathe => return None,
        };
        arr(job).into_iter().next()
    }
    fn sanitize_list(k: Kind, raw: &Value) -> Vec<Value> {
        match k {
            Kind::Tools => arr(cut_data(json!({ "op": "tools", "raw": raw }))),
            Kind::Laser => arr(layer_cuts(json!({ "op": "laser", "raw": raw }))),
            Kind::Plasma => arr(layer_cuts(json!({ "op": "plasma", "raw": raw }))),
            Kind::Lathe => js_json(json!(latheset::clean_tools(raw))).as_array().cloned().unwrap_or_default(),
        }
    }
    /// Drehbank: ganze Liste neu prüfen (setLatheTools)
    fn set_lathe(&mut self, list: Vec<Value>) {
        self.lathe.items = Self::sanitize_list(Kind::Lathe, &Value::Array(list));
    }
    fn free_color(list: &[Value]) -> Option<&'static str> {
        LAYER_COLORS.iter().copied().find(|c| !list.iter().any(|x| text(x, "color") == *c))
    }

    // -------------------------------------------------------------- Ändern

    /// Neuer Eintrag hinten (addTool / addLayer / addCut / add_tool der Drehbank); Rückgabe: Kennung
    pub fn add(&mut self, k: Kind, data: &Value) -> Option<String> {
        if k == Kind::Lathe {
            let ids: Vec<String> = self.lathe.items.iter().map(|x| id_of(x).to_string()).collect();
            let mut n = 1;
            while ids.contains(&format!("l{n}")) {
                n += 1;
            }
            let id = format!("l{n}");
            let most = self.lathe.items.iter().fold(0.0f64, |m, x| m.max(num(x, "num")));
            let mut o = data.clone();
            o["id"] = json!(id);
            o["num"] = json!((most + 1.0).min(999.0));
            let mut list = self.lathe.items.clone();
            list.push(js_json(o));
            self.set_lathe(list);
            return Some(id);
        }
        let mut d = data.clone();
        if k != Kind::Tools && !d.get("color").and_then(Value::as_str).is_some_and(|c| !c.is_empty()) {
            let items = &self.lib(k).items;
            d["color"] = json!(Self::free_color(items).unwrap_or(LAYER_COLORS[items.len() % LAYER_COLORS.len()]));
        }
        let id = self.new_id(k);
        d["id"] = json!(id);
        let x = self.stamp(Self::sanitize(k, &d)?);
        let id = id_of(&x).to_string();
        self.lib_mut(k).items.push(x);
        Some(id)
    }

    /// Werte ändern ({...alt, ...neu, id}); Drehbank: Eintrag ersetzen
    pub fn update(&mut self, k: Kind, id: &str, data: &Value) {
        let Some(i) = self.lib(k).pos(id) else { return };
        if k == Kind::Lathe {
            let mut list = self.lathe.items.clone();
            list[i] = data.clone();
            self.set_lathe(list);
            return;
        }
        let mut merged = spread(&self.lib(k).items[i], data);
        merged["id"] = json!(id);
        if let Some(x) = Self::sanitize(k, &merged) {
            let x = self.stamp(x);
            self.lib_mut(k).items[i] = x;
        }
    }

    /// Löschen – mindestens ein Eintrag bleibt; der gelöschte Standard geht auf den ersten
    pub fn remove(&mut self, k: Kind, id: &str) -> bool {
        let l = self.lib_mut(k);
        if l.items.len() <= 1 || l.get(id).is_none() {
            return false;
        }
        l.items.retain(|x| id_of(x) != id);
        if l.active.as_deref() == Some(id) || l.active.as_deref().is_some_and(|a| l.get(a).is_none()) {
            l.active = l.items.first().map(|x| id_of(x).to_string());
        }
        if k == Kind::Lathe {
            let list = self.lathe.items.clone();
            self.set_lathe(list);
        }
        true
    }

    /// Kopie direkt dahinter („… (Kopie)“, bei Laser/Plasma eine freie Farbe); Drehbank: hinten mit neuer Nummer
    pub fn duplicate(&mut self, k: Kind, id: &str, tx: &Texts) -> Option<String> {
        let src = self.lib(k).get(id)?.clone();
        if k == Kind::Lathe {
            let mut o = src;
            if let Some(m) = o.as_object_mut() {
                m.remove("id");
                m.remove("num");
            }
            return self.add(k, &o);
        }
        let mut d = src.clone();
        d["id"] = json!(self.new_id(k));
        d["name"] = json!(tx.raw("lib.copyName").replace("{name}", text(&src, "name")));
        if k != Kind::Tools {
            d["color"] = json!(Self::free_color(&self.lib(k).items).unwrap_or(text(&src, "color")));
        }
        let x = self.stamp(Self::sanitize(k, &d)?);
        let nid = id_of(&x).to_string();
        let at = self.lib(k).pos(id)? + 1;
        self.lib_mut(k).items.insert(at, x);
        Some(nid)
    }

    /// Zwei Einträge tauschen ihre Plätze (swapTools; moveLayer/moveCut mit dem Nachbarn)
    pub fn swap(&mut self, k: Kind, a: &str, b: &str) {
        let l = self.lib_mut(k);
        if let (Some(i), Some(j)) = (l.pos(a), l.pos(b)) {
            if i != j {
                l.items.swap(i, j);
            }
        }
    }
    /// Nach oben (-1) / unten (+1) in der ganzen Liste
    pub fn shift(&mut self, k: Kind, id: &str, dir: i64) {
        let l = self.lib_mut(k);
        let Some(i) = l.pos(id) else { return };
        let j = i as i64 + dir;
        if j >= 0 && (j as usize) < l.items.len() {
            l.items.swap(i, j as usize);
        }
    }

    pub fn set_active(&mut self, k: Kind, id: &str) {
        let l = self.lib_mut(k);
        if l.get(id).is_some() {
            l.active = Some(id.to_string());
        }
    }

    /// Einstellungen ändern – Rust gibt nur die Felder zurück, die übernommen werden (setToolSettings …)
    pub fn set_settings(&mut self, k: Kind, s: &Value) {
        let add = match k {
            Kind::Tools => {
                let mats: Vec<Value> = self.materials.iter().map(|m| m["id"].clone()).collect();
                cut_data(json!({ "op": "toolSet", "s": s, "materials": mats }))
            }
            Kind::Laser => layer_cuts(json!({ "op": "laserSet", "s": s })),
            Kind::Plasma => layer_cuts(json!({ "op": "plasmaSet", "s": s })),
            Kind::Lathe => return,
        };
        let l = self.lib_mut(k);
        l.settings = spread(&l.settings, &add);
    }

    // -------------------------------------------------------------- Fräse: Rechner und Namen

    /// Schnittdaten-Vorschlag (calcCutData)
    pub fn calc_cut(&self, tool: &Value, material: &str) -> Value {
        let st = &self.tools.settings;
        cut_data(json!({ "op": "calc", "tool": tool, "materials": self.materials, "material": material,
            "st": { "minRpm": st["minRpm"], "maxRpm": st["maxRpm"], "maxFeed": st["maxFeed"], "rigid": st["rigid"] } }))
    }
    /// Grenzen der Maschine aus den Einstellungen (für millcatalog.rs)
    pub fn limits(&self) -> cutdata::Limits {
        let s = |k: &str| self.tools.settings[k].clone();
        cutdata::Limits { min_rpm: s("minRpm"), max_rpm: s("maxRpm"), max_feed: s("maxFeed"), rigid: s("rigid") }
    }
    /// Fräser ohne Material-Haken, bei denen klar ist, wofür sie sind: Haken setzen. (gesetzt, offen geblieben)
    pub fn suggest_mats(&mut self) -> (usize, usize) {
        let open: Vec<(String, Vec<&str>)> = self.tools.items.iter().filter(|t| no_mats(t)).map(|t| (id_of(t).to_string(), crate::toolmats::suggest(t))).collect();
        let mut n = 0;
        for (id, m) in open.iter().filter(|x| !x.1.is_empty()) {
            self.update(Kind::Tools, id, &json!({ "mats": m }));
            n += 1;
        }
        (n, open.len() - n)
    }
    /// Typische Maße je Art (TYPE_DEFAULTS)
    pub fn type_defaults() -> Value {
        cut_data(json!({ "op": "types" }))
    }
    /// Name eines Materials: eingebaute übersetzt, eigene wie eingegeben
    pub fn material_name(&self, id: &str, tx: &Texts) -> String {
        match self.materials.iter().find(|m| text(m, "id") == id) {
            Some(m) if m.get("custom") == Some(&Value::Bool(true)) => {
                let n = text(m, "name");
                if n.is_empty() { "?".into() } else { n.into() }
            }
            _ => tx.t(&format!("tl.mat.{id}")),
        }
    }
    /// Alle Werkzeuge für ein Material neu rechnen (Knopf „alle neu berechnen“). Was für etwas anderes angehakt ist,
    /// bleibt: ein Alu-Fräser soll keine Holzwerte bekommen
    pub fn recalc_all(&mut self, material: &str) {
        let ids: Vec<String> = self.tools.items.iter().map(|x| id_of(x).to_string()).collect();
        for id in ids {
            // ein Schleppmesser fräst nicht: seine Werte bleiben
            let Some(tl) = self.tools.get(&id).cloned().filter(|t| !is_knife(t) && !crate::toolmats::wrong_for(t, material)) else { continue };
            let r = self.calc_cut(&tl, material);
            let d = json!({ "rpm": r["rpm"], "feedrate": r["feedrate"], "plungeFeed": r["plungeFeed"], "stepZ": r["stepZ"] });
            self.update(Kind::Tools, &id, &d);
        }
    }

    /// Werkstatt-Sync: Stand aus dem Ordner übernehmen (applySyncedTools/Layers/Cuts): prüfen wie jede Liste, nach der
    /// gemeinsamen Reihenfolge sortieren. false = nichts Brauchbares (dann bleibt alles); (true, false) = schon gleich
    pub fn apply_synced(&mut self, k: Kind, entries: &[Value], order: &[Value]) -> (bool, bool) {
        if k == Kind::Lathe {
            return (false, false);
        }
        let clean = Self::sanitize_list(k, &Value::Array(entries.to_vec()));
        let mut list = crate::rules::sort_by_order(&clean, order);
        // der andere Rechner kann in einer anderen Sprache laufen
        crate::shipnames::follow_all(k, &mut list, &self.lang);
        if list.is_empty() {
            return (false, false);
        }
        let l = self.lib_mut(k);
        if js_json(Value::Array(list.clone())) == js_json(Value::Array(l.items.clone())) {
            return (true, false);
        }
        l.items = list;
        if l.active.as_deref().is_none_or(|a| l.get(a).is_none()) {
            l.active = l.items.first().map(|x| id_of(x).to_string());
        }
        (true, true)
    }

    // -------------------------------------------------------------- Speichern (nur im Probestück)

    /// Liste, Standard und Einstellungen einer Bibliothek in die Datei des Probestücks
    pub fn store(&self, k: Kind, own: &mut Store) {
        let (list, active, settings) = k.keys();
        let l = self.lib(k);
        own.set(list, Value::Array(l.items.clone()).to_string());
        if let (Some(a), Some(id)) = (active, l.active_id()) {
            own.set(a, id);
        }
        if let Some(s) = settings {
            own.set(s, l.settings.to_string());
        }
        if k == Kind::Tools {
            own.set(KEY_PROFILES, Value::Array(self.profiles.clone()).to_string());
        }
    }
    /// Nur die Einstellungen. Beim Laser und beim Plasma gelten sie erst mit einer gespeicherten Liste (siehe `load`): Hat noch
    /// nie jemand eine Ebene geändert, kommt sie mit, sonst wäre der Haken gleich wieder weg
    pub fn store_settings(&self, k: Kind, st: &Settings, own: &mut Store) {
        let (list, _, settings) = k.keys();
        let missing = !st.get(list).is_some_and(|l| serde_json::from_str::<Vec<Value>>(&l).is_ok_and(|l| !l.is_empty()));
        if missing && matches!(k, Kind::Laser | Kind::Plasma) {
            self.store(k, own);
        } else if let Some(key) = settings {
            own.set(key, self.lib(k).settings.to_string());
        }
    }
    /// Eigene Werte einer Bibliothek löschen: danach gelten wieder die der App
    pub fn forget(k: Kind, own: &mut Store) {
        let (list, active, settings) = k.keys();
        own.remove(list);
        for x in [active, settings].into_iter().flatten() {
            own.remove(x);
        }
        if k == Kind::Tools {
            own.remove(KEY_PROFILES);
        }
    }

    // -------------------------------------------------------------- Sicherung (libbak.rs der App)

    /// Ein Teil der Sicherungsdatei (exportToolLibrary …)
    fn export_part(&self, k: Kind) -> Value {
        let l = self.lib(k);
        match k {
            Kind::Lathe => json!({ "tools": l.items }),
            _ => {
                let mut m = Map::new();
                m.insert(k.list_key().into(), json!(l.items));
                m.insert("settings".into(), l.settings.clone());
                m.insert("active".into(), l.active_id().map(Value::String).unwrap_or(Value::Null));
                if k == Kind::Tools {
                    m.insert("profiles".into(), json!(self.profiles));
                }
                Value::Object(m)
            }
        }
    }

    /// Sicherung der gewünschten Teile zusammenstellen (created = Zeitpunkt als ISO-Text)
    pub fn build_file(&self, kinds: &[Kind], app: &str, created: &str) -> Value {
        let mut f = Map::new();
        f.insert("format".into(), json!(LIB_FORMAT));
        f.insert("version".into(), json!(1));
        f.insert("app".into(), json!(app));
        f.insert("created".into(), json!(created));
        for k in KINDS {
            if kinds.contains(&k) {
                f.insert(k.id().into(), self.export_part(k));
            }
        }
        Value::Object(f)
    }
    /// Text der Datei wie JSON.stringify(f, null, 2) + "\n"
    pub fn file_text(f: &Value) -> String {
        format!("{}\n", serde_json::to_string_pretty(f).unwrap_or_default())
    }

    /// Anzahl Einträge je Teil
    pub fn counts(f: &Value) -> [usize; 4] {
        KINDS.map(|k| f.get(k.id()).and_then(|p| p.get(k.list_key())).and_then(Value::as_array).map_or(0, Vec::len))
    }
    /// "12 Werkzeuge, 3 Laser-Ebenen"
    pub fn counts_text(c: &[usize; 4], kinds: &[Kind], tx: &Texts) -> String {
        KINDS
            .iter()
            .zip(c)
            .filter(|(k, n)| kinds.contains(k) && **n > 0)
            .map(|(k, n)| tx.tv(&format!("lib.io.n.{}", k.id()), &[("n", n.to_string())]))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Datei-Inhalt lesen (parse_lib_file): auch eine nackte Liste (Art aus den Feldern) und Fusion-360-Bibliotheken.
    /// Err = keine Bibliothek (lib.io.invalid)
    pub fn parse_file(&self, src: &str) -> Result<LibFile, ()> {
        let data: Value = serde_json::from_str(src.strip_prefix('\u{feff}').unwrap_or(src)).map_err(|_| ())?;
        let mut f = Map::new();
        f.insert("format".into(), json!(LIB_FORMAT));
        f.insert("version".into(), json!(1));
        let mut skipped = 0;
        let has = |o: &Value, k: &str| o.as_object().is_some_and(|m| m.contains_key(k));
        if let Value::Array(a) = &data {
            let first = a.iter().find(|x| is_obj(x) || x.is_array()).cloned().unwrap_or(json!({}));
            if has(&first, "kerf") || has(&first, "pierceDelay") {
                f.insert("plasma".into(), json!({ "cuts": data }));
            } else if has(&first, "power") || has(&first, "interval") {
                f.insert("laser".into(), json!({ "layers": data }));
            } else if has(&first, "kappa") && has(&first, "vcPct") {
                f.insert("lathe".into(), json!({ "tools": data }));
            } else if has(&first, "diameter") || has(&first, "feedrate") {
                f.insert("tools".into(), json!({ "tools": data }));
            }
        } else if fusiontools::is_fusion_library(&data) {
            let (tools, sk) = fusiontools::fusion_to_tools(&data, text(&self.tools.settings, "material"));
            f.insert("app".into(), json!("Fusion 360"));
            f.insert("tools".into(), json!({ "tools": js_json(json!(tools)) }));
            skipped = sk;
        } else if is_obj(&data) {
            if let Some(fm) = data.get("format").filter(|v| truthy(v)) {
                if fm.as_str() != Some(LIB_FORMAT) {
                    return Err(());
                }
            }
            for k in ["app", "created"] {
                if let Some(s @ Value::String(_)) = data.get(k) {
                    f.insert(k.into(), s.clone());
                }
            }
            for kd in KINDS {
                if let Some(p) = data.get(kd.id()).filter(|p| truthy(p)) {
                    if p.get(kd.list_key()).is_some_and(Value::is_array) {
                        f.insert(kd.id().into(), p.clone());
                    }
                }
            }
        }
        let mut f = Value::Object(f);
        if Self::counts(&f).iter().all(|n| *n == 0) {
            return Err(());
        }
        // Kennungen als Text, sonst verwirft sanitize die Einträge
        for (kd, prefix) in [(Kind::Tools, "t"), (Kind::Laser, "L"), (Kind::Plasma, "P")] {
            if let Some(Value::Array(list)) = f.get_mut(kd.id()).and_then(|p| p.get_mut(kd.list_key())) {
                for (i, x) in list.iter_mut().enumerate() {
                    if truthy(x) && (is_obj(x) || x.is_array()) && !x.get("id").is_some_and(Value::is_string) {
                        let id = match x.get("id") {
                            None | Some(Value::Null) => format!("{prefix}{}", i + 1),
                            Some(v) => crate::twosided::js_string(v),
                        };
                        if let Some(m) = x.as_object_mut() {
                            m.insert("id".into(), json!(id));
                        }
                    }
                }
            }
        }
        Ok(LibFile { data: f, fusion_skipped: skipped, vectric: None })
    }

    /// Werkzeuge aus einer .vtdb-Datei von Vectric (vectrictools.rs). Err = keine oder beschädigt
    pub fn parse_vectric(&self, bytes: &[u8]) -> Result<LibFile, ()> {
        let (tools, n) = crate::vectrictools::read(bytes, text(&self.tools.settings, "material")).filter(|(l, _)| !l.is_empty()).ok_or(())?;
        let data = json!({ "format": LIB_FORMAT, "version": 1, "app": "Vectric", "tools": { "tools": js_json(json!(tools)) } });
        Ok(LibFile { data, fusion_skipped: 0, vectric: Some(n) })
    }

    /// Teile aus der Datei übernehmen; Rückgabe: Anzahl übernommener Einträge je Teil
    pub fn apply_file(&mut self, f: &Value, kinds: &[Kind], replace: bool) -> [usize; 4] {
        let mut r = [0usize; 4];
        for (i, k) in KINDS.iter().enumerate() {
            let Some(p) = f.get(k.id()).filter(|p| truthy(p)) else { continue };
            if !kinds.contains(k) {
                continue;
            }
            r[i] = match k {
                Kind::Lathe => self.import_lathe(p, replace),
                _ => self.import_part(*k, p, replace),
            };
            if *k == Kind::Tools {
                self.import_profiles(p.get("profiles"), replace);
            }
        }
        r
    }

    /// importToolLibrary / importLaserLibrary / importPlasmaLibrary
    fn import_part(&mut self, k: Kind, data: &Value, replace: bool) -> usize {
        let list = Self::sanitize_list(k, data.get(k.list_key()).unwrap_or(&Value::Null));
        let list = self.fresh_x(k, list);
        if list.is_empty() {
            return 0;
        }
        if !replace {
            return self.merge(k, list);
        }
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::with_capacity(list.len());
        for x in list {
            let mut x = x;
            let id = if seen.contains(&id_of(&x).to_string()) {
                // neue Kennung, die weder in der alten noch in der neuen Liste vorkommt
                loop {
                    let c = self.new_id(k);
                    if !seen.contains(&c) {
                        break c;
                    }
                }
            } else {
                id_of(&x).to_string()
            };
            seen.push(id.clone());
            x["id"] = json!(id);
            out.push(self.stamp(x));
        }
        let n = out.len();
        let want = data.get("active").and_then(Value::as_str).map(String::from);
        let l = self.lib_mut(k);
        l.items = out;
        l.active = want.filter(|w| l.get(w).is_some()).or_else(|| l.items.first().map(|x| id_of(x).to_string()));
        if let Some(s) = data.get("settings").filter(|s| is_obj(s)) {
            let pick: &[&str] = match k {
                Kind::Tools => &["minRpm", "maxRpm", "maxFeed", "material"],
                Kind::Laser => &["sMax", "dynamic", "avoidCut", "optimizeOrder"],
                _ => &[],
            };
            let s = if pick.is_empty() {
                s.clone()
            } else {
                // { a: s.a, … } – fehlende Felder sind undefined und fallen beim Übergeben weg
                Value::Object(pick.iter().filter_map(|f| s.get(*f).map(|v| (f.to_string(), v.clone()))).collect())
            };
            self.set_settings(k, &s);
        }
        n
    }

    /// Fehlende Einträge übernehmen (mergeProjectTools / mergeProjectLayers / mergeProjectCuts ohne Formen)
    fn merge(&mut self, k: Kind, incoming: Vec<Value>) -> usize {
        self.merge_ids(k, incoming).0
    }
    /// wie `merge`, dazu die Kennungen, die sich dabei geändert haben (alt, neu) – die Formen werden damit umgehängt
    fn merge_ids(&mut self, k: Kind, mut incoming: Vec<Value>) -> (usize, Vec<(String, String)>) {
        // aus einer Datei in einer anderen Sprache: „Cut“ ist hier „Schneiden“ und kein neuer Eintrag
        crate::shipnames::follow_all(k, &mut incoming, &self.lang);
        let at = arr(layer_cuts(json!({ "op": "same", "kind": k.id(), "own": self.lib(k).items, "inc": incoming })));
        let (mut added, mut moved) = (0, vec![]);
        for (i, e) in incoming.into_iter().enumerate() {
            let old = id_of(&e).to_string();
            let same = at.get(i).and_then(Value::as_i64).filter(|&x| x >= 0).and_then(|x| self.lib(k).items.get(x as usize)).map(|s| id_of(s).to_string());
            let id = match same {
                Some(id) => id,
                None => {
                    let id = if self.lib(k).get(&old).is_some() { self.new_id(k) } else { old.clone() };
                    let mut e = e;
                    e["id"] = json!(id);
                    let e = self.stamp(e);
                    self.lib_mut(k).items.push(e);
                    added += 1;
                    id
                }
            };
            if id != old {
                moved.push((old, id));
            }
        }
        (added, moved)
    }
    /// Projekt öffnen: Liste der Datei prüfen und übernehmen. Gibt die Zahl der neuen Einträge und die geänderten Kennungen
    pub fn merge_project(&mut self, k: Kind, raw: Option<&Value>) -> (usize, Vec<(String, String)>) {
        match raw {
            Some(v @ Value::Array(_)) => self.merge_ids(k, Self::sanitize_list(k, v)),
            _ => (0, vec![]),
        }
    }
    /// Ebenen, die im Projekt geändert oder angelegt wurden (Generatoren, 3D-Modelle), in die Bibliothek: `now` war vorher
    /// `last` = ganze Bibliothek. Gelöscht wird hier nie etwas: was im Projekt fehlt, bleibt in der Bibliothek
    pub fn take_layers(&mut self, now: &[Value], last: &[Value]) {
        let has = |l: &[Value], id: &str| l.iter().any(|x| id_of(x) == id);
        let mut items = Vec::new();
        for e in now {
            items.push(if last.contains(e) { self.laser.get(id_of(e)).cloned().unwrap_or_else(|| e.clone()) } else { self.stamp(e.clone()) });
        }
        // nach „Rückgängig“ über einen Sprachwechsel hinweg stehen im Projekt noch die Namen von vorher
        crate::shipnames::follow_all(Kind::Laser, &mut items, &self.lang);
        items.extend(self.laser.items.iter().filter(|x| !has(now, id_of(x))).cloned());
        self.laser.items = Self::sanitize_list(Kind::Laser, &Value::Array(items));
    }
    /// Einträge, die von den Formen benutzt werden (toolsUsedBy / layersUsedBy / cutsUsedBy): eigene Kennung, sonst Standard
    pub fn used_by(&self, k: Kind, shapes: &[Value]) -> Vec<Value> {
        let key = match k {
            Kind::Tools => "toolId",
            Kind::Laser => "laserLayerId",
            Kind::Plasma => "plasmaCutId",
            Kind::Lathe => return vec![],
        };
        let l = self.lib(k);
        let std = l.active_id();
        let ids: std::collections::HashSet<&str> = shapes
            .iter()
            .filter_map(|s| s.get(key).and_then(Value::as_str).and_then(|id| l.get(id)).or_else(|| std.as_deref().and_then(|id| l.get(id))).or_else(|| l.items.first()))
            .map(id_of)
            // die Werkzeuge fürs Restmaterial
            .chain(shapes.iter().filter(|_| k == Kind::Tools).filter_map(|s| s.get("restToolId")?.as_str()))
            // und der Schaftfräser für den flachen Boden beim V-Carve
            .chain(shapes.iter().filter(|_| k == Kind::Tools).filter_map(|s| s.get("vClearToolId")?.as_str()))
            // und die der weiteren Bearbeitungen
            .chain(shapes.iter().filter(|_| k == Kind::Tools).flat_map(op_tools))
            .collect();
        l.items.iter().filter(|x| ids.contains(id_of(x))).cloned().collect()
    }

    /// importLatheLibrary (latheset.rs import)
    fn import_lathe(&mut self, data: &Value, replace: bool) -> usize {
        let r = js_json(latheset::import(data, &self.lathe.items, replace));
        if let Some(Value::Array(t)) = r.get("tools") {
            self.set_lathe(t.clone());
        }
        r.get("n").and_then(Value::as_u64).unwrap_or(0) as usize
    }

    /// importMillProfiles: keine Liste in der Datei = nichts ändern
    fn import_profiles(&mut self, data: Option<&Value>, replace: bool) -> usize {
        let Some(raw @ Value::Array(_)) = data else { return 0 };
        let incoming = arr(cut_data(json!({ "op": "profiles", "raw": raw })));
        if replace {
            self.profiles = incoming.clone();
            return incoming.len();
        }
        let at = arr(layer_cuts(json!({ "op": "same", "kind": "profiles", "own": self.profiles, "inc": incoming })));
        let mut added = 0;
        for (i, p) in incoming.into_iter().enumerate() {
            if at.get(i).and_then(Value::as_i64).is_some_and(|x| x >= 0) || self.profiles.len() >= 200 {
                continue;
            }
            let mut p = p;
            if self.profiles.iter().any(|x| id_of(x) == id_of(&p)) {
                self.next += 1;
                p["id"] = json!(format!("mp{}", base36(self.next * 7919 + 13)));
            }
            self.profiles.push(p);
            added += 1;
        }
        added
    }
}

/// Erste .json-Datei aus einer ZIP-Datei (Fusion „.tools“) als Text – höchstens 64 MB
pub fn unzip_json(bytes: &[u8]) -> Option<String> {
    let max = 64 * 1024 * 1024;
    let dir = crate::zipread::directory(bytes).ok()?;
    let i = dir.iter().position(|it| it.cand && it.name.to_lowercase().ends_with(".json"))?;
    let got = crate::zipread::files(bytes, &[i], 1, max, max).ok()?;
    got.into_iter().next().map(|(_, d)| String::from_utf8_lossy(&d).into_owned())
}

/// Kurzinfo eines Werkzeugs für die Liste (wie page_state in toolh.rs)
pub fn tool_info(tl: &Value, tx: &Texts) -> String {
    let ty = text(tl, "type");
    let cone = CONE_TYPES.contains(&ty);
    if is_knife(tl) {
        return format!("{} · {} · F{}", tx.t("tl.type.dragknife"), tx.tv("nat.knife.info", &[("d", fmt(num(tl, "knifeOff")))]), crate::jsmath::js_num(num(tl, "feedrate")));
    }
    let mut s = format!("{} · Ø {} mm", tx.t(&format!("tl.type.{ty}")), fmt(num(tl, "diameter")));
    let wear = num(tl, "wearOffset");
    if wear != 0.0 && !cone && !matches!(ty, "taper" | "roundover" | "tslot") {
        let d = (num(tl, "diameter") - wear).max(0.01);
        s.push_str(&format!(" ({})", tx.tv("tl.wearInfo", &[("d", fmt(d))])));
    }
    s.push_str(&format!(" · {}", tx.tv("tl.flutesN", &[("n", crate::jsmath::js_num(num(tl, "flutes")))])));
    if ty == "threadmill" {
        let x = if tl.get("threadSingle") == Some(&Value::Bool(true)) {
            tx.t("tl.single")
        } else {
            let p = num(tl, "pitch");
            format!("P{}", fmt(if p != 0.0 { p } else { 1.0 }))
        };
        s.push_str(&format!(" · {x}"));
    }
    let coat = text(tl, "coating");
    if !coat.is_empty() && coat != "none" {
        s.push_str(&format!(" · {}", coating_label(coat)));
    }
    s.push_str(&format!(" · S{} · F{}", crate::jsmath::js_num(num(tl, "rpm")), crate::jsmath::js_num(num(tl, "feedrate"))));
    s
}
/// COATING_LABEL (toolCoating.ts)
pub fn coating_label(c: &str) -> &'static str {
    match c {
        "tin" => "TiN",
        "tialn" => "TiAlN",
        "altin" => "AlTiN",
        "alcrn" => "AlCrN",
        "crn" => "CrN",
        "zrn" => "ZrN",
        "dlc" => "DLC",
        _ => "",
    }
}

/// Namensvorschlag: "3 mm Schaftfräser 2-schneidig", "V-Stichel 60° Ø6" (auto_name in toolh.rs)
pub fn auto_name(x: &Value, tx: &Texts) -> String {
    auto_recipe(x).say(tx)
}
/// Bauplan dazu (shipnames.rs erkennt den Namen daran in jeder Sprache wieder)
pub fn auto_recipe(x: &Value) -> Name {
    let ty = text(x, "type");
    let typ = ("type", Part::Key(format!("tl.type.{ty}")));
    let val = |k: &'static str, v: String| (k, Part::Plain(v));
    let size = |k: &'static str, field: &str| val(k, fmt(num(x, field)));
    let key = |k: &str| Part::Key(k.into());
    let plain = |s: &str| Part::Plain(s.into());
    let d = size("d", "diameter");
    match ty {
        "vbit" | "chamfer" | "countersink" | "spotdrill" => Name::new(key("tl.autoNameAngle"), vec![typ, size("a", "angle"), d]),
        "roundover" => Name::new(plain("{type} R{r} Ø{d}"), vec![typ, size("r", "cornerR"), d]),
        "tslot" => Name::new(plain("{type} Ø{d}/{neck}"), vec![typ, d, size("neck", "neckDia")]),
        // die Schneidenlänge bleibt immer in mm
        "dragknife" => Name::new(plain("{type} {off}"), vec![typ, val("off", format!("{} mm", fmt(num(x, "knifeOff"))))]),
        "threadmill" if x.get("threadSingle") == Some(&Value::Bool(true)) => Name::new(key("tl.autoNameSingle"), vec![typ, d]),
        "threadmill" => {
            let p = num(x, "pitch");
            Name::new(key("tl.autoNamePitch"), vec![typ, val("p", fmt(if p != 0.0 { p } else { 1.0 })), d])
        }
        _ => Name::new(key("tl.autoName"), vec![d, typ, val("z", crate::jsmath::js_num(num(x, "flutes")))]),
    }
}

/// Kurzinfo „Füllen · 50 % · 3000 mm/min“ (layerInfo)
pub fn layer_info(l: &Value, tx: &Texts) -> String {
    let n = |k: &str| crate::jsmath::js_num(num(l, k));
    let mode = text(l, "mode");
    let mode_t = tx.t(&format!("laser.mode.{mode}"));
    let passes = num(l, "passes");
    let tail = if passes > 1.0 { format!(" · {}×", n("passes")) } else { String::new() };
    if mode == "fill+line" && (num(l, "fillPower") != num(l, "power") || num(l, "fillSpeed") != num(l, "speed")) {
        return tx.tv("laser.infoBoth", &[("mode", mode_t), ("pf", n("fillPower")), ("ff", n("fillSpeed")), ("p", n("power")), ("f", n("speed"))]) + &tail;
    }
    tx.tv("laser.info", &[("mode", mode_t), ("p", n("power")), ("f", n("speed"))]) + &tail
}

/// Kurzinfo eines Plasma-Schnitts (cutInfo)
pub fn cut_info(c: &Value, tx: &Texts) -> String {
    let n = |k: &str| crate::jsmath::js_num(num(c, k));
    tx.tv("plasma.info", &[("f", n("speed")), ("k", n("kerf")), ("d", n("pierceDelay"))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn st(pairs: &[(&str, &str)]) -> Settings {
        Settings::from_map(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>())
    }
    fn fresh(pairs: &[(&str, &str)]) -> Libs {
        Libs::load(&st(pairs), &Texts::new("en")).fixed(1_700_000_000_000.0)
    }

    #[test]
    fn a_fresh_app_has_the_same_lists_as_the_app() {
        let l = fresh(&[]);
        // initToolLibrary: zwei Fräser ab Werk (cutdata.rs), gewählt der erste
        assert_eq!(l.tools.items.len(), 2);
        assert_eq!(id_of(&l.tools.items[0]), "t1");
        assert_eq!(text(&l.tools.items[0], "name"), "3 mm general purpose end mill");
        assert_eq!(num(&l.tools.items[0], "rampAngle"), 3.0);
        assert_eq!(l.tools.active.as_deref(), Some("t1"));
        assert_eq!(l.tools.settings, json!({ "minRpm": 0, "maxRpm": 24000, "maxFeed": 3000, "spindleW": 0, "material": "softwood", "rigid": "normal", "router": "none", "dial": "" }));
        // Laser: drei Ebenen, Standard L1 (die dritte), Plasma: drei Schnitte, Drehbank: vier Werkzeuge
        assert_eq!(l.laser.items.iter().map(id_of).collect::<Vec<_>>(), ["L2", "L3", "L1"]);
        assert_eq!(l.laser.active.as_deref(), Some("L1"));
        assert_eq!(l.plasma.items.iter().map(id_of).collect::<Vec<_>>(), ["P1", "P2", "P3"]);
        assert_eq!(l.plasma.active.as_deref(), Some("P1"));
        assert_eq!(l.lathe.items.iter().map(id_of).collect::<Vec<_>>(), ["l1", "l2", "l3", "l4"]);
        assert_eq!(l.materials.len(), 16);
        assert_eq!(l.laser.settings["sMax"], 1000);
        assert_eq!(l.plasma.settings["thc"], "none");
    }

    #[test]
    fn reads_the_lists_of_the_app_and_keeps_its_choice() {
        let tools = r#"[{"id":"a","name":"Eins","type":"ball","diameter":4,"flutes":2,"stepZ":1,"feedrate":900,"rpm":16000},{"id":"b","name":"Zwei","type":"endmill","diameter":2,"flutes":1,"stepZ":0.5,"feedrate":500,"rpm":20000}]"#;
        let l = fresh(&[("cnc_craft_tool_library", tools), ("cnc_craft_active_tool_id", "b"), ("cnc_craft_tool_settings", r#"{"maxRpm":30000,"material":"alu"}"#), ("cnc_craft_laser_settings", r#"{"sMax":255}"#)]);
        assert_eq!(l.tools.items.iter().map(id_of).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(l.tools.active.as_deref(), Some("b"));
        assert_eq!(l.tools.settings["maxRpm"], 30000);
        assert_eq!(l.tools.settings["material"], "alu");
        // keine gespeicherten Ebenen: die App legt sie ab Werk an und speichert dabei ihre Einstellungen ab Werk
        assert_eq!(l.laser.settings["sMax"], 1000);
        let l2 = fresh(&[("cnc_craft_laser_layers", r#"[{"id":"q","name":"x","power":20}]"#), ("cnc_craft_laser_settings", r#"{"sMax":255}"#)]);
        assert_eq!(l2.laser.settings["sMax"], 255);
        assert_eq!(l2.laser.active.as_deref(), Some("q"));
    }

    /// A tick in the laser or plasma settings stays, also when no layer has ever been changed
    #[test]
    fn a_setting_stays_without_stored_layers() {
        for (k, key) in [(Kind::Laser, "partByPart"), (Kind::Plasma, "shareCuts")] {
            let mut l = fresh(&[]);
            l.set_settings(k, &json!({ key: true }));
            let mut own = Store::default();
            l.store_settings(k, &Settings::from_map(Default::default()), &mut own);
            let again = fresh(&own.entries().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>());
            assert_eq!(again.lib(k).settings[key], true, "{key}");
            assert_eq!(again.lib(k).items, l.lib(k).items);
            // with a stored list only the settings are written
            let list = k.keys().0;
            let st = Settings::from_map([(list.to_string(), own.get(list).unwrap().to_string())].into_iter().collect());
            let mut own = Store::default();
            l.store_settings(k, &st, &mut own);
            assert!(own.get(list).is_none() && own.get(k.keys().2.unwrap()).is_some());
        }
    }

    #[test]
    fn add_change_copy_move_and_delete_like_the_app() {
        let tx = Texts::new("en");
        let mut l = fresh(&[]);
        let id = l.add(Kind::Laser, &json!({ "name": "Neu", "mode": "fill", "power": 40, "speed": 2000 })).unwrap();
        let x = l.laser.get(&id).unwrap().clone();
        // freie Farbe: die drei ab Werk haben #3d8bff, #2ecc71, #ff4040 – die erste freie ist #ffb020
        assert_eq!(text(&x, "color"), "#ffb020");
        assert_eq!(num(&x, "updated"), 1_700_000_000_000.0);
        assert_eq!(text(&x, "device"), "native");
        l.update(Kind::Laser, &id, &json!({ "power": 140 }));
        assert_eq!(num(l.laser.get(&id).unwrap(), "power"), 100.0, "in Grenzen (sanitize)");
        let c = l.duplicate(Kind::Laser, &id, &tx).unwrap();
        assert_eq!(text(l.laser.get(&c).unwrap(), "name"), "Neu (copy)");
        assert_eq!(l.laser.pos(&c), Some(l.laser.pos(&id).unwrap() + 1));
        assert_eq!(text(l.laser.get(&c).unwrap(), "color"), "#c06bff");
        l.shift(Kind::Laser, &c, -1);
        assert_eq!(l.laser.pos(&c), Some(3));
        l.set_active(Kind::Laser, &c);
        assert!(l.remove(Kind::Laser, &c));
        assert_eq!(l.laser.active.as_deref(), Some("L2"), "gelöschter Standard → der erste");
        // mindestens einer bleibt
        let mut one = fresh(&[("cnc_craft_plasma_cuts", r#"[{"id":"P9","name":"x"}]"#)]);
        assert!(!one.remove(Kind::Plasma, "P9"));
        // Drehbank: l5 mit Nummer 5, Kopie bekommt l6
        let n = l.add(Kind::Lathe, &json!({ "type": "groove", "name": "Stich", "width": 3 })).unwrap();
        assert_eq!(n, "l5");
        assert_eq!(num(l.lathe.get("l5").unwrap(), "num"), 5.0);
        assert_eq!(l.duplicate(Kind::Lathe, "l5", &tx).as_deref(), Some("l6"));
        let mut t = l.lathe.get("l6").unwrap().clone();
        t["width"] = json!(99);
        l.update(Kind::Lathe, "l6", &t);
        assert_eq!(num(l.lathe.get("l6").unwrap(), "width"), 20.0, "latheset.rs: höchstens 20");
        // Werkzeug-Einstellungen: nur erlaubte Werte
        l.set_settings(Kind::Tools, &json!({ "maxRpm": 5, "rigid": "rubber", "material": "mdf" }));
        assert_eq!((l.tools.settings["maxRpm"].clone(), l.tools.settings["rigid"].clone(), l.tools.settings["material"].clone()), (json!(100), json!("normal"), json!("mdf")));
    }

    #[test]
    fn the_calculator_and_names_are_the_ones_of_the_app() {
        let tx = Texts::new("en");
        let l = fresh(&[]);
        let t1 = l.tools.items[0].clone();
        let c = l.calc_cut(&t1, "softwood");
        // dieselbe Rechnung wie cutdata.rs (Zwilling der App)
        let want = cutdata::run(&serde_json::from_value(json!({ "op": "calc", "tool": t1, "materials": l.materials, "material": "softwood", "st": { "minRpm": 0, "maxRpm": 24000, "maxFeed": 3000, "rigid": "normal" } })).unwrap());
        assert_eq!(c, js_json(want));
        assert!(c["rpm"].as_f64().unwrap() > 0.0);
        assert_eq!(auto_name(&json!({ "type": "vbit", "angle": 60, "diameter": 6 }), &tx), tx.tv("tl.autoNameAngle", &[("type", tx.t("tl.type.vbit")), ("a", "60".into()), ("d", "6".into())]));
        assert_eq!(auto_name(&json!({ "type": "endmill", "diameter": 3.175, "flutes": 2 }), &tx), tx.tv("tl.autoName", &[("d", "3.18".into()), ("type", tx.t("tl.type.endmill")), ("z", "2".into())]));
        assert_eq!(l.material_name("alu", &tx), tx.t("tl.mat.alu"));
    }

    /// Sicherung: eine Datei der App wird gelesen, dieselben Teile kommen wieder heraus
    #[test]
    fn material_ticks_are_suggested_saved_and_respected() {
        let mut l = fresh(&[]);
        let start = l.tools.items.len();
        let mut add = |name: &str, extra: Value| {
            let id = l.add(Kind::Tools, &spread(&json!({ "name": name, "type": "endmill", "diameter": 6, "flutes": 3, "rpm": 9999, "feedrate": 777 }), &extra)).unwrap();
            assert!(l.tools.get(&id).unwrap().get("mats").is_none(), "{name}");
            id
        };
        let (alu, open) = (add("Alu 6 mm", json!({})), add("Fräser 6 mm", json!({})));
        let before = l.tools.items.iter().filter(|t| no_mats(t)).count();
        let (n, left) = l.suggest_mats();
        assert_eq!(n + left, before);
        assert_eq!(l.tools.items.len(), start + 2);
        assert_eq!(l.tools.get(&alu).unwrap()["mats"], json!(["alu"]));
        // unklar: bleibt offen und damit überall zu sehen
        assert!(no_mats(l.tools.get(&open).unwrap()));
        // zweites Mal: nichts mehr zu tun
        assert_eq!(l.suggest_mats(), (0, left));
        // „alle berechnen“ für Holz lässt den Alu-Fräser in Ruhe, der offene wird gerechnet
        l.recalc_all("softwood");
        assert_eq!(l.tools.get(&alu).unwrap()["rpm"], json!(9999));
        assert_ne!(l.tools.get(&open).unwrap()["rpm"], json!(9999));
        l.recalc_all("alu");
        assert_ne!(l.tools.get(&alu).unwrap()["rpm"], json!(9999));
        // Haken wieder weg: das Feld verschwindet aus der Datei
        l.update(Kind::Tools, &alu, &json!({ "mats": [] }));
        assert!(l.tools.get(&alu).unwrap().get("mats").is_none());
    }

    #[test]
    fn backup_file_round_trip_in_the_format_of_the_app() {
        let tx = Texts::new("en");
        let l = fresh(&[]);
        let f = l.build_file(&KINDS, "CNC Craft Native", "2026-12-12T10:00:00.000Z");
        let text = Libs::file_text(&f);
        assert!(text.starts_with("{\n  \"format\": \"cnc-craft-library\",\n  \"version\": 1,\n  \"app\": \"CNC Craft Native\",\n  \"created\": \"2026-12-12T10:00:00.000Z\",\n  \"tools\": {\n    \"tools\": ["));
        assert!(text.ends_with("}\n"));
        assert_eq!(Libs::counts(&f), [2, 3, 3, 4]);
        assert_eq!(Libs::counts_text(&Libs::counts(&f), &KINDS, &tx), "2 tools, 3 laser layers, 3 plasma cuts, 4 lathe tools");
        let back = l.parse_file(&text).unwrap();
        assert_eq!(back.fusion_skipped, 0);
        assert_eq!(back.data["tools"], f["tools"]);
        assert_eq!(back.data["laser"], f["laser"]);
        // alles schon da: hinzufügen übernimmt nichts – außer zwei Drehmeißeln: wie in der App (latheset.rs) sind die
        // Werkzeuge ab Werk ungeprüft (Stechstahl und Bohrer mit eps 0), eingelesen werden sie geprüft (eps 10) und zählen
        // dann als neu
        let mut m = l.clone();
        assert_eq!(m.apply_file(&back.data, &KINDS, false), [0, 0, 0, 2]);
        assert_eq!(m.tools.items, l.tools.items);
        // ersetzen: Listen wie in der Datei, Standard aus der Datei
        let mut r = fresh(&[("cnc_craft_tool_library", r#"[{"id":"z","name":"Alt","diameter":8}]"#)]);
        assert_eq!(r.apply_file(&back.data, &[Kind::Tools], true), [2, 0, 0, 0]);
        assert_eq!(r.tools.items.iter().map(id_of).collect::<Vec<_>>(), ["t1", "t2"]);
        assert_eq!(r.tools.active.as_deref(), Some("t1"));
    }

    #[test]
    fn reads_bare_lists_and_refuses_foreign_files() {
        let l = fresh(&[]);
        let f = l.parse_file(r#"[{"name":"Blech","kerf":1.2,"speed":900}]"#).unwrap();
        assert_eq!(Libs::counts(&f.data), [0, 0, 1, 0]);
        assert_eq!(f.data["plasma"]["cuts"][0]["id"], "P1", "Kennung als Text ergänzt");
        let f = l.parse_file("\u{feff}[{\"id\":7,\"name\":\"Ebene\",\"power\":30}]").unwrap();
        assert_eq!(f.data["laser"]["layers"][0]["id"], "7");
        let f = l.parse_file(r#"[{"name":"VCMT","type":"turn","kappa":93,"vcPct":120}]"#).unwrap();
        assert_eq!(Libs::counts(&f.data), [0, 0, 0, 1]);
        assert!(l.parse_file(r#"{"format":"cnc-craft-settings","tools":{"tools":[{}]}}"#).is_err());
        assert!(l.parse_file(r#"{"format":"cnc-craft-library"}"#).is_err());
        assert!(l.parse_file("kaputt").is_err());
        // hinzufügen: neue Einträge, eine schon vergebene Kennung wird neu vergeben
        let mut m = l.clone();
        let f = l.parse_file(r#"{"format":"cnc-craft-library","plasma":{"cuts":[{"id":"P1","name":"Anders","speed":700}]}}"#).unwrap();
        assert_eq!(m.apply_file(&f.data, &KINDS, false), [0, 0, 1, 0]);
        assert_eq!(m.plasma.items.len(), 4);
        assert_ne!(id_of(&m.plasma.items[3]), "P1");
        assert_eq!(text(&m.plasma.items[3], "name"), "Anders");
    }

    #[test]
    fn stores_only_in_the_file_of_the_trial_piece() {
        let dir = std::env::temp_dir().join(format!("cnc-native-libdata-{}", std::process::id()));
        let mut own = Store::at(dir.join("own.json"));
        let mut l = fresh(&[]);
        l.set_active(Kind::Tools, "t2");
        l.store(Kind::Tools, &mut own);
        assert_eq!(own.get("cnc_craft_active_tool_id"), Some("t2"));
        // was gespeichert wurde, liest die App (und das Probestück) genauso wieder
        let mut s = st(&[]);
        s.overlay(&own);
        let back = Libs::load(&s, &Texts::new("en"));
        assert_eq!(back.tools.items, l.tools.items);
        assert_eq!(back.tools.active.as_deref(), Some("t2"));
        Libs::forget(Kind::Tools, &mut own);
        assert_eq!(own.entries().count(), 0);
    }

    /// Bibliothek auf Deutsch angelegt, Programm heute auf Chinesisch: mitgelieferte Namen ziehen mit um, eigene nicht
    #[test]
    fn shipped_names_follow_the_language_of_the_program() {
        let de = Libs::load(&st(&[]), &Texts::new("de"));
        let mut layers = de.laser.items.clone();
        let mut mine = layers[0].clone();
        (mine["id"], mine["name"], mine["updated"]) = (json!("own"), json!("Birke gravieren"), json!(5));
        layers.push(mine);
        let (tools, cuts) = (Value::Array(de.tools.items.clone()).to_string(), Value::Array(de.plasma.items.clone()).to_string());
        let pairs = [("cnc_craft_laser_layers", Value::Array(layers.clone()).to_string()), ("cnc_craft_tool_library", tools), ("cnc_craft_plasma_cuts", cuts)];
        let s = st(&pairs.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
        let l = Libs::load(&s, &Texts::new("zh"));
        let names = |k: Kind| l.lib(k).items.iter().map(|x| text(x, "name")).collect::<Vec<_>>();
        assert_eq!(names(Kind::Laser), ["雕刻（填充）", "划线", "切割", "Birke gravieren"]);
        assert_eq!(names(Kind::Plasma), ["钢 2 毫米 (40 A)", "钢 4 毫米 (40 A)", "钢 6 毫米 (40 A)"]);
        assert_eq!(names(Kind::Tools), ["3 毫米通用立铣刀", "6 毫米平面铣刀/开槽铣刀"]);
        // nur der Name: Kennung, Werte und Zeitstempel bleiben
        for (a, b) in l.laser.items.iter().zip(&layers) {
            let mut a = a.clone();
            a["name"] = b["name"].clone();
            assert_eq!(&a, b);
        }
        // und wieder zurück
        assert_eq!(Libs::load(&s, &Texts::new("de")).laser.items, js_json(json!(layers)).as_array().unwrap().clone());
    }
}
