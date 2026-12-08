//! SEITE „BOARD FLASHEN“ – ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/flashPage.ts`:
//! Board wählen (und erraten), Datei prüfen (Sperren und Hinweise), Versions- und Board-Vergleich, Anschluss-Liste,
//! Sicherung der $$-Werte vor dem Flashen, „auf eigene Gefahr“, Flashen mit Fortschritt, Abbrechen, Fehlerhilfe und
//! Einstellungen zurückspielen. Gezeichnet wird mit `flashw.rs` (dieselbe Seite wie bisher).
//!
//! Sicherheit (wie bisher):
//!   - Gesperrte Kombinationen (falscher Chip, falsche Dateiart, zu groß, anderes Modell) werden nie geflasht:
//!     vor dem Flashen wird noch einmal geprüft, dazu „auf eigene Gefahr“ und eine Rückfrage mit Datei, Chip und Port.
//!   - Während des Flashens (busy) geht kein zweiter Start; geflasht wird genau die geprüfte Datei für das geprüfte Board.
//!   - Alles, was mit Tauri spricht (flash_*, Ports, Senden an die Maschine, Dateidialog, Datei lesen), bleibt im
//!     TypeScript und wird nur über `host` gerufen. Die Byte-Prüfung von .bin/.hex macht flinsp.rs.
use js_sys::{Array, Function, Object, Promise, Reflect};
use serde_json::{json, Value};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, spawn_local, JsFuture};

fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into()).unwrap().unchecked_into()
}
fn get(o: &JsValue, k: &str) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    let target = if o.is_object() || o.is_function() {
        o.clone()
    } else {
        global_fn("Object").call1(&JsValue::NULL, o).unwrap_or(JsValue::UNDEFINED)
    };
    Reflect::get(&target, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
fn set(o: &JsValue, k: &str, v: &JsValue) {
    let _ = Reflect::set(o, &k.into(), v);
}
/// String(v) wie im TypeScript
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        global_fn("String")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
fn num(v: &JsValue) -> f64 {
    v.as_f64().unwrap_or_else(|| {
        global_fn("Number")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|n| n.as_f64())
            .unwrap_or(f64::NAN)
    })
}
fn obj(pairs: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in pairs {
        set(&o, k, v);
    }
    o.into()
}
fn mtry(o: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let Ok(f) = get(o, name).dyn_into::<Function>() else {
        return Ok(JsValue::UNDEFINED);
    };
    let a = Array::new();
    for x in args {
        a.push(x);
    }
    Reflect::apply(&f, o, &a)
}
fn mcall(o: &JsValue, name: &str, args: &[JsValue]) -> JsValue {
    mtry(o, name, args).unwrap_or(JsValue::UNDEFINED)
}
async fn wait(p: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(Promise::resolve(&p)).await
}
async fn sleep(ms: f64) {
    let p = Promise::new(&mut |res, _| {
        let _ = mcall(&js_sys::global(), "setTimeout", &[res.into(), ms.into()]);
    });
    let _ = JsFuture::from(p).await;
}
/// Zahl als Text wie String(n) im TypeScript
fn nstr(n: f64) -> String {
    jstr(&JsValue::from_f64(n))
}
/// "0x" + n.toString(16).toUpperCase()
fn hex(n: f64) -> String {
    let s = js_sys::Number::from(n).to_string_with_radix(16).map(String::from).unwrap_or_default();
    format!("0x{}", s.to_uppercase())
}
/// (n / 1048576).toFixed(n >= 1048576 ? 1 : 2) + " MB"
fn mb(n: f64) -> String {
    let d = if n >= 1048576.0 { 1 } else { 2 };
    let s = js_sys::Number::from(n / 1048576.0)
        .to_fixed(d)
        .map(String::from)
        .unwrap_or_default();
    format!("{s} MB")
}
/// s.trim() wie im TypeScript (gleiche Leerzeichen-Liste)
fn js_trim(s: &str) -> String {
    String::from(js_sys::JsString::from(s).trim())
}
/// /needle/i.test(hay) – ohne u-Schalter vergleicht JS nur ASCII-Buchstaben ohne Groß/klein
fn has_ci(hay: &str, needle: &str) -> bool {
    hay.to_ascii_lowercase().contains(&needle.to_ascii_lowercase())
}
fn parse_int(s: &str, radix: u32) -> f64 {
    num(&global_fn("parseInt")
        .call2(&JsValue::NULL, &s.into(), &radix.into())
        .unwrap_or(JsValue::UNDEFINED))
}
fn confirm(msg: &str) -> bool {
    mcall(&js_sys::global(), "confirm", &[msg.into()]).is_truthy()
}
/// new Date(v).toLocaleString() / .toLocaleDateString()
fn date_str(v: &JsValue, how: &str) -> String {
    let d: JsValue = js_sys::Date::new(v).into();
    jstr(&mcall(&d, how, &[]))
}
fn local_get(key: &str) -> Option<String> {
    let ls = Reflect::get(&js_sys::global(), &"localStorage".into()).ok()?;
    mtry(&ls, "getItem", &[key.into()]).ok()?.as_string()
}
fn local_set(key: &str, v: &str) -> bool {
    let Ok(ls) = Reflect::get(&js_sys::global(), &"localStorage".into()) else {
        return false;
    };
    mtry(&ls, "setItem", &[key.into(), v.into()]).is_ok()
}
fn doc() -> JsValue {
    get(&js_sys::global(), "document")
}
/// document.getElementById(id) – undefined, wenn es fehlt
fn el(id: &str) -> JsValue {
    let e = mcall(&doc(), "getElementById", &[id.into()]);
    if e.is_null() {
        JsValue::UNDEFINED
    } else {
        e
    }
}
/// el.value ("" ohne Element)
fn val(e: &JsValue) -> String {
    get(e, "value").as_string().unwrap_or_default()
}
fn on(e: &JsValue, ev: &str, f: impl FnMut(JsValue) + 'static) {
    if e.is_undefined() {
        return;
    }
    let c = Closure::<dyn FnMut(JsValue)>::new(f).into_js_value();
    let _ = mtry(e, "addEventListener", &[ev.into(), c]);
}
fn keys_len(o: &JsValue) -> f64 {
    mtry(&global_fn("Object").into(), "keys", &[o.clone()])
        .map(|k| Array::from(&k).length() as f64)
        .unwrap_or(0.0)
}

// ---------------------------------------------------------------------------------------------------------------------
// Boards und Adressen (wie BOARDS / LINKS im TypeScript)

const MB: f64 = 1048576.0;

#[derive(Clone, Copy)]
struct Board {
    id: &'static str,
    name_key: Option<&'static str>,
    name: Option<&'static str>,
    /// "esp" | "avr" | "manual" (manual = kann CNC Craft nicht flashen – nur Anleitung)
    kind: &'static str,
    chip_id: Option<f64>,
    chip: &'static str,
    flash: Option<f64>,
    max_hex: Option<f64>,
    /// MKS DLC32: true = MAX, false = normales DLC32
    max: Option<bool>,
    links: &'static [&'static str],
    fw_expect: Option<&'static str>,
    hal_guide: Option<&'static str>,
    orig_guide: Option<&'static str>,
    orig_title: Option<&'static str>,
    orig_open: Option<&'static str>,
    manual_guide: Option<&'static str>,
    manual_title: Option<&'static str>,
}
const NB: Board = Board {
    id: "",
    name_key: None,
    name: None,
    kind: "esp",
    chip_id: None,
    chip: "",
    flash: None,
    max_hex: None,
    max: None,
    links: &[],
    fw_expect: None,
    hal_guide: None,
    orig_guide: None,
    orig_title: None,
    orig_open: None,
    manual_guide: None,
    manual_title: None,
};

static BOARDS: [Board; 18] = [
    Board {
        id: "mks-dlc32-max",
        name: Some("MKS DLC32 MAX (V1.0 / V1.2)"),
        chip_id: Some(9.0),
        chip: "ESP32-S3",
        flash: Some(8.0 * MB),
        max: Some(true),
        links: &["fl.link.mksMax", "fl.link.grblhal"],
        fw_expect: Some("MKS DLC32 MAX"),
        hal_guide: Some("max"),
        orig_guide: Some("max"),
        ..NB
    },
    Board {
        id: "mks-dlc32",
        name: Some("MKS DLC32 (V2.0 / V2.1)"),
        chip_id: Some(0.0),
        chip: "ESP32",
        max: Some(false),
        links: &["fl.link.mks", "fl.link.fluidnc", "fl.link.grblhal"],
        fw_expect: Some("MKS DLC32 2."),
        orig_guide: Some("dlc32"),
        ..NB
    },
    // FluidNC-Boards: eigene Anleitungen (fl.orig.<guide>.howto/.after)
    Board {
        id: "pibot-v588-ultra",
        name: Some("PiBot Controller V5.88 Ultra"),
        chip_id: Some(9.0),
        chip: "ESP32-S3",
        flash: Some(8.0 * MB),
        links: &["fl.link.pibot588", "fl.link.fluidnc", "fl.link.grblhal"],
        orig_guide: Some("pb588"),
        orig_title: Some("fl.orig.pb588.title"),
        orig_open: Some("fl.orig.pibot.open"),
        ..NB
    },
    Board {
        id: "pibot-v496-pro",
        name: Some("PiBot FluidNC V4.96 Pro"),
        chip_id: Some(0.0),
        chip: "ESP32",
        links: &["fl.link.pibot", "fl.link.fluidnc", "fl.link.grblhal"],
        orig_guide: Some("pb496"),
        orig_title: Some("fl.orig.pb496.title"),
        orig_open: Some("fl.orig.pibot.open"),
        ..NB
    },
    Board {
        id: "6pack",
        name: Some("6 Pack CNC Controller (DevKit / Integrated ESP32)"),
        chip_id: Some(0.0),
        chip: "ESP32",
        links: &["fl.link.6pack", "fl.link.fluidnc"],
        orig_guide: Some("6pack"),
        orig_title: Some("fl.orig.6pack.title"),
        orig_open: Some("fl.orig.6pack.open"),
        ..NB
    },
    Board {
        id: "jackpot",
        name: Some("Jackpot CNC Controller (V1 Engineering)"),
        chip_id: Some(0.0),
        chip: "ESP32",
        links: &["fl.link.jackpot", "fl.link.fluidnc"],
        orig_guide: Some("jackpot"),
        orig_title: Some("fl.orig.jackpot.title"),
        orig_open: Some("fl.orig.jackpot.open"),
        ..NB
    },
    Board {
        id: "jackpot3",
        name: Some("Jackpot3 CNC Controller (V1 Engineering)"),
        chip_id: Some(0.0),
        chip: "ESP32",
        links: &["fl.link.jackpot3", "fl.link.fluidnc"],
        orig_guide: Some("jp3"),
        orig_title: Some("fl.orig.jp3.title"),
        orig_open: Some("fl.orig.jp3.open"),
        ..NB
    },
    Board {
        id: "openbuilds-bbx32",
        name: Some("OpenBuilds BlackBox X32"),
        chip_id: Some(0.0),
        chip: "ESP32",
        links: &["fl.link.bbx32", "fl.link.grblhal"],
        orig_guide: Some("bbx32"),
        orig_title: Some("fl.orig.bbx32.title"),
        orig_open: Some("fl.orig.bbx32.open"),
        ..NB
    },
    Board {
        id: "btt-rodent",
        name: Some("BIGTREETECH Rodent (V1.0 / V1.1)"),
        chip_id: Some(0.0),
        chip: "ESP32",
        flash: Some(4.0 * MB),
        links: &["fl.link.rodent", "fl.link.fluidnc"],
        orig_guide: Some("rodent"),
        orig_title: Some("fl.orig.rodent.title"),
        orig_open: Some("fl.orig.rodent.open"),
        ..NB
    },
    Board {
        id: "mega-ramps",
        name: Some("Arduino Mega 2560 + RAMPS 1.4"),
        kind: "manual",
        chip: "ATmega2560",
        links: &["fl.link.grblMega5x"],
        manual_guide: Some("fl.manual.mega"),
        ..NB
    },
    Board {
        id: "btt-skr-pro",
        name: Some("BTT SKR Pro V1.1 / V1.2"),
        kind: "manual",
        chip: "STM32F407",
        links: &["fl.link.grblhal"],
        manual_guide: Some("fl.manual.skr"),
        ..NB
    },
    Board {
        id: "sienci-slb",
        name: Some("Sienci SuperLongBoard"),
        kind: "manual",
        chip: "STM32F412",
        links: &["fl.link.slb"],
        manual_guide: Some("fl.manual.slb"),
        ..NB
    },
    Board {
        id: "openbuilds-bb4x",
        name: Some("OpenBuilds BlackBox 4X (GRBL)"),
        kind: "avr",
        chip: "ATmega328P",
        max_hex: Some(32256.0),
        links: &["fl.link.bb4x", "fl.link.grbl"],
        orig_guide: Some("bb4x"),
        orig_title: Some("fl.orig.bb4x.title"),
        orig_open: Some("fl.orig.bb4x.open"),
        ..NB
    },
    Board {
        id: "esp32",
        name_key: Some("fl.board.esp32"),
        chip_id: Some(0.0),
        chip: "ESP32",
        links: &["fl.link.fluidnc", "fl.link.grblhal"],
        ..NB
    },
    Board {
        id: "esp32s3",
        name_key: Some("fl.board.esp32s3"),
        chip_id: Some(9.0),
        chip: "ESP32-S3",
        links: &["fl.link.grblhal"],
        ..NB
    },
    Board {
        id: "arduino-uno",
        name_key: Some("fl.board.uno"),
        kind: "avr",
        chip: "ATmega328P",
        max_hex: Some(32256.0),
        links: &["fl.link.grbl"],
        ..NB
    },
    Board {
        id: "arduino-nano",
        name_key: Some("fl.board.nano"),
        kind: "avr",
        chip: "ATmega328P",
        max_hex: Some(30720.0),
        links: &["fl.link.grbl"],
        ..NB
    },
    // UNO R4: kein GRBL und kein grblHAL-Treiber – nur ein Hinweis, keine Links
    Board {
        id: "arduino-uno-r4",
        name: Some("Arduino UNO R4 (Minima / WiFi)"),
        kind: "manual",
        chip: "Renesas RA4M1",
        links: &[],
        manual_guide: Some("fl.manual.unoR4"),
        manual_title: Some("fl.manual.unoR4.title"),
        ..NB
    },
];

const BACKUP_KEY: &str = "cnc_craft_settings_backup";
const BOARD_KEY: &str = "cnc_craft_flash_board";
/// Reihenfolge wie im TypeScript (Object.keys)
const LINKS: &[(&str, &str)] = &[
    (
        "fl.link.mksMax",
        "https://github.com/makerbase-mks/MKS-DLC32/tree/main/MKS--DLC32-MAX-main/firmware",
    ),
    ("fl.link.mks", "https://github.com/makerbase-mks/MKS-DLC32/tree/main/MKS-DLC32-main"),
    ("fl.link.grbl", "https://github.com/gnea/grbl/releases"),
    ("fl.link.fluidnc", "https://github.com/bdring/FluidNC/releases"),
    ("fl.link.grblhal", "https://webbuilder.grblhal.org/"),
    (
        "fl.link.pibot",
        "https://wiki.pibot.com/doku.php?id=pibot_cnc_laser_series:v496_pro:docs:start",
    ),
    (
        "fl.link.pibot588",
        "https://wiki.pibot.com/doku.php?id=pibot_cnc_laser_series:v588_ultra:docs:start",
    ),
    ("fl.link.6pack", "https://github.com/bdring/6-Pack_CNC_Controller/wiki"),
    ("fl.link.jackpot", "https://docs.v1e.com/electronics/jackpot/"),
    ("fl.link.jackpot3", "https://docs.v1e.com/electronics/jackpot3/"),
    ("fl.link.rodent", "https://github.com/bigtreetech/Rodent"),
    ("fl.link.bbx32", "https://github.com/OpenBuilds/OpenBuilds-CONTROL/releases"),
    ("fl.link.bb4x", "https://github.com/OpenBuilds/OpenBuilds-CONTROL"),
    ("fl.link.slb", "https://resources.sienci.com/view/slb-firmware-flashing/"),
    ("fl.link.grblMega5x", "https://github.com/fra589/grbl-Mega-5X"),
    // Weboberfläche für grblHAL (ESP3D-WebUI v3) – muss nach jedem Flashen neu aufs Board
    (
        "fl.link.webuiFile",
        "https://github.com/luc-github/ESP3D-WEBUI/tree/3.0/dist/CNC/GRBLHal",
    ),
];
fn link(k: &str) -> &'static str {
    LINKS.iter().find(|(n, _)| *n == k).map(|(_, u)| *u).unwrap_or("")
}

fn esp_chip(id: f64) -> Option<&'static str> {
    Some(match id {
        x if x == 0.0 => "ESP32",
        x if x == 2.0 => "ESP32-S2",
        x if x == 9.0 => "ESP32-S3",
        x if x == 5.0 => "ESP32-C3",
        x if x == 12.0 => "ESP32-C2",
        x if x == 13.0 => "ESP32-C6",
        x if x == 16.0 => "ESP32-H2",
        _ => return None,
    })
}

/// Texte der Seite für flashw.rs (T()/tip() und Feldnamen)
const FLASH_TX: [&str; 34] = [
    "fl.title",
    "fl.desc",
    "fl.step.board",
    "fl.step.file",
    "fl.pick",
    "fl.bundled",
    "fl.bundledTip",
    "fl.step.port",
    "fl.step.backup",
    "fl.restore",
    "fl.restoreTip",
    "fl.step.flash",
    "fl.go",
    "dlg.cancel",
    "fl.board.choose",
    "fl.info.chip",
    "fl.info.type",
    "fl.info.size",
    "fl.info.flash",
    "fl.info.parts",
    "fl.info.offset",
    "fl.offsetTip",
    "fl.info.version",
    "fl.where",
    "m.noPorts",
    "m.scanTip",
    "fl.baudTip",
    "fl.usbJtag",
    "fl.willDisconnect",
    "fl.backupBefore",
    "fl.risk",
    "fl.riskHw",
    "fl.helpTitle",
    "fl.help",
];

/// $-Werte, die bei allen GRBL-Abkömmlingen dasselbe bedeuten (Achsen-Werte und Grundeinstellungen)
const COMMON_KEYS: [u32; 31] = [
    0, 1, 2, 3, 11, 12, 13, 20, 23, 24, 25, 26, 27, 30, 31, 100, 101, 102, 103, 110, 111, 112, 113, 120, 121, 122, 123, 130, 131, 132, 133,
];
fn common_key(k: &str) -> bool {
    COMMON_KEYS.iter().any(|n| format!("${n}") == k)
}
/// Firmware-Familie: grblHAL / FluidNC / GRBL (inkl. Grbl_ESP32, MKS)
fn fw_family(fw: &str) -> &'static str {
    if has_ci(fw, "grblhal") {
        "hal"
    } else if has_ci(fw, "fluidnc") {
        "fluid"
    } else {
        "grbl"
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Zustand

#[derive(Clone)]
struct FileInfo {
    path: String,
    name: String,
    /// "esp" | "avr" | "elf" | "zip"
    kind: String,
    size: f64,
    chip: String,
    /// ESP-Chipkennung aus dem Datei-Kopf (None = unbekannt; NaN = fehlte in der Antwort)
    chip_id: Option<f64>,
    merged: bool,
    offset: f64,
    flash_size: f64,
    version: String,
    warnings: Vec<String>,
    /// nur ZIP: (Name, Adresse)
    parts: Vec<(String, f64)>,
    /// ZIP: Board-Name steht NICHT in der Firmware (board_ok === false)
    board_false: bool,
}

struct State {
    host: JsValue,
    /// Zähler je Start: Ereignisse eines älteren Starts tun nichts mehr
    gen: u32,
    /// aus = nur für den Zwillings-Test (dann zeichnet die alte Fassung)
    on: bool,
    board: Option<usize>,
    file: Option<FileInfo>,
    risk_ok: bool,
    ports: Vec<JsValue>,
    busy: bool,
    stage: String,
    pct: f64,
    /// (ok, Kopf, danach)
    result: Option<(bool, String, String)>,
}
thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
}
fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    ST.with(|s| s.borrow_mut().as_mut().map(f))
}
fn host() -> Host {
    Host(with(|s| s.host.clone()).unwrap_or(JsValue::UNDEFINED))
}
fn live(gen: u32) -> bool {
    with(|s| s.on && s.gen == gen).unwrap_or(false)
}
fn board() -> Option<&'static Board> {
    with(|s| s.board).flatten().map(|i| &BOARDS[i])
}
fn file() -> Option<FileInfo> {
    with(|s| s.file.clone()).flatten()
}
fn busy() -> bool {
    with(|s| s.busy).unwrap_or(false)
}
fn ports() -> Vec<JsValue> {
    with(|s| s.ports.clone()).unwrap_or_default()
}
fn set_ports(p: &JsValue) {
    let list: Vec<JsValue> = if Array::is_array(p) {
        Array::from(p).iter().collect()
    } else {
        Vec::new()
    };
    with(|s| s.ports = list);
}
fn find_board(id: &str) -> Option<usize> {
    BOARDS.iter().position(|b| b.id == id)
}

#[derive(Clone)]
struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
        mtry(&self.0, name, args)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]).unwrap_or(JsValue::UNDEFINED))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), obj(v)]).unwrap_or(JsValue::UNDEFINED))
    }
    fn log(&self, s: &str) {
        let _ = self.call("log", &[s.into()]);
    }
    fn m(&self) -> JsValue {
        get(&self.0, "machine")
    }
    fn connected(&self) -> bool {
        get(&self.m(), "connected").is_truthy()
    }
    async fn list_ports(&self) -> Result<JsValue, JsValue> {
        wait(self.call("listPorts", &[])?).await
    }
    async fn send(&self, line: &str, ms: f64) -> Result<JsValue, JsValue> {
        wait(self.call("sendAndWait", &[line.into(), ms.into(), true.into()])?).await
    }
    fn board_name(&self, b: &Board) -> String {
        match b.name_key {
            Some(k) => self.t(k),
            None => b.name.filter(|n| !n.is_empty()).unwrap_or(b.id).to_string(),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Datei prüfen

/// Antwort von flash_inspect_bin / flash_inspect_hex (flinsp.rs) übernehmen
fn file_from_js(o: &JsValue) -> FileInfo {
    let cid = get(o, "chipId");
    FileInfo {
        path: jstr(&get(o, "path")),
        name: jstr(&get(o, "name")),
        kind: jstr(&get(o, "kind")),
        size: num(&get(o, "size")),
        chip: jstr(&get(o, "chip")),
        chip_id: if cid.is_null() { None } else { Some(num(&cid)) },
        merged: get(o, "merged").is_truthy(),
        offset: num(&get(o, "offset")),
        flash_size: num(&get(o, "flashSize")),
        version: jstr(&get(o, "version")),
        warnings: Array::from(&get(o, "warnings")).iter().map(|w| jstr(&w)).collect(),
        parts: Vec::new(),
        board_false: false,
    }
}
fn opt_str(v: &JsValue) -> String {
    if v.is_undefined() || v.is_null() {
        String::new()
    } else {
        jstr(v)
    }
}

/// .elf prüfen (der Rust-Teil der App wandelt sie probeweise um)
async fn inspect_elf(h: &Host, path: &str, name: &str) -> Result<FileInfo, JsValue> {
    let info = wait(h.call("elfInspect", &[path.into()])?).await?;
    let mut version = [get(&info, "project"), get(&info, "version")]
        .iter()
        .filter(|v| v.is_truthy())
        .map(jstr)
        .collect::<Vec<_>>()
        .join(" ");
    let idf = get(&info, "idf");
    if idf.is_truthy() {
        version.push_str(&format!(" (ESP-IDF {})", jstr(&idf)));
    }
    let cid = get(&info, "chip_id");
    Ok(FileInfo {
        path: path.into(),
        name: name.into(),
        kind: "elf".into(),
        size: num(&get(&info, "size")),
        chip: opt_str(&get(&info, "chip")),
        // fehlt die Kennung, ist sie im TypeScript undefined (≠ null) – dann gilt sie als falscher Chip
        chip_id: if cid.is_null() {
            None
        } else if cid.is_undefined() {
            Some(f64::NAN)
        } else {
            Some(num(&cid))
        },
        merged: false,
        offset: 65536.0,
        flash_size: board().and_then(|b| b.flash).filter(|f| *f != 0.0).unwrap_or(4.0 * MB),
        version: js_trim(&version),
        warnings: vec![h.t("fl.warn.elf")],
        parts: Vec::new(),
        board_false: false,
    })
}

/// grblHAL-ZIP prüfen (der Rust-Teil der App liest sie: Teile, Adressen, Chip, Flash-Größe, Board-Name)
async fn inspect_zip(h: &Host, path: &str, name: &str) -> Result<FileInfo, JsValue> {
    let expect: JsValue = board().and_then(|b| b.fw_expect).map(JsValue::from).unwrap_or(JsValue::NULL);
    let z = wait(h.call("zipInspect", &[path.into(), expect])?).await?;
    let pv = get(&z, "parts");
    let list: Vec<JsValue> = if pv.is_truthy() {
        Array::from(&pv).iter().collect()
    } else {
        Vec::new()
    };
    let size = list.iter().fold(0.0, |a, p| a + num(&get(p, "size")));
    let cid = get(&z, "chip_id");
    let ver = get(&z, "version");
    Ok(FileInfo {
        path: path.into(),
        name: name.into(),
        kind: "zip".into(),
        size,
        chip: opt_str(&get(&z, "chip")),
        chip_id: if cid.is_null() || cid.is_undefined() {
            None
        } else {
            Some(num(&cid))
        },
        merged: true,
        offset: 0.0,
        flash_size: num(&get(&z, "needs_flash")),
        version: if ver.is_truthy() { jstr(&ver) } else { String::new() },
        warnings: Vec::new(),
        parts: list.iter().map(|p| (jstr(&get(p, "name")), num(&get(p, "offset")))).collect(),
        board_false: get(&z, "board_ok").as_bool() == Some(false),
    })
}

/// Passt die Datei zum gewählten Board? (Sperren, Hinweise) – Sperren lassen nie flashen
fn check_file(h: &Host, b: Option<&Board>, f: Option<&FileInfo>) -> (Vec<String>, Vec<String>) {
    let mut blocks = Vec::new();
    let mut warns = Vec::new();
    let Some(b) = b else {
        blocks.push(h.t("fl.chk.noBoard"));
        return (blocks, warns);
    };
    let bn = || JsValue::from(h.board_name(b));
    if b.kind == "manual" {
        blocks.push(h.tv("fl.chk.manual", &[("board", bn())]));
        return (blocks, warns);
    }
    let Some(f) = f else {
        return (blocks, warns);
    };
    if b.kind == "avr" && f.kind != "avr" {
        blocks.push(h.tv("fl.chk.needHex", &[("board", bn())]));
    }
    if b.kind == "esp" && f.kind == "avr" {
        blocks.push(h.tv("fl.chk.needBin", &[("board", bn())]));
    }
    if b.kind == "avr" && f.kind == "zip" {
        blocks.push(h.tv("fl.chk.needHex", &[("board", bn())]));
    }
    let flash = b.flash.filter(|x| *x != 0.0);
    if b.kind == "esp" && f.kind != "avr" {
        match f.chip_id {
            None => warns.push(h.tv("fl.chk.chipUnknown", &[("chip", b.chip.into())])),
            Some(id) => {
                if Some(id) != b.chip_id {
                    let file = esp_chip(id).map(String::from).unwrap_or_else(|| f.chip.clone());
                    blocks.push(h.tv(
                        "fl.chk.wrongChip",
                        &[("file", file.into()), ("board", bn()), ("chip", b.chip.into())],
                    ));
                }
            }
        }
        if let Some(fl) = flash {
            if f.size + f.offset > fl {
                blocks.push(h.tv("fl.chk.tooBig", &[("s", mb(fl).into())]));
            }
        }
        if f.kind == "zip" {
            if let Some(fl) = flash {
                if f.flash_size > fl {
                    blocks.push(h.tv("fl.chk.zipFlash", &[("need", mb(f.flash_size).into()), ("have", mb(fl).into())]));
                }
            }
            // grblHAL-Firmware für ein anderes Board? (der Board-Name steht in der Firmware)
            if f.board_false {
                let t = h.tv("fl.chk.zipBoard", &[("board", bn())]);
                if has_ci(&f.version, "grblhal") {
                    blocks.push(t);
                } else {
                    warns.push(t);
                }
            }
        }
        // MKS: Datei für das andere Modell (MAX ↔ normal)?
        let both = format!("{} {}", f.name, f.version);
        if let Some(max) = b.max {
            if has_ci(&both, "DLC32") && has_ci(&both, "MAX") != max {
                blocks.push(h.tv("fl.chk.otherModel", &[("board", bn())]));
            }
        }
    }
    if b.kind == "avr" && f.kind == "avr" {
        if f.size == 0.0 || f.size.is_nan() {
            blocks.push(h.t("fl.warn.noHex"));
        } else if let Some(mx) = b.max_hex.filter(|x| *x != 0.0) {
            if f.size > mx {
                blocks.push(h.tv("fl.warn.hexTooBig", &[("n", f.size.into())]));
            }
        }
    }
    (blocks, warns)
}

// ---------------------------------------------------------------------------------------------------------------------
// Versionen und Board-Vergleich

/// erste Stelle wie /\d+(\.\d+)+/ (min = Anzahl „.Zahl“-Gruppen mindestens, max = höchstens)
fn digits_at(b: &[u8], i: usize, min: usize, max: usize) -> Option<usize> {
    let run = |mut j: usize| {
        let s = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        (j > s).then_some(j)
    };
    let mut j = run(i)?;
    let mut groups = 0;
    while groups < max && j + 1 < b.len() && b[j] == b'.' && b[j + 1].is_ascii_digit() {
        j = run(j + 1)?;
        groups += 1;
    }
    (groups >= min).then_some(j)
}
fn find_ver(s: &str, min: usize, max: usize) -> Option<&str> {
    let b = s.as_bytes();
    (0..b.len())
        .filter(|&i| b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_digit()))
        .find_map(|i| digits_at(b, i, min, max).map(|e| &s[i..e]))
}
/// "1.0.10" vs "1.0.4" -> 1 / 0 / -1 (None = nicht vergleichbar)
fn cmp_version(a: &str, b: &str) -> Option<i32> {
    let parts =
        |s: &str| find_ver(s, 1, usize::MAX).map(|m| m.split('.').map(|x| x.parse::<f64>().unwrap_or(f64::NAN)).collect::<Vec<f64>>());
    let (pa, pb) = (parts(a)?, parts(b)?);
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (pa.get(i).copied().unwrap_or(0.0), pb.get(i).copied().unwrap_or(0.0));
        if x != y {
            return Some(if x > y { 1 } else { -1 });
        }
    }
    Some(0)
}

/// Was ist gerade auf dem Board – und passt die Datei dazu? (Namen vom Board sind fremder Text: nur als Text gezeichnet)
fn board_compare(h: &Host, f: Option<&FileInfo>) -> Value {
    let m = h.m();
    let info = get(&m, "info");
    let (name, version, date, seen) = if h.connected() && get(&info, "version").is_truthy() {
        (get(&info, "name"), get(&info, "version"), get(&info, "date"), JsValue::from(""))
    } else {
        let bi = h.call("lastBoardInfo", &[]).unwrap_or(JsValue::NULL);
        if !bi.is_truthy() {
            return Value::Null;
        }
        (get(&bi, "name"), get(&bi, "version"), get(&bi, "date"), get(&bi, "seen"))
    };
    if !version.is_truthy() {
        return Value::Null;
    }
    let when = if seen.is_truthy() {
        format!(
            " · {}",
            h.tv("fl.board.seen", &[("d", date_str(&seen, "toLocaleDateString").into())])
        )
    } else {
        String::new()
    };
    let mut items = Vec::new();
    if let Some(f) = f {
        let file_name = format!("{} {}", f.version, f.name);
        let c = cmp_version(find_ver(&file_name, 2, 2).unwrap_or(""), &jstr(&version));
        match c {
            Some(1) => items.push(json!({"cls": "fl-cmp fl-newer", "text": format!("⬆ {}", h.t("fl.board.newer"))})),
            Some(0) => items.push(json!({"cls": "fl-cmp", "text": format!("＝ {}", h.t("fl.board.same"))})),
            Some(-1) => items.push(json!({"cls": "fl-cmp fl-older", "text": format!("⬇ {}", h.t("fl.board.older"))})),
            _ => {}
        }
        // MAX-Datei für normales DLC32 oder umgekehrt?
        let bn = jstr(&name);
        if has_ci(&bn, "DLC32") && has_ci(&file_name, "DLC32") && has_ci(&bn, "MAX") != has_ci(&file_name, "MAX") {
            items.push(json!({"cls": "sp-warn", "text": format!("⚠ {}", h.tv("fl.board.otherModel", &[("board", name.clone())]))}));
        }
    }
    let nm = [&name, &version]
        .iter()
        .filter(|v| v.is_truthy())
        .map(|v| jstr(v))
        .collect::<Vec<_>>()
        .join(" · ");
    let rest = if date.is_truthy() {
        format!(" ({})", jstr(&h.call("fmtBuildDate", &[date]).unwrap_or(JsValue::UNDEFINED)))
    } else {
        String::new()
    } + &when;
    json!({"now": h.t("fl.board.now"), "name": nm, "rest": rest, "items": items})
}

fn port_label(p: &JsValue) -> String {
    let (chip, product) = (get(p, "chip"), get(p, "product"));
    let mut s = jstr(&get(p, "name"));
    if chip.is_truthy() {
        s.push_str(&format!(" – {}", jstr(&chip)));
    }
    if product.is_truthy() {
        s.push_str(&format!(" · {}", jstr(&product)));
    }
    s
}
fn port_is(p: &JsValue, name: &str) -> bool {
    get(p, "name").as_string().as_deref() == Some(name)
}

/// Board automatisch vorwählen: gemerkte Wahl, sonst das verbundene / zuletzt gesehene Board
fn guess_board(h: &Host) -> Option<usize> {
    if let Some(i) = local_get(BOARD_KEY).and_then(|id| find_board(&id)) {
        return Some(i);
    }
    let n = if h.connected() {
        get(&get(&h.m(), "info"), "name")
    } else {
        get(&h.call("lastBoardInfo", &[]).unwrap_or(JsValue::NULL), "name")
    };
    let name = if n.is_truthy() { jstr(&n) } else { String::new() };
    if has_ci(&name, "DLC32") {
        return find_board(if has_ci(&name, "MAX") { "mks-dlc32-max" } else { "mks-dlc32" });
    }
    None
}

fn set_board(b: Option<usize>) {
    let flash = b.and_then(|i| BOARDS[i].flash).filter(|f| *f != 0.0);
    with(|s| {
        s.board = b;
        s.risk_ok = false;
        if let (Some(f), Some(fl)) = (s.file.as_mut(), flash) {
            if f.kind == "elf" {
                f.flash_size = fl;
            }
        }
    });
    if let Some(i) = b {
        local_set(BOARD_KEY, BOARDS[i].id);
    }
}

fn load_backup() -> JsValue {
    match local_get(BACKUP_KEY) {
        Some(r) if !r.is_empty() => js_sys::JSON::parse(&r).unwrap_or(JsValue::NULL),
        _ => JsValue::NULL,
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Darstellung

fn render() {
    let root = el("flash-page");
    if root.is_undefined() {
        return;
    }
    let h = host();
    let Some((bi, f, risk_ok, ports, busy, stage, pct, result)) = with(|s| {
        (
            s.board,
            s.file.clone(),
            s.risk_ok,
            s.ports.clone(),
            s.busy,
            s.stage.clone(),
            s.pct,
            s.result.clone(),
        )
    }) else {
        return;
    };
    let b = bi.map(|i| &BOARDS[i]);
    let m = h.m();
    let sel = {
        let v = val(&el("fl-port"));
        let p = get(&m, "port");
        if !v.is_empty() {
            v
        } else if p.is_truthy() {
            jstr(&p)
        } else {
            String::new()
        }
    };
    let sel_baud = Some(val(&el("fl-baud")))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "921600".into());
    let backup = load_backup();
    let jtag = ports
        .iter()
        .find(|p| port_is(p, &sel))
        .and_then(|p| get(p, "chip").as_string())
        .is_some_and(|c| c.starts_with("ESP32-S3/C3"));
    let (blocks, warns) = check_file(&h, b, f.as_ref());
    let can_flash = b.is_some() && f.is_some() && !busy && blocks.is_empty() && risk_ok;
    let accept = match b {
        Some(b) if b.kind == "avr" => ".hex",
        Some(_) => ".bin / .elf / .zip",
        None => "",
    };
    let links: Vec<&str> = match b {
        Some(b) => b.links.to_vec(),
        None => LINKS.iter().map(|(k, _)| *k).filter(|k| *k != "fl.link.webuiFile").collect(),
    };
    let tx: serde_json::Map<String, Value> = FLASH_TX.iter().map(|k| (k.to_string(), Value::from(h.t(k)))).collect();
    let boards: Vec<Value> = BOARDS
        .iter()
        .map(|x| json!([x.id, format!("{} – {}", h.board_name(x), x.chip), b.is_some_and(|b| b.id == x.id)]))
        .collect();
    let (note_kind, note_text, note_title, note_guide) = match b {
        Some(b) if b.manual_guide.is_some() => (
            "manual",
            h.tv("fl.chk.manual", &[("board", h.board_name(b).into())]),
            h.t(b.manual_title.unwrap_or("fl.manual.title")),
            h.t(b.manual_guide.unwrap_or_default()),
        ),
        Some(b) => (
            "accepts",
            h.tv("fl.board.accepts", &[("files", accept.into()), ("chip", b.chip.into())]),
            String::new(),
            String::new(),
        ),
        None => ("none", h.t("fl.chk.noBoard"), String::new(), String::new()),
    };
    let file_v = match &f {
        Some(f) => {
            let kind_text = match f.kind.as_str() {
                "avr" => h.t("fl.type.hex"),
                "elf" => h.t("fl.type.elf"),
                "zip" => h.t("fl.type.zip"),
                _ if f.merged => h.t("fl.type.merged"),
                _ => h.t("fl.type.app"),
            };
            let parts = if f.kind == "zip" {
                Value::from(
                    f.parts
                        .iter()
                        .map(|(n, o)| format!("{n} → {}", hex(*o)))
                        .collect::<Vec<_>>()
                        .join(" · "),
                )
            } else {
                Value::Null
            };
            let offset = if f.kind != "avr" && f.kind != "zip" {
                Value::from(hex(f.offset))
            } else {
                Value::Null
            };
            json!({"chip": f.chip, "kind_text": kind_text, "size": mb(f.size), "flash": mb(f.flash_size), "parts": parts,
                "offset": offset, "version": f.version})
        }
        None => Value::Null,
    };
    let warns_all: Vec<String> = match &f {
        Some(f) => {
            let mut w = f.warnings.clone();
            w.extend(warns);
            if f.kind == "esp" && f.merged {
                w.push(h.t("fl.warn.mergedResets"));
            }
            w
        }
        None => Vec::new(),
    };
    let orig = match b.and_then(|b| b.orig_guide.map(|g| (b, g))) {
        Some((b, g)) => json!({
            "title": h.t(b.orig_title.unwrap_or("fl.orig.title")), "howto": h.t(&format!("fl.orig.{g}.howto")),
            "open": match b.links.first() { Some(l) => json!([link(l), h.t(b.orig_open.unwrap_or("fl.orig.open"))]), None => Value::Null },
            "after_t": h.t("fl.hal.afterTitle"), "after": h.t(&format!("fl.orig.{g}.after")),
        }),
        None => Value::Null,
    };
    let hal = match b.and_then(|b| b.hal_guide) {
        Some(g) => json!({
            "title": h.t("fl.hal.title"), "howto": h.t(&format!("fl.hal.{g}.howto")), "open": [link("fl.link.grblhal"), h.t("fl.hal.open")],
            "after_t": h.t("fl.hal.afterTitle"), "after": h.t(&format!("fl.hal.{g}.after")),
            "web_t": h.t("fl.hal.webTitle"), "web": h.t(&format!("fl.hal.{g}.web")), "webui": [link("fl.link.webuiFile"), h.t("fl.hal.webuiFile")],
        }),
        None => Value::Null,
    };
    let bauds = if f.as_ref().is_none_or(|f| f.kind != "avr") {
        json!(["921600", "460800", "230400", "115200"]
            .iter()
            .map(|x| json!([x, *x == sel_baud]))
            .collect::<Vec<_>>())
    } else {
        Value::Null
    };
    let backup_text = if backup.is_truthy() {
        let st = get(&backup, "settings");
        h.tv(
            "fl.backupHave",
            &[
                ("n", keys_len(&st).into()),
                ("date", date_str(&get(&backup, "date"), "toLocaleString").into()),
                ("fw", get(&backup, "firmware")),
            ],
        )
    } else {
        h.t("fl.backupNone")
    };
    let has_file = f.is_some();
    let data = json!({
        "tx": tx,
        "busy": busy,
        "boards": boards,
        "note_kind": note_kind,
        "note_text": note_text,
        "note_title": note_title,
        "note_guide": note_guide,
        "compare": board_compare(&h, f.as_ref()),
        "pick_dis": busy || b.is_none_or(|b| b.kind == "manual"),
        "file_name": f.as_ref().map(|f| f.name.clone()).unwrap_or_else(|| h.t("fl.noFile")),
        "bundled": b.is_none_or(|b| b.kind == "avr"),
        "file": file_v,
        "blocks": if has_file { blocks.clone() } else { Vec::new() },
        "warns": warns_all,
        "orig": orig,
        "hal": hal,
        "links": links.iter().map(|k| json!([link(k), h.t(k)])).collect::<Vec<_>>(),
        "ports": ports.iter().map(|p| json!([jstr(&get(p, "name")), port_label(p), port_is(p, &sel)])).collect::<Vec<_>>(),
        "bauds": bauds,
        "jtag": jtag,
        "will_disc": h.connected(),
        "backup_text": backup_text,
        "restore": backup.is_truthy(),
        "risk_on": risk_ok,
        "risk_dis": busy || !has_file || !blocks.is_empty(),
        "can_flash": can_flash,
        "pct": nstr(pct),
        "stage": stage,
        "result": result.map(|(ok, head, after)| json!({"ok": ok, "head": head, "after": after})),
    });
    if let Err(e) = crate::flashw::mount_flash_page(root.unchecked_into(), &data.to_string()) {
        web_sys::console::warn_2(&"Rust flash page".into(), &e);
        return;
    }
    bind();
}

fn bind() {
    on(&el("fl-board"), "change", |_| {
        let id = val(&el("fl-board"));
        set_board(find_board(&id));
        with(|s| s.result = None);
        render();
    });
    on(&el("fl-pick"), "click", |_| spawn_local(pick_file()));
    on(&el("fl-bundled"), "click", |_| {
        let _ = future_to_promise(bundled(JsValue::UNDEFINED));
    });
    on(&el("fl-scan"), "click", |_| {
        spawn_local(async {
            if let Ok(p) = host().list_ports().await {
                set_ports(&p);
            }
            render();
        })
    });
    on(&el("fl-port"), "change", |_| render());
    on(&el("fl-risk"), "change", |_| {
        let c = get(&el("fl-risk"), "checked").is_truthy();
        with(|s| s.risk_ok = c);
        render();
    });
    on(&el("fl-go"), "click", |_| spawn_local(start_flash()));
    on(&el("fl-cancel"), "click", |_| {
        // Abbrechen geht an den Rust-Teil der App (flash_cancel); Fehler sind egal
        if let Ok(p) = host().call("flashCancel", &[]) {
            spawn_local(async move {
                let _ = wait(p).await;
            });
        }
    });
    on(&el("fl-restore"), "click", |_| spawn_local(restore_settings()));
    on(&el("fl-offset"), "change", |_| {
        let v = val(&el("fl-offset"));
        let hexa = js_sys::JsString::from(v.as_str()).trim().to_lower_case().starts_with("0x", 0);
        let n = parse_int(&v, if hexa { 16 } else { 10 });
        with(|s| {
            if let Some(f) = s.file.as_mut() {
                if n.is_finite() && n >= 0.0 {
                    f.offset = n;
                }
            }
            s.risk_ok = false;
        });
        render();
    });
    let list = mcall(&doc(), "querySelectorAll", &["#flash-page [data-url]".into()]);
    for a in Array::from(&list).iter() {
        let a2 = a.clone();
        on(&a, "click", move |e| {
            let _ = mtry(&e, "preventDefault", &[]);
            let url = jstr(&get(&get(&a2, "dataset"), "url"));
            let h = host();
            match h.call("openUrl", &[url.as_str().into()]) {
                Ok(p) => spawn_local(async move {
                    if wait(p).await.is_err() {
                        host().log(&url);
                    }
                }),
                Err(_) => h.log(&url),
            }
        });
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Aktionen

/// Mitgelieferte GRBL-1.1h-Datei für Arduino UNO/Nano auswählen (z. B. statt Estlcam-Firmware)
async fn bundled(board_id: JsValue) -> Result<JsValue, JsValue> {
    let h = host();
    if let Err(e) = bundled_run(&h, board_id).await {
        h.log(&format!("{} {}", h.t("log.error"), jstr(&e)));
    }
    Ok(JsValue::UNDEFINED)
}
async fn bundled_run(h: &Host, board_id: JsValue) -> Result<(), JsValue> {
    if board_id.is_truthy() {
        set_board(find_board(&jstr(&board_id)));
    } else if board().is_none_or(|b| b.kind != "avr") {
        set_board(find_board("arduino-uno"));
    }
    let text = wait(h.call("bundled", &[])?).await?;
    let mut f = file_from_js(&crate::flinsp::flash_inspect_hex(get(&h.0, "t"), &jstr(&text), "grbl_v1.1h.20190825.hex", "bundled:grbl")?);
    f.version = "GRBL 1.1h (20190825)".into();
    with(|s| {
        s.file = Some(f);
        s.risk_ok = false;
        s.result = None;
        s.stage.clear();
        s.pct = 0.0;
    });
    if ports().is_empty() {
        let p = h.list_ports().await?;
        set_ports(&p);
    }
    render();
    h.log(&h.tv("fl.bundledChosen", &[("btn", h.t("fl.go").into())]));
    Ok(())
}

async fn pick_file() {
    let h = host();
    let Some(b) = board() else {
        h.log(&h.t("fl.chk.noBoard"));
        return;
    };
    if let Err(e) = pick_run(&h, b).await {
        h.log(&format!("{} {}", h.t("log.error"), jstr(&e)));
    }
}
async fn pick_run(h: &Host, b: &Board) -> Result<(), JsValue> {
    let ext: &[&str] = if b.kind == "avr" { &["hex"] } else { &["bin", "elf", "zip"] };
    let exts: Array = ext.iter().map(|e| JsValue::from(*e)).collect();
    let fname = format!("Firmware ({})", ext.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(", "));
    let filters: Array = [obj(&[("name", fname.into()), ("extensions", exts.into())])].iter().collect();
    let opts = obj(&[
        ("multiple", false.into()),
        ("directory", false.into()),
        ("title", h.t("fl.pick").into()),
        ("filters", filters.into()),
    ]);
    let p = wait(h.call("pickDialog", &[opts])?).await?;
    if !p.is_truthy() {
        return Ok(());
    }
    let path = jstr(&if p.is_object() { get(&p, "path") } else { p });
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or(&path)
        .to_string();
    let low = name.to_ascii_lowercase();
    let f = if low.ends_with(".zip") || low.ends_with(".elf") {
        let zip = low.ends_with(".zip");
        let r = if zip {
            inspect_zip(h, &path, &name).await
        } else {
            inspect_elf(h, &path, &name).await
        };
        match r {
            Ok(f) => f,
            Err(e) => {
                with(|s| s.file = None);
                h.log(&h.tv(if zip { "fl.zipFailed" } else { "fl.elfFailed" }, &[("e", jstr(&e).into())]));
                render();
                return Ok(());
            }
        }
    } else {
        let bytes = wait(h.call("readFile", &[path.as_str().into()])?).await?;
        let r = if low.ends_with(".hex") {
            let td = Reflect::construct(&global_fn("TextDecoder"), &Array::new())?;
            let text = mtry(&td, "decode", &[bytes])?;
            crate::flinsp::flash_inspect_hex(get(&h.0, "t"), &jstr(&text), &name, &path)?
        } else {
            crate::flinsp::flash_inspect_bin(get(&h.0, "t"), &js_sys::Uint8Array::new(&bytes).to_vec(), &name, &path)?
        };
        file_from_js(&r)
    };
    with(|s| {
        s.file = Some(f);
        s.risk_ok = false;
        s.result = None;
        s.stage.clear();
        s.pct = 0.0;
    });
    render();
    Ok(())
}

/// $$-Werte im Speicher sichern (Komplettdateien setzen sie zurück)
async fn backup_now(h: &Host) -> Result<bool, JsValue> {
    if !h.connected() {
        return Ok(false);
    }
    let size = || num(&get(&get(&h.m(), "settings"), "size"));
    if size() == 0.0 {
        h.send("$$", 8000.0).await?;
    }
    if size() == 0.0 {
        return Ok(false);
    }
    let m = h.m();
    let date = mcall(&js_sys::Date::new_0().into(), "toISOString", &[]);
    let fw = js_trim(&format!("{} {}", jstr(&get(&m, "firmware")), jstr(&get(&m, "version"))));
    let settings = mtry(&global_fn("Object").into(), "fromEntries", &[get(&m, "settings")])?;
    let b = obj(&[("date", date), ("firmware", fw.into()), ("settings", settings)]);
    let Some(text) = js_sys::JSON::stringify(&b).ok().and_then(|s| s.as_string()) else {
        return Ok(false);
    };
    if !local_set(BACKUP_KEY, &text) {
        return Ok(false);
    }
    h.log(&h.tv("fl.backupDone", &[("n", size().into())]));
    Ok(true)
}

async fn start_flash() {
    let h = host();
    let (Some(b), Some(f)) = (board(), file()) else {
        return;
    };
    if busy() {
        return;
    }
    // nochmal prüfen – gesperrte Kombinationen werden nie geflasht
    let (blocks, _) = check_file(&h, Some(b), Some(&f));
    if let Some(first) = blocks.first() {
        h.log(&format!("{} {}", h.t("log.error"), first));
        return;
    }
    if !with(|s| s.risk_ok).unwrap_or(false) {
        h.log(&h.t("fl.riskNeeded"));
        return;
    }
    let port_el = el("fl-port");
    if port_el.is_undefined() {
        return;
    }
    let port = val(&port_el);
    if port.is_empty() {
        h.log(&h.t("m.choosePort"));
        return;
    }
    let baud_v = Some(val(&el("fl-baud")))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "115200".into());
    let baud = parse_int(&baud_v, 10);
    let want_backup = get(&el("fl-backup"), "checked").is_truthy();
    let usb_jtag = ports()
        .iter()
        .find(|p| port_is(p, &port))
        .is_some_and(|p| get(p, "vid").as_f64() == Some(12346.0));
    let msg = h.tv(
        "fl.confirm",
        &[
            ("file", f.name.as_str().into()),
            ("chip", format!("{} → {}", f.chip, h.board_name(b)).into()),
            ("port", port.as_str().into()),
        ],
    );
    if !confirm(&msg) {
        return;
    }
    // noch einmal: zwischen Klick und Antwort darf kein zweiter Start begonnen haben
    if busy() {
        return;
    }
    let prep = h.t("fl.stage.prepare");
    with(|s| {
        s.busy = true;
        s.result = None;
        s.pct = 0.0;
        s.stage = prep;
    });
    render();
    let abort = |h: &Host, e: Option<JsValue>| {
        if let Some(e) = e {
            h.log(&format!("{} {}", h.t("log.error"), jstr(&e)));
        }
        with(|s| {
            s.busy = false;
            s.stage.clear();
        });
        render();
    };
    if want_backup && h.connected() {
        match backup_now(&h).await {
            Ok(true) => {}
            Ok(false) => {
                if !confirm(&h.t("fl.confirmNoBackup")) {
                    abort(&h, None);
                    return;
                }
            }
            Err(e) => {
                abort(&h, Some(e));
                return;
            }
        }
    }
    if h.connected() {
        let r = match h.call("disconnect", &[]) {
            Ok(p) => wait(p).await,
            Err(e) => Err(e),
        };
        if let Err(e) = r {
            abort(&h, Some(e));
            return;
        }
    }

    // geflasht wird genau die geprüfte Datei für das geprüfte Board
    let flash_size = b.flash.filter(|x| *x != 0.0).unwrap_or(f.flash_size);
    let call = if f.kind == "zip" {
        h.call(
            "flashZip",
            &[
                port.as_str().into(),
                f.path.as_str().into(),
                baud.into(),
                usb_jtag.into(),
                flash_size.into(),
            ],
        )
    } else {
        h.call(
            "flashFirmware",
            &[
                port.as_str().into(),
                f.path.as_str().into(),
                f.kind.as_str().into(),
                f.offset.into(),
                baud.into(),
                usb_jtag.into(),
                flash_size.into(),
            ],
        )
    };
    let res = match call {
        Ok(p) => wait(p).await,
        Err(e) => Err(e),
    };
    match res {
        Ok(res) => {
            let info = js_sys::JSON::parse(&jstr(&res)).unwrap_or_else(|_| Object::new().into());
            let chip = get(&info, "chip");
            let bytes = get(&info, "bytes");
            let secs = get(&info, "seconds");
            let kb = js_sys::Math::round((if bytes.is_truthy() { num(&bytes) } else { f.size }) / 1024.0);
            let head = h.tv(
                "fl.success",
                &[
                    ("chip", if chip.is_truthy() { chip } else { f.chip.as_str().into() }),
                    ("kb", kb.into()),
                    (
                        "s",
                        if secs.is_null() || secs.is_undefined() {
                            "–".into()
                        } else {
                            secs
                        },
                    ),
                ],
            );
            let after = h.t(if has_ci(&f.version, "grblhal") {
                "fl.hal.after"
            } else {
                "fl.afterHint"
            });
            let done = h.t("fl.stage.done");
            with(|s| {
                s.pct = 100.0;
                s.stage = done;
                s.result = Some((true, head, after));
            });
            h.log(&h.tv("fl.successLog", &[("file", f.name.as_str().into())]));
        }
        Err(e) => {
            let msg = jstr(&e);
            let head = error_help(&h, &msg);
            with(|s| {
                s.stage.clear();
                s.result = Some((false, head, String::new()));
            });
            h.log(&format!("{} {}", h.t("fl.failedLog"), msg));
        }
    }
    with(|s| {
        s.busy = false;
        s.risk_ok = false;
    });
    render();
}

fn error_help(h: &Host, msg: &str) -> String {
    let m = || JsValue::from(msg);
    if msg == "no bootloader" {
        return h.t("fl.err.noBoot");
    }
    if msg == "cancelled" {
        return h.t("fl.err.cancelled");
    }
    if msg.starts_with("wrong chip") {
        return h.tv("fl.err.wrongChip", &[("m", msg.replacen("wrong chip: ", "", 1).into())]);
    }
    if msg.starts_with("baud") {
        return h.t("fl.err.baud");
    }
    if msg.contains("too large") {
        return h.tv("fl.err.tooLarge", &[("m", m())]);
    }
    if msg.starts_with("verify") {
        return h.t("fl.err.verify");
    }
    if msg.starts_with("elf:") {
        return h.tv("fl.elfFailed", &[("e", m())]);
    }
    if msg.starts_with("zip:") {
        return h.tv("fl.zipFailed", &[("e", m())]);
    }
    if ["busy", "denied", "Permission", "in use", "Access"].iter().any(|w| has_ci(msg, w)) {
        return h.tv("fl.err.portBusy", &[("m", m())]);
    }
    h.tv("fl.err.other", &[("m", m())])
}

/// Gesicherte Einstellungen zurück aufs Board (verbindet bei Bedarf selbst)
async fn restore_settings() {
    let h = host();
    let b = load_backup();
    if !b.is_truthy() || busy() {
        return;
    }
    let pv = val(&el("fl-port"));
    let port: JsValue = if pv.is_empty() { get(&h.m(), "port") } else { pv.into() };
    let settings = get(&b, "settings");
    let msg = h.tv(
        "fl.confirmRestore",
        &[
            ("n", keys_len(&settings).into()),
            ("date", date_str(&get(&b, "date"), "toLocaleString").into()),
        ],
    );
    if !confirm(&msg) || busy() {
        return;
    }
    let st = h.t("fl.stage.restore");
    with(|s| {
        s.busy = true;
        s.stage = st;
        s.pct = 0.0;
    });
    render();
    if let Err(e) = restore_run(&h, &b, port).await {
        with(|s| s.stage.clear());
        h.log(&format!("{} {}", h.t("log.error"), jstr(&e)));
    }
    with(|s| s.busy = false);
    render();
}
async fn restore_run(h: &Host, b: &JsValue, port: JsValue) -> Result<(), JsValue> {
    let m = h.m();
    if !h.connected() {
        wait(h.call("connect", &[port, 115200.into()])?).await?;
        // warten, bis sich das Board meldet
        let t0 = js_sys::Date::now();
        while !get(&m, "firmware").is_truthy() && js_sys::Date::now() - t0 < 10000.0 {
            sleep(200.0).await;
        }
    }
    h.send("$$", 8000.0).await?;
    let now_fw = || format!("{} {}", jstr(&get(&m, "firmware")), jstr(&get(&m, "version")));
    // Andere Firmware als beim Sichern (z. B. MKS -> grblHAL)? Dann bedeuten viele Nummern etwas anderes –
    // nur die Werte zurückspielen, die bei GRBL, grblHAL, Grbl_ESP32/MKS gleich sind
    let bfw = get(b, "firmware");
    let changed = fw_family(&jstr(&bfw)) != fw_family(&now_fw());
    if changed {
        let from: JsValue = if bfw.is_truthy() { bfw.clone() } else { "?".into() };
        h.log(&h.tv("fl.restoreCommonOnly", &[("from", from), ("to", js_trim(&now_fw()).into())]));
    }
    let settings = get(b, "settings");
    let all = mtry(&global_fn("Object").into(), "keys", &[settings.clone()])?;
    let ms = get(&m, "settings");
    let keys: Vec<String> = Array::from(&all)
        .iter()
        .map(|k| jstr(&k))
        .filter(|k| {
            mcall(&ms, "has", &[k.as_str().into()]).is_truthy()
                && mcall(&ms, "get", &[k.as_str().into()]) != get(&settings, k)
                && (!changed || common_key(k))
        })
        .collect();
    let (mut ok, mut fail) = (0u32, 0u32);
    for (i, k) in keys.iter().enumerate() {
        let r = h.send(&format!("{k}={}", jstr(&get(&settings, k))), 4000.0).await?;
        if get(&r, "ok").is_truthy() {
            ok += 1;
        } else {
            fail += 1;
        }
        let pct = js_sys::Math::round(((i + 1) as f64 / keys.len() as f64) * 100.0);
        with(|s| s.pct = pct);
        let bar = el("fl-bar");
        if !bar.is_undefined() {
            set(&get(&bar, "style"), "width", &format!("{}%", nstr(pct)).into());
        }
    }
    h.send("$$", 8000.0).await?;
    let same = Array::from(&all).length() as f64 - keys.len() as f64;
    let stage = h.tv("fl.restored", &[("ok", ok.into()), ("fail", fail.into()), ("same", same.into())]);
    with(|s| s.stage = stage.clone());
    h.log(&stage);
    Ok(())
}

/// Fortschritt vom Flashen (Ereignis „flash-progress“ des Rust-Teils der App)
fn on_progress(gen: u32, e: JsValue) {
    if !live(gen) {
        return;
    }
    let h = host();
    let pl = get(&e, "payload");
    let p = if pl.is_truthy() { pl } else { Object::new().into() };
    let ps = get(&p, "stage");
    let key = format!("fl.stage.{}", jstr(&ps));
    let tk = h.t(&key);
    let mut stage = if tk == key { jstr(&ps) } else { tk };
    let is = |w: &str| ps.as_string().as_deref() == Some(w);
    let msg = get(&p, "msg");
    if is("chip") && msg.is_truthy() {
        stage.push_str(&format!(": {}", jstr(&msg)));
    }
    let mut pct = with(|s| s.pct).unwrap_or(0.0);
    let total = get(&p, "total");
    if is("write") && total.is_truthy() {
        pct = js_sys::Math::round((num(&get(&p, "done")) / num(&total)) * 100.0);
        stage.push_str(&format!(" {}", nstr(pct)));
        stage.push('%');
    }
    with(|s| {
        s.stage = stage.clone();
        s.pct = pct;
    });
    let (bar, st) = (el("fl-bar"), el("fl-stage"));
    if !bar.is_undefined() {
        set(&get(&bar, "style"), "width", &format!("{}%", nstr(pct)).into());
    }
    if !st.is_undefined() {
        set(&st, "textContent", &stage.into());
    }
}

thread_local! {
    static GEN: RefCell<u32> = const { RefCell::new(0) };
}

/// Start: host mit Texten, Maschine und allen Befehlen, die mit der App/dem Board sprechen (TypeScript)
#[wasm_bindgen]
pub fn flash_init(host_v: JsValue) {
    let gen = GEN.with(|g| {
        *g.borrow_mut() += 1;
        *g.borrow()
    });
    ST.with(|s| {
        *s.borrow_mut() = Some(State {
            host: host_v,
            gen,
            on: true,
            board: None,
            file: None,
            risk_ok: false,
            ports: Vec::new(),
            busy: false,
            stage: String::new(),
            pct: 0.0,
            result: None,
        })
    });
    let h = host();
    let b = guess_board(&h);
    with(|s| s.board = b);
    spawn_local(async move {
        let cb = Closure::<dyn FnMut(JsValue)>::new(move |e| on_progress(gen, e)).into_js_value();
        if let Ok(p) = h.call("listen", &["flash-progress".into(), cb]) {
            let _ = wait(p).await;
        }
        let win: JsValue = js_sys::global().into();
        let ev = jstr(&get(&h.0, "MACHINE_EVENT"));
        on(&win, &ev, move |e| {
            if !live(gen) {
                return;
            }
            let d = get(&e, "detail");
            let ty = get(&if d.is_truthy() { d } else { Object::new().into() }, "type")
                .as_string()
                .unwrap_or_default();
            if ty == "info" && board().is_none() {
                let b = guess_board(&host());
                with(|s| s.board = b);
            }
            if (ty == "connected" || ty == "disconnected" || ty == "info") && !busy() {
                render();
            }
        });
        on(&win, "cnc-language-changed", move |_| {
            if live(gen) {
                render();
            }
        });
        // Ports erst holen, wenn der Reiter geöffnet wird
        let tab = mcall(&doc(), "querySelector", &["[data-tab=\"tab-flash\"]".into()]);
        if !tab.is_null() {
            on(&tab, "click", move |_| {
                if !live(gen) {
                    return;
                }
                spawn_local(async move {
                    let p = host().list_ports().await;
                    if !live(gen) {
                        return;
                    }
                    if let Ok(p) = p {
                        set_ports(&p);
                    }
                    if !busy() {
                        render();
                    }
                });
            });
        }
        render();
    });
}

/// Mitgelieferte GRBL 1.1h wählen (Maschinen-Assistent; board_id = "arduino-uno" / "arduino-nano" oder leer)
#[wasm_bindgen]
pub fn flash_bundled(board_id: JsValue) -> Promise {
    future_to_promise(bundled(board_id))
}

/// Nur für den Zwillings-Test: aus = Ereignisse und Reiter-Klick tun hier nichts (dann arbeitet die alte Fassung)
#[wasm_bindgen]
pub fn flash_enable(on: bool) {
    with(|s| s.on = on);
}
