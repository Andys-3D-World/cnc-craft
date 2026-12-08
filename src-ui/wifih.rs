//! WLAN EINRICHTEN: ABLAUF IN RUST – vorher src/ui/wifiSetup.ts.
//!
//! Board erkennen/wählen, Felder prüfen (Plan aus wifiCodec → src-wasm/wifiplan.rs), WLANs suchen ([ESP410], bei
//! grblHAL über die Weboberfläche), Zustand lesen ($I, [ESP110]/[ESP111]), eigenes WLAN einschalten, Weboberfläche
//! anpingen ([ESP800]), Senden (Leitung oder Weboberfläche), Neustart. Das Fenster zeichnet wifiw.rs.
//! Das Passwort steht nie im Stand fürs Fenster, nie in der Konsole und nie in einer Fehlermeldung: Zeilen mit Geheimnis
//! erscheinen als „wifi.logSecret“ bzw. maskiert (••••••••), gesendet wird über die Leitung immer „quiet“.
//! host: t, machine, sendAndWait, MACHINE_EVENT, invoke(cmd, args), wifiFirmware, isMksWifi, analyze, planWifi,
//! parseApList, signalBars, hostSlug, isDefaultHost, hostLine.
use crate::edcmd::{doc, global_fn, go, jstr};
use crate::fixw::obj;
use crate::flinsp::js_ws;
use crate::gglue::*;
use js_sys::{Array, Promise, JSON};
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const KEY_HOST: &str = "cnc_craft_wifi_web_host";
const KEY_BOARD: &str = "cnc_craft_wifi_board";
const BOARD_CHOICES: [&str; 5] = ["auto", "mks", "esp32", "fluidnc", "grblhal"];
/// Adresse, unter der das Board sein eigenes WLAN aufmacht
const BOARD_AP_IP: &str = "192.168.4.1";

#[derive(Serialize, Clone, Default)]
struct Cls {
    cls: String,
    text: String,
}
fn cls(c: &str, t: impl Into<String>) -> Cls {
    Cls { cls: c.into(), text: t.into() }
}
#[derive(Serialize, Clone, Default)]
struct Check {
    chips: Option<Vec<Cls>>,
    line: Option<Cls>,
    notes: Vec<String>,
}
#[derive(Serialize, Clone)]
struct Guide {
    full: bool,
    title: String,
    now: Cls,
    steps: Vec<String>,
    btn: String,
    tip: String,
}
#[derive(Serialize, Clone)]
struct Ap {
    ssid: String,
    tip: String,
    bars: String,
    lock: String,
}
#[derive(Serialize, Clone, Default)]
struct Aps {
    busy: String,
    list: Vec<Ap>,
    note: String,
}
#[derive(Serialize, Clone, Default)]
struct Res {
    cls: String,
    text: String,
    btn: String,
    join: Option<Cls>,
}
#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Model {
    check: Check,
    hint: Cls,
    guide: Option<Guide>,
    guide_shown: bool,
    host_row: bool,
    ping: Cls,
    cmds: String,
    send: bool,
    scan_busy: bool,
    scan_shown: bool,
    aps_shown: bool,
    aps: Aps,
    result: Res,
}

#[derive(Clone)]
struct BoardWifi {
    mode: String,
    ip: String,
    ap_name: String,
}

fn js_string(v: &JsValue) -> String {
    fcall(&global_fn("String").into(), &JsValue::NULL, &[v.clone()], "String").map(|s| jstr(&s)).unwrap_or_default()
}
fn jerr(msg: &str) -> JsValue {
    js_sys::Error::new(msg).into()
}
fn some(v: &JsValue) -> bool {
    !v.is_null() && !v.is_undefined()
}
/// v?.k
fn opt(v: &JsValue, k: &str) -> JsValue {
    if v.is_object() || v.is_function() {
        pget(v, k).unwrap_or(JsValue::UNDEFINED)
    } else if some(v) {
        // Grundwerte (Text, Zahl): Eigenschaften wie in JS über ein Objekt
        pget(&js_sys::Object::from(v.clone()).into(), k).unwrap_or(JsValue::UNDEFINED)
    } else {
        JsValue::UNDEFINED
    }
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}
fn win() -> JsValue {
    web_sys::window().map(JsValue::from).unwrap_or(JsValue::UNDEFINED)
}
fn jtrim(s: &str) -> &str {
    s.trim_matches(js_ws)
}
async fn sleep(ms: f64) {
    let p = Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms as i32);
        }
    });
    let _ = JsFuture::from(p).await;
}
async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}

// ---------------------------------------------------------------------
// Texte der Board-Antworten lesen (wie die regulären Ausdrücke im alten Teil)
// ---------------------------------------------------------------------

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
fn ci_at(s: &[char], i: usize, p: &str) -> bool {
    let p: Vec<char> = p.chars().collect();
    i + p.len() <= s.len() && s[i..i + p.len()].iter().zip(&p).all(|(a, b)| a.eq_ignore_ascii_case(b))
}
fn cs_at(s: &[char], i: usize, p: &str) -> bool {
    let p: Vec<char> = p.chars().collect();
    i + p.len() <= s.len() && s[i..i + p.len()] == p[..]
}
fn skip_ws(s: &[char], mut i: usize) -> usize {
    while i < s.len() && js_ws(s[i]) {
        i += 1;
    }
    i
}
/// `\d{1,3}(?:\.\d{1,3}){3}` ab i (gierig) → Ende
fn ip_at(s: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    for k in 0..4 {
        if k > 0 {
            if j < s.len() && s[j] == '.' {
                j += 1;
            } else {
                return None;
            }
        }
        let st = j;
        while j < s.len() && j - st < 3 && s[j].is_ascii_digit() {
            j += 1;
        }
        if j == st {
            return None;
        }
    }
    Some(j)
}
fn line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// IP aus der $I-Antwort von grblHAL (Heimnetz-IP bevorzugt, 0.0.0.0 = noch keine)
/// `/\b(AP\s*)?IP\s*[:=]\s*(\d{1,3}(?:\.\d{1,3}){3})/i`
fn hal_ip(lines: &[String]) -> String {
    let mut ap = String::new();
    for l in lines {
        let s: Vec<char> = l.chars().collect();
        let mut hit: Option<(bool, String)> = None;
        'pos: for i in 0..s.len() {
            if i > 0 && is_word(s[i - 1]) {
                continue;
            }
            for with_ap in [true, false] {
                let mut j = i;
                if with_ap {
                    if !ci_at(&s, j, "AP") {
                        continue;
                    }
                    j = skip_ws(&s, j + 2);
                }
                if !ci_at(&s, j, "IP") {
                    continue;
                }
                j = skip_ws(&s, j + 2);
                if j < s.len() && (s[j] == ':' || s[j] == '=') {
                    j = skip_ws(&s, j + 1);
                } else {
                    continue;
                }
                if let Some(e) = ip_at(&s, j) {
                    hit = Some((with_ap, s[j..e].iter().collect()));
                    break 'pos;
                }
            }
        }
        let Some((with_ap, ip)) = hit else { continue };
        if ip == "0.0.0.0" {
            continue;
        }
        if with_ap || ip == BOARD_AP_IP {
            if ap.is_empty() {
                ap = ip;
            }
        } else {
            return ip;
        }
    }
    ap
}

/// Was macht das WLAN des Boards gerade? ($I: [MSG:Mode=STA:SSID=…:Status=Connected:IP=…])
fn parse_wifi_info(lines: &[String]) -> Option<BoardWifi> {
    let mut res: Option<BoardWifi> = None;
    for l in lines {
        let s: Vec<char> = l.chars().collect();
        // /Mode=(STA|AP)\b(.*)/i
        let mut m: Option<(String, Vec<char>)> = None;
        for i in 0..s.len() {
            if !ci_at(&s, i, "Mode=") {
                continue;
            }
            let j = i + 5;
            let alt = if ci_at(&s, j, "STA") && (j + 3 >= s.len() || !is_word(s[j + 3])) {
                Some(3)
            } else if ci_at(&s, j, "AP") && (j + 2 >= s.len() || !is_word(s[j + 2])) {
                Some(2)
            } else {
                None
            };
            if let Some(n) = alt {
                let rest: Vec<char> = s[j + n..].iter().copied().take_while(|c| !line_term(*c)).collect();
                m = Some((s[j..j + n].iter().collect::<String>().to_uppercase(), rest));
                break;
            }
        }
        let Some((mode, r)) = m else { continue };
        // /IP=(\d{1,3}(?:\.\d{1,3}){3})/
        let mut ip = String::new();
        for i in 0..r.len() {
            if cs_at(&r, i, "IP=") {
                if let Some(e) = ip_at(&r, i + 3) {
                    ip = r[i + 3..e].iter().collect();
                    break;
                }
            }
        }
        // /:SS[DI]{2}=([^:\]]*)/i
        let mut name = String::new();
        for i in 0..r.len() {
            if ci_at(&r, i, ":SS")
                && i + 5 < r.len()
                && "DIdi".contains(r[i + 3])
                && "DIdi".contains(r[i + 4])
                && r[i + 5] == '='
            {
                name = r[i + 6..].iter().take_while(|c| **c != ':' && **c != ']').collect();
                break;
            }
        }
        // !/Status=Not/i
        let connected = !(0..r.len()).any(|i| ci_at(&r, i, "Status=Not"));
        if mode == "STA" && connected && !ip.is_empty() && ip != "0.0.0.0" {
            return Some(BoardWifi { mode, ip, ap_name: res.map(|x| x.ap_name).unwrap_or_default() });
        }
        if mode == "AP" {
            res = Some(BoardWifi { mode, ip: if ip.is_empty() { BOARD_AP_IP.into() } else { ip }, ap_name: name });
        } else if res.is_none() {
            res = Some(BoardWifi { mode, ip: String::new(), ap_name: String::new() });
        }
    }
    res
}
/// `/(?:ESP110|Radio\/Mode|WiFi\/Mode)\s*=\s*(\S+)/i` → Gruppe 1
fn pick_mode(lines: &[String]) -> String {
    for l in lines {
        let s: Vec<char> = l.chars().collect();
        for i in 0..s.len() {
            for alt in ["ESP110", "Radio/Mode", "WiFi/Mode"] {
                if !ci_at(&s, i, alt) {
                    continue;
                }
                let mut j = skip_ws(&s, i + alt.chars().count());
                if j < s.len() && s[j] == '=' {
                    j = skip_ws(&s, j + 1);
                    let v: String = s[j..].iter().take_while(|c| !js_ws(**c)).collect();
                    if !v.is_empty() {
                        return jtrim(&v).to_string();
                    }
                }
            }
        }
    }
    String::new()
}
/// `/^(?:IP:?\s*)?(\d{1,3}(?:\.\d{1,3}){3})$/` → Gruppe 1
fn pick_ip(lines: &[String]) -> String {
    for l in lines {
        let s: Vec<char> = l.chars().collect();
        let mut starts = vec![];
        if cs_at(&s, 0, "IP") {
            let mut j = 2;
            if j < s.len() && s[j] == ':' {
                j += 1;
            }
            starts.push(skip_ws(&s, j));
        }
        starts.push(0);
        for st in starts {
            if let Some(e) = ip_at(&s, st) {
                if e == s.len() {
                    return s[st..e].iter().collect();
                }
            }
        }
    }
    String::new()
}
/// `l.replace(/(Password=|\]|=)(.*)$/, a + "••••••••")` – Geheimnis nie zeigen
fn mask(l: &str) -> String {
    let s: Vec<char> = l.chars().collect();
    for i in 0..s.len() {
        for alt in ["Password=", "]", "="] {
            if cs_at(&s, i, alt) {
                let after = i + alt.chars().count();
                if !s[after..].iter().any(|c| line_term(*c)) {
                    return format!("{}{}••••••••", s[..i].iter().collect::<String>(), alt);
                }
            }
        }
    }
    l.to_string()
}

// ---------------------------------------------------------------------
// Maschine
// ---------------------------------------------------------------------

struct Hx {
    g: G,
    ev: String,
}
impl Hx {
    fn m(&self, k: &str) -> JsValue {
        pget(&self.g.v("machine"), k).unwrap_or(JsValue::UNDEFINED)
    }
    fn connected(&self) -> bool {
        self.m("connected").is_truthy()
    }
    fn setting(&self, k: &str) -> JsValue {
        mc(&self.m("settings"), "get", &[k.into()]).unwrap_or(JsValue::UNDEFINED)
    }
    fn has_setting(&self, k: &str) -> bool {
        mc(&self.m("settings"), "has", &[k.into()]).map(|v| v.is_truthy()).unwrap_or(false)
    }
    fn t(&self, k: &str) -> String {
        self.g.t(k).map(|v| js_string(&v)).unwrap_or_default()
    }
    fn tw(&self, k: &str, kv: &[(&str, JsValue)]) -> String {
        self.g.tw(k, kv).map(|v| js_string(&v)).unwrap_or_default()
    }
    /// Verbunden über WLAN? Dann ist die Weboberfläche unter derselben IP
    fn tcp_host(&self) -> String {
        let p = js_string(&self.m("port"));
        let Some(rest) = p.strip_prefix("tcp://") else { return String::new() };
        if let Some(i) = rest.rfind(':') {
            let tail = &rest[i + 1..];
            if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
                return rest[..i].to_string();
            }
        }
        rest.to_string()
    }
    fn default_host(&self) -> String {
        let h = self.tcp_host();
        if h.is_empty() {
            BOARD_AP_IP.into()
        } else {
            h
        }
    }
    fn fw(&self) -> String {
        self.g.c("wifiFirmware", &[]).map(|v| js_string(&v)).unwrap_or_else(|_| "none".into())
    }
    fn detect(&self) -> String {
        let fw = self.fw();
        if fw == "esp32" {
            return if self.g.c("isMksWifi", &[]).map(|v| v.is_truthy()).unwrap_or(false) { "mks".into() } else { "esp32".into() };
        }
        fw
    }
    /// Gewählt oder erkannt -> Firmware-Art + MKS-Nummern ja/nein
    fn resolve(&self, choice: &str) -> (String, bool) {
        let b = if choice == "auto" { self.detect() } else { choice.to_string() };
        match b.as_str() {
            "none" => ("none".into(), false),
            "mks" => ("esp32".into(), true),
            _ => (b, false),
        }
    }
    async fn send_and_wait(&self, line: &str, ms: f64, quiet: bool) -> R<JsValue> {
        aw(self.g.c("sendAndWait", &[line.into(), ms.into(), quiet.into()])?).await
    }
    async fn web(&self, host: &str, command: &str) -> R<JsValue> {
        aw(self.g.c("invoke", &["esp_web_command".into(), obj(&[("host", host.into()), ("command", command.into())])])?).await
    }
    /// horcht auf Maschinen-Ereignisse, bis das Ergebnis fallen gelassen wird
    fn grab(&self, f: impl Fn(&JsValue) + 'static) -> Grab {
        let cb = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| {
            let d = opt(&e, "detail");
            f(&d);
        })
        .into_js_value();
        let _ = mc(&win(), "addEventListener", &[self.ev.as_str().into(), cb.clone()]);
        Grab { ev: self.ev.clone(), cb }
    }
    /// Befehl über die Leitung schicken und die Antwortzeilen einsammeln
    async fn ask(&self, cmd: &str) -> Vec<String> {
        let lines = Rc::new(RefCell::new(Vec::<String>::new()));
        let l2 = lines.clone();
        let g = self.grab(move |d| {
            let ty = opt(d, "type");
            let data = opt(d, "data");
            let txt = if ty == JsValue::from("text") {
                let t = opt(&data, "text");
                if t.is_truthy() {
                    js_string(&t)
                } else {
                    String::new()
                }
            } else if ty == JsValue::from("setting") {
                format!("{}={}", js_string(&opt(&data, "key")), js_string(&opt(&data, "value")))
            } else {
                String::new()
            };
            if !txt.is_empty() {
                l2.borrow_mut().push(jtrim(&txt).to_string());
            }
        });
        if self.send_and_wait(cmd, 3000.0, true).await.is_ok() {
            sleep(150.0).await;
        }
        drop(g);
        let v = lines.borrow().clone();
        v
    }
    async fn read_board_wifi(&self, fw: &str) -> BoardWifi {
        if fw == "esp32" {
            if let Some(r) = parse_wifi_info(&self.ask("$I").await) {
                return r;
            }
        }
        let mode = pick_mode(&self.ask("[ESP110]").await);
        let ip = pick_ip(&self.ask("[ESP111]").await);
        BoardWifi { mode: mode.to_uppercase(), ip: if ip == "0.0.0.0" { String::new() } else { ip }, ap_name: String::new() }
    }
    fn parse_aps(&self, lines: JsValue) -> R<Vec<JsValue>> {
        Ok(items(&self.g.c("parseApList", &[lines])?)?.iter().collect())
    }
    /// Das Board nach WLANs in der Nähe suchen lassen ([ESP410]); erster Aufruf liefert oft noch nichts
    async fn scan(&self, cancelled: &dyn Fn() -> bool, fw: &str) -> R<Vec<JsValue>> {
        if fw == "grblhal" {
            return self.scan_hal(cancelled).await;
        }
        for _ in 0..4 {
            if cancelled() || !self.connected() {
                return Ok(vec![]);
            }
            let lines = Rc::new(RefCell::new(Vec::<String>::new()));
            let l2 = lines.clone();
            let g = self.grab(move |d| {
                let data = opt(d, "data");
                let t = opt(&data, "text");
                if opt(d, "type") == JsValue::from("text") && t.is_truthy() {
                    l2.borrow_mut().push(js_string(&t));
                }
            });
            let r: R<()> = async {
                let a = self.send_and_wait("[ESP410]", 12000.0, true).await?;
                sleep(400.0).await; // Rest der Antwort abwarten
                if !opt(&a, "ok").is_truthy() && lines.borrow().is_empty() {
                    return Err(jerr("scan-failed"));
                }
                Ok(())
            }
            .await;
            drop(g);
            r?;
            let arr: Array = lines.borrow().iter().map(|s| JsValue::from(s.as_str())).collect();
            let aps = self.parse_aps(arr.into())?;
            if !aps.is_empty() {
                return Ok(aps);
            }
            if cancelled() {
                return Ok(vec![]);
            }
            sleep(2500.0).await;
        }
        Ok(vec![])
    }
    /// grblHAL: [ESP410] nur über die Weboberfläche (http://IP/command?plain=[ESP410])
    async fn scan_hal(&self, cancelled: &dyn Fn() -> bool) -> R<Vec<JsValue>> {
        let mut host = self.tcp_host();
        if host.is_empty() {
            host = hal_ip(&self.ask("$I").await);
        }
        if host.is_empty() {
            return Err(jerr("hal-no-ip"));
        }
        for _ in 0..3 {
            if cancelled() {
                return Ok(vec![]);
            }
            let body = match self.web(&host, "[ESP410]").await {
                Ok(b) => b,
                Err(e) => return Err(jerr(if js_string(&e).contains("auth") { "hal-auth" } else { "hal-web" })),
            };
            let aps = self.parse_aps(Array::of1(&body).into())?;
            if !aps.is_empty() {
                return Ok(aps);
            }
            // erster Aufruf startet oft erst die Suche
            sleep(2500.0).await;
        }
        Ok(vec![])
    }
}
struct Grab {
    ev: String,
    cb: JsValue,
}
impl Drop for Grab {
    fn drop(&mut self) {
        let _ = mc(&win(), "removeEventListener", &[self.ev.as_str().into(), self.cb.clone()]);
    }
}

fn is_ap_ip(ip: &str) -> bool {
    ip == BOARD_AP_IP
}

// ---------------------------------------------------------------------
// Fenster
// ---------------------------------------------------------------------

struct RestartFor {
    route: String,
    restart: String,
    host: String,
}

struct Run {
    h: Hx,
    log: JsValue,
    ov: JsValue,
    push: RefCell<Option<JsValue>>,
    board_choice: RefCell<String>,
    fw: RefCell<String>,
    mks: Cell<bool>,
    m: RefCell<Model>,
    old_host: String,
    ap_name: RefCell<String>,
    state: RefCell<Option<BoardWifi>>,
    state_asked: Cell<bool>,
    watch: Cell<Option<i32>>,
    watch_busy: Cell<bool>,
    plan: RefCell<JsValue>,
    restart_for: RefCell<Option<RestartFor>>,
}
type W = Rc<Run>;

impl Run {
    fn q(&self, id: &str) -> JsValue {
        mc(&self.ov, "querySelector", &[format!("#{id}").into()]).unwrap_or(JsValue::NULL)
    }
    fn val(&self, id: &str) -> String {
        js_string(&pget(&self.q(id), "value").unwrap_or(JsValue::UNDEFINED))
    }
    fn set_val(&self, id: &str, v: &str) {
        set(&self.q(id), "value", v);
    }
    fn lg(&self, s: String) {
        let _ = fcall(&self.log, &JsValue::NULL, &[s.into()], "log");
    }
    fn show(&self) {
        let p = self.push.borrow().clone();
        if let Some(f) = p {
            if let Ok(j) = serde_json::to_string(&*self.m.borrow()) {
                let _ = fcall(&f, &JsValue::NULL, &[j.into()], "push");
            }
        }
    }
    fn close(&self) {
        *self.push.borrow_mut() = None;
        crate::wifiw::close_wifi_setup();
    }
    fn open_now(&self) -> bool {
        mc(&pget(&doc(), "body").unwrap_or(JsValue::NULL), "contains", &[self.ov.clone()]).map(|v| v.is_truthy()).unwrap_or(false)
    }
    fn mode(&self) -> String {
        let r = mc(&self.ov, "querySelector", &["input[name=wifi-mode]:checked".into()]).unwrap_or(JsValue::NULL);
        let v = opt(&r, "value");
        if v.is_truthy() {
            js_string(&v)
        } else {
            "sta".into()
        }
    }
}

/// Erst-Einrichtung über das eigene WLAN des Boards: Anleitung zeigen, Zustand einmal vom Board holen
async fn show_guide(w: W) -> R<()> {
    if !w.h.tcp_host().is_empty() {
        w.m.borrow_mut().guide_shown = false;
        w.show();
        return Ok(()); // per WLAN verbunden: IP ist bekannt
    }
    let fw = w.fw.borrow().clone();
    let ap_name = w.ap_name.borrow().clone();
    let name = if !ap_name.is_empty() { ap_name } else if fw == "grblhal" { String::new() } else { "MKS_DLC".into() };
    let state = w.state.borrow().clone();
    let in_home = state.as_ref().map(|s| !s.ip.is_empty() && !is_ap_ip(&s.ip) && s.mode != "AP").unwrap_or(false);
    let ap_on = state.as_ref().map(|s| s.mode == "AP" || is_ap_ip(&s.ip)).unwrap_or(false);
    let now = match &state {
        None => cls("wifi-g-now", w.h.t("wifi.g.reading")),
        Some(s) if in_home => cls("wifi-g-now warn", w.h.tw("wifi.g.nowHome", &[("ip", s.ip.as_str().into())])),
        Some(_) if ap_on => cls("wifi-g-now ok", w.h.tw("wifi.g.nowAp", &[("ap", name.as_str().into())])),
        Some(_) => cls("wifi-g-now", w.h.t("wifi.g.nowUnknown")),
    };
    let ap_shown = if name.is_empty() { "?".to_string() } else { name.clone() };
    {
        let mut m = w.m.borrow_mut();
        m.guide = Some(Guide {
            full: !in_home,
            title: w.h.t("wifi.g.title"),
            now,
            steps: vec![
                w.h.tw("wifi.g.s1", &[("ap", ap_shown.into())]),
                w.h.tw("wifi.g.s2", &[("ip", BOARD_AP_IP.into())]),
                w.h.t("wifi.g.s3"),
            ],
            btn: format!("📡 {}", w.h.t("wifi.g.apOn")),
            tip: w.h.t("wifi.g.apOnTip"),
        });
        m.guide_shown = true;
    }
    w.show();
    // Zustand und Namen des Board-WLANs vom Board holen (einmal)
    if !w.state_asked.get() && w.h.connected() && w.h.tcp_host().is_empty() && fw != "grblhal" {
        w.state_asked.set(true);
        let st = w.h.read_board_wifi(&fw).await;
        if !st.ap_name.is_empty() {
            *w.ap_name.borrow_mut() = st.ap_name.clone();
        }
        // Board ist schon in einem Netz: dessen IP vorschlagen (geht, wenn der Rechner im selben Netz ist)
        let active = pget(&doc(), "activeElement").unwrap_or(JsValue::NULL);
        if !st.ip.is_empty() && active != w.q("wifi-host") {
            w.set_val("wifi-host", &st.ip);
        }
        *w.state.borrow_mut() = Some(st);
        let _ = go(show_guide(w.clone()));
        start_watch(&w);
    }
    Ok(())
}

async fn ap_on_click(w: W) -> R<()> {
    let ok = mc(&win(), "confirm", &[w.h.t("wifi.g.apOnConfirm").into()])?;
    if !ok.is_truthy() {
        return Ok(());
    }
    let fw = w.fw.borrow().clone();
    let cmds: Vec<&str> = if fw == "fluidnc" {
        vec!["$WiFi/Mode=AP", "$Bye"]
    } else if fw == "grblhal" {
        vec!["$73=2"]
    } else if w.mks.get() {
        vec!["[ESP110]AP", "$50=1", "[ESP444]RESTART"]
    } else {
        vec!["[ESP110]AP", "[ESP444]RESTART"]
    };
    for c in cmds {
        if w.h.send_and_wait(c, 3000.0, true).await.is_ok() {
            w.lg(w.h.tw("wifi.logSent", &[("line", c.into()), ("via", "GRBL".into())]));
        }
    }
    let k = if fw == "grblhal" { "wifi.g.apOnHal" } else { "wifi.g.apOnDone" };
    w.lg(w.h.t(k));
    w.m.borrow_mut().ping.text = w.h.t(k);
    w.show();
    // ab jetzt gilt die feste Adresse im WLAN des Boards
    let ap_name = w.ap_name.borrow().clone();
    *w.state.borrow_mut() = Some(BoardWifi { mode: "AP".into(), ip: BOARD_AP_IP.into(), ap_name });
    w.set_val("wifi-host", BOARD_AP_IP);
    let _ = go(show_guide(w.clone()));
    start_watch(&w);
    Ok(())
}

/// Adresse alle paar Sekunden prüfen – so sieht man sofort, wenn der Rechner im richtigen WLAN ist
fn start_watch(w: &W) {
    if w.watch.get().is_some() {
        return;
    }
    let w2 = w.clone();
    let cb = Closure::<dyn Fn()>::new(move || {
        let w = w2.clone();
        if !w.open_now() {
            if let Some(id) = w.watch.take() {
                if let Some(win) = web_sys::window() {
                    win.clear_interval_with_handle(id);
                }
            }
            return;
        }
        if w.watch_busy.get() || !w.m.borrow().host_row {
            return;
        }
        // nur solange das Board noch nicht antwortet, und nicht während gesendet wird
        let (okc, sending) = {
            let m = w.m.borrow();
            (m.ping.cls.split(' ').any(|c| c == "wifi-ok"), m.send)
        };
        if okc || sending {
            return;
        }
        let h = jtrim(&w.val("wifi-host")).to_string();
        if h.is_empty() {
            return;
        }
        w.watch_busy.set(true);
        let w3 = w.clone();
        let _ = go(async move {
            ping(&w3, &h, true).await;
            w3.watch_busy.set(false);
            Ok(())
        });
    })
    .into_js_value();
    let id = web_sys::window().and_then(|win| win.set_interval_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 4000).ok());
    w.watch.set(id);
}

/// Ist die Weboberfläche erreichbar? ([ESP800] = Firmware-Info, ändert nichts)
async fn ping(w: &W, host: &str, quiet: bool) -> bool {
    if !quiet {
        w.m.borrow_mut().ping = cls("wifi-note", w.h.tw("wifi.pinging", &[("ip", host.into())]));
        w.show();
    }
    match w.h.web(host, "[ESP800]").await {
        Ok(_) => {
            w.m.borrow_mut().ping = cls("wifi-note wifi-ok", format!("✓ {}", w.h.tw("wifi.pingOk", &[("ip", host.into())])));
            w.show();
            true
        }
        Err(_) => {
            let k = if is_ap_ip(host) { "wifi.pingFailAp" } else { "wifi.pingFail" };
            let ap = w.ap_name.borrow().clone();
            let ap = if ap.is_empty() { "MKS_DLC".to_string() } else { ap };
            w.m.borrow_mut().ping = cls("wifi-note wifi-bad", format!("✗ {}", w.h.tw(k, &[("ip", host.into()), ("ap", ap.into())])));
            w.show();
            false
        }
    }
}

/// WLANs in der Nähe (sucht das Board selbst)
async fn do_scan(w: W) -> R<()> {
    if w.m.borrow().scan_busy {
        return Ok(());
    }
    {
        let mut m = w.m.borrow_mut();
        m.scan_busy = true;
        m.aps_shown = true;
        m.aps = Aps { busy: w.h.t("wifi.scanning"), list: vec![], note: String::new() };
    }
    w.show();
    let fw = w.fw.borrow().clone();
    let w2 = w.clone();
    let cancelled = move || !w2.open_now();
    let r = w.h.scan(&cancelled, &fw).await;
    let aps = match r {
        Ok(list) if !list.is_empty() => {
            let mut out = vec![];
            for a in list {
                let sig = opt(&a, "signal");
                out.push(Ap {
                    ssid: js_string(&opt(&a, "ssid")),
                    tip: format!("{} %", js_string(&sig)),
                    bars: js_string(&w.h.g.c("signalBars", &[sig])?),
                    lock: if opt(&a, "secure").is_truthy() { "🔒".into() } else { w.h.t("wifi.open") },
                });
            }
            Aps { busy: String::new(), list: out, note: w.h.t("wifi.scanHint") }
        }
        Ok(_) => Aps { busy: String::new(), list: vec![], note: w.h.t("wifi.scanNone") },
        Err(e) => {
            let msg = opt(&e, "message");
            let why = if msg.is_truthy() { js_string(&msg) } else { String::new() };
            let key = match why.as_str() {
                "hal-no-ip" => "wifi.scanHalNoIp",
                "hal-auth" => "wifi.scanHalAuth",
                "hal-web" => "wifi.scanHalWeb",
                _ => "wifi.scanFailed",
            };
            Aps { busy: String::new(), list: vec![], note: w.h.t(key) }
        }
    };
    {
        let mut m = w.m.borrow_mut();
        m.aps = aps;
        m.scan_busy = false;
    }
    w.show();
    Ok(())
}

fn str_list(v: &JsValue) -> Vec<String> {
    items(v).map(|a| a.iter().map(|x| js_string(&x)).collect()).unwrap_or_default()
}
fn secret_has(plan: &JsValue, i: usize) -> bool {
    items(&opt(plan, "secret")).map(|a| a.iter().any(|x| x == JsValue::from(i as f64))).unwrap_or(false)
}

/// Felder prüfen, Plan rechnen, Stand neu zeichnen
fn refresh(w: &W) -> R<()> {
    let ssid = w.val("wifi-ssid");
    let pw = w.val("wifi-pw");
    let host = jtrim(&w.val("wifi-host")).to_string();
    let name_val = w.val("wifi-name");
    let fw = w.fw.borrow().clone();
    let old_host = w.old_host.clone();
    let slug = js_string(&w.h.g.c("hostSlug", &[name_val.as_str().into()])?);
    let new_host = if !slug.is_empty() && slug != old_host && slug != js_string(&w.h.g.c("hostSlug", &[old_host.as_str().into()])?) { slug.clone() } else { String::new() };
    // grblHAL: Name im Heimnetz steht bei ESP32-Boards in $320, bei Ethernet-Boards in $300
    let hal_key = if w.h.has_setting("$320") {
        "$320"
    } else if w.h.has_setting("$300") {
        "$300"
    } else {
        "$320"
    };
    let s39 = w.h.setting("$39");
    let s70 = w.h.setting("$70");
    let mut plan = w.h.g.c(
        "planWifi",
        &[
            fw.as_str().into(),
            w.mode().into(),
            ssid.as_str().into(),
            pw.as_str().into(),
            true.into(),
            if some(&s39) { s39 } else { JsValue::NULL },
            w.mks.get().into(),
            new_host.as_str().into(),
            if some(&s70) { s70 } else { JsValue::NULL },
            hal_key.into(),
        ],
    )?;
    // nur umbenennen (ohne WLAN-Daten): nur den Namen schicken
    let name_only = ssid.is_empty() && !new_host.is_empty() && fw != "none";
    if name_only {
        let line = w.h.g.c("hostLine", &[fw.as_str().into(), new_host.as_str().into(), hal_key.into()])?;
        let restart = match fw.as_str() {
            "fluidnc" => "$Bye",
            "esp32" => "[ESP444]RESTART",
            "grblhal" => "$REBOOT",
            _ => "",
        };
        plan = obj(&[
            ("route", "serial".into()),
            ("lines", Array::of1(&line).into()),
            ("secret", Array::new().into()),
            ("restart", restart.into()),
            ("notes", Array::of1(&"wifi.note.nameOnly".into()).into()),
            ("error", "".into()),
        ]);
    }
    let default_old = !old_host.is_empty() && w.h.g.c("isDefaultHost", &[old_host.as_str().into()])?.is_truthy();
    let hint = Cls {
        cls: if slug.is_empty() && default_old { "wifi-note wifi-warn".into() } else { "wifi-note".into() },
        text: if !slug.is_empty() {
            let pre = if slug != jtrim(&name_val) { format!("{} ", w.h.tw("wifi.nameAs", &[("h", slug.as_str().into())])) } else { String::new() };
            format!("{pre}{}", w.h.tw("wifi.nameLocal", &[("h", slug.as_str().into())]))
        } else if default_old {
            w.h.tw("wifi.nameDefault", &[("h", old_host.as_str().into())])
        } else {
            String::new()
        },
    };
    let r = w.h.g.c("analyze", &[format!("{ssid}{pw}").into()])?;
    let join = |k: &str| -> R<(usize, String)> {
        let a = pget(&r, k)?;
        Ok((jnum_len(&a), js_string(&mc(&a, "join", &[" ".into()])?)))
    };
    let mut chips = vec![];
    let (n, j) = join("realtime")?;
    if n > 0 {
        chips.push(cls("wifi-chip warn", format!("{j} – {}", w.h.t("wifi.c.realtime"))));
    }
    let (n, j) = join("nonAscii")?;
    if n > 0 {
        chips.push(cls("wifi-chip warn", format!("{j} – {}", w.h.t("wifi.c.nonAscii"))));
    }
    let (n, j) = join("comment")?;
    if n > 0 {
        chips.push(cls("wifi-chip", format!("{j} – {}", w.h.t("wifi.c.comment"))));
    }
    if pget(&r, "space")?.is_truthy() {
        chips.push(cls("wifi-chip", format!("␣ – {}", w.h.t("wifi.c.space"))));
    }
    let error = opt(&plan, "error");
    let route = js_string(&opt(&plan, "route"));
    let ok_line = if error.is_truthy() {
        cls("wifi-bad", format!("✗ {}", js_string(&w.h.g.c("t", &[error.clone()])?)))
    } else {
        cls("wifi-ok", format!("✓ {}", w.h.t(if route == "web" { "wifi.route.web" } else { "wifi.route.serial" })))
    };
    let notes: Vec<String> = str_list(&opt(&plan, "notes")).iter().map(|n| w.h.t(n)).collect();
    let web = route == "web" && !error.is_truthy();
    {
        let mut m = w.m.borrow_mut();
        m.hint = hint;
        m.check = Check {
            chips: if !ssid.is_empty() || !pw.is_empty() {
                Some(if chips.is_empty() { vec![cls("wifi-chip ok", w.h.t("wifi.c.allOk"))] } else { chips })
            } else {
                None
            },
            line: if !ssid.is_empty() { Some(ok_line) } else { None },
            notes,
        };
        m.host_row = web;
    }
    *w.plan.borrow_mut() = plan.clone();
    let guide_shown = w.m.borrow().guide_shown;
    if web && !guide_shown && w.h.tcp_host().is_empty() {
        let _ = go(show_guide(w.clone()));
    }
    {
        let mut m = w.m.borrow_mut();
        if !web {
            m.guide_shown = false;
            m.ping.text = String::new();
        }
        let lines = str_list(&opt(&plan, "lines"));
        let shown: Vec<String> = lines.iter().enumerate().map(|(i, l)| if secret_has(&plan, i) { mask(l) } else { l.clone() }).collect();
        m.cmds = shown.join("\n") + &if route == "web" { format!("\n(→ http://{}/command?plain=…)", if host.is_empty() { "IP" } else { &host }) } else { String::new() };
        let need_host = route == "web" && host.is_empty();
        m.send = error.is_truthy() || (ssid.is_empty() && !name_only) || need_host || fw == "none";
    }
    w.show();
    Ok(())
}
fn jnum_len(a: &JsValue) -> usize {
    pget(a, "length").ok().and_then(|v| v.as_f64()).unwrap_or(0.0) as usize
}

async fn send(w: W) -> R<()> {
    refresh(&w)?;
    let plan = w.plan.borrow().clone();
    if opt(&plan, "error").is_truthy() {
        return Ok(());
    }
    {
        let mut m = w.m.borrow_mut();
        m.send = true;
        m.result = Res { cls: "wifi-result".into(), text: w.h.t("wifi.sending"), btn: String::new(), join: None };
    }
    w.show();
    let host = jtrim(&w.val("wifi-host")).to_string();
    let r = send_run(&w, &plan, &host).await;
    if let Err(e) = r {
        let msg = if e.is_instance_of::<js_sys::Error>() { js_string(&opt(&e, "message")) } else { js_string(&e) };
        let k = format!("cam.ipErr.{msg}");
        let tk = w.h.t(&k);
        let shown = if tk != k { tk } else { msg };
        {
            let mut m = w.m.borrow_mut();
            m.result = Res { cls: "wifi-result bad".into(), text: format!("✗ {}", w.h.tw("wifi.failed", &[("e", shown.into())])), btn: String::new(), join: None };
            m.send = false;
        }
        w.show();
    }
    Ok(())
}
async fn send_run(w: &W, plan: &JsValue, host: &str) -> R<()> {
    let lines = str_list(&opt(plan, "lines"));
    let switch_last = opt(plan, "switchLast").is_truthy();
    let route = js_string(&opt(plan, "route"));
    let mut switched = false;
    let shown_of = |i: usize| if secret_has(plan, i) { w.h.t("wifi.logSecret") } else { lines[i].clone() };
    if route == "web" {
        if let Some(st) = storage() {
            let _ = st.set_item(KEY_HOST, host);
        }
        // erst prüfen, ob das Board dort überhaupt antwortet – sonst klare Meldung statt Netzwerkfehler
        if !ping(w, host, false).await {
            {
                let mut m = w.m.borrow_mut();
                m.result.text = String::new();
                m.send = false;
            }
            w.show();
            return Ok(());
        }
        for i in 0..lines.len() {
            let shown = shown_of(i);
            if let Err(e) = w.h.web(host, &lines[i]).await {
                // Board hat beim Umschalten sein eigenes WLAN abgeschaltet -> keine Antwort mehr: das ist gut so
                if switch_last && i == lines.len() - 1 && !js_string(&e).starts_with("http-") {
                    w.lg(w.h.tw("wifi.logSent", &[("line", shown.as_str().into()), ("via", "Web".into())]));
                    switched = true;
                    break;
                }
                return Err(jerr(&w.h.tw("wifi.err.webRejected", &[("line", shown.as_str().into()), ("e", js_string(&e).into())])));
            }
            w.lg(w.h.tw("wifi.logSent", &[("line", shown.as_str().into()), ("via", "Web".into())]));
        }
    } else {
        for i in 0..lines.len() {
            let a = w.h.send_and_wait(&lines[i], 6000.0, true).await?; // quiet: Passwort nicht in die Konsole
            w.lg(w.h.tw("wifi.logSent", &[("line", shown_of(i).into()), ("via", "GRBL".into())]));
            let ok = opt(&a, "ok").is_truthy();
            let code = opt(&a, "code");
            let pos = !code.is_undefined() && code.gt(&JsValue::from(0));
            if !ok && switch_last && i == lines.len() - 1 && !pos {
                switched = true;
                break;
            }
            if !ok {
                let e = if some(&code) { js_string(&code) } else { String::new() };
                return Err(jerr(&w.h.tw("wifi.err.rejected", &[("line", shown_of(i).into()), ("e", e.into())])));
            }
        }
    }
    if switch_last {
        // MKS: wechselt sofort, kein Neustart nötig
        let ssid = w.val("wifi-ssid");
        let k = if w.mode() == "sta" {
            if switched {
                "wifi.switchedNoAnswer"
            } else {
                "wifi.switched"
            }
        } else {
            "wifi.switchedAp"
        };
        w.m.borrow_mut().result = Res { cls: "wifi-result ok".into(), text: format!("✓ {}", w.h.tw(k, &[("ssid", ssid.as_str().into())])), btn: String::new(), join: None };
        w.show();
        if w.mode() == "sta" && w.h.connected() && w.h.tcp_host().is_empty() {
            // per USB nachsehen, ob das Board drin ist und welche IP es bekommen hat
            w.m.borrow_mut().result.join = Some(cls("wifi-note", w.h.t("wifi.checkingJoin")));
            w.show();
            let mut found = String::new();
            let mut n = 0;
            while n < 6 && found.is_empty() && w.open_now() {
                sleep(2500.0).await;
                if let Some(st) = parse_wifi_info(&w.h.ask("$I").await) {
                    if st.mode == "STA" && !st.ip.is_empty() && !is_ap_ip(&st.ip) {
                        found = st.ip;
                    }
                }
                n += 1;
            }
            w.m.borrow_mut().result.join = Some(if !found.is_empty() {
                cls("wifi-note wifi-ok", format!("✓ {}", w.h.tw("wifi.joinedAt", &[("ssid", ssid.as_str().into()), ("ip", found.as_str().into())])))
            } else {
                cls("wifi-note wifi-bad", format!("✗ {}", w.h.tw("wifi.joinFailed", &[("ssid", ssid.as_str().into())])))
            });
            w.show();
            if !found.is_empty() {
                if let Some(st) = storage() {
                    let _ = st.set_item(KEY_HOST, &found);
                }
                w.lg(w.h.tw("wifi.joinedAt", &[("ssid", ssid.as_str().into()), ("ip", found.as_str().into())]));
            }
        }
        return Ok(());
    }
    let restart = js_string(&opt(plan, "restart"));
    let has_restart = opt(plan, "restart").is_truthy();
    *w.restart_for.borrow_mut() = if has_restart { Some(RestartFor { route: route.clone(), restart, host: host.to_string() }) } else { None };
    w.m.borrow_mut().result = if has_restart {
        Res { cls: "wifi-result ok".into(), text: format!("✓ {} ", w.h.t("wifi.done")), btn: format!("↻ {}", w.h.t("wifi.restart")), join: None }
    } else {
        Res { cls: "wifi-result ok".into(), text: format!("✓ {} {}", w.h.t("wifi.done"), w.h.t("wifi.powerCycle")), btn: String::new(), join: None }
    };
    w.show();
    Ok(())
}
async fn restart(w: W) -> R<()> {
    let (route, cmd, host) = match &*w.restart_for.borrow() {
        Some(r) => (r.route.clone(), r.restart.clone(), r.host.clone()),
        None => return Ok(()),
    };
    if !mc(&win(), "confirm", &[w.h.t("wifi.restartConfirm").into()])?.is_truthy() {
        return Ok(());
    }
    // Board startet neu – Verbindung bricht ab: Fehler sind hier normal
    if route == "web" {
        let _ = w.h.web(&host, &cmd).await;
    } else {
        let _ = w.h.send_and_wait(&cmd, 3000.0, true).await;
    }
    w.lg(w.h.t("wifi.restarted"));
    w.close();
    Ok(())
}

fn on(target: &JsValue, ev: &str, f: impl Fn(JsValue) + 'static) {
    if !target.is_truthy() {
        return;
    }
    let cb = Closure::<dyn Fn(JsValue)>::new(f).into_js_value();
    let _ = mc(target, "addEventListener", &[ev.into(), cb]);
}
fn onclick(target: &JsValue, f: impl Fn() + 'static) {
    let cb = Closure::<dyn Fn()>::new(f).into_js_value();
    set(target, "onclick", cb);
}

/// WLAN-Fenster öffnen (Knopf 📶)
#[wasm_bindgen]
pub fn wifi_open(host: JsValue, log: JsValue) -> Result<(), JsValue> {
    let ov = mc(&doc(), "getElementById", &["wifi-overlay".into()])?;
    if ov.is_truthy() {
        mc(&ov, "remove", &[])?;
    }
    let ev = jstr(&pget(&host, "MACHINE_EVENT")?);
    let h = Hx { g: G(host), ev };
    // Stand beim Öffnen: gewähltes Board, Firmware, feste Texte
    let stored = storage().and_then(|s| s.get_item(KEY_BOARD).ok().flatten()).unwrap_or_default();
    let board_choice = if !stored.is_empty() && BOARD_CHOICES.contains(&stored.as_str()) { stored } else { "auto".to_string() };
    // ohne Verbindung keine Auswahl erzwingen
    let (fw, mks) = if h.connected() { h.resolve(&board_choice) } else { ("none".into(), false) };
    let detected = h.detect();
    let label = |b: &str| h.t(&format!("wifi.b.{b}"));
    let fwv = h.m("firmware");
    let ver = h.m("version");
    let info = h.m("info");
    let iname = opt(&info, "name");
    let parts: Vec<String> = [fwv, ver].iter().filter(|v| v.is_truthy()).map(js_string).collect();
    let fw_name = parts.join(" ") + &if iname.is_truthy() { format!(" · {}", js_string(&iname)) } else { String::new() };
    let boards: Array = BOARD_CHOICES
        .iter()
        .map(|b| {
            let l = if *b == "auto" { h.tw("wifi.b.auto", &[("b", label(&detected).into())]) } else { label(b) };
            obj(&[("value", (*b).into()), ("label", l.into()), ("selected", (*b == board_choice).into())])
        })
        .collect();
    let tx = obj(&[
        ("title", format!("📶 {}", h.t("wifi.title")).into()),
        ("board", h.tw("wifi.board", &[("fw", (if fw_name.is_empty() { "?".to_string() } else { fw_name }).into())]).into()),
        ("bLabel", h.t("wifi.b.label").into()),
        ("bTip", h.t("wifi.b.tip").into()),
        ("boards", boards.into()),
        ("sta", format!(" 🏠 {}", h.t("wifi.sta")).into()),
        ("ap", format!(" 📡 {}", h.t("wifi.ap")).into()),
        ("ssid", h.t("wifi.ssid").into()),
        ("scanTip", h.t("wifi.scanTip").into()),
        ("pw", h.t("wifi.pw").into()),
        ("showPw", h.t("wifi.showPw").into()),
        ("name", h.t("wifi.name").into()),
        ("namePh", h.t("wifi.namePh").into()),
        ("nameTip", h.t("wifi.nameTip").into()),
        ("host", h.t("wifi.host").into()),
        ("pingTip", h.t("wifi.pingTip").into()),
        ("cmds", h.t("wifi.cmds").into()),
        ("cancel", h.t("dlg.cancel").into()),
        ("send", format!("📶 {}", h.t("wifi.send")).into()),
    ]);
    let push: Rc<RefCell<Option<JsValue>>> = Rc::new(RefCell::new(None));
    let p2 = push.clone();
    let bind = Closure::<dyn Fn(JsValue)>::new(move |cb: JsValue| {
        *p2.borrow_mut() = Some(cb);
    })
    .into_js_value();
    crate::wifiw::open_wifi_setup(&jstr(&JSON::stringify(&tx)?.into()), obj(&[("bind", bind)]))?;
    let ov = mc(&doc(), "getElementById", &["wifi-overlay".into()])?;
    if !ov.is_truthy() {
        return Ok(());
    }
    let info_host = opt(&info, "host");
    let old_host = if info_host.is_truthy() { js_string(&info_host) } else { String::new() };
    let cb_now = push.borrow().clone();
    let w: W = Rc::new(Run {
        h,
        log,
        ov: ov.clone(),
        push: RefCell::new(cb_now),
        board_choice: RefCell::new(board_choice),
        fw: RefCell::new(fw),
        mks: Cell::new(mks),
        m: RefCell::new(Model {
            hint: cls("wifi-note", ""),
            ping: cls("wifi-note", ""),
            scan_shown: true,
            result: Res { cls: "wifi-result".into(), ..Default::default() },
            ..Default::default()
        }),
        old_host,
        ap_name: RefCell::new(String::new()),
        state: RefCell::new(None),
        state_asked: Cell::new(false),
        watch: Cell::new(None),
        watch_busy: Cell::new(false),
        plan: RefCell::new(JsValue::UNDEFINED),
        restart_for: RefCell::new(None),
    });
    {
        let w2 = w.clone();
        on(&ov, "keydown", move |e| {
            let _ = mc(&e, "stopPropagation", &[]);
            if pget(&e, "key").map(|k| k == JsValue::from("Escape")).unwrap_or(false) {
                w2.close();
            }
        });
    }
    {
        let w2 = w.clone();
        on(&ov, "mousedown", move |e| {
            if pget(&e, "target").map(|t| t == w2.ov).unwrap_or(false) {
                w2.close();
            }
        });
    }
    {
        let w2 = w.clone();
        onclick(&w.q("wifi-cancel"), move || w2.close());
    }
    w.set_val("wifi-host", &w.h.default_host());
    // Standard-Namen ab Werk nicht vorbelegen (sonst würde „mks_grbl“ unbemerkt zu „mks-grbl“)
    let def = !w.old_host.is_empty() && w.h.g.c("isDefaultHost", &[w.old_host.as_str().into()])?.is_truthy();
    let name0 = if !w.old_host.is_empty() && !def { w.old_host.clone() } else { String::new() };
    w.set_val("wifi-name", &name0);
    {
        let w2 = w.clone();
        onclick(&w.q("wifi-ping"), move || {
            let h = jtrim(&w2.val("wifi-host")).to_string();
            if !h.is_empty() {
                let w3 = w2.clone();
                let _ = go(async move {
                    ping(&w3, &h, false).await;
                    Ok(())
                });
            }
        });
    }
    {
        let w2 = w.clone();
        onclick(&w.q("wifi-eye"), move || {
            let p = w2.q("wifi-pw");
            let ty = pget(&p, "type").unwrap_or(JsValue::UNDEFINED);
            set(&p, "type", if ty == JsValue::from("password") { "text" } else { "password" });
        });
    }
    {
        let w2 = w.clone();
        let cb = Closure::<dyn Fn() -> JsValue>::new(move || go(do_scan(w2.clone()))).into_js_value();
        set(&w.q("wifi-scan"), "onclick", cb);
    }
    {
        let w2 = w.clone();
        on(&w.q("wifi-board-sel"), "change", move |_| {
            let v = w2.val("wifi-board-sel");
            *w2.board_choice.borrow_mut() = v.clone();
            if let Some(st) = storage() {
                let _ = st.set_item(KEY_BOARD, &v);
            }
            if w2.h.connected() {
                let (f, m) = w2.h.resolve(&v);
                *w2.fw.borrow_mut() = f;
                w2.mks.set(m);
            }
            let _ = refresh(&w2);
        });
    }
    {
        let w2 = w.clone();
        on(&ov, "input", move |e| {
            let el = pget(&e, "target").unwrap_or(JsValue::NULL);
            if opt(&el, "tagName") != JsValue::from("INPUT") {
                return;
            }
            if opt(&el, "id") == JsValue::from("wifi-host") {
                w2.m.borrow_mut().ping = cls("wifi-note", "");
            }
            let _ = refresh(&w2);
        });
    }
    for r in Array::from(&mc(&ov, "querySelectorAll", &["input[name=wifi-mode]".into()])?).iter() {
        let w2 = w.clone();
        on(&r, "change", move |_| {
            let ap = w2.mode() == "ap";
            {
                let mut m = w2.m.borrow_mut();
                if ap {
                    m.aps_shown = false;
                }
                m.scan_shown = w2.mode() == "sta";
            }
            let _ = refresh(&w2);
        });
    }
    {
        let w2 = w.clone();
        onclick(&w.q("wifi-send"), move || {
            let _ = go(send(w2.clone()));
        });
    }
    // Knöpfe, die neu gezeichnet werden (WLAN aus der Liste, eigenes WLAN an, Neustart): Klick über das Fenster
    {
        let w2 = w.clone();
        on(&ov, "click", move |e| {
            let el = pget(&e, "target").unwrap_or(JsValue::NULL);
            let closest = |sel: &str| mc(&el, "closest", &[sel.into()]).unwrap_or(JsValue::NULL);
            let ap = closest("#wifi-aps .wifi-ap");
            if ap.is_truthy() {
                let ssid = pget(&pget(&ap, "dataset").unwrap_or(JsValue::NULL), "ssid").unwrap_or(JsValue::UNDEFINED);
                set(&w2.q("wifi-ssid"), "value", ssid);
                w2.m.borrow_mut().aps_shown = false;
                let _ = refresh(&w2);
                let _ = mc(&w2.q("wifi-pw"), "focus", &[]);
                return;
            }
            if closest("#wifi-ap-on").is_truthy() {
                let _ = go(ap_on_click(w2.clone()));
                return;
            }
            if closest("#wifi-restart").is_truthy() {
                let _ = go(restart(w2.clone()));
            }
        });
    }
    // das Fenster bindet sofort beim Öffnen; den Rückruf übernehmen
    *w.push.borrow_mut() = push.borrow().clone();
    refresh(&w)?;
    {
        let w2 = w.clone();
        let cb = Closure::once_into_js(move || {
            let _ = mc(&w2.q("wifi-ssid"), "focus", &[]);
        });
        if let Some(win) = web_sys::window() {
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 0);
        }
    }
    // Board mit WLAN: gleich nach Netzen suchen (nur für „In mein Heimnetz“ sinnvoll)
    if *w.fw.borrow() != "none" {
        let _ = go(do_scan(w.clone()));
    }
    Ok(())
}
