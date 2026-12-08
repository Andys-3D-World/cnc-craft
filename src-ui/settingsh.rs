//! REITER „EINSTELLUNGEN ($$)“: ABLAUF IN RUST – vorher src/ui/settingsPage.ts.
//!
//! Baut den Stand des Reiters als Daten (Gruppen, Achsen-Tabelle, Board-Infos, grblHAL-Beschreibungen) und zeichnet ihn mit
//! settingsw.rs. Lesen ($$), Schreiben ($n=…), Sichern/Wiederherstellen (Datei), Schritte/mm-Rechner (Fahrt nach Rückfrage)
//! und Werkseinstellung ($RST=…, nach Rückfrage) laufen hier. Gesendet wird nur über send/sendAndWait aus machine.ts – der
//! Stopp hängt nicht an diesem Teil. Texte vom Board (Namen, Beschreibungen, Werte) gehen nur als Text in die Oberfläche.
//! host: t, keysWithPrefix, machine, MACHINE_EVENT, sendAndWait, send, errorText, canCommand, fmtBuildDate, activeMachineId,
//! hal, resetHal, flushHal, swapHal, startHalRecord, takeHalRecord, halInfoNow, save, open, writeFile, readTextFile.
use crate::edcmd::{doc, global_fn, go, jstr};
use crate::fixw::obj;
use crate::flinsp::js_ws;
use crate::gglue::*;
use js_sys::{Array, Object, Promise, JSON};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

#[derive(Clone, Copy)]
struct Def {
    n: u32,
    kind: &'static str,
    unit: Option<&'static str>,
    group: &'static str,
    opts: &'static [u32],
}
const fn d(n: u32, kind: &'static str, unit: Option<&'static str>, group: &'static str) -> Def {
    Def { n, kind, unit, group, opts: &[] }
}
const fn e(n: u32, opts: &'static [u32]) -> Def {
    Def { n, kind: "enum", unit: None, group: "mks", opts }
}
const O3: &[u32] = &[0, 1, 2];
const DEFS: [Def; 41] = [
    d(0, "int", Some("µs"), "motor"),
    d(1, "int", Some("ms"), "motor"),
    d(2, "mask", None, "motor"),
    d(3, "mask", None, "motor"),
    d(4, "bool", None, "motor"),
    d(5, "bool", None, "limits"),
    d(6, "bool", None, "motor"),
    d(10, "int", None, "general"),
    d(11, "float", Some("mm"), "general"),
    d(12, "float", Some("mm"), "general"),
    d(13, "bool", None, "general"),
    d(20, "bool", None, "limits"),
    d(21, "bool", None, "limits"),
    d(22, "bool", None, "limits"),
    d(23, "mask", None, "limits"),
    d(24, "float", Some("mm/min"), "limits"),
    d(25, "float", Some("mm/min"), "limits"),
    d(26, "int", Some("ms"), "limits"),
    d(27, "float", Some("mm"), "limits"),
    d(30, "float", Some("S"), "spindle"),
    d(31, "float", Some("S"), "spindle"),
    d(32, "bool", None, "spindle"),
    // ---- MKS-Boards (DLC32, DLC32 MAX) – nur sichtbar, wenn das Board sie meldet ----
    d(40, "bool", None, "mks"),
    d(41, "bool", None, "mks"),
    e(42, O3),
    e(43, O3),
    e(44, O3),
    e(45, O3),
    e(46, &[1, 2]),
    d(47, "bool", None, "mks"),
    e(48, O3),
    e(50, &[0, 1, 2, 3]),
    d(51, "text", None, "mks"),
    d(52, "text", None, "mks"),
    d(53, "text", None, "mks"),
    d(54, "text", None, "mks"),
    d(453, "float", Some("mm"), "mks"),
    d(454, "float", Some("mm"), "mks"),
    d(455, "float", Some("mm"), "mks"),
    d(456, "float", Some("mm/min"), "mks"),
    d(457, "float", Some("mm/min"), "mks"),
];
/// Schritte/mm, Geschw., Beschl., Verfahrweg
const AXIS_BASE: [u32; 4] = [100, 110, 120, 130];
const AXES: [&str; 6] = ["X", "Y", "Z", "A", "B", "C"];
const GROUPS: [&str; 5] = ["limits", "spindle", "motor", "general", "mks"];
/// GRBL-Optionen aus [OPT:…] (Buchstaben)
const OPT_KEYS: &str = "VNMCPZHTADS0R+*$#IEWL2";

#[derive(Default)]
struct St {
    edits: BTreeMap<String, String>,
    busy: bool,
    pending: i32,
    auto_read_at: f64,
    hal_tried: BTreeSet<String>,
}

struct Ctx {
    g: G,
    log: JsValue,
    s: RefCell<St>,
}
type C = Rc<Ctx>;

// ---------------------------------------------------------------------
// kleine JS-gleiche Helfer
// ---------------------------------------------------------------------

fn parse_int(s: &str) -> f64 {
    global_fn("parseInt").call2(&JsValue::NULL, &s.into(), &10.into()).ok().and_then(|v| v.as_f64()).unwrap_or(f64::NAN)
}
fn parse_float(s: &str) -> f64 {
    global_fn("parseFloat").call1(&JsValue::NULL, &s.into()).ok().and_then(|v| v.as_f64()).unwrap_or(f64::NAN)
}
/// String(n) wie in JS
fn num_str(n: f64) -> String {
    jstr(&JsValue::from_f64(n))
}
/// ToInt32
fn to_i32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let t = x.trunc() % 4294967296.0;
    let t = if t < 0.0 { t + 4294967296.0 } else { t };
    (t as u64 as u32) as i32
}
/// `parseInt(v, 10) || 0` als Ganzzahl für Bit-Rechnungen
fn bits_of(v: &str) -> i32 {
    to_i32(parse_int(v))
}
fn jtrim(s: &str) -> &str {
    s.trim_matches(js_ws)
}
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}
/// `key.slice(1)` als Zahl (parseInt)
fn key_num(k: &str) -> f64 {
    parse_int(&k.chars().skip(1).collect::<String>())
}
/// Schlüssel nach Nummer sortieren – mit dem Array.sort von JS, damit auch seltsame Schlüssel gleich landen
fn sort_keys(keys: Vec<String>) -> Vec<String> {
    let a: Array = keys.iter().map(|k| JsValue::from(k.as_str())).collect();
    let cmp = Closure::<dyn Fn(JsValue, JsValue) -> f64>::new(|x: JsValue, y: JsValue| key_num(&jstr(&x)) - key_num(&jstr(&y)));
    let _ = mc(&a, "sort", &[cmp.as_ref().clone()]);
    a.iter().map(|v| jstr(&v)).collect()
}
fn opt(v: &JsValue, k: &str) -> JsValue {
    if v.is_object() || v.is_function() {
        pget(v, k).unwrap_or(JsValue::UNDEFINED)
    } else {
        JsValue::UNDEFINED
    }
}
fn some(v: &JsValue) -> bool {
    !v.is_null() && !v.is_undefined()
}
fn win() -> JsValue {
    web_sys::window().map(JsValue::from).unwrap_or(JsValue::UNDEFINED)
}
async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
async fn sleep(ms: i32) {
    let p = Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms);
        }
    });
    let _ = JsFuture::from(p).await;
}
fn set_timeout(f: impl FnOnce() + 'static, ms: i32) -> i32 {
    let cb = Closure::once_into_js(f);
    web_sys::window().and_then(|w| w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms).ok()).unwrap_or(0)
}
fn clear_timeout(id: i32) {
    if let Some(w) = web_sys::window() {
        w.clear_timeout_with_handle(id);
    }
}
fn arr(v: Vec<JsValue>) -> JsValue {
    v.into_iter().collect::<Array>().into()
}
fn s_or_null(v: Option<String>) -> JsValue {
    v.map(JsValue::from).unwrap_or(JsValue::NULL)
}

// ---------------------------------------------------------------------
// Maschine, grblHAL-Infos
// ---------------------------------------------------------------------

impl Ctx {
    fn m(&self) -> JsValue {
        self.g.v("machine")
    }
    fn mv(&self, k: &str) -> JsValue {
        opt(&self.m(), k)
    }
    fn ms(&self, k: &str) -> String {
        jstr(&self.mv(k))
    }
    fn connected(&self) -> bool {
        self.mv("connected").is_truthy()
    }
    fn settings(&self) -> JsValue {
        self.mv("settings")
    }
    fn sget(&self, k: &str) -> Option<String> {
        let v = mc(&self.settings(), "get", &[k.into()]).unwrap_or(JsValue::UNDEFINED);
        if v.is_undefined() {
            None
        } else {
            Some(jstr(&v))
        }
    }
    fn shas(&self, k: &str) -> bool {
        mc(&self.settings(), "has", &[k.into()]).map(|v| v.is_truthy()).unwrap_or(false)
    }
    fn ssize(&self) -> f64 {
        opt(&self.settings(), "size").as_f64().unwrap_or(0.0)
    }
    fn skeys(&self) -> Vec<String> {
        mc(&self.settings(), "keys", &[]).map(|it| Array::from(&it).iter().map(|v| jstr(&v)).collect()).unwrap_or_default()
    }
    fn t(&self, k: &str) -> JsValue {
        self.g.t(k).unwrap_or_else(|_| k.into())
    }
    fn ts(&self, k: &str) -> String {
        jstr(&self.t(k))
    }
    fn tw(&self, k: &str, kv: &[(&str, JsValue)]) -> JsValue {
        self.g.tw(k, kv).unwrap_or_else(|_| k.into())
    }
    fn log(&self, m: impl Into<JsValue>) {
        let _ = fcall(&self.log, &JsValue::NULL, &[m.into()], "log");
    }
    fn log_err(&self, e: &JsValue) {
        self.log(format!("{} {}", self.ts("log.error"), jstr(e)));
    }
    fn is_hal(&self) -> bool {
        self.mv("firmware") == JsValue::from("grblHAL")
    }
    fn hal(&self) -> JsValue {
        self.g.v("hal")
    }
    fn hal_settings(&self) -> JsValue {
        opt(&self.hal(), "settings")
    }
    fn hal_get(&self, n: f64) -> JsValue {
        mc(&self.hal_settings(), "get", &[JsValue::from_f64(n)]).unwrap_or(JsValue::UNDEFINED)
    }
    fn hal_size(&self) -> f64 {
        opt(&self.hal_settings(), "size").as_f64().unwrap_or(0.0)
    }
    fn hal_loaded(&self) -> bool {
        opt(&self.hal(), "loaded").is_truthy()
    }
    fn active_id(&self) -> String {
        self.g.c("activeMachineId", &[]).map(|v| jstr(&v)).unwrap_or_default()
    }
    fn job_active(&self) -> bool {
        opt(&self.mv("job"), "active").is_truthy()
    }
    fn can_command(&self) -> bool {
        self.g.c("canCommand", &[]).map(|v| v.is_truthy()).unwrap_or(false)
    }
    fn confirm(&self, msg: JsValue) -> bool {
        mc(&win(), "confirm", &[msg]).map(|v| v.is_truthy()).unwrap_or(false)
    }
    fn mks_key(k: &str) -> bool {
        DEFS.iter().any(|d| d.group == "mks" && format!("${}", d.n) == k)
    }
    fn known(k: &str) -> bool {
        DEFS.iter().any(|d| format!("${}", d.n) == k) || AXIS_BASE.iter().any(|b| (0..AXES.len()).any(|i| format!("${}", b + i as u32) == k))
    }
    /// Bei grblHAL bedeuten $40–$54 etwas anderes als bei der MKS-Firmware
    fn is_known(&self, k: &str) -> bool {
        Self::known(k) && !(self.is_hal() && Self::mks_key(k))
    }
    /// Eingabefeld-Art: bei grblHAL so, wie das Board es meldet
    fn kind_for(&self, n: u32, fallback: &'static str) -> String {
        let s = if self.is_hal() { self.hal_get(n as f64) } else { JsValue::UNDEFINED };
        if some(&s) {
            hal_kind(&s).into()
        } else {
            fallback.into()
        }
    }
    /// WLAN-Passwörter nie offen zeigen: MKS $52/$54, grblHAL $75/$77 und alles, was grblHAL als Passwort meldet
    fn is_secret(&self, key: &str) -> bool {
        if !self.is_hal() {
            return key == "$52" || key == "$54";
        }
        key == "$75" || key == "$77" || opt(&self.hal_get(key_num(key)), "type") == JsValue::from(8)
    }
    /// Eigene Übersetzung vorhanden? Sonst None
    fn own(&self, key: &str, p: Option<JsValue>) -> Option<JsValue> {
        let v = match p {
            Some(p) => self.g.c("t", &[key.into(), p]).unwrap_or_else(|_| key.into()),
            None => self.t(key),
        };
        if v == JsValue::from(key) {
            None
        } else {
            Some(v)
        }
    }
    fn cur(&self, key: &str) -> String {
        if let Some(v) = self.s.borrow().edits.get(key) {
            return v.clone();
        }
        self.sget(key).unwrap_or_default()
    }
    fn axis_count(&self) -> usize {
        let mut n = 3;
        for i in 3..AXES.len() {
            if self.shas(&format!("${}", 100 + i)) {
                n = i + 1;
            }
        }
        n
    }
    fn edited(&self, k: &str) -> bool {
        self.s.borrow().edits.contains_key(k)
    }
    fn n_edits(&self) -> usize {
        self.s.borrow().edits.len()
    }
    fn busy(&self) -> bool {
        self.s.borrow().busy
    }
    fn set_busy(&self, b: bool) {
        self.s.borrow_mut().busy = b;
    }
}

fn hal_kind(s: &JsValue) -> &'static str {
    match opt(s, "type").as_f64() {
        Some(x) if x == 0.0 => "bool",
        Some(x) if x == 1.0 || x == 2.0 => "bits",
        Some(x) if x == 3.0 => "radio",
        Some(x) if x == 4.0 => "mask",
        Some(x) if x == 6.0 => "float",
        Some(x) if x == 7.0 || x == 9.0 => "text",
        Some(x) if x == 8.0 => "password",
        _ => "int",
    }
}

fn labels_of(v: &JsValue) -> Vec<JsValue> {
    if Array::is_array(v) {
        Array::from(v).iter().collect()
    } else {
        vec![]
    }
}

// ---------------------------------------------------------------------
// Der Reiter als Daten
// ---------------------------------------------------------------------

/// Eingabefeld als Daten
fn field_model(c: &Ctx, key: &str, kind: &str, def: Option<&Def>, labels: Vec<JsValue>) -> JsValue {
    let v = c.cur(key);
    let changed = c.edited(key);
    if !c.shas(key) && !changed {
        return obj(&[("t", "na".into())]);
    }
    let base = |t: &str| -> Vec<(&'static str, JsValue)> { vec![("t", t.into()), ("key", key.into())] };
    match kind {
        "bits" => {
            let m = bits_of(&v);
            let names: Vec<JsValue> = if labels.is_empty() { (0..8).map(|i| JsValue::from(i.to_string())).collect() } else { labels };
            let boxes: Vec<JsValue> = names
                .iter()
                .enumerate()
                .filter(|(_, l)| **l != JsValue::from("N/A"))
                .map(|(i, l)| obj(&[("i", (i as u32).into()), ("label", l.clone()), ("on", (m & 1i32.wrapping_shl(i as u32) != 0).into())]))
                .collect();
            let mut kv = base("bits");
            kv.extend([("v", v.as_str().into()), ("changed", changed.into()), ("boxes", arr(boxes))]);
            obj(&kv)
        }
        "radio" => {
            let n = parse_int(&v);
            let names: Vec<JsValue> = if labels.is_empty() { vec![v.as_str().into()] } else { labels };
            let opts: Vec<JsValue> = names
                .iter()
                .enumerate()
                .filter(|(_, l)| **l != JsValue::from("N/A"))
                .map(|(i, l)| obj(&[("v", i.to_string().into()), ("label", format!("{i} – {}", jstr(l)).into()), ("sel", ((i as f64) == n).into())]))
                .collect();
            let extra = if n >= 0.0 && n < names.len() as f64 { JsValue::NULL } else { v.as_str().into() };
            obj(&[("t", "select".into()), ("key", key.into()), ("changed", changed.into()), ("opts", arr(opts)), ("extra", extra)])
        }
        "password" => obj(&[("t", "text".into()), ("key", key.into()), ("v", v.as_str().into()), ("changed", changed.into()), ("secret", true.into())]),
        "bool" => {
            let on = jtrim(&v) == "1";
            obj(&[("t", "bool".into()), ("key", key.into()), ("changed", changed.into()), ("on", on.into()), ("label", c.t(if on { "set.on" } else { "set.off" }))])
        }
        "mask" => {
            let m = bits_of(&v);
            let boxes: Vec<JsValue> = AXES[..c.axis_count().max(3)]
                .iter()
                .enumerate()
                .map(|(i, a)| obj(&[("i", (i as u32).into()), ("label", (*a).into()), ("on", (m & (1 << i) != 0).into())]))
                .collect();
            obj(&[("t", "mask".into()), ("key", key.into()), ("v", v.as_str().into()), ("changed", changed.into()), ("boxes", arr(boxes))])
        }
        "enum" if def.is_some_and(|d| !d.opts.is_empty()) => {
            let d = def.unwrap();
            let n = parse_int(&v);
            let opts: Vec<JsValue> = d
                .opts
                .iter()
                .map(|o| {
                    obj(&[
                        ("v", o.to_string().into()),
                        ("label", format!("{o} – {}", c.ts(&format!("set.{}.o{o}", d.n))).into()),
                        ("sel", (*o as f64 == n).into()),
                    ])
                })
                .collect();
            let extra = if d.opts.iter().any(|o| *o as f64 == n) { JsValue::NULL } else { v.as_str().into() };
            obj(&[("t", "select".into()), ("key", key.into()), ("changed", changed.into()), ("opts", arr(opts)), ("extra", extra)])
        }
        "text" => obj(&[("t", "text".into()), ("key", key.into()), ("v", v.as_str().into()), ("changed", changed.into()), ("secret", c.is_secret(key).into())]),
        _ => obj(&[("t", "num".into()), ("key", key.into()), ("v", v.as_str().into()), ("changed", changed.into()), ("kind", kind.into())]),
    }
}

fn row(c: &Ctx, key: &str, name: JsValue, desc: JsValue, en: JsValue, f: JsValue, unit: JsValue, range: JsValue, reboot: JsValue) -> JsValue {
    obj(&[
        ("key", key.into()),
        ("changed", c.edited(key).into()),
        ("name", name),
        ("desc", desc),
        ("en", en),
        ("range", range),
        ("reboot", reboot),
        ("f", f),
        ("unit", unit),
    ])
}

/// „ist eine Zahl“ wie Number.isFinite(parseFloat(v || ""))
fn numeric(v: Option<String>) -> bool {
    parse_float(&v.unwrap_or_default()).is_finite()
}

/// Der ganze Reiter als Daten
fn model(c: &Ctx) -> JsValue {
    let connected = c.connected();
    let proto = c.mv("protocol");
    let version = c.mv("version");
    let ver_or = |d: &str| esc(&if version.is_truthy() { jstr(&version) } else { d.to_string() });
    if connected && proto == JsValue::from("k40") {
        return obj(&[("mode", "k40".into()), ("text", c.tw("sp.k40.text", &[("board", ver_or("M2").into())]))]);
    }
    if connected && proto == JsValue::from("marlin") {
        return obj(&[("mode", "marlin".into()), ("text", c.tw("sp.marlin.text", &[("v", ver_or("?").into())]))]);
    }
    if connected && proto == JsValue::from("ruida") {
        return obj(&[("mode", "ruida".into()), ("text", c.tw("sp.ruida.text", &[("card", ver_or("?").into())]))]);
    }
    let have = c.ssize() > 0.0;
    let axes = c.axis_count();
    let bi = c.mv("info");
    let (bver, bname, braw) = (opt(&bi, "version"), opt(&bi, "name"), opt(&bi, "raw"));
    let fw_ver = format!("{} {}", c.ms("firmware"), c.ms("version"));
    let fw_ver = jtrim(&fw_ver).to_string();
    let board = if !connected || (!bver.is_truthy() && !bname.is_truthy() && !opt(&braw, "length").is_truthy()) {
        JsValue::NULL
    } else {
        let date = opt(&bi, "date");
        let rx = opt(&bi, "rx");
        let pairs: Vec<(JsValue, JsValue)> = vec![
            (c.t("sp.board.name"), bname.clone()),
            (c.t("sp.board.version"), bver.clone()),
            (c.t("sp.board.date"), if date.is_truthy() { c.g.c("fmtBuildDate", &[date]).unwrap_or(JsValue::UNDEFINED) } else { "".into() }),
            (c.t("sp.board.firmware"), fw_ver.as_str().into()),
            (c.t("sp.board.buffer"), if rx.is_truthy() { format!("{} {}", jstr(&rx), c.ts("sp.board.chars")).into() } else { "".into() }),
            (c.t("sp.board.esp"), opt(&bi, "fw")),
        ];
        let rows: Vec<JsValue> = pairs.into_iter().filter(|(_, v)| v.is_truthy()).map(|(label, value)| obj(&[("label", label), ("value", value)])).collect();
        let optv = opt(&bi, "options");
        let ostr = if optv.is_truthy() { jstr(&optv) } else { String::new() };
        let opts: Vec<String> = ostr
            .chars()
            .filter(|ch| OPT_KEYS.contains(*ch))
            .map(|ch| {
                let k = match ch {
                    '$' => "sp.opt.dollar".to_string(),
                    '#' => "sp.opt.hash".to_string(),
                    '*' => "sp.opt.star".to_string(),
                    '+' => "sp.opt.plus".to_string(),
                    _ => format!("sp.opt.{ch}"),
                };
                let v = c.ts(&k);
                if v == k {
                    ch.to_string()
                } else {
                    v
                }
            })
            .collect();
        let opts = opts.join(" · ");
        obj(&[("rows", arr(rows)), ("opts", if opts.is_empty() { JsValue::NULL } else { opts.into() }), ("raw", braw)])
    };
    let mut sections: Vec<JsValue> = vec![];
    if have {
        for g in GROUPS {
            if g == "mks" && (c.is_hal() || !DEFS.iter().any(|d| d.group == "mks" && c.shas(&format!("${}", d.n)))) {
                continue;
            }
            let rows: Vec<JsValue> = DEFS
                .iter()
                .filter(|d| d.group == g)
                .map(|d| {
                    let key = format!("${}", d.n);
                    let labels = labels_of(&opt(&c.hal_get(d.n as f64), "labels"));
                    let f = field_model(c, &key, &c.kind_for(d.n, d.kind), Some(d), labels);
                    row(c, &key, c.t(&format!("set.{}.n", d.n)), c.t(&format!("set.{}.d", d.n)), JsValue::NULL, f, s_or_null(d.unit.map(String::from)), JsValue::NULL, JsValue::NULL)
                })
                .collect();
            sections.push(obj(&[("titleKey", format!("sp.group.{g}").into()), ("title", JsValue::NULL), ("count", JsValue::NULL), ("rows", arr(rows)), ("other", JsValue::NULL)]));
        }
        let others = sort_keys(c.skeys().into_iter().filter(|k| !c.is_known(k)).collect());
        if c.is_hal() && c.hal_loaded() {
            // nach grblHAL-Gruppe ordnen (Reihenfolge des ersten Auftretens, dann nach Nummer sortiert)
            let mut by_group: Vec<(f64, Vec<String>)> = vec![];
            for k in &others {
                let gv = opt(&c.hal_get(key_num(k)), "group");
                let g = if some(&gv) { gv.as_f64().unwrap_or(f64::NAN) } else { -1.0 };
                match by_group.iter_mut().find(|(x, _)| *x == g || (x.is_nan() && g.is_nan())) {
                    Some((_, l)) => l.push(k.clone()),
                    None => by_group.push((g, vec![k.clone()])),
                }
            }
            let order = Array::new();
            for (g, _) in &by_group {
                order.push(&JsValue::from_f64(*g));
            }
            let cmp = Closure::<dyn Fn(JsValue, JsValue) -> f64>::new(|a: JsValue, b: JsValue| a.as_f64().unwrap_or(f64::NAN) - b.as_f64().unwrap_or(f64::NAN));
            let _ = mc(&order, "sort", &[cmp.as_ref().clone()]);
            for gj in order.iter() {
                let g = gj.as_f64().unwrap_or(f64::NAN);
                let keys = by_group.iter().find(|(x, _)| *x == g || (x.is_nan() && g.is_nan())).map(|(_, l)| l.clone()).unwrap_or_default();
                let own_ = if g >= 0.0 { mc(&opt(&c.hal(), "groups"), "get", &[gj.clone()]).unwrap_or(JsValue::UNDEFINED) } else { JsValue::FALSE };
                let rows: Vec<JsValue> = keys
                    .iter()
                    .map(|key| {
                        let n = key_num(key);
                        let s = c.hal_get(n);
                        let cycle = if (44.0..=49.0).contains(&n) { Some(obj(&[("n", JsValue::from_f64(n - 43.0))])) } else { None };
                        let tn = if n == 310.0 || n == 320.0 { 300.0 } else { n };
                        let tn = num_str(tn);
                        let own_name = if cycle.is_some() { c.own("hal.homeCycle.n", cycle.clone()) } else { c.own(&format!("hal.{tn}.n"), None) };
                        let name = own_name.unwrap_or_else(|| {
                                let sn = opt(&s, "name");
                                esc(&if sn.is_truthy() { jstr(&sn) } else { key.clone() }).into()
                            });
                        let desc_key = if cycle.is_some() { "hal.homeCycle.d".to_string() } else { format!("hal.{tn}.d") };
                        let own_desc = c.own(&desc_key, None);
                        let kind: String = if some(&s) {
                            hal_kind(&s).into()
                        } else if numeric(c.sget(key)) {
                            "float".into()
                        } else {
                            "text".into()
                        };
                        let sdesc = opt(&s, "desc");
                        let desc = match &own_desc {
                            Some(v) if v.is_truthy() => v.clone(),
                            _ => JsValue::NULL,
                        };
                        let en = if own_desc.is_none() && sdesc.is_truthy() { sdesc } else { JsValue::NULL };
                        let f = field_model(c, key, &kind, None, labels_of(&opt(&s, "labels")));
                        let unit = opt(&s, "unit");
                        let (mn, mx) = (opt(&s, "min"), opt(&s, "max"));
                        let range = if some(&s) && (mn.is_truthy() || mx.is_truthy()) {
                            c.tw("sp.hal.range", &[("min", if mn.is_truthy() { mn } else { "–".into() }), ("max", if mx.is_truthy() { mx } else { "–".into() })])
                        } else {
                            JsValue::NULL
                        };
                        let reboot = if opt(&s, "reboot").is_truthy() { format!("↻ {}", c.ts("sp.hal.reboot")).into() } else { JsValue::NULL };
                        row(c, key, name, desc, en, f, if unit.is_truthy() { unit } else { JsValue::NULL }, range, reboot)
                    })
                    .collect();
                let own_ok = own_.is_truthy();
                sections.push(obj(&[
                    ("titleKey", if own_ok { JsValue::NULL } else { "sp.group.other".into() }),
                    ("title", if own_ok { own_ } else { JsValue::NULL }),
                    ("count", (keys.len() as u32).into()),
                    ("other", JsValue::NULL),
                    ("rows", arr(rows)),
                ]));
            }
        } else if !others.is_empty() {
            let fw = c.mv("firmware");
            let items: Vec<JsValue> = others
                .iter()
                .map(|k| {
                    let kind = if c.is_secret(k) { "password" } else if numeric(c.sget(k)) { "float" } else { "text" };
                    obj(&[("key", k.as_str().into()), ("changed", c.edited(k).into()), ("f", field_model(c, k, kind, None, vec![]))])
                })
                .collect();
            sections.push(obj(&[
                ("titleKey", "sp.group.other".into()),
                ("title", JsValue::NULL),
                ("count", (others.len() as u32).into()),
                ("rows", arr(vec![])),
                (
                    "other",
                    obj(&[("desc", c.tw("sp.otherDesc", &[("fw", esc(&if fw.is_truthy() { jstr(&fw) } else { "?".into() }).into())])), ("items", arr(items))]),
                ),
            ]));
        }
    }
    let n_edits = c.n_edits() as u32;
    let size = c.ssize();
    let status = if connected {
        if have {
            c.tw("sp.statusData", &[("fw", esc(if fw_ver.is_empty() { "GRBL" } else { &fw_ver }).into()), ("n", size.into())])
        } else {
            c.t("sp.statusNoData")
        }
    } else {
        c.t("sp.statusOffline")
    };
    let axes_rows: Vec<JsValue> = if have {
        AXES[..axes]
            .iter()
            .enumerate()
            .map(|(ai, a)| {
                let cells: Vec<JsValue> = AXIS_BASE
                    .iter()
                    .map(|b| {
                        let key = format!("${}", b + ai as u32);
                        obj(&[("key", key.as_str().into()), ("f", field_model(c, &key, "float", None, vec![]))])
                    })
                    .collect();
                obj(&[("a", (*a).into()), ("cells", arr(cells))])
            })
            .collect()
    } else {
        vec![]
    };
    let steps: JsValue = Object::new().into();
    for (i, a) in AXES.iter().enumerate() {
        set(&steps, a, c.cur(&format!("${}", 100 + i)));
    }
    obj(&[
        ("mode", "grbl".into()),
        ("connected", connected.into()),
        ("busy", c.busy().into()),
        ("haveData", have.into()),
        ("edits", n_edits.into()),
        ("write", c.tw("sp.write", &[("n", n_edits.into())])),
        ("status", status),
        ("board", board),
        ("fluid", (c.mv("firmware") == JsValue::from("FluidNC")).into()),
        ("halNote", if c.is_hal() && have { c.t(if c.hal_loaded() { "sp.hal.note" } else { "sp.hal.notLoaded" }) } else { JsValue::NULL }),
        ("empty", if have { JsValue::NULL } else { c.t(if connected { "sp.emptyConnected" } else { "sp.emptyOffline" }) }),
        ("axes", arr(axes_rows)),
        ("calcAxes", arr(["X", "Y", "Z"].iter().map(|a| JsValue::from(*a)).collect())),
        ("steps", steps),
        ("sections", arr(sections)),
    ])
}

// ---------------------------------------------------------------------
// Zeichnen
// ---------------------------------------------------------------------

fn render(c: &C) {
    let root = mc(&doc(), "getElementById", &["settings-page".into()]).unwrap_or(JsValue::NULL);
    if !root.is_truthy() {
        return;
    }
    // grblHAL-Beschreibungen einmal nachladen (nicht bei K40/Marlin/Ruida)
    let p = c.ms("protocol");
    if !(c.connected() && ["k40", "marlin", "ruida"].contains(&p.as_str())) {
        auto_load_hal(c);
    }
    let data = JSON::stringify(&model(c)).map(|s| jstr(&s.into())).unwrap_or_default();
    let texts: JsValue = Object::new().into();
    for p in ["sp.", "set.on", "set.off"] {
        if let Ok(keys) = c.g.c("keysWithPrefix", &[p.into()]) {
            for k in Array::from(&keys).iter() {
                let ks = jstr(&k);
                set(&texts, &ks, c.t(&ks));
            }
        }
    }
    let texts = stringify(&texts).unwrap_or_default();
    let host: JsValue = Object::new().into();
    let cb = |f: Box<dyn Fn(Vec<JsValue>)>| -> JsValue {
        Closure::<dyn Fn(JsValue, JsValue)>::new(move |a: JsValue, b: JsValue| f(vec![a, b])).into_js_value()
    };
    let c1 = c.clone();
    set(&host, "change", cb(Box::new(move |a| field_change(&c1, &a[0]))));
    let c1 = c.clone();
    set(&host, "read", cb(Box::new(move |_| {
        let c2 = c1.clone();
        go(async move { read_all(&c2).await });
    })));
    let c1 = c.clone();
    set(&host, "write", cb(Box::new(move |_| {
        let c2 = c1.clone();
        go(async move { write_all(&c2).await });
    })));
    let c1 = c.clone();
    set(&host, "discard", cb(Box::new(move |_| {
        c1.s.borrow_mut().edits.clear();
        render(&c1);
    })));
    let c1 = c.clone();
    set(&host, "backup", cb(Box::new(move |_| {
        let c2 = c1.clone();
        go(async move {
            backup(&c2).await;
            Ok(())
        });
    })));
    let c1 = c.clone();
    set(&host, "restore", cb(Box::new(move |_| {
        let c2 = c1.clone();
        go(async move {
            restore(&c2).await;
            Ok(())
        });
    })));
    let c1 = c.clone();
    set(&host, "factory", cb(Box::new(move |_| open_factory_reset(&c1))));
    let c1 = c.clone();
    set(&host, "m503", cb(Box::new(move |_| {
        if let Ok(p) = c1.g.c("send", &["M503".into()]) {
            let c2 = c1.clone();
            go(async move {
                if let Err(e) = aw(p).await {
                    c2.log_err(&e);
                }
                Ok(())
            });
        }
    })));
    let c1 = c.clone();
    set(&host, "calcApply", cb(Box::new(move |a| calc_apply(&c1, &jstr(&a[0]), &a[1]))));
    let c1 = c.clone();
    set(&host, "calcMove", cb(Box::new(move |a| {
        let c2 = c1.clone();
        let (ax, tg) = (jstr(&a[0]), jstr(&a[1]));
        go(async move {
            calc_move(&c2, &ax, &tg).await;
            Ok(())
        });
    })));
    // wie vorher (loadRustUi().then): erst nach dem laufenden Ereignis neu aufbauen
    let Ok(el) = root.dyn_into::<web_sys::HtmlElement>() else { return };
    let later = Closure::once_into_js(move |_v: JsValue| {
        let _ = crate::settingsw::mount_settings_page(el, &texts, &data, host);
    });
    let _ = mc(&Promise::resolve(&JsValue::UNDEFINED).into(), "then", &[later]);
}

/// Kann grblHAL jetzt nach den Beschreibungen gefragt werden? Nicht während einer Referenzfahrt oder Bewegung
fn hal_ready(c: &Ctx) -> bool {
    let s = opt(&c.mv("status"), "state");
    (!s.is_truthy() || s == JsValue::from("Idle") || s == JsValue::from("Alarm")) && c.mv("homeState") != JsValue::from("pending")
}

/// grblHAL ohne Beschreibungen: einmal selbst nachladen
fn auto_load_hal(c: &C) {
    let id = c.active_id();
    if c.is_hal() && c.connected() && c.ssize() > 0.0 && !c.hal_loaded() && !c.busy() && !c.job_active() && hal_ready(c) && !c.s.borrow().hal_tried.contains(&id) {
        c.s.borrow_mut().hal_tried.insert(id);
        let c1 = c.clone();
        set_timeout(
            move || {
                if c1.busy() || !c1.connected() {
                    return;
                }
                if !hal_ready(&c1) {
                    let id = c1.active_id();
                    c1.s.borrow_mut().hal_tried.remove(&id);
                    return;
                }
                c1.set_busy(true);
                render(&c1);
                let c2 = c1.clone();
                go(async move {
                    let r = load_hal_details(&c2).await;
                    c2.set_busy(false);
                    render(&c2);
                    r
                });
            },
            50,
        );
    }
}

/// grblHAL nach seinen Einstellungen fragen (Gruppen, Arten, Beschreibungen)
async fn load_hal_details(c: &C) -> R<()> {
    c.g.c("resetHal", &[])?;
    c.g.c("startHalRecord", &[])?;
    for cmd in ["$EG", "$ES", "$ESG"] {
        let r = aw(c.g.c("sendAndWait", &[cmd.into(), 10000.into(), true.into()])?).await?;
        if !pget(&r, "ok")?.is_truthy() && cmd == "$ES" && c.hal_size() == 0.0 {
            break; // ältere grblHAL-Version ohne $ES
        }
    }
    c.g.c("flushHal", &[])?;
    let rec = c.g.c("takeHalRecord", &[])?;
    c.g.c("halInfoNow", &[rec])?;
    let loaded = c.hal_size() > 0.0;
    set(&c.hal(), "loaded", loaded);
    if !loaded && !hal_ready(c) {
        let id = c.active_id();
        c.s.borrow_mut().hal_tried.remove(&id);
        return Ok(());
    }
    c.log(if loaded { c.tw("sp.hal.loaded", &[("n", c.hal_size().into())]) } else { c.t("sp.hal.failed") });
    Ok(())
}

// ---------------------------------------------------------------------
// Bedienung
// ---------------------------------------------------------------------

fn normalize(v: &str) -> String {
    let n = parse_float(v);
    if n.is_finite() {
        num_str(n)
    } else {
        jtrim(v).to_string()
    }
}
fn set_edit(c: &Ctx, key: &str, value: &str) {
    let same = c.sget(key).is_some_and(|o| normalize(&o) == normalize(value));
    let mut s = c.s.borrow_mut();
    if same {
        s.edits.remove(key);
    } else {
        s.edits.insert(key.to_string(), value.to_string());
    }
}

/// Feld geändert (data-key/-kind/-bit am Feld)
fn field_change(c: &C, inp: &JsValue) {
    let ds = opt(inp, "dataset");
    let key = jstr(&opt(&ds, "key"));
    let kind = jstr(&opt(&ds, "kind"));
    let checked = opt(inp, "checked").is_truthy();
    let value = jstr(&opt(inp, "value"));
    match kind.as_str() {
        "bool" => set_edit(c, &key, if checked { "1" } else { "0" }),
        "enum" => set_edit(c, &key, &value),
        "text" => {
            let v = jtrim(&value);
            if v.is_empty() {
                set(inp, "value", c.cur(&key));
                return;
            }
            set_edit(c, &key, v);
        }
        "mask" => {
            let m = bits_of(&c.cur(&key));
            let sh = (to_i32(parse_int(&jstr(&opt(&ds, "bit")))) as u32) & 31;
            let bit = 1i32 << sh;
            let m = if checked { m | bit } else { m & !bit };
            set_edit(c, &key, &m.to_string());
        }
        _ => {
            let v = jtrim(&value).replacen(',', ".", 1);
            if v.is_empty() || !parse_float(&v).is_finite() {
                set(inp, "value", c.cur(&key));
                return;
            }
            set_edit(c, &key, &v);
        }
    }
    render(c);
}

/// Rechner: neuen Schritte/mm-Wert als Änderung übernehmen
fn calc_apply(c: &C, key: &str, v: &JsValue) {
    set_edit(c, key, &jstr(v));
    render(c);
    c.log(c.tw("sp.calc.applied", &[("key", key.into()), ("v", v.clone())]));
}

/// Rechner: Soll-Strecke fahren (nach Rückfrage, nur wenn die Maschine Befehle annimmt)
async fn calc_move(c: &C, axis: &str, target: &str) {
    if !c.can_command() {
        c.log(c.t("conn.connectFirst"));
        return;
    }
    let d = parse_float(target);
    if !(d > 0.0) {
        return;
    }
    if !c.confirm(c.tw("sp.calc.confirmMove", &[("a", axis.into()), ("d", d.into())])) {
        return;
    }
    let line = format!("$J=G21 G91 {axis}{} F500", num_str(d));
    let r = match c.g.c("send", &[line.into()]) {
        Ok(p) => aw(p).await,
        Err(e) => Err(e),
    };
    if let Err(e) = r {
        c.log_err(&e);
    }
}

async fn read_all(c: &C) -> R<()> {
    if !c.connected() {
        return Ok(());
    }
    c.set_busy(true);
    render(c);
    let res = aw(c.g.c("sendAndWait", &["$$".into(), 8000.into()])?).await?;
    if pget(&res, "ok")?.is_truthy() || c.ssize() > 0.0 {
        c.log(c.tw("sp.readOk", &[("n", c.ssize().into())]));
    } else {
        c.log(c.t("sp.readFailed"));
    }
    // grblHAL: einmal je Verbindung die Beschreibungen holen
    if c.is_hal() && !c.hal_loaded() && c.ssize() > 0.0 && hal_ready(c) {
        load_hal_details(c).await?;
    }
    c.set_busy(false);
    render(c);
    Ok(())
}

fn code_positive(code: &JsValue) -> bool {
    !code.is_undefined() && code.gt(&JsValue::from(0))
}

async fn write_all(c: &C) -> R<()> {
    if c.n_edits() == 0 || !c.connected() {
        return Ok(());
    }
    if !c.can_command() {
        c.log(c.t("m.why.job running"));
        return Ok(());
    }
    if !c.confirm(c.tw("sp.confirmWrite", &[("n", (c.n_edits() as u32).into())])) {
        return Ok(());
    }
    c.set_busy(true);
    render(c);
    let keys = sort_keys(c.s.borrow().edits.keys().cloned().collect());
    let mut unsure: Vec<(String, String)> = vec![];
    let (mut ok, mut failed) = (0u32, 0u32);
    for key in keys {
        // inzwischen verworfen (andere Maschine, getrennt, Wert zurückgesetzt): nicht schicken – früher ging „$n=undefined“ raus
        let Some(v) = c.s.borrow().edits.get(&key).cloned() else { continue };
        let r = aw(c.g.c("sendAndWait", &[format!("{key}={v}").into(), 4000.into()])?).await?;
        let code = pget(&r, "code")?;
        if pget(&r, "ok")?.is_truthy() {
            ok += 1;
            c.s.borrow_mut().edits.remove(&key);
        } else if code_positive(&code) {
            failed += 1;
            let text = c.g.c("errorText", &[code])?;
            c.log(c.tw("sp.writeFailed", &[("key", key.as_str().into()), ("v", v.as_str().into()), ("text", text)]));
        } else {
            unsure.push((key, v)); // keine Antwort – nach dem Zurücklesen prüfen
        }
    }
    c.set_busy(false);
    // Zurücklesen: was wirklich auf der Maschine steht, zählt
    read_all(c).await?;
    for (key, v) in unsure {
        if c.sget(&key).is_some_and(|now| normalize(&now) == normalize(&v)) {
            ok += 1;
            c.s.borrow_mut().edits.remove(&key);
        } else {
            failed += 1;
            c.log(c.tw("sp.writeFailed", &[("key", key.as_str().into()), ("v", v.as_str().into()), ("text", c.t("sp.noAnswer"))]));
        }
    }
    c.log(c.tw("sp.written", &[("ok", ok.into()), ("failed", failed.into())]));
    render(c);
    Ok(())
}

async fn backup_inner(c: &C) -> R<bool> {
    let fw = c.mv("firmware");
    let fwl = if fw.is_truthy() { jstr(&fw) } else { "grbl".into() }.to_lowercase();
    let filters = arr(vec![obj(&[("name", "Text".into()), ("extensions", arr(vec!["txt".into(), "nc".into()]))])]);
    let p = aw(c.g.c("save", &[obj(&[("title", c.t("sp.backup")), ("defaultPath", format!("grbl-settings-{fwl}.txt").into()), ("filters", filters)])])?).await?;
    if !p.is_truthy() {
        return Ok(false);
    }
    let keys = sort_keys(c.skeys());
    let now = jstr(&js_sys::Date::new_0().to_iso_string().into());
    let mut text = format!("; CNC Craft – {} {} – {now}\n", c.ms("firmware"), c.ms("version"));
    text += &keys.iter().map(|k| format!("{k}={}", c.sget(k).unwrap_or_else(|| "undefined".into()))).collect::<Vec<_>>().join("\n");
    text.push('\n');
    let bytes = js_sys::Uint8Array::from(text.as_bytes());
    let ps = jstr(&p);
    aw(c.g.c("writeFile", &[ps.as_str().into(), bytes.into()])?).await?;
    c.log(c.tw("sp.backupSaved", &[("p", ps.into())]));
    Ok(true)
}
async fn backup(c: &C) -> bool {
    match backup_inner(c).await {
        Ok(b) => b,
        Err(e) => {
            c.log_err(&e);
            false
        }
    }
}

// ---------------------------------------------------------------------
// Werkseinstellung (GRBL 1.1, grblHAL, Grbl_ESP32 / MKS, FluidNC)
//   $RST=$  alle $-Einstellungen auf die Werte der Firmware
//   $RST=#  Nullpunkte G54–G59, G28/G30, G92 und Werkzeuglänge löschen
//   $RST=*  beides (bei ESP32-Boards zusätzlich die WLAN-Zugangsdaten)
// ---------------------------------------------------------------------

fn is_esp32_board(c: &Ctx) -> bool {
    let info = c.mv("info");
    let or_empty = |v: JsValue| if v.is_truthy() { jstr(&v) } else { String::new() };
    let s = format!("{} {} {} {}", c.ms("firmware"), c.ms("version"), or_empty(opt(&info, "name")), or_empty(opt(&info, "fw"))).to_ascii_lowercase();
    ["fluidnc", "esp32", "mks", "dlc32"].iter().any(|w| s.contains(w)) || c.ms("port").starts_with("tcp://")
}

fn open_factory_reset(c: &C) {
    if !c.connected() {
        return;
    }
    if !c.can_command() || c.job_active() {
        c.log(c.t("m.why.job running"));
        return;
    }
    let data = obj(&[
        ("esp", is_esp32_board(c).into()),
        ("viaWifi", c.ms("port").starts_with("tcp://").into()),
        ("haveData", (c.ssize() > 0.0).into()),
        ("fluid", (c.mv("firmware") == JsValue::from("FluidNC")).into()),
    ]);
    let texts: JsValue = Object::new().into();
    if let Ok(keys) = c.g.c("keysWithPrefix", &["sp.rst.".into()]) {
        for k in Array::from(&keys).iter() {
            let ks = jstr(&k);
            set(&texts, &ks, c.t(&ks));
        }
    }
    let host: JsValue = Object::new().into();
    let c1 = c.clone();
    let go_cb = Closure::<dyn Fn(JsValue, JsValue)>::new(move |k: JsValue, want: JsValue| {
        let c2 = c1.clone();
        let k = jstr(&k);
        let want = want.is_truthy();
        go(async move { factory_go(&c2, &k, want).await });
    });
    set(&host, "go", go_cb.into_js_value());
    let (texts, data) = (stringify(&texts).unwrap_or_default(), stringify(&data).unwrap_or_default());
    // wie vorher (loadRustUi().then): erst nach dem Klick öffnen, nicht im Besitz des Reiters (der beim Neuzeichnen verschwindet)
    let later = Closure::once_into_js(move |_v: JsValue| {
        let _ = crate::settingsw::open_sp_reset(&texts, &data, host);
    });
    let _ = mc(&Promise::resolve(&JsValue::UNDEFINED).into(), "then", &[later]);
}

/// Werkseinstellung: nachfragen, sichern (wenn gewünscht), Fenster schließen, zurücksetzen
async fn factory_go(c: &C, k: &str, want_backup: bool) -> R<()> {
    let o = match k {
        "$" => "1",
        "#" => "2",
        _ => "3",
    };
    if !c.confirm(c.tw("sp.rst.confirm", &[("what", c.t(&format!("sp.rst.o{o}")))])) {
        return Ok(());
    }
    if want_backup && k != "#" {
        // ohne gespeicherte Sicherung kein Zurücksetzen (Abbrechen im Speichern-Dialog = abbrechen)
        if !backup(c).await {
            c.log(c.t("sp.rst.noBackup"));
            return Ok(());
        }
    }
    crate::settingsw::close_sp_reset();
    factory_reset(c, k).await
}

async fn factory_reset(c: &C, k: &str) -> R<()> {
    if !c.connected() {
        return Ok(());
    }
    c.set_busy(true);
    render(c);
    let cmd = format!("$RST={k}");
    c.log(c.tw("sp.rst.running", &[("cmd", cmd.as_str().into())]));
    let r = aw(c.g.c("sendAndWait", &[cmd.as_str().into(), 8000.into()])?).await?;
    c.set_busy(false);
    let code = pget(&r, "code")?;
    if !pget(&r, "ok")?.is_truthy() && code_positive(&code) {
        let text = c.g.c("errorText", &[code])?;
        c.log(c.tw("sp.rst.failed", &[("text", text)]));
        render(c);
        return Ok(());
    }
    c.s.borrow_mut().edits.clear();
    c.log(c.t(if k == "#" { "sp.rst.doneOffsets" } else { "sp.rst.done" }));
    if k != "#" {
        mc(&c.settings(), "clear", &[])?;
        sleep(600).await;
        if c.connected() {
            read_all(c).await?;
        }
    }
    render(c);
    Ok(())
}

/// Zeile einer Sicherung: /^(\$\d+)\s*=\s*([-\d.]+)/ (nach trim)
fn restore_line(line: &str) -> Option<(String, String)> {
    let s = jtrim(line);
    let c: Vec<char> = s.chars().collect();
    if c.first() != Some(&'$') {
        return None;
    }
    let mut i = 1;
    while i < c.len() && c[i].is_ascii_digit() {
        i += 1;
    }
    if i == 1 {
        return None;
    }
    let key: String = c[..i].iter().collect();
    while i < c.len() && js_ws(c[i]) {
        i += 1;
    }
    if c.get(i) != Some(&'=') {
        return None;
    }
    i += 1;
    while i < c.len() && js_ws(c[i]) {
        i += 1;
    }
    let st = i;
    while i < c.len() && (c[i] == '-' || c[i] == '.' || c[i].is_ascii_digit()) {
        i += 1;
    }
    if i == st {
        return None;
    }
    Some((key, c[st..i].iter().collect()))
}

async fn restore_inner(c: &C) -> R<()> {
    let filters = arr(vec![obj(&[("name", "Text".into()), ("extensions", arr(vec!["txt".into(), "nc".into(), "gcode".into()]))])]);
    let p = aw(c.g.c("open", &[obj(&[("multiple", false.into()), ("directory", false.into()), ("title", c.t("sp.restore")), ("filters", filters)])])?).await?;
    if !p.is_truthy() {
        return Ok(());
    }
    let path = if p.is_object() { pget(&p, "path")? } else { p };
    let text = jstr(&aw(c.g.c("readTextFile", &[jstr(&path).into()])?).await?);
    let mut n = 0u32;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some((key, v)) = restore_line(line) else { continue };
        if !c.shas(&key) {
            continue;
        }
        set_edit(c, &key, &v);
        n += 1;
    }
    c.log(c.tw("sp.restoreLoaded", &[("n", n.into()), ("changed", (c.n_edits() as u32).into())]));
    render(c);
    Ok(())
}
async fn restore(c: &C) {
    if let Err(e) = restore_inner(c).await {
        c.log_err(&e);
    }
}

// ---------------------------------------------------------------------
// Start
// ---------------------------------------------------------------------

fn on_event(c: &C, e: &JsValue) {
    let d = opt(e, "detail");
    let d = if d.is_truthy() { d } else { Object::new().into() };
    let ty = jstr(&opt(&d, "type"));
    let data = opt(&d, "data");
    match ty.as_str() {
        "setting" | "info" => {
            // viele Zeilen hintereinander -> nur einmal neu zeichnen
            clear_timeout(c.s.borrow().pending);
            let c1 = c.clone();
            let id = set_timeout(move || render(&c1), if ty == "setting" { 120 } else { 150 });
            c.s.borrow_mut().pending = id;
        }
        "switched" => {
            // andere Maschine ausgewählt: Änderungen und grblHAL-Infos gehörten zur alten
            c.s.borrow_mut().edits.clear();
            let id = opt(&data, "id");
            let to = if id.is_truthy() { id } else { c.active_id().into() };
            let _ = c.g.c("swapHal", &[opt(&data, "from"), to]);
            render(c);
        }
        "welcome" => {
            let _ = c.g.c("resetHal", &[]);
            let id = c.active_id();
            c.s.borrow_mut().hal_tried.remove(&id); // neue Verbindung: Beschreibungen neu holen
            // Beim Verbinden gleich lesen (kurz warten, bis $I durch ist)
            let now = js_sys::Date::now();
            if c.mv("protocol") == JsValue::from("grbl") && now - c.s.borrow().auto_read_at > 5000.0 {
                c.s.borrow_mut().auto_read_at = now;
                let c1 = c.clone();
                set_timeout(
                    move || {
                        if c1.connected() && !c1.job_active() && !c1.busy() {
                            let c2 = c1.clone();
                            go(async move { read_all(&c2).await });
                        }
                    },
                    700,
                );
            }
            render(c);
        }
        "state" => auto_load_hal(c),
        "connected" | "disconnected" => {
            if ty == "disconnected" {
                c.s.borrow_mut().edits.clear();
                let _ = c.g.c("resetHal", &[]);
            }
            render(c);
        }
        _ => {}
    }
}

/// Reiter starten: hört auf Meldungen der Maschine und auf den Sprachwechsel
#[wasm_bindgen]
pub fn sp_init(host: JsValue, log: JsValue) -> Result<(), JsValue> {
    let ev = jstr(&pget(&host, "MACHINE_EVENT")?);
    let c: C = Rc::new(Ctx { g: G(host), log, s: RefCell::new(St::default()) });
    let c1 = c.clone();
    let on = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| on_event(&c1, &e));
    let w = win();
    mc(&w, "addEventListener", &[ev.into(), on.into_js_value()])?;
    let c1 = c.clone();
    let lang = Closure::<dyn Fn(JsValue)>::new(move |_e: JsValue| render(&c1));
    mc(&w, "addEventListener", &["cnc-language-changed".into(), lang.into_js_value()])?;
    render(&c);
    Ok(())
}
