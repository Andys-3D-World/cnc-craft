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
use crate::texts::Texts;
use crate::theme::{self, W};
use crate::theme::{ACCENT, BG_PANEL, DANGER, DIM, MUTED, TEXT};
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

/// Symbol je Bauteil (comp_icon in wiringpw.rs) – als Emoji, gemalt wird das Symbol der App (emotext.rs)
pub fn comp_icon(c: &str) -> &'static str {
    match c {
        "overview" => "🗺️",
        "psu" => "🔌",
        "motors" => "⚙️",
        "extdrv" => "🎛️",
        "limits" => "🛑",
        "probe" => "📍",
        "laser" => "🔦",
        "rotary" => "🔄",
        "spindle" => "🌀",
        "vevorSp" => "〰️",
        "modbus" => "🔗",
        "plasma" => "⚡",
        "air" => "💨",
        "estop" => "🚨",
        "door" => "🚪",
        "display" => "🖥️",
        "io" => "🔘",
        "latheAxes" => "⚙️",
        "lathe" => "🔩",
        "latheHand" => "✋",
        "atc" => "🔧",
        "atcDiy" => "🛠️",
        _ => "",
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

#[derive(Clone, Copy, Debug, PartialEq, Default)]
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

/// Breite von Zeichnung und Text unter den Bauteil-Knöpfen: 62 % und 38 % (mind. 280), 14 Abstand (.wr-body);
/// bis 1000 Punkte Fensterbreite steht der Text unter der Zeichnung (dann `None`)
pub fn split_body(w: f32, win_w: f32) -> (f32, Option<f32>) {
    if win_w <= 1000.0 {
        return (w, None);
    }
    let side = ((w - 14.0) * 0.38).max(280.0);
    (w - 14.0 - side, Some(side))
}

/// Unterreiter der Seite, in der Reihenfolge der App („Programm“ gibt es nur hier)
pub const SUBS: [(Sub, &str); 4] = [(Sub::Calibrate, "nav.calibrate"), (Sub::Flash, "nav.flash"), (Sub::Wiring, "nav.wiring"), (Sub::Program, "nat.prog.tab")];
/// Abstand der Unterreiter (.setup-nav gap) und Platz davor (Trennlinie)
const SUB_GAP: f32 = 3.0;
const SUB_LEAD: f32 = 21.0;

/// Passen die Unterreiter in die Kopfleiste? `free` = Platz zwischen den Seiten-Reitern und den Knöpfen rechts,
/// `texts` = Breite ihrer Schriften. Ergebnis: Innenabstand je Reiter (9 wie in der App, eng 5); None = eigene Zeile
pub fn nav_pad(free: f32, texts: &[f32]) -> Option<f32> {
    let n = texts.len() as f32;
    let base = SUB_LEAD + texts.iter().sum::<f32>() + SUB_GAP * (n - 1.0).max(0.0);
    [9.0, 5.0].into_iter().find(|pad| base + 2.0 * pad * n <= free)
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
        // Unterreiter stehen wie in der App in der Kopfleiste (shell.rs header); ist dort kein Platz: eine schmale Leiste oben
        let area = if self.setup_pad(ui, r).is_some() {
            r
        } else {
            let p = ui.painter().clone();
            let bar = Rect::from_min_size(r.min, vec2(r.width(), 36.0));
            p.rect_filled(bar, 0.0, BG_PANEL);
            p.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, crate::theme::BORDER));
            self.setup_nav(ui, pos2(bar.min.x + 14.0, bar.center().y), 9.0);
            Rect::from_min_max(pos2(r.min.x, bar.max.y + 1.0), r.max)
        };
        // Karte wie .workshop-panel: $$ und Flashen .settings-panel (980, Abstand 16), Anschlussplan .wiring-panel (1400,
        // Innenabstand 20). Gerollt wird die ganze Seite, jede Unterseite für sich
        let (id, max_w, pad) = match self.setup.sub {
            Sub::Calibrate => ("setup-cal", 980.0, 24.0),
            Sub::Flash => ("setup-flash", 980.0, 24.0),
            Sub::Program => ("setup-prog", 980.0, 24.0),
            Sub::Wiring => ("setup-wiring", 1400.0, 20.0),
        };
        crate::pagelook::scroll_card(ui, area, id, max_w, 16.0, pad, |ui| match self.setup.sub {
            Sub::Program => self.prog_page(ui),
            Sub::Flash => self.flash_page(ui),
            Sub::Calibrate => self.settings_page(ui),
            Sub::Wiring => self.wiring_view(ui),
        });
    }

    /// Innenabstand der Unterreiter in der Kopfleiste (None = sie passen nicht hinein). `r` = Fläche über die ganze Breite
    pub(crate) fn setup_pad(&self, ui: &egui::Ui, r: Rect) -> Option<f32> {
        let free = self.header_free(ui, r);
        let ws: Vec<f32> = SUBS.iter().map(|(_, k)| crate::shell::text_w(ui, &self.tx.t(k), crate::pagelook::setup_tab_font())).collect();
        nav_pad(free, &ws)
    }

    /// Unterreiter ab `at` (linker Rand, Mitte der Höhe)
    fn setup_nav(&mut self, ui: &egui::Ui, at: egui::Pos2, pad: f32) {
        let mut x = at.x;
        for (sub, key) in SUBS {
            let (resp, w) = crate::pagelook::setup_tab(ui, pos2(x, at.y - 11.0), &self.tx.t(key), self.setup.sub == sub, pad);
            if resp.clicked() {
                self.setup.sub = sub;
                crate::rpanel::store_keys(self, &[(crate::remember::KEY_SETUP, crate::remember::sub_key(sub).to_string())]);
            }
            x += w + SUB_GAP;
        }
    }

    /// Unterreiter in der Kopfleiste nach den Seiten-Reitern (Ende bei `x`), mit Trennlinie davor (.setup-nav)
    pub(crate) fn header_setup_nav(&mut self, ui: &egui::Ui, x: f32, cy: f32, pad: f32) {
        let lx = x + SUB_LEAD - 10.0;
        ui.painter().line_segment([pos2(lx, cy - 13.0), pos2(lx, cy + 13.0)], Stroke::new(1.0, crate::theme::BORDER));
        self.setup_nav(ui, pos2(x + SUB_LEAD, cy), pad);
    }

    fn wiring_view(&mut self, ui: &mut egui::Ui) {
        let tx = &self.tx;
        let Some(w) = self.setup.w.clone() else { return };
        let pg = page(&w, tx);
        let mut nw = w.clone();
        let win = ui.ctx().content_rect().size();
        ui.spacing_mut().item_spacing.y = 0.0;
        // Überschrift und Beschreibung wie die App (h2 „🔌 Anschlussplan“, .panel-desc)
        crate::pagelook::h2(ui, &mut self.icons, Some("plug"), &tx.t("wr.title"));
        ui.add_space(6.0);
        crate::pagelook::desc(ui, &tx.t("wr.desc"));
        ui.add_space(14.0);
        // Board und Eckdaten links, Einsteiger/Profi rechts (.wr-top)
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 32.0), Layout::right_to_left(Align::Center), |ui| {
            // .wr-level: ein Rahmen, gewählter Teil Akzent
            let lv = [("beginner", "🙂", "wr.level.beginner"), ("pro", "🛠️", "wr.level.pro")];
            let items: Vec<(String, bool)> = lv.iter().map(|(v, e, k)| (format!("{e} {}", tx.t(k)), (w.level == "pro") == (*v == "pro"))).collect();
            if let Some(i) = crate::pagelook::segmented(ui, &items) {
                nw.level = lv[i].0.into();
            }
            ui.add_space(12.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(RichText::new(tx.t("wr.board")).font(theme::font(11.2, W::Semi)).color(TEXT));
                let shown = pg.makers.iter().flat_map(|m| m.1.iter()).find(|x| x.0 == w.board).map(|x| x.1.clone()).unwrap_or_default();
                // Auswahl 280 bis 460 breit, die Eckdaten direkt dahinter; reicht der Platz nicht, werden sie gekürzt (…)
                let facts = crate::shell::text_w(ui, &pg.facts, theme::font(9.9, W::Regular));
                let cw = (ui.available_width() - facts - 12.0).clamp(280.0, 460.0);
                egui::ComboBox::from_id_salt("wr-board").selected_text(RichText::new(shown).font(theme::mono(11.2))).width(cw - 16.0).height(520.0).show_ui(ui, |ui| {
                    for (mk, items) in &pg.makers {
                        ui.label(RichText::new(mk).font(theme::font(9.4, W::Bold)).color(DIM));
                        for (id, label) in items {
                            ui.selectable_value(&mut nw.board, id.clone(), label);
                        }
                    }
                });
                ui.add(egui::Label::new(RichText::new(&pg.facts).color(MUTED).font(theme::font(9.9, W::Regular))).truncate()).on_hover_text(&pg.facts);
            });
        });
        ui.add_space(12.0);
        // Bauteile (.wr-chips: Symbol und Name, Rand und Fläche in der Farbe des Bauteils, wenn gewählt; nicht verfügbar = blass)
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for c in &pg.chips {
                let cc = if c.comp == "overview" { ACCENT } else { hex(comp_color(&c.comp)) };
                if crate::pagelook::chip(ui, &format!("{} {}", comp_icon(&c.comp), c.text), cc, c.comp == pg.comp, c.na).clicked() {
                    nw.comp = c.comp.clone();
                }
            }
        });
        if let Some(e) = &self.setup.err {
            ui.add_space(6.0);
            ui.label(RichText::new(e).color(DANGER));
        }
        ui.add_space(12.0);
        // Zeichnung links (wr-draw, 62 %), Text rechts (wr-side, mind. 280); schmales Fenster: Text darunter
        let (dw, side) = split_body(ui.available_width(), win.x);
        let at = ui.cursor().min;
        let sc = wiredraw::scene(&w, tx);
        let dh = wiredraw::draw_height(ui, dw, sc.vb, win.y, tx);
        let draw_r = Rect::from_min_size(at, vec2(dw, dh));
        if let Some(c) = wiredraw::draw_ui(ui, draw_r, &sc, &mut self.setup.zoom, tx) {
            nw.comp = c;
        }
        // .wr-side: ohne eigenen Kasten, Text direkt auf der Karte
        let (side_at, side_w) = match side {
            Some(sw) => (pos2(at.x + dw + 14.0, at.y), sw),
            None => (pos2(at.x, at.y + dh + 14.0), dw),
        };
        let max = Rect::from_min_size(side_at, vec2(side_w, f32::INFINITY));
        let out = ui.scope_builder(UiBuilder::new().max_rect(max).layout(Layout::top_down(Align::Min)), |ui| {
            // feste Breite: sonst wächst der Inhalt über die Karte und lange Zeilen (auch Warnungen) werden abgeschnitten
            ui.set_max_width(side_w);
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            side_ui(ui, tx, &pg, &w, &mut nw);
        });
        ui.allocate_rect(Rect::from_min_max(at, pos2(at.x + ui.available_width(), out.response.rect.max.y.max(draw_r.max.y))), Sense::hover());
        // .wr-foot: Quelle der Pinbelegung, dazu der Hinweis des Probestücks
        ui.add_space(12.0);
        crate::emotext::label_lh(ui, &format!("ℹ️ {}", pg.foot), theme::font(9.6, W::Regular), MUTED, 1.4);
        ui.add_space(4.0);
        crate::emotext::label_lh(ui, &tx.t("nat.setup.note"), theme::font(9.6, W::Regular), MUTED, 1.4);
        if nw != w {
            if let Some(own) = &mut self.setup.own {
                nw.store(own);
                self.setup.err = own.save().err().map(|e| self.tx.tv("nat.lib.saveErr", &[("e", e)]));
            }
            self.setup.w = Some(nw);
        }
    }
}

/// Abstand der Blöcke in der rechten Spalte (.wr-side gap)
const GAP: f32 = 8.0;

/// .wr-side h3: 1,05 rem fett
fn h3(ui: &mut egui::Ui, s: &str) {
    crate::emotext::label(ui, s, theme::font(13.65, W::Bold), TEXT);
    ui.add_space(GAP);
}
/// .wr-side h4: 0,8 rem, Großbuchstaben, gedämpft
fn h4(ui: &mut egui::Ui, s: &str) {
    ui.add_space(6.0);
    h4_in(ui, s);
}
fn h4_in(ui: &mut egui::Ui, s: &str) {
    crate::emotext::label(ui, &s.to_uppercase(), theme::font(10.4, W::Bold), MUTED);
    ui.add_space(GAP);
}
/// Absatz der Seite (.wr-side: 0,86 rem, Zeilenhöhe 1,45)
fn para(ui: &mut egui::Ui, s: &str, col: Color32) {
    para_w(ui, s, col, W::Regular);
}
fn para_w(ui: &mut egui::Ui, s: &str, col: Color32, w: W) {
    crate::emotext::label_lh(ui, s, theme::font(11.2, w), col, 1.45);
    ui.add_space(GAP);
}

/// Kasten .wr-ms (Sensor-Art, Mikroschritte): Rand, Rundung 10, leicht bläulich
fn ms_box(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(62, 123, 250, 15))
        .stroke(Stroke::new(1.0, crate::theme::BORDER))
        .corner_radius(10)
        .inner_margin(egui::Margin { left: 10, right: 10, top: 8, bottom: 2 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            h4_in(ui, title);
            body(ui);
        });
    ui.add_space(GAP);
}

/// Auswahlliste mit Beschriftung darüber (.wr-ms-row label): Breite `w`
fn ms_select(ui: &mut egui::Ui, id: &str, label: &str, shown: String, w: f32, list: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.set_width(w);
        ui.add(egui::Label::new(RichText::new(label).font(theme::font(9.6, W::Regular)).color(MUTED)).truncate());
        ui.add_space(2.0);
        egui::ComboBox::from_id_salt(id).selected_text(RichText::new(shown).font(theme::mono(10.66))).width(w - 16.0).truncate().show_ui(ui, list);
    });
}

fn sen_ui(ui: &mut egui::Ui, tx: &Texts, s: &Sen, w: &Wiring, nw: &mut Wiring) {
    ms_box(ui, &tx.t("wr.sen.title"), |ui| {
        let list = [("mech", s.mech_label.clone()), ("npn", tx.t("wr.sen.npn")), ("pnp", tx.t("wr.sen.pnp"))];
        let items: Vec<(String, bool)> = list.iter().map(|(v, l)| (l.clone(), w.sen_type == *v)).collect();
        // .wr-sen bricht um, wenn die drei Knöpfe nicht nebeneinander passen
        let need: f32 = items.iter().map(|(l, _)| crate::shell::text_w(ui, l, theme::font(10.4, W::Semi)) + 20.0).sum();
        let hit = if need <= ui.available_width() {
            crate::pagelook::segmented_pad(ui, &items, 10.0, 28.0)
        } else {
            let mut hit = None;
            for (i, it) in items.iter().enumerate() {
                if crate::pagelook::segmented_pad(ui, std::slice::from_ref(it), 10.0, 28.0).is_some() {
                    hit = Some(i);
                }
            }
            hit
        };
        if let Some(i) = hit {
            nw.sen_type = list[i].0.into();
        }
        ui.add_space(6.0);
        if w.sen_type != "mech" {
            let fw = ui.available_width();
            ms_select(ui, "wr-sen-volt", &tx.t("wr.sen.volt"), format!("{} V", fs(w.sen_volt)), fw, |ui| {
                for v in [5.0, 12.0, 24.0] {
                    ui.selectable_value(&mut nw.sen_volt, v, format!("{} V", fs(v)));
                }
            });
            ui.add_space(6.0);
        }
        para(ui, &format!("🔎 {}", s.inputs), MUTED);
    });
}

fn ms_ui(ui: &mut egui::Ui, tx: &Texts, m: &Ms, w: &Wiring, nw: &mut Wiring) {
    ms_box(ui, &tx.t("wr.ms.title"), |ui| {
        let drv = boards::driver(&w.drv);
        let (st_div, _) = drv.ms(w.div);
        // so viele Felder nebeneinander, wie mit mind. 110 Breite passen
        let n = if m.is_shield { 3.0f32 } else { 2.0 };
        let avail = ui.available_width();
        let per = ((avail + 8.0) / 118.0).floor().clamp(1.0, n);
        let fw = ((avail - 8.0 * (per - 1.0)) / per - 0.5).max(60.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            let mut d = drv.id.to_string();
            ms_select(ui, "wr-drv", &tx.t("wr.ms.driver"), drv.name.to_string(), fw, |ui| {
                for x in boards::DRIVERS.iter() {
                    ui.selectable_value(&mut d, x.id.to_string(), x.name);
                }
            });
            if d != drv.id {
                nw.set_driver(&d);
            }
            let name = |d: f64| if d == 1.0 { tx.t("wr.ms.full") } else { format!("1/{}", fs(d)) };
            ms_select(ui, "wr-div", &tx.t("wr.ms.div"), name(f64::from(st_div)), fw, |ui| {
                for d in &m.divs {
                    if ui.selectable_label(*d == f64::from(st_div), name(*d)).clicked() {
                        nw.div = *d;
                    }
                }
            });
            if m.is_shield {
                let label = |a: &str| if a.is_empty() { tx.t("wr.ms.cloneOff") } else { tx.tv("wr.ms.cloneAxis", &[("axis", a.to_string())]) };
                ms_select(ui, "wr-clone", &tx.t("wr.ms.clone"), label(&w.clone), fw, |ui| {
                    for a in ["", "X", "Y", "Z"] {
                        ui.selectable_value(&mut nw.clone, a.to_string(), label(a));
                    }
                });
            }
        });
        ui.add_space(6.0);
        para_w(ui, &format!("🔧 {}", m.res), TEXT, W::Semi);
        if let Some(t) = &m.tmc {
            para(ui, t, MUTED);
        }
        if let Some(t) = &m.clone_on {
            para_w(ui, &format!("🔀 {t}"), TEXT, W::Semi);
        }
        para(ui, &m.steps, MUTED);
    });
}

/// Liste (.wr-steps mit Zahlen, .wr-pro mit Punkten): Einzug 20, Abstand 6
fn list(ui: &mut egui::Ui, items: &[String], numbered: bool) {
    for (i, s) in items.iter().enumerate() {
        let f = theme::font(11.2, W::Regular);
        let at = ui.cursor().min;
        let mark = if numbered { format!("{}.", i + 1) } else { "•".into() };
        let g = crate::emotext::layout(ui.painter(), &mark, &f, TEXT, f32::INFINITY, Some(11.2 * 1.45));
        g.paint(ui.ctx(), ui.painter(), pos2(at.x + 15.0 - g.size().x, at.y), TEXT);
        ui.horizontal_top(|ui| {
            ui.add_space(20.0); // add_space setzt keinen Abstand dahinter
            ui.vertical(|ui| crate::emotext::label_lh(ui, s, f, TEXT, 1.45));
        });
        ui.add_space(6.0);
    }
    ui.add_space(GAP - 6.0);
}

/// Einträge auf Zeilen verteilen (flex-wrap): Breiten → Anzahl je Zeile
fn flow(ws: &[f32], avail: f32, gap: f32) -> Vec<usize> {
    let mut rows = vec![];
    let (mut n, mut x) = (0, 0.0f32);
    for w in ws {
        let add = if n == 0 { *w } else { gap + w };
        if n > 0 && x + add > avail {
            rows.push(n);
            (n, x) = (1, *w);
        } else {
            n += 1;
            x += add;
        }
    }
    if n > 0 {
        rows.push(n);
    }
    rows
}

/// .wr-settings: Einstellungen als Plaketten in Mono, nebeneinander; eine zu lange bricht in ihrer Plakette um
fn codes(ui: &mut egui::Ui, items: &[String]) {
    let f = theme::mono(10.14);
    let avail = ui.available_width();
    let ws: Vec<f32> = items.iter().map(|s| (crate::shell::text_w(ui, s, f.clone()) + 17.0).min(avail)).collect();
    let mut i = 0;
    for n in flow(&ws, avail, 5.0) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for k in i..i + n {
                egui::Frame::new().fill(Color32::from_white_alpha(15)).stroke(Stroke::new(1.0, crate::theme::BORDER)).corner_radius(5).inner_margin(egui::Margin::symmetric(7, 2)).show(ui, |ui| {
                    ui.set_max_width(ws[k] - 16.0);
                    ui.add(egui::Label::new(RichText::new(&items[k]).font(f.clone())).wrap());
                });
            }
        });
        ui.add_space(5.0);
        i += n;
    }
    ui.add_space(GAP - 5.0);
}

/// .wr-table: Kopf gedämpft, Zellen in Mono mit feiner Linie darunter; Spalten brechen um, wenn es eng wird
fn pin_table(ui: &mut egui::Ui, tx: &Texts, rows: &[Row]) {
    let heads: Vec<String> = ["wr.col.part", "wr.col.board", "wr.col.mcu", "wr.col.fn"].iter().map(|k| tx.t(k)).collect();
    let (hf, cf) = (theme::font(9.9, W::Semi), theme::mono(9.9));
    let own: Vec<[String; 4]> = rows.iter().map(|r| [&r.part, &r.board, &r.mcu, &r.func].map(|s| crate::emotext::stand_ins(ui.painter(), &cf, s.clone()))).collect();
    let cells: Vec<[&str; 4]> = own.iter().map(|r| [r[0].as_str(), r[1].as_str(), r[2].as_str(), r[3].as_str()]).collect();
    // Wunschbreite je Spalte, dann alle im gleichen Verhältnis kürzen
    let mut ws = [0.0f32; 4];
    for (c, w) in ws.iter_mut().enumerate() {
        let lead = if c == 0 { 16.0 } else { 0.0 };
        let widest = cells.iter().map(|r| crate::shell::text_w(ui, r[c], cf.clone())).fold(0.0, f32::max);
        *w = (widest + lead).max(crate::shell::text_w(ui, &heads[c], hf.clone())) + 13.0;
    }
    let avail = ui.available_width();
    let sum: f32 = ws.iter().sum();
    let k = avail / sum.max(1.0);
    ws.iter_mut().for_each(|w| *w *= k);
    let line = |ui: &egui::Ui, r: Rect, c: Color32| {
        ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, c));
    };
    let put = |ui: &mut egui::Ui, txt: [&str; 4], f: &egui::FontId, col: Color32, dot: Option<Color32>, edge: Color32| {
        let gs: Vec<_> = (0..4)
            .map(|c| {
                let lead = if c == 0 && dot.is_some() { 16.0 } else { 0.0 };
                ui.painter().layout(txt[c].to_string(), f.clone(), col, (ws[c] - 12.0 - lead).max(20.0))
            })
            .collect();
        let h = gs.iter().map(|g| g.size().y).fold(0.0, f32::max) + 8.0;
        let (r, _) = ui.allocate_exact_size(vec2(avail, h), Sense::hover());
        let mut x = r.min.x;
        for (c, g) in gs.into_iter().enumerate() {
            let mut gx = x + 6.0;
            if let (0, Some(d)) = (c, dot) {
                ui.painter().rect_filled(Rect::from_min_size(pos2(gx, r.min.y + 5.0), vec2(10.0, 10.0)), 2, d);
                gx += 16.0;
            }
            ui.painter().galley(pos2(gx, r.min.y + 4.0), g, col);
            x += ws[c];
        }
        line(ui, r, edge);
    };
    put(ui, [&heads[0], &heads[1], &heads[2], &heads[3]], &hf, MUTED, None, crate::theme::BORDER);
    for (r, c) in rows.iter().zip(&cells) {
        put(ui, *c, &cf, TEXT, Some(hex(&r.color)), Color32::from_white_alpha(13));
    }
    ui.add_space(GAP);
}

fn side_ui(ui: &mut egui::Ui, tx: &Texts, pg: &Page, w: &Wiring, nw: &mut Wiring) {
    use crate::pagelook::{bar_note, Note};
    let with_icon = |t: &str| format!("{} {t}", comp_icon(&pg.comp));
    match &pg.side {
        Side::Overview { legend, facts } => {
            h3(ui, &with_icon(&tx.t("wr.overview")));
            para(ui, &tx.t("wr.overviewText"), MUTED);
            // .wr-legend: Kästchen mit Rand in der Bauteil-Farbe, 0,78 rem
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 6.0);
                ui.spacing_mut().interact_size.y = 14.0;
                ui.set_row_height(14.0);
                for (c, l) in legend {
                    let g = ui.painter().layout_no_wrap(l.clone(), theme::font(10.14, W::Regular), TEXT);
                    let (r, _) = ui.allocate_exact_size(vec2(17.0 + g.size().x, g.size().y.max(14.0)), Sense::hover());
                    ui.painter().rect_stroke(Rect::from_min_size(pos2(r.min.x, r.center().y - 6.0), vec2(12.0, 12.0)), 3, Stroke::new(2.0, hex(c)), StrokeKind::Inside);
                    ui.painter().galley(pos2(r.min.x + 17.0, r.center().y - g.size().y / 2.0), g, TEXT);
                }
            });
            ui.add_space(GAP);
            for (l, v) in facts {
                crate::emotext::label_lh(ui, &format!("<b>{l}</b> {v}"), theme::font(10.4, W::Regular), TEXT, 1.45);
                ui.add_space(3.0);
            }
            ui.add_space(GAP - 3.0);
            bar_note(ui, Note::Danger, &format!("⚡ {}", tx.t("wr.safety")));
        }
        Side::Na { head, sen, note } => {
            h3(ui, &with_icon(head));
            if let Some(s) = sen {
                sen_ui(ui, tx, s, w, nw);
            }
            bar_note(ui, Note::Warn, note);
        }
        Side::Full { head, sen, notes, ms, steps, rows, pro, settings, buy, test } => {
            h3(ui, &with_icon(head));
            if let Some(s) = sen {
                sen_ui(ui, tx, s, w, nw);
            }
            for n in notes {
                bar_note(ui, Note::Warn, &format!("⚠ {n}"));
                ui.add_space(GAP);
            }
            if let Some(m) = ms {
                ms_ui(ui, tx, m, w, nw);
            }
            if w.level != "pro" {
                h4(ui, &tx.t("wr.steps"));
                list(ui, steps, true);
            } else {
                // Profi: Pin-Tabelle, Profi-Hinweise, Schritte zum Aufklappen (Einsteiger sehen nur die Schritte, wie die App)
                h4(ui, &tx.t("wr.pinTable"));
                pin_table(ui, tx, rows);
                if !pro.is_empty() {
                    h4(ui, &tx.t("wr.proNotes"));
                    list(ui, pro, false);
                }
                egui::CollapsingHeader::new(RichText::new(tx.t("wr.steps")).font(theme::font(10.4, W::Regular)).color(MUTED)).id_salt("wr-steps").show(ui, |ui| list(ui, steps, true));
                ui.add_space(GAP);
            }
            if !settings.is_empty() {
                h4(ui, &tx.t("wr.settings"));
                codes(ui, settings);
            }
            if !buy.is_empty() {
                h4(ui, &format!("🛒 {}", tx.t("wr.buy")));
                para(ui, &tx.t("wr.buy.intro"), MUTED);
                // .wr-buy li: Rand, Rundung 7, 0,8 rem; Beispiele in Akzentfarbe
                for b in buy {
                    egui::Frame::new().stroke(Stroke::new(1.0, crate::theme::BORDER)).corner_radius(7).inner_margin(egui::Margin::symmetric(9, 7)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        crate::emotext::label_lh(ui, &format!("{} × {}", b.n, b.name), theme::font(10.4, W::Bold), TEXT, 1.4);
                        ui.add_space(2.0);
                        crate::emotext::label_lh(ui, &b.text, theme::font(10.4, W::Regular), TEXT, 1.4);
                        for e in &b.eg {
                            ui.add_space(4.0);
                            crate::emotext::label_lh(ui, e, theme::font(9.9, W::Regular), ACCENT, 1.4);
                        }
                    });
                    ui.add_space(GAP);
                }
            }
            if let Some(t) = test {
                bar_note(ui, Note::Ok, &format!("✅ {t}"));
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
        crate::theme::apply(&ctx);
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
    fn sub_tabs_go_into_the_header_when_they_fit() {
        let ws = [90.0, 80.0, 70.0, 60.0];
        // 21 davor + 300 Schrift + 3 × 3 Abstand = 330; je Reiter 2 × 9 bzw. 2 × 5 innen
        assert_eq!(nav_pad(402.0, &ws), Some(9.0));
        assert_eq!(nav_pad(401.0, &ws), Some(5.0));
        assert_eq!(nav_pad(370.0, &ws), Some(5.0));
        assert_eq!(nav_pad(369.0, &ws), None);
        assert_eq!(nav_pad(-50.0, &ws), None);
    }

    #[test]
    fn drawing_and_text_share_the_width() {
        let (d, s) = split_body(1360.0, 1700.0);
        assert!((d + 14.0 + s.unwrap() - 1360.0).abs() < 1e-3 && (s.unwrap() - 1346.0 * 0.38).abs() < 1e-3);
        // rechts nie unter 280, schmales Fenster: untereinander
        assert_eq!(split_body(700.0, 1001.0), (406.0, Some(280.0)));
        assert_eq!(split_body(930.0, 1000.0), (930.0, None));
    }

    #[test]
    fn codes_wrap_like_flex() {
        assert_eq!(flow(&[40.0, 40.0, 40.0], 90.0, 5.0), vec![2, 1]);
        assert_eq!(flow(&[100.0, 10.0], 90.0, 5.0), vec![1, 1]);
        assert!(flow(&[], 90.0, 5.0).is_empty());
    }

    #[test]
    fn every_part_has_the_icon_of_the_app() {
        for c in std::iter::once("overview").chain(boards::COMPS) {
            assert!(crate::emotext::icon_of(comp_icon(c)).is_some(), "{c}");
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
