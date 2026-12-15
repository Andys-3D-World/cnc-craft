//! SEITE „EINRICHTEN“ WIE IN DER APP (index.html #tab-machine): drei Reiter „Einstellungen ($$)“, „Board flashen“ und
//! „Anschlüsse“ (src-ui/wiringpw.rs + wiringw.rs). Die $$-Seite steht in setpage.rs, „Board flashen“ in flashpage.rs.
//!
//! Anschlüsse: Board wählen (nach Hersteller), Einsteiger/Profi, Bauteil wählen; daneben Übersicht bzw. Plan des Bauteils
//! links als Zeichnung (wiredraw.rs: Platine, Stecker, Pins, Bauteile, Kabel wie wiringpw.rs), rechts als Text: Hinweise,
//! Sensor- und Mikroschritt-Wahl, Schritte (Einsteiger) bzw. Pin-Tabelle und Profi-Hinweise (Profi), Einstellungen,
//! Teileliste, Prüfen. Die Daten kommen unverändert aus src-ui/boards.rs. Die Wahl wird wie in der App unter
//! cnc_craft_wiring_* gemerkt – nur in der Datei des Probestücks (natstore.rs).
use crate::boards;
use crate::wiredraw;
use crate::natstore::Store;
use crate::settings::Settings;
use crate::texts::{plain, Texts};
use crate::theme::{self, W};
use crate::theme::{ACCENT, BG_INPUT, BG_PANEL, DANGER, DIM, MUTED, TEXT, WARNING};
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense, Stroke, StrokeKind, UiBuilder, Layout, Align};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const KEY_BOARD: &str = "cnc_craft_wiring_board";
pub const KEY_LEVEL: &str = "cnc_craft_wiring_level";
pub const KEY_COMP: &str = "cnc_craft_wiring_comp";
pub const KEY_MS: &str = "cnc_craft_wiring_ms";
pub const KEY_SEN: &str = "cnc_craft_wiring_sensor";

/// Farbe je Bauteil (comp_color in wiringpw.rs)
pub fn comp_color(c: &str) -> &'static str {
    match c {
        "psu" => "#e5484d",
        "motors" => "#3e7bfa",
        "extdrv" => "#7c8cff",
        "limits" => "#f5c518",
        "probe" => "#f08c00",
        "laser" => "#ff5db1",
        "rotary" => "#ffa94d",
        "spindle" => "#9b5de5",
        "vevorSp" => "#7b61ff",
        "modbus" => "#b388ff",
        "plasma" => "#00b4d8",
        "air" => "#30a46c",
        "estop" => "#ff3b3b",
        "door" => "#a3a3a3",
        "display" => "#7dd3fc",
        "io" => "#2dd4bf",
        "latheAxes" => "#8fb4e8",
        "lathe" => "#c4a484",
        "latheHand" => "#d9b38c",
        "atc" => "#4cc38a",
        "atcDiy" => "#86d8ae",
        _ => "#888888",
    }
}

/// Funktions-Texte der Pins (in boards.rs deutsch) -> Übersetzungs-Schlüssel (FN_KEYS in wiringpw.rs)
const FN_KEYS: [(&str, &str); 34] = [
    ("Spindel-Richtung", "wr.fn.spdir"),
    ("Spindel/Laser PWM (GRBL 1.1)", "wr.fn.pwm11"),
    ("Taster", "wr.fn.probe"),
    ("Taster (Probe)", "wr.fn.probe"),
    ("Tür", "wr.fn.door"),
    ("Flammen-Sensor", "wr.fn.flame"),
    ("Kühlung M8", "wr.fn.cool"),
    ("Spindel (MOSFET)", "wr.fn.spmos"),
    ("Reset/Abbruch", "wr.fn.abort"),
    ("Nebel M7 (Option)", "wr.fn.mist"),
    ("Arduino-Reset", "wr.fn.ardreset"),
    ("Z-Limit (GRBL 1.1)", "wr.fn.zlim11"),
    ("Eingang oder Relais (Brücke)", "wr.fn.inOrRelay"),
    ("Optokoppler (Vorwärts)", "wr.fn.optoFwd"),
    ("Optokoppler (Rückwärts)", "wr.fn.optoRev"),
    ("Relais (Brücke ⑬)", "wr.fn.relay13"),
    ("Längensensor (Brücke ⑩)", "wr.fn.tls10"),
    ("Nebel M7 / MOSFET", "wr.fn.mistMos"),
    ("Kühlung M8 / MOSFET", "wr.fn.coolMos"),
    ("Spindel PWM", "wr.fn.spPwm"),
    ("Laserleistung analog", "wr.fn.lasAna"),
    ("Wasserschutz (24 V)", "wr.fn.water"),
    ("Laserleistung PWM", "wr.fn.lasPwm"),
    ("Laser ein (aktiv low)", "wr.fn.lasOn"),
    ("Puls (OC)", "wr.fn.pulse"),
    ("Richtung (OC)", "wr.fn.dirOc"),
    ("Läuft (OC)", "wr.fn.runOc"),
    ("Luft/Gebläse (OC)", "wr.fn.airOc"),
    ("Fußschalter Start/Pause", "wr.fn.foot"),
    ("Tür-Schutz", "wr.fn.doorGuard"),
    ("Laser von Hand", "wr.fn.lasHand"),
    ("Spindel ein", "wr.fn.spOn"),
    ("Spindel-Rückmeldung", "wr.fn.spFb"),
    ("MOSFET-Ausgang", "wr.fn.mosOut"),
];

// ------------------------------------------------------------------ Daten (aus boards.rs, nur was der Text braucht)

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct BPin {
    k: String,
    label: String,
    mcu: Option<String>,
    #[serde(rename = "fn")]
    func: Option<String>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct BConn {
    id: String,
    label: String,
    pins: Vec<BPin>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Wire {
    from: String,
    to: String,
    color: String,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Part {
    kind: String,
    name: String,
    wires: Vec<Wire>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Hookup {
    comp: String,
    parts: Vec<Part>,
    settings: Vec<String>,
    unavailable: Option<String>,
}
impl Hookup {
    fn na(&self) -> bool {
        self.unavailable.as_deref().is_some_and(|s| !s.is_empty())
    }
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Deco {
    kind: String,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Board {
    id: String,
    maker: String,
    mcu: String,
    fw: String,
    source: String,
    volt: String,
    conns: Vec<BConn>,
    deco: Vec<Deco>,
    inputs: String,
    only: Option<bool>,
    hookups: HashMap<String, Hookup>,
}
fn parse<T: serde::de::DeserializeOwned + Default>(v: &Value) -> T {
    serde_json::from_value(v.clone()).unwrap_or_default()
}
fn fs(x: f64) -> String {
    crate::jsmath::js_num(x)
}

// ------------------------------------------------------------------ Zustand

/// Gemerkte Wahl (wiring_init in wiringpw.rs)
#[derive(Clone, PartialEq, Debug)]
pub struct Wiring {
    pub board: String,
    pub level: String,
    pub comp: String,
    pub drv: String,
    pub div: f64,
    pub clone: String,
    pub sen_type: String,
    pub sen_volt: f64,
}

/// Board aus dem, was die App schon weiß (guess_board in wiringpw.rs: zuletzt verbundenes Board, Board-Flashen)
pub fn guess_board(st: &Settings) -> String {
    let name = match st.get("cnc_craft_board_info").filter(|s| !s.is_empty()) {
        Some(raw) => match serde_json::from_str::<Value>(&raw) {
            Ok(v) if !v.is_null() => v["name"].as_str().unwrap_or("").to_string(),
            Ok(_) => String::new(),
            Err(_) => return "cnc-shield-v3".into(),
        },
        None => String::new(),
    };
    let up = name.to_uppercase();
    let squeezed: String = up.split_whitespace().collect();
    if squeezed.contains("DLC32MAX") {
        return "mks-dlc32-max".into();
    }
    if up.contains("DLC32") {
        return "mks-dlc32-v21".into();
    }
    let fl = st.get("cnc_craft_flash_board").unwrap_or_default();
    if boards::boards().iter().any(|b| b["id"] == fl.as_str()) {
        return fl;
    }
    match fl.as_str() {
        "mks-dlc32-max" => return "mks-dlc32-max".into(),
        "mks-dlc32" => return "mks-dlc32-v21".into(),
        "arduino-nano" => return "nano-shield-v4".into(),
        _ => {}
    }
    if up.contains("V588") || up.contains("V5.88") || up.chars().collect::<Vec<_>>().windows(4).any(|w| w[0] == 'V' && w[1] == '5' && w[3] == '8' && w[2] == '8') || fl == "pibot-v588-ultra" {
        return "pibot-v588-ultra".into();
    }
    if up.contains("PIBOT") || up.contains("V49PB") || fl == "pibot-v496-pro" {
        return "pibot-v496-pro".into();
    }
    "cnc-shield-v3".into()
}

impl Wiring {
    pub fn load(st: &Settings) -> Self {
        let mut board = st.get(KEY_BOARD).unwrap_or_default();
        if !boards::boards().iter().any(|b| b["id"] == board.as_str()) {
            board = guess_board(st);
        }
        let level = if st.get(KEY_LEVEL).as_deref() == Some("pro") { "pro" } else { "beginner" };
        let comp = st.get(KEY_COMP).unwrap_or_else(|| "overview".into());
        let ms = st.json(KEY_MS).unwrap_or(Value::Null);
        let sen = st.json(KEY_SEN).unwrap_or(Value::Null);
        let sen_type = sen["type"].as_str().filter(|t| ["mech", "npn", "pnp"].contains(t)).unwrap_or("mech").to_string();
        let sen_volt = sen["volt"].as_f64().filter(|v| [5.0, 12.0, 24.0].contains(v)).unwrap_or(24.0);
        // {...{drv:"a4988",div:16,clone:""}, ...gespeichert}
        let s = |k: &str, d: &str| match &ms[k] {
            Value::Null => d.to_string(),
            Value::String(x) => x.clone(),
            x => x.to_string(),
        };
        Wiring {
            board,
            level: level.into(),
            comp,
            drv: s("drv", "a4988"),
            div: if ms["div"].is_null() { 16.0 } else { ms["div"].as_f64().unwrap_or(f64::NAN) },
            clone: s("clone", ""),
            sen_type,
            sen_volt,
        }
    }
    fn ms_json(&self) -> String {
        json!({ "drv": self.drv, "div": crate::libdata::js_json(json!(self.div)), "clone": self.clone }).to_string()
    }
    fn sen_json(&self) -> String {
        format!(r#"{{"type":"{}","volt":{}}}"#, self.sen_type, fs(self.sen_volt))
    }
    /// alle Werte in die Datei des Probestücks
    pub fn store(&self, own: &mut Store) {
        own.set(KEY_BOARD, self.board.clone());
        own.set(KEY_LEVEL, self.level.clone());
        own.set(KEY_COMP, self.comp.clone());
        own.set(KEY_MS, self.ms_json());
        own.set(KEY_SEN, self.sen_json());
    }
    pub fn set_driver(&mut self, id: &str) {
        self.drv = id.to_string();
        self.div = f64::from(boards::driver(id).std);
    }
}

// ------------------------------------------------------------------ Seite als Daten (render in wiringpw.rs)

pub struct Row {
    pub color: String,
    pub part: String,
    pub board: String,
    pub mcu: String,
    pub func: String,
}
pub struct Buy {
    pub n: usize,
    pub name: String,
    pub text: String,
    pub eg: Vec<String>,
}
pub struct Sen {
    pub mech_label: String,
    pub inputs: String,
}
pub struct Ms {
    pub res: String,
    pub tmc: Option<String>,
    pub clone_on: Option<String>,
    pub steps: String,
    pub is_shield: bool,
    pub divs: Vec<f64>,
}
pub enum Side {
    Overview { legend: Vec<(String, String)>, facts: Vec<(String, String)> },
    Na { head: String, sen: Option<Sen>, note: String },
    Full {
        head: String,
        sen: Option<Sen>,
        notes: Vec<String>,
        ms: Option<Ms>,
        steps: Vec<String>,
        rows: Vec<Row>,
        pro: Vec<String>,
        settings: Vec<String>,
        buy: Vec<Buy>,
        test: Option<String>,
    },
}
pub struct Chip {
    pub comp: String,
    pub text: String,
    pub na: bool,
}
pub struct Page {
    /// Hersteller -> (Kennung, „Name – MCU“)
    pub makers: Vec<(String, Vec<(String, String)>)>,
    pub facts: String,
    pub chips: Vec<Chip>,
    pub side: Side,
    pub foot: String,
    /// gezeigtes Bauteil (unbekanntes -> Übersicht)
    pub comp: String,
}

pub(crate) fn fn_text(tx: &Texts, f: &str) -> String {
    match FN_KEYS.iter().find(|(k, _)| *k == f) {
        Some((_, key)) => tx.t(key),
        None => f.to_string(),
    }
}
fn part_name(tx: &Texts, p: &Part) -> String {
    let base = tx.t(&format!("wr.part.{}", p.kind));
    if p.name.is_empty() {
        base
    } else {
        format!("{base} {}", p.name)
    }
}
/// Liste von Schritten/Hinweisen ({k, p}) übersetzt; Werte wie String(x) in JavaScript
fn steps(tx: &Texts, v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            let vars: Vec<(String, String)> = s["p"]
                .as_object()
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| {
                            let t = match v {
                                Value::String(x) => x.clone(),
                                Value::Number(n) => fs(n.as_f64().unwrap_or(0.0)),
                                x => x.to_string(),
                            };
                            (k.clone(), t)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let vars: Vec<(&str, String)> = vars.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            tx.tv(s["k"].as_str().unwrap_or(""), &vars)
        })
        .collect()
}
/// "stecker.pin" -> Stecker, Pin-Nummer
fn board_pin<'a>(b: &'a Board, r: &str) -> Option<(&'a BConn, usize)> {
    let mut it = r.split('.');
    let cid = it.next()?;
    let pk = it.next()?;
    let c = b.conns.iter().find(|x| x.id == cid)?;
    let i = c.pins.iter().position(|p| p.k == pk)?;
    Some((c, i))
}
/// jedes Bauteil einmal, mit Anzahl (Motoren, Schalter, externe Treiber, Drehachsen ohne Namen zusammen)
fn buy_groups(parts: &[Part]) -> Vec<(Part, usize)> {
    let mut out: Vec<(Part, usize)> = Vec::new();
    for p in parts {
        let mut q = p.clone();
        if matches!(p.kind.as_str(), "motor" | "switch" | "extdrv" | "rotary") {
            q.name.clear();
        }
        match out.iter_mut().find(|(o, _)| o.kind == q.kind && o.name == q.name) {
            Some(e) => e.1 += 1,
            None => out.push((q, 1)),
        }
    }
    out
}

/// Die Seite zur Wahl w (render in wiringpw.rs, ohne Zeichnung)
pub fn page(w: &Wiring, tx: &Texts) -> Page {
    let comps = boards::COMPS;
    let bv = boards::board(&w.board);
    let b: Board = parse(bv);
    let only = b.only == Some(true);
    let comp = if w.comp != "overview" && !comps.contains(&w.comp.as_str()) { "overview".to_string() } else { w.comp.clone() };
    let mut hkv = if comp == "overview" { Value::Null } else { bv["hookups"][&comp].clone() };
    let mut hk: Option<Hookup> = if hkv.is_null() { None } else { Some(parse(&hkv)) };
    let sen_comp = hk.as_ref().is_some_and(|x| !x.na()) && (comp == "limits" || comp == "probe");
    if sen_comp && w.sen_type != "mech" {
        hkv = boards::sensor_hookup(bv, &hkv, &w.sen_type, w.sen_volt);
        hk = Some(parse(&hkv));
    }
    let drv = boards::driver(&w.drv);
    let (st_div, st_m) = drv.ms(w.div);
    let st_div = f64::from(st_div);
    let is_shield = b.id == "cnc-shield-v3";
    let has_sockets = b.deco.iter().any(|d| d.kind == "shsock" || d.kind == "socket");
    // Auswahl nach Hersteller (sortiert wie localeCompare – für die Namen der Hersteller reicht Groß/Klein egal)
    let all = boards::boards();
    let mut makers: Vec<String> = Vec::new();
    for x in all {
        let mk = x["maker"].as_str().unwrap_or("").to_string();
        if !makers.contains(&mk) {
            makers.push(mk);
        }
    }
    makers.sort_by_key(|a| a.to_lowercase());
    let makers = makers
        .into_iter()
        .map(|mk| {
            let items = all
                .iter()
                .filter(|x| x["maker"] == mk.as_str())
                .map(|x| {
                    let s = |k: &str| x[k].as_str().unwrap_or("").to_string();
                    (s("id"), format!("{} – {}", s("name"), s("mcu")))
                })
                .collect();
            (mk, items)
        })
        .collect();
    let sen = |c: &str| Sen {
        mech_label: tx.t(if c == "probe" { "wr.sen.mechProbe" } else { "wr.sen.mech" }),
        inputs: tx.t(&format!("wr.sen.in.{}", b.inputs)),
    };
    let side = match &hk {
        None => Side::Overview {
            legend: comps.iter().filter(|c| b.hookups.get(**c).is_some_and(|x| !x.na())).map(|c| (comp_color(c).to_string(), tx.t(&format!("wr.comp.{c}")))).collect(),
            facts: vec![(tx.t("wr.fact.mcu"), b.mcu.clone()), (tx.t("wr.fact.volt"), b.volt.clone()), (tx.t("wr.fact.fw"), tx.t(&b.fw))],
        },
        Some(hk) => {
            let head = tx.t(&format!("wr.comp.{}", hk.comp));
            let sen = sen_comp.then(|| sen(&hk.comp));
            if hk.na() {
                Side::Na { head, sen, note: tx.t(hk.unavailable.as_deref().unwrap_or("")) }
            } else {
                let mut rows = Vec::new();
                for p in &hk.parts {
                    for wi in &p.wires {
                        if wi.to.starts_with('@') {
                            continue;
                        }
                        let Some((c, i)) = board_pin(&b, &wi.to) else { continue };
                        let pin = &c.pins[i];
                        rows.push(Row {
                            color: wi.color.clone(),
                            part: format!("{} · {}", part_name(tx, p), wi.from),
                            board: format!("{}{}", if c.label.is_empty() { String::new() } else { format!("{} · ", c.label) }, pin.label),
                            mcu: pin.mcu.as_deref().filter(|s| !s.is_empty()).unwrap_or("–").to_string(),
                            func: fn_text(tx, pin.func.as_deref().unwrap_or("")),
                        });
                    }
                }
                let ms = (comp == "motors" && has_sockets).then(|| {
                    let on: Vec<usize> = (0..3).filter(|k| st_m[*k]).collect();
                    let lst = on.iter().map(|k| if is_shield { format!("M{k}") } else { (k + 1).to_string() }).collect::<Vec<_>>().join(" + ");
                    let res = if is_shield {
                        if on.is_empty() { tx.t("wr.ms.noJumpers") } else { tx.tv("wr.ms.jumpers", &[("list", lst.clone())]) }
                    } else if on.is_empty() {
                        tx.t("wr.ms.noDip")
                    } else {
                        tx.tv("wr.ms.dip", &[("list", lst.clone())])
                    };
                    let mut divs: Vec<f64> = drv.steps.iter().map(|x| f64::from(x.0)).collect();
                    divs.sort_by(|a, c| a.total_cmp(c));
                    Ms {
                        res,
                        tmc: drv.id.starts_with("tmc").then(|| tx.t("wr.ms.tmc")),
                        clone_on: (is_shield && !w.clone.is_empty()).then(|| tx.tv("wr.ms.cloneOn", &[("axis", w.clone.clone())])),
                        steps: tx.tv("wr.ms.steps", &[("div", fs(st_div)), ("belt", fs(200.0 * st_div / 40.0)), ("screw", fs(200.0 * st_div / 8.0))]),
                        is_shield,
                        divs,
                    }
                });
                let buy = buy_groups(&hk.parts)
                    .into_iter()
                    .map(|(p, n)| Buy {
                        n,
                        name: part_name(tx, &p),
                        text: tx.t(&boards::buy_key(&p.kind, &p.name)),
                        eg: boards::buy_examples(&p.kind, &p.name).iter().map(|e| tx.t("wr.buy.eg").replace("{eg}", e)).collect(),
                    })
                    .collect();
                Side::Full {
                    head,
                    sen,
                    notes: steps(tx, &hkv["notes"]),
                    ms,
                    steps: steps(tx, &hkv["steps"]),
                    rows,
                    pro: steps(tx, &hkv["pro"]),
                    settings: hk.settings.clone(),
                    buy,
                    test: (!only).then(|| tx.t(if b.maker == "Ruida" { "wr.test.ruida" } else { "wr.test" })),
                }
            }
        }
    };
    let chips = std::iter::once(Chip { comp: "overview".into(), text: tx.t("wr.overview"), na: false })
        .chain(comps.iter().filter(|c| (!boards::OPTIONAL_COMPS.contains(c) && !only) || b.hookups.contains_key(**c)).map(|c| Chip {
            comp: c.to_string(),
            text: tx.t(&format!("wr.comp.{c}")),
            na: b.hookups.get(*c).is_none_or(|x| x.na()),
        }))
        .collect();
    Page { makers, facts: format!("{} · {} · {}", b.mcu, b.volt, tx.t(&b.fw)), chips, side, foot: tx.t(&b.source), comp }
}

// ------------------------------------------------------------------ Oberfläche

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Sub {
    Calibrate,
    Flash,
    #[default]
    Wiring,
    /// Einstellungen des Programms (progset.rs) – nur im Probestück eine eigene Seite
    Program,
}

#[derive(Default)]
pub struct SetupTab {
    pub(crate) sub: Sub,
    w: Option<Wiring>,
    own: Option<Store>,
    err: Option<String>,
    /// Ausschnitt der Zeichnung (Zoomen/Verschieben)
    zoom: wiredraw::Zoom,
}

/// Fläche unter den Bauteil-Knöpfen teilen: Zeichnung links (flex 62 %), Text rechts (flex 38 %, mind. 280),
/// 14 Abstand; unter 640 Breite übereinander (Zeichnung oben, höchstens die Hälfte)
pub fn split_body(r: Rect) -> (Rect, Rect) {
    let gap = 14.0;
    if r.width() >= 640.0 {
        let side = ((r.width() - gap) * 0.38).max(280.0);
        let dw = r.width() - gap - side;
        (Rect::from_min_size(r.min, vec2(dw, r.height())), Rect::from_min_max(pos2(r.min.x + dw + gap, r.min.y), r.max))
    } else {
        let dh = (r.height() * 0.5).max(0.0);
        (Rect::from_min_size(r.min, vec2(r.width(), dh)), Rect::from_min_max(pos2(r.min.x, (r.min.y + dh + gap).min(r.max.y)), r.max))
    }
}

pub fn hex(c: &str) -> Color32 {
    crate::libtab::hex(c)
}

impl App {
    /// Seite „Board flashen“ zeigen (Assistent: GRBL aufspielen, wizFlash in mwflow.rs)
    pub fn show_flash_page(&mut self) {
        self.st.page = crate::shell::Page::Setup;
        self.setup.sub = Sub::Flash;
    }

    pub fn setup_page(&mut self, ui: &mut egui::Ui, r: Rect) {
        if self.setup.w.is_none() {
            let own = Store::load();
            let mut st = Settings::load_app();
            st.overlay(&own);
            self.setup.w = Some(Wiring::load(&st));
            self.setup.own = Some(own);
        }
        let p = ui.painter().clone();
        // Unterreiter wie .setup-nav der App (dort in der Kopfleiste neben „Einrichten“): eine schmale Leiste oben
        let bar = Rect::from_min_size(r.min, vec2(r.width(), 36.0));
        p.rect_filled(bar, 0.0, BG_PANEL);
        p.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, crate::theme::BORDER));
        let mut x = bar.min.x + 14.0;
        for (sub, key) in [(Sub::Calibrate, "nav.calibrate"), (Sub::Flash, "nav.flash"), (Sub::Wiring, "nav.wiring"), (Sub::Program, "nat.prog.tab")] {
            let (resp, w) = crate::pagelook::setup_tab(ui, pos2(x, bar.center().y - 12.0), &self.tx.t(key), self.setup.sub == sub);
            if resp.clicked() {
                self.setup.sub = sub;
            }
            x += w + 4.0;
        }
        let area = Rect::from_min_max(pos2(r.min.x, bar.max.y + 1.0), r.max);
        // Karte wie .workshop-panel: $$ und Flashen .settings-panel (980, Abstand 16), Anschlussplan .wiring-panel (1400, Innenabstand 20)
        match self.setup.sub {
            Sub::Program => {
                let body = crate::pagelook::page_card(ui, area, 980.0, 16.0, 24.0);
                self.prog_page(ui, body);
            }
            Sub::Flash => {
                let body = crate::pagelook::page_card(ui, area, 980.0, 16.0, 24.0);
                self.flash_page(ui, body);
            }
            Sub::Calibrate => {
                let body = crate::pagelook::page_card(ui, area, 980.0, 16.0, 24.0);
                self.settings_page(ui, body);
            }
            Sub::Wiring => {
                let body = crate::pagelook::page_card(ui, area, 1400.0, 16.0, 20.0);
                self.wiring_view(ui, body);
            }
        }
    }

    fn wiring_view(&mut self, ui: &mut egui::Ui, r: Rect) {
        let tx = &self.tx;
        let Some(w) = self.setup.w.clone() else { return };
        let pg = page(&w, tx);
        let mut nw = w.clone();
        let icons = &mut self.icons;
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            ui.set_clip_rect(r.expand(2.0));
            // Überschrift und Beschreibung wie die App (h2 „🔌 Anschlussplan“, .panel-desc)
            crate::pagelook::h2(ui, icons, Some("plug"), &tx.t("wr.title"));
            ui.add_space(4.0);
            crate::pagelook::desc(ui, &tx.t("wr.desc"));
            ui.add_space(14.0);
            // Board, Eckdaten, Einsteiger/Profi (.wr-top)
            ui.horizontal(|ui| {
                ui.label(RichText::new(tx.t("wr.board")).font(theme::font(11.2, W::Semi)).color(TEXT));
                let shown = pg.makers.iter().flat_map(|m| m.1.iter()).find(|x| x.0 == w.board).map(|x| x.1.clone()).unwrap_or_default();
                egui::ComboBox::from_id_salt("wr-board").selected_text(RichText::new(shown).font(theme::mono(10.4))).width(300.0).height(520.0).show_ui(ui, |ui| {
                    for (mk, items) in &pg.makers {
                        ui.label(RichText::new(mk).font(theme::font(9.4, W::Bold)).color(DIM));
                        for (id, label) in items {
                            ui.selectable_value(&mut nw.board, id.clone(), label);
                        }
                    }
                });
                // Einsteiger/Profi rechts, die Eckdaten dazwischen gekürzt (…) – zu breit schob die Zeile die ganze Seite unter die rechte Leiste
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // .wr-level: ein Rahmen, gewählter Teil Akzent
                    let lv = [("beginner", "wr.level.beginner"), ("pro", "wr.level.pro")];
                    let items: Vec<(String, bool)> = lv.iter().map(|(v, k)| (tx.t(k), w.level == *v || (*v == "beginner" && w.level != "pro"))).collect();
                    if let Some(i) = crate::pagelook::segmented(ui, &items) {
                        nw.level = lv[i].0.into();
                    }
                    ui.add_space(12.0);
                    ui.add(egui::Label::new(RichText::new(&pg.facts).color(MUTED).font(theme::font(9.9, W::Regular))).truncate()).on_hover_text(&pg.facts);
                });
            });
            ui.add_space(12.0);
            // Bauteile (.wr-chips: Rundung 16, Rand und Fläche in der Farbe des Bauteils, wenn gewählt)
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for c in &pg.chips {
                    let on = c.comp == pg.comp;
                    let cc = if c.comp == "overview" { ACCENT } else { hex(comp_color(&c.comp)) };
                    let dot = (c.comp != "overview").then_some(cc);
                    if crate::pagelook::chip(ui, &c.text, cc, dot, on, c.na).clicked() {
                        nw.comp = c.comp.clone();
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new(tx.t("nat.setup.note")).color(WARNING).font(theme::font(9.4, W::Regular)));
            if let Some(e) = &self.setup.err {
                ui.label(RichText::new(e).color(DANGER));
            }
            ui.add_space(10.0);
            let rest = ui.available_rect_before_wrap();
            // Zeichnung links (wr-draw, 62 %), Text rechts (wr-side, mind. 280); schmal: Zeichnung oben, Text darunter
            let (draw_r, side_r) = split_body(rest);
            let sc = wiredraw::scene(&w, tx);
            if let Some(c) = wiredraw::draw_ui(ui, draw_r, &sc, &mut self.setup.zoom, tx) {
                nw.comp = c;
            }
            // .wr-side: ohne eigenen Kasten, Text direkt auf der Karte
            let rest = side_r;
            let side_w = rest.width();
            ui.scope_builder(UiBuilder::new().max_rect(rest), |ui| {
                egui::ScrollArea::vertical().id_salt("wr-side").auto_shrink([false, false]).max_width(side_w).show(ui, |ui| {
                    // feste Breite: sonst wächst der Inhalt über die rechte Leiste und lange Zeilen (auch Warnungen) werden abgeschnitten
                    ui.set_max_width(side_w - 14.0);
                    side_ui(ui, tx, &pg, &w, &mut nw);
                    ui.add_space(10.0);
                    ui.label(RichText::new(format!("ⓘ {}", pg.foot)).color(MUTED).font(theme::font(9.1, W::Regular)));
                });
            });
        });
        if nw != w {
            if let Some(own) = &mut self.setup.own {
                nw.store(own);
                self.setup.err = own.save().err().map(|e| self.tx.tv("nat.lib.saveErr", &[("e", e)]));
            }
            self.setup.w = Some(nw);
        }
    }
}

/// .wr-side h3: 1,05 rem fett
fn h3(ui: &mut egui::Ui, s: &str) {
    ui.label(RichText::new(s).font(theme::font(13.65, W::Bold)).color(TEXT));
    ui.add_space(6.0);
}
/// .wr-side h4: 0,8 rem, Großbuchstaben, gedämpft
fn h4(ui: &mut egui::Ui, s: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(s.to_uppercase()).font(theme::font(10.4, W::Semi)).color(MUTED));
    ui.add_space(4.0);
}
/// Absatz der Seite (.wr-side: 0,86 rem, Zeilenhöhe 1,45)
fn para(ui: &mut egui::Ui, s: &str, col: Color32) {
    ui.add(egui::Label::new(RichText::new(plain(s)).color(col).font(theme::font(11.2, W::Regular))).wrap());
}

fn sen_ui(ui: &mut egui::Ui, tx: &Texts, s: &Sen, w: &Wiring, nw: &mut Wiring) {
    h4(ui, &tx.t("wr.sen.title"));
    ui.horizontal(|ui| {
        for (v, label) in [("mech", s.mech_label.clone()), ("npn", tx.t("wr.sen.npn")), ("pnp", tx.t("wr.sen.pnp"))] {
            let on = w.sen_type == v;
            let b = egui::Button::new(RichText::new(label).color(if on { Color32::WHITE } else { MUTED })).fill(if on { ACCENT } else { BG_INPUT }).corner_radius(6);
            if ui.add(b).clicked() {
                nw.sen_type = v.into();
            }
        }
    });
    if w.sen_type != "mech" {
        ui.horizontal(|ui| {
            ui.label(tx.t("wr.sen.volt"));
            egui::ComboBox::from_id_salt("wr-sen-volt").selected_text(format!("{} V", fs(w.sen_volt))).show_ui(ui, |ui| {
                for v in [5.0, 12.0, 24.0] {
                    ui.selectable_value(&mut nw.sen_volt, v, format!("{} V", fs(v)));
                }
            });
        });
    }
    para(ui, &s.inputs, MUTED);
}

fn ms_ui(ui: &mut egui::Ui, tx: &Texts, m: &Ms, w: &Wiring, nw: &mut Wiring) {
    h4(ui, &tx.t("wr.ms.title"));
    let drv = boards::driver(&w.drv);
    let (st_div, _) = drv.ms(w.div);
    ui.horizontal_wrapped(|ui| {
        ui.label(tx.t("wr.ms.driver"));
        let mut d = drv.id.to_string();
        egui::ComboBox::from_id_salt("wr-drv").selected_text(drv.name).show_ui(ui, |ui| {
            for x in boards::DRIVERS.iter() {
                ui.selectable_value(&mut d, x.id.to_string(), x.name);
            }
        });
        if d != drv.id {
            nw.set_driver(&d);
        }
        ui.label(tx.t("wr.ms.div"));
        let name = |d: f64| if d == 1.0 { tx.t("wr.ms.full") } else { format!("1/{}", fs(d)) };
        egui::ComboBox::from_id_salt("wr-div").selected_text(name(f64::from(st_div))).show_ui(ui, |ui| {
            for d in &m.divs {
                if ui.selectable_label(*d == f64::from(st_div), name(*d)).clicked() {
                    nw.div = *d;
                }
            }
        });
        if m.is_shield {
            ui.label(tx.t("wr.ms.clone"));
            let label = |a: &str| if a.is_empty() { tx.t("wr.ms.cloneOff") } else { tx.tv("wr.ms.cloneAxis", &[("axis", a.to_string())]) };
            egui::ComboBox::from_id_salt("wr-clone").selected_text(label(&w.clone)).show_ui(ui, |ui| {
                for a in ["", "X", "Y", "Z"] {
                    ui.selectable_value(&mut nw.clone, a.to_string(), label(a));
                }
            });
        }
    });
    para(ui, &m.res, TEXT);
    if let Some(t) = &m.tmc {
        para(ui, t, MUTED);
    }
    if let Some(t) = &m.clone_on {
        para(ui, t, TEXT);
    }
    para(ui, &m.steps, MUTED);
}

fn list(ui: &mut egui::Ui, items: &[String], numbered: bool) {
    for (i, s) in items.iter().enumerate() {
        ui.horizontal_top(|ui| {
            ui.label(RichText::new(if numbered { format!("{}.", i + 1) } else { "•".into() }).color(MUTED).font(theme::font(11.2, W::Regular)));
            ui.add(egui::Label::new(RichText::new(plain(s)).font(theme::font(11.2, W::Regular))).wrap());
        });
    }
}

fn side_ui(ui: &mut egui::Ui, tx: &Texts, pg: &Page, w: &Wiring, nw: &mut Wiring) {
    match &pg.side {
        Side::Overview { legend, facts } => {
            h3(ui, &tx.t("wr.overview"));
            para(ui, &tx.t("wr.overviewText"), MUTED);
            ui.add_space(6.0);
            // .wr-legend: Kästchen mit Rand in der Bauteil-Farbe, 0,78 rem
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
                for (c, l) in legend {
                    let (rr, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().rect_stroke(rr, 2, Stroke::new(1.5, hex(c)), StrokeKind::Inside);
                    ui.label(RichText::new(l).font(theme::font(10.14, W::Regular)));
                    ui.add_space(8.0);
                }
            });
            ui.add_space(6.0);
            for (l, v) in facts {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new(l).font(theme::font(10.14, W::Bold)));
                    ui.label(RichText::new(v).font(theme::font(10.14, W::Regular)));
                });
            }
            ui.add_space(6.0);
            crate::pagelook::bar_note(ui, crate::pagelook::Note::Danger, &tx.t("wr.safety"));
        }
        Side::Na { head, sen, note } => {
            h3(ui, head);
            if let Some(s) = sen {
                sen_ui(ui, tx, s, w, nw);
            }
            para(ui, note, MUTED);
        }
        Side::Full { head, sen, notes, ms, steps, rows, pro, settings, buy, test } => {
            h3(ui, head);
            if let Some(s) = sen {
                sen_ui(ui, tx, s, w, nw);
            }
            for n in notes {
                crate::pagelook::bar_note(ui, crate::pagelook::Note::Warn, n);
                ui.add_space(4.0);
            }
            if let Some(m) = ms {
                ms_ui(ui, tx, m, w, nw);
            }
            let beginner = w.level != "pro";
            if beginner {
                h4(ui, &tx.t("wr.steps"));
                list(ui, steps, true);
            } else {
                // Profi: Pin-Tabelle, Profi-Hinweise, Schritte zum Aufklappen (Einsteiger sehen nur die Schritte, wie die App)
                h4(ui, &tx.t("wr.pinTable"));
                // .wr-table: Kopf gedämpft halbfett, Zellen Mono 0,76 rem, feine Linien
                let mono = theme::mono(9.9);
                egui::Grid::new("wr-pins").num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
                    for c in ["wr.col.part", "wr.col.board", "wr.col.mcu", "wr.col.fn"] {
                        ui.label(RichText::new(tx.t(c)).color(MUTED).font(theme::font(9.9, W::Semi)));
                    }
                    ui.end_row();
                    for r in rows {
                        ui.horizontal(|ui| {
                            let (rr, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            ui.painter().rect_filled(rr, 2, hex(&r.color));
                            ui.label(RichText::new(&r.part).font(mono.clone()));
                        });
                        ui.label(RichText::new(&r.board).font(mono.clone()));
                        ui.label(RichText::new(&r.mcu).font(mono.clone()));
                        ui.label(RichText::new(&r.func).font(mono.clone()));
                        ui.end_row();
                    }
                });
                if !pro.is_empty() {
                    h4(ui, &tx.t("wr.proNotes"));
                    list(ui, pro, false);
                }
                egui::CollapsingHeader::new(tx.t("wr.steps")).id_salt("wr-steps").show(ui, |ui| list(ui, steps, true));
            }
            if !settings.is_empty() {
                h4(ui, &tx.t("wr.settings"));
                // .wr-settings code: Mono, Rand, Rundung 5 – je Eintrag eine Zeile, lange Einträge brechen in ihrem Kasten um
                // (nebeneinander gesetzt machten lange FluidNC-Pfade die Spalte breiter als das Fenster)
                for s in settings {
                    egui::Frame::new().fill(Color32::from_white_alpha(15)).stroke(Stroke::new(1.0, crate::theme::BORDER)).corner_radius(5).inner_margin(egui::Margin::symmetric(7, 2)).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(s).font(theme::mono(10.14))).wrap());
                    });
                    ui.add_space(4.0);
                }
            }
            if !buy.is_empty() {
                h4(ui, &tx.t("wr.buy"));
                para(ui, &tx.t("wr.buy.intro"), MUTED);
                // .wr-buy li: Rand, Rundung 7, 0,8 rem; Beispiele in Akzentfarbe
                for b in buy {
                    ui.add_space(8.0);
                    egui::Frame::new().stroke(Stroke::new(1.0, crate::theme::BORDER)).corner_radius(7).inner_margin(egui::Margin::symmetric(9, 7)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(format!("{} × {}", b.n, b.name)).font(theme::font(10.4, W::Bold)));
                        ui.add(egui::Label::new(RichText::new(plain(&b.text)).font(theme::font(10.4, W::Regular))).wrap());
                        for e in &b.eg {
                            ui.add(egui::Label::new(RichText::new(plain(e)).font(theme::font(9.9, W::Regular)).color(ACCENT)).wrap());
                        }
                    });
                }
            }
            if let Some(t) = test {
                ui.add_space(8.0);
                crate::pagelook::bar_note(ui, crate::pagelook::Note::Ok, t);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(pairs: &[(&str, &str)]) -> Settings {
        Settings::from_map(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
    }

    #[test]
    fn choice_is_loaded_like_in_the_app() {
        let w = Wiring::load(&st(&[]));
        assert_eq!((w.board.as_str(), w.level.as_str(), w.comp.as_str()), ("cnc-shield-v3", "beginner", "overview"));
        assert_eq!((w.drv.as_str(), w.div, w.clone.as_str(), w.sen_type.as_str(), w.sen_volt), ("a4988", 16.0, "", "mech", 24.0));
        let w = Wiring::load(&st(&[
            (KEY_BOARD, "mks-dlc32-max"),
            (KEY_LEVEL, "pro"),
            (KEY_COMP, "limits"),
            (KEY_MS, r#"{"drv":"tmc2209","div":32}"#),
            (KEY_SEN, r#"{"type":"npn","volt":12}"#),
        ]));
        assert_eq!((w.board.as_str(), w.level.as_str(), w.comp.as_str()), ("mks-dlc32-max", "pro", "limits"));
        assert_eq!((w.drv.as_str(), w.div, w.clone.as_str(), w.sen_type.as_str(), w.sen_volt), ("tmc2209", 32.0, "", "npn", 12.0));
        // unbekanntes Board: aus dem zuletzt verbundenen geraten
        let w = Wiring::load(&st(&[(KEY_BOARD, "nope"), ("cnc_craft_board_info", r#"{"name":"MKS DLC32 Max V1"}"#)]));
        assert_eq!(w.board, "mks-dlc32-max");
        assert_eq!(guess_board(&st(&[("cnc_craft_board_info", r#"{"name":"MKS DLC32 V2.1"}"#)])), "mks-dlc32-v21");
        assert_eq!(guess_board(&st(&[("cnc_craft_flash_board", "arduino-nano")])), "nano-shield-v4");
        assert_eq!(guess_board(&st(&[("cnc_craft_board_info", "{broken")])), "cnc-shield-v3");
        // Merken in der Form der App
        let mut own = Store::default();
        let mut w = Wiring::load(&st(&[]));
        w.set_driver("drv8825");
        w.store(&mut own);
        let s = Settings::from_map(own.entries().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        assert_eq!(s.get(KEY_MS).as_deref(), Some(r#"{"drv":"drv8825","div":32,"clone":""}"#));
        assert_eq!(s.get(KEY_SEN).as_deref(), Some(r#"{"type":"mech","volt":24}"#));
        assert_eq!(Wiring::load(&s), w);
    }

    #[test]
    fn every_plan_of_every_board_has_its_texts() {
        let tx = Texts::new("en");
        let en: serde_json::Map<String, Value> = serde_json::from_str(include_str!("../../src/i18n/lang/en.json")).unwrap();
        let has = |k: &str| en.contains_key(k);
        for bv in boards::boards() {
            let b: Board = parse(bv);
            assert!(has(&b.fw) && has(&b.source), "{}", b.id);
            for (c, hk) in &b.hookups {
                assert!(has(&format!("wr.comp.{c}")), "{c}");
                let hkv = &bv["hookups"][c];
                for list in ["notes", "steps", "pro"] {
                    for s in hkv[list].as_array().into_iter().flatten() {
                        assert!(has(s["k"].as_str().unwrap_or("")), "{} {c} {}", b.id, s["k"]);
                    }
                }
                if let Some(u) = hk.unavailable.as_deref().filter(|s| !s.is_empty()) {
                    assert!(has(u), "{u}");
                }
                for p in &hk.parts {
                    assert!(has(&format!("wr.part.{}", p.kind)), "{}", p.kind);
                    assert!(has(&boards::buy_key(&p.kind, &p.name)), "{} {}", p.kind, p.name);
                }
                // jede Seite lässt sich bauen; jeder Draht zum Board findet seinen Pin
                let w = Wiring { board: b.id.clone(), comp: c.clone(), ..Wiring::load(&st(&[])) };
                let pg = page(&w, &tx);
                if let Side::Full { rows, .. } = &pg.side {
                    let wires = hk.parts.iter().flat_map(|p| &p.wires).filter(|x| !x.to.starts_with('@')).count();
                    assert_eq!(rows.len(), wires, "{} {c}", b.id);
                }
            }
        }
    }

    #[test]
    fn plan_of_the_shield_spindle_and_motors() {
        let tx = Texts::new("en");
        let w = Wiring { comp: "motors".into(), ..Wiring::load(&st(&[])) };
        let pg = page(&w, &tx);
        assert!(pg.chips.iter().any(|c| c.comp == "overview") && pg.chips.iter().any(|c| c.comp == "motors"));
        let Side::Full { ms: Some(m), .. } = &pg.side else { panic!("motors on the shield show the microstep choice") };
        // A4988 1/16: alle drei Brücken
        assert_eq!(m.res, tx.tv("wr.ms.jumpers", &[("list", "M0 + M1 + M2".into())]));
        assert_eq!(m.divs, vec![1.0, 2.0, 4.0, 8.0, 16.0]);
        assert_eq!(m.steps, tx.tv("wr.ms.steps", &[("div", "16".into()), ("belt", "80".into()), ("screw", "400".into())]));
        // unbekanntes Bauteil -> Übersicht
        let pg = page(&Wiring { comp: "nope".into(), ..w.clone() }, &tx);
        assert_eq!(pg.comp, "overview");
        assert!(matches!(pg.side, Side::Overview { .. }));
        // induktiver Sensor: anderer Plan, Spannungswahl
        let pg = page(&Wiring { comp: "limits".into(), sen_type: "npn".into(), ..w }, &tx);
        let Side::Full { sen: Some(_), rows, .. } = &pg.side else { panic!("limits have the sensor choice") };
        assert!(!rows.is_empty());
    }

    #[test]
    fn every_plan_draws_without_a_screen() {
        let tx = Texts::new("pl");
        let ctx = egui::Context::default();
        let base = Wiring::load(&st(&[]));
        for bv in boards::boards() {
            let id = bv["id"].as_str().unwrap_or("").to_string();
            for comp in std::iter::once("overview").chain(boards::COMPS) {
                for level in ["beginner", "pro"] {
                    let w = Wiring { board: id.clone(), comp: comp.into(), level: level.into(), sen_type: "pnp".into(), ..base.clone() };
                    let pg = page(&w, &tx);
                    let mut nw = w.clone();
                    let _ = ctx.run_ui(egui::RawInput::default(), |ui| side_ui(ui, &tx, &pg, &w, &mut nw));
                    assert_eq!(nw, w, "drawing alone changes nothing");
                }
            }
        }
    }

    #[test]
    fn same_parts_are_counted_once() {
        let p = |kind: &str, name: &str| Part { kind: kind.into(), name: name.into(), wires: vec![] };
        let g = buy_groups(&[p("motor", "X"), p("motor", "Y"), p("relay", "a"), p("relay", "b"), p("relay", "a")]);
        let got: Vec<(String, String, usize)> = g.into_iter().map(|(q, n)| (q.kind, q.name, n)).collect();
        assert_eq!(got, vec![("motor".into(), String::new(), 2), ("relay".into(), "a".into(), 2), ("relay".into(), "b".into(), 1)]);
    }
}
