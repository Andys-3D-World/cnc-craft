//! VERBINDEN & BEDIENEN (Reiter „Maschine“) IN RUST – vorher src/connection.ts (gleiche Reihenfolge, gleiche Meldungen,
//! gleiche Kennungen und Klassen).
//!
//! Hier: Ports auflisten, Netzwerk-Suche 📡, Verbinden/Trennen (auch die Suche, wenn eine WLAN-Maschine eine neue Adresse
//! hat), Firmware- und Status-Anzeige, Position, mehrere Maschinen (Liste, Auswählen, „+“), Steuerknöpfe (Entsperren,
//! Referenzfahrt, Nullpunkt, Overrides), Bett aus $130/$131, beim Verbinden Bett lesen und nach Rückfrage referenzieren,
//! WLAN-Knopf, Konsole und manuelles Fahren (Schritte, Tempo-Stufen, Drücken beim Halte-Fahren).
//! Gesendet wird nur über die Funktionen des Fensters (send, realtime, connect … in machine.ts), wie bisher.
//!
//! Im Fenster (connection.ts) bleibt alles, was anhält: Reset, Jog-Abbruch (Mitte), Loslassen beim Halte-Fahren und
//! „Alle stoppen“ – die warten nie auf Rust. Namen von Geräten und Antworten des Boards nur maskiert ins HTML.
use crate::fixw::{arr, fixed, get, mcall, obj, Host};
use crate::tcflow::{promise_now, run_now};
use crate::zerohome::{zero_home_step, ZeroHome, ZERO_HOME_TIMEOUT};
use js_sys::{Array, Function, JsString, Object, Promise, Reflect, RegExp, JSON};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

const KEY_LAST: &str = "cnc_craft_last_port";
/// Adresse eines Ruida-Funds in der Suche (ruida::UDP_PORT)
const RUIDA_PORT: &str = ":50200";
const KEY_RUIDA_IP: &str = "cnc_craft_ruida_ip";
const KEY_LAST_RUIDA: &str = "cnc_craft_last_port_ruida";
const KEY_NET_GRBL: &str = "cnc_craft_net_addr"; // GRBL über Netzwerk: "host:port"
const KEY_NET_FOUND: &str = "cnc_craft_net_found"; // zuletzt gefundene Netzwerk-Maschinen (für die nächste Suche)
const NET: &str = "__net__"; // Eintrag „Netzwerk (IP)“ in der Port-Auswahl (Ruida und GRBL)
const AUTO_KEY: &str = "cnc_craft_connect_auto";
const PREFS_KEY: &str = "cnc_craft_jog";

/// Feste Teile des Reiters (beim Start gesucht, wie im TypeScript)
#[derive(Clone)]
struct Els {
    ps: JsValue,
    bs: JsValue,
    cb: JsValue,
    cmd: JsValue,
    ip: JsValue,
    find: JsValue,
    slots: JsValue,
    auto_bed: JsValue,
    auto_home: JsValue,
    custom: JsValue,
    steps: Vec<JsValue>,
    slider: JsValue,
    fdisp: JsValue,
    hold: JsValue,
    levels: Vec<JsValue>,
}

struct St {
    els: Option<Els>,
    ports: JsValue,
    ip_for: String,
    finding: bool,
    prefs: JsValue,
    active_step: JsValue,
    jog_end: JsValue,
    feed_fn: JsValue,
    distance_fn: JsValue,
    redraw_fn: JsValue,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static ST: RefCell<St> = RefCell::new(St {
        els: None,
        ports: Array::new().into(),
        ip_for: String::new(),
        finding: false,
        prefs: JsValue::UNDEFINED,
        active_step: JsValue::from(1.0),
        jog_end: JsValue::NULL,
        feed_fn: JsValue::UNDEFINED,
        distance_fn: JsValue::UNDEFINED,
        redraw_fn: JsValue::UNDEFINED,
    });
}

fn host() -> Host {
    HOST.with(|h| h.borrow().clone()).unwrap_or(Host(JsValue::UNDEFINED))
}
fn els() -> Els {
    ST.with(|s| s.borrow().els.clone()).expect("conn_init zuerst")
}
fn st<T>(f: impl FnOnce(&mut St) -> T) -> T {
    ST.with(|s| f(&mut s.borrow_mut()))
}

// ------------------------------------------------------------------ Helfer

fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into()).unwrap_or(JsValue::UNDEFINED).unchecked_into()
}
/// `String(v)`
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        global_fn("String").call1(&JsValue::NULL, v).ok().and_then(|s| s.as_string()).unwrap_or_default()
    })
}
/// `Number(v)`
fn jnum(v: &JsValue) -> f64 {
    v.as_f64().unwrap_or_else(|| {
        global_fn("Number").call1(&JsValue::NULL, v).ok().and_then(|n| n.as_f64()).unwrap_or(f64::NAN)
    })
}
/// `a || b`
fn or(a: JsValue, b: JsValue) -> JsValue {
    if a.is_truthy() {
        a
    } else {
        b
    }
}
/// `s.trim()` wie in JS
fn jtrim(s: &str) -> String {
    JsString::from(s).trim().into()
}
fn sv(o: &JsValue, k: &str, v: impl Into<JsValue>) {
    if o.is_null() || o.is_undefined() {
        return;
    }
    let _ = Reflect::set(o, &k.into(), &v.into());
}
fn gs(o: &JsValue, k: &str) -> String {
    jstr(&get(o, k))
}
fn idx(o: &JsValue, i: &JsValue) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    Reflect::get(o, i).unwrap_or(JsValue::UNDEFINED)
}
fn at(o: &JsValue, i: u32) -> JsValue {
    idx(o, &JsValue::from(i))
}
fn win() -> JsValue {
    js_sys::global().into()
}
fn byid(id: &str) -> JsValue {
    mcall(&get(&win(), "document"), "getElementById", &[id.into()])
}
fn qsa(root: &JsValue, sel: &str) -> Vec<JsValue> {
    let nl = mcall(root, "querySelectorAll", &[sel.into()]);
    if nl.is_undefined() || nl.is_null() {
        return vec![];
    }
    Array::from(&nl).iter().collect()
}
fn display(el: &JsValue, v: &str) {
    sv(&get(el, "style"), "display", v);
}
fn toggle(el: &JsValue, cls: &str, force: JsValue) {
    mcall(&get(el, "classList"), "toggle", &[cls.into(), force]);
}
fn class_has(el: &JsValue, cls: &str) -> bool {
    mcall(&get(el, "classList"), "contains", &[cls.into()]).is_truthy()
}
fn class_op(el: &JsValue, op: &str, cls: &str) {
    mcall(&get(el, "classList"), op, &[cls.into()]);
}
fn dataset(el: &JsValue, k: &str) -> JsValue {
    get(&get(el, "dataset"), k)
}
fn listen(target: &JsValue, ev: &str, f: impl FnMut(JsValue) + 'static) {
    if target.is_null() || target.is_undefined() {
        return;
    }
    let cb = Closure::<dyn FnMut(JsValue)>::new(f);
    mcall(target, "addEventListener", &[ev.into(), cb.as_ref().clone()]);
    cb.forget();
}
fn fn0(f: impl FnMut() -> JsValue + 'static) -> JsValue {
    Closure::<dyn FnMut() -> JsValue>::new(f).into_js_value()
}
fn set_timeout(f: impl FnOnce() + 'static, ms: f64) {
    mcall(&win(), "setTimeout", &[Closure::once_into_js(f), ms.into()]);
}
async fn sleep(ms: f64) {
    let p = Promise::new(&mut |res, _| {
        mcall(&win(), "setTimeout", &[res.into(), ms.into()]);
    });
    let _ = JsFuture::from(p).await;
}
fn new_event(ctor: &str, name: &str) -> JsValue {
    Reflect::construct(&global_fn(ctor), &Array::of1(&name.into())).unwrap_or(JsValue::UNDEFINED)
}
fn dispatch(target: &JsValue, ev: JsValue) {
    mcall(target, "dispatchEvent", &[ev]);
}
fn redraw() {
    dispatch(&win(), new_event("CustomEvent", "cnc-redraw"));
}
fn lget(k: &str) -> String {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|ls| ls.get_item(k).ok().flatten())
        .unwrap_or_default()
}
fn lset(k: &str, v: &str) {
    if let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = ls.set_item(k, v);
    }
}
/// `a || b` für Texte
fn nz(a: String, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        a
    }
}
/// Text sicher in HTML einsetzen (Gerätenamen, Antworten des Boards …)
fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn t(k: &str) -> String {
    host().t(k)
}
fn tv(k: &str, v: &[(&str, JsValue)]) -> String {
    host().tv(k, v)
}
fn log(s: &str) {
    host().log(s);
}
fn hc(k: &str, args: &[JsValue]) -> JsValue {
    host().call(k, args)
}
fn hb(k: &str) -> bool {
    hc(k, &[]).is_truthy()
}
/// Fenster-Funktion rufen; Fehler (auch geworfene) kommen zurück
fn call(k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = get(&host().0, k).dyn_into().map_err(|_| JsValue::from_str(&format!("{k} fehlt")))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
/// `await fn(...)`
async fn acall(k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let v = call(k, args)?;
    JsFuture::from(Promise::resolve(&v)).await
}
fn mach() -> JsValue {
    get(&host().0, "machine")
}
fn status() -> JsValue {
    get(&mach(), "status")
}
fn connected() -> bool {
    get(&mach(), "connected").is_truthy()
}
fn setting(k: &str) -> JsValue {
    mcall(&get(&mach(), "settings"), "get", &[k.into()])
}

/// Fehler beim Verbinden verständlich machen (z. B. "already-connected")
fn why_text(e: &JsValue) -> String {
    let s = jstr(e);
    let k = format!("m.why.{s}");
    let tk = t(&k);
    if tk != k {
        tk
    } else {
        s
    }
}
fn err_line(e: &JsValue) -> String {
    format!("{} {}", t("log.error"), why_text(e))
}

// ------------------------------------------------------------------ Ports

// Netzwerk geht bei Ruida und GRBL (FluidNC, grblHAL, ESP32-Boards per WLAN, xTool F1) – nicht bei Marlin/K40
fn net_capable() -> bool {
    hb("isRuidaMachine") || (!hb("isMarlinMachine") && !hb("isK40Machine"))
}
fn sync_ip_field() {
    let e = els();
    if !e.ip.is_truthy() {
        return;
    }
    let proto = if hb("isRuidaMachine") { "ruida" } else { "grbl" };
    let changed = st(|s| {
        if s.ip_for != proto {
            s.ip_for = proto.into();
            true
        } else {
            false
        }
    });
    if changed {
        sv(&e.ip, "value", if proto == "ruida" { nz(lget(KEY_RUIDA_IP), "192.168.1.100") } else { lget(KEY_NET_GRBL) });
        sv(&e.ip, "placeholder", if proto == "ruida" { "192.168.1.100" } else { "192.168.4.1" });
        sv(&e.ip, "title", t(if proto == "ruida" { "m.ruidaIpTip" } else { "m.netIpTip" }));
    }
    let show = net_capable() && gs(&e.ps, "value") == NET;
    display(&e.ip, if show { "" } else { "none" });
    // Netzwerk-Suche: findet GRBL-Boards und Ruida-Steuerungen (netscan.rs).
    // Immer sichtbar, auch wenn ein USB-Port gewählt ist – ein Klick schaltet auf „Netzwerk“ um
    let find_btn = byid("net-find-btn");
    if find_btn.is_truthy() {
        display(&find_btn, if net_capable() { "" } else { "none" });
    }
    if !show {
        hide_find();
    }
    if !hb("isRuidaMachine") && !hb("isK40Machine") {
        display(&e.bs, if show { "none" } else { "" });
    }
}

// ------------------------------------------------------------------ Netzwerk-Suche (IP-Finder)

fn hide_find() {
    let f = els().find;
    if f.is_truthy() {
        display(&f, "none");
        sv(&f, "innerHTML", "");
    }
}
fn pick(addr: &str) {
    let e = els();
    if !e.ip.is_truthy() {
        return;
    }
    let ruida_dev = addr.ends_with(RUIDA_PORT);
    let addr = addr.strip_suffix(RUIDA_PORT).unwrap_or(addr); // Ruida: immer derselbe Port, nur die IP eintragen
    hide_find();
    lset(if ruida_dev { KEY_RUIDA_IP } else { KEY_NET_GRBL }, addr);
    if ruida_dev == hb("isRuidaMachine") {
        sv(&e.ip, "value", addr);
        log(&tv("net.picked", &[("addr", addr.into())]));
        return;
    }
    // andere Steuerung als die gewählte Maschine: Adresse merken und die Maschine wählen lassen – nie mit dem falschen
    // Protokoll verbinden und nie von selbst umstellen (Arbeitsraum, Nullpunkt und S-Wert hängen daran)
    lset(if ruida_dev { KEY_LAST_RUIDA } else { KEY_LAST }, NET);
    log(&tv(if ruida_dev { "net.isRuida" } else { "net.isGrbl" }, &[("addr", addr.into())]));
    if let Some(b) = qsa(&get(&win(), "document"), ".mw-open").first() {
        mcall(b, "click", &[]);
    }
}
/// Ruida am USB-Kabel: nur die Anschlüsse auflisten (FTDI zuerst) – an eine Ruida wird kein „?“ geschickt
async fn ruida_usb() -> Result<(), JsValue> {
    if connected() {
        return Ok(());
    }
    scan().await?;
    let ports = arr(&st(|s| s.ports.clone()));
    let Some(p) = ports.iter().find(|p| get(p, "chip") == "FTDI").or(ports.first()) else {
        log(&t("usb.ruidaNone"));
        return Ok(());
    };
    let e = els();
    sv(&e.ps, "value", get(p, "name"));
    dispatch(&e.ps, new_event("Event", "change"));
    log(&tv("usb.ruidaFound", &[("port", get(p, "name"))]));
    Ok(())
}
/// zuletzt gefundene Maschinen (Adresse, Firmware, Name)
fn known_devices() -> Vec<JsValue> {
    JSON::parse(&nz(lget(KEY_NET_FOUND), "[]")).map(|v| arr(&v)).unwrap_or_default()
}
fn addr_of(d: &JsValue) -> String {
    format!("{}:{}", gs(d, "ip"), gs(d, "port"))
}
/// Adressen, die die Suche zuerst und gründlich prüft
fn hints() -> JsValue {
    let e = els();
    let mut h = vec![jstr(&or(get(&e.ip, "value"), "".into())), lget(KEY_NET_GRBL)];
    h.extend(known_devices().iter().map(addr_of));
    let out = Array::new();
    let mut seen: Vec<String> = vec![];
    for s in h.iter().map(|s| jtrim(s)).filter(|s| !s.is_empty()) {
        if !seen.contains(&s) {
            out.push(&s.as_str().into());
            seen.push(s);
        }
    }
    out.into()
}
fn grbl_of(devs: &JsValue) -> Vec<JsValue> {
    arr(devs).into_iter().filter(|d| get(d, "kind") == "grbl").collect()
}
fn remember_found(devs: &JsValue) {
    let grbl = grbl_of(devs);
    if grbl.is_empty() {
        return;
    }
    // neue Funde vorne, alte (die diesmal nicht da waren) behalten – höchstens 8
    let merged = Array::new();
    for d in &grbl {
        merged.push(d);
    }
    for o in known_devices() {
        if !grbl.iter().any(|n| get(n, "ip") == get(&o, "ip") && get(n, "port") == get(&o, "port")) {
            merged.push(&o);
        }
    }
    let merged = merged.slice(0, 8);
    if let Ok(s) = JSON::stringify(&merged) {
        lset(KEY_NET_FOUND, &String::from(s));
    }
}
async fn find_devices() {
    let e = els();
    if !e.find.is_truthy() || st(|s| s.finding) || connected() {
        return;
    }
    if gs(&e.ps, "value") != NET && arr(&Array::from(&get(&e.ps, "options")).into()).iter().any(|o| get(o, "value") == NET) {
        sv(&e.ps, "value", NET);
        dispatch(&e.ps, new_event("Event", "change")); // Adressfeld zeigen
    }
    st(|s| s.finding = true);
    let btn = byid("net-find-btn");
    sv(&btn, "disabled", true);
    display(&e.find, "");
    sv(
        &e.find,
        "innerHTML",
        format!("<div class=\"net-find-busy\"><span class=\"net-spin\"></span>{}</div>", esc(&t("net.searching"))),
    );
    let res: Result<(), JsValue> = async {
        let r = acall("netScan", &[hints()]).await?;
        if r.is_null() || r.is_undefined() {
            return Err(js_sys::TypeError::new("r is undefined").into());
        }
        let devs = or(get(&r, "devices"), Array::new().into());
        remember_found(&devs);
        // Liste samt Beschriftung aus Rust (src-wasm/connlist.rs)
        let slots: Array = arr(&hc("machineSlots", &[]))
            .iter()
            .map(|m| obj(&[("connected", get(m, "connected")), ("port", get(m, "port"))]))
            .collect();
        let own = get(&r, "own");
        let html = hc(
            "netFindHtml",
            &[
                get(&host().0, "t"),
                obj(&[("own", if own.is_string() { own } else { "".into() }), ("devs", devs.clone()), ("slots", slots.into())]),
            ],
        );
        sv(&e.find, "innerHTML", html);
        let x = mcall(&e.find, "querySelector", &[".net-find-x".into()]);
        listen(&x, "click", |_| hide_find());
        for b in qsa(&e.find, ".net-find-item") {
            let b2 = b.clone();
            listen(&b, "click", move |_| pick(&jstr(&dataset(&b2, "addr"))));
        }
        let grbl = grbl_of(&devs);
        log(&tv("net.log", &[("n", get(&devs, "length")), ("g", (grbl.len() as f64).into())]));
        // genau eine Maschine gefunden: gleich eintragen (Liste bleibt zum Nachsehen offen)
        if hb("isRuidaMachine") {
            let ru: Vec<JsValue> = arr(&devs).into_iter().filter(|d| get(d, "kind") == "ruida").collect();
            if ru.len() == 1 && e.ip.is_truthy() {
                sv(&e.ip, "value", get(&ru[0], "ip"));
                lset(KEY_RUIDA_IP, &gs(&ru[0], "ip"));
            }
        } else if grbl.len() == 1 && e.ip.is_truthy() {
            sv(&e.ip, "value", addr_of(&grbl[0]));
            lset(KEY_NET_GRBL, &gs(&e.ip, "value"));
        }
        Ok(())
    }
    .await;
    if let Err(err) = res {
        sv(
            &e.find,
            "innerHTML",
            format!("<div class=\"net-find-none\">{}</div>", esc(&tv("net.error", &[("e", jstr(&err).into())]))),
        );
    }
    st(|s| s.finding = false);
    sv(&btn, "disabled", false);
}

async fn scan() -> Result<(), JsValue> {
    let e = els();
    if hb("isK40Machine") {
        // K40-Original-Board ist kein serieller Port, sondern ein USB-Gerät (CH341, 1a86:5512)
        let n = acall("k40Count", &[]).await?;
        st(|s| s.ports = Array::new().into());
        sv(&e.ps, "innerHTML", hc("k40OptsHtml", &[get(&host().0, "t"), n]));
        sync_ip_field();
        show_info();
        return Ok(());
    }
    let ports = acall("listPorts", &[]).await?;
    st(|s| s.ports = ports.clone());
    let list_v = arr(&ports);
    let ruida = hb("isRuidaMachine");
    let net = net_capable();
    let last = lget(if ruida { KEY_LAST_RUIDA } else { KEY_LAST });
    let cur = if gs(&e.ps, "value") == NET { String::new() } else { gs(&e.ps, "value") };
    // Ruida: USB-Kabel = serieller Port mit FTDI-Chip – den zuerst anbieten, wenn noch nichts gewählt war
    let ftdi = list_v.iter().find(|p| get(p, "chip") == "FTDI").map(|p| get(p, "name")).unwrap_or(JsValue::UNDEFINED);
    let keep: JsValue = if ruida {
        or(or(last.as_str().into(), ftdi), NET.into())
    } else if last == NET && net {
        NET.into()
    } else {
        or(cur.as_str().into(), last.as_str().into())
    };
    // Namen kommen vom USB-Gerät selbst – werden beim Bauen maskiert (src-wasm/connlist.rs)
    let list = !list_v.is_empty();
    let pl: Array = list_v
        .iter()
        .map(|p| obj(&[("name", get(p, "name")), ("chip", get(p, "chip")), ("product", get(p, "product"))]))
        .collect();
    sv(
        &e.ps,
        "innerHTML",
        hc(
            "portOptsHtml",
            &[
                get(&host().0, "t"),
                obj(&[("ruida", ruida.into()), ("net", net.into()), ("netVal", NET.into()), ("ports", pl.into())]),
            ],
        ),
    );
    if keep.is_truthy() && (list_v.iter().any(|p| get(p, "name") == keep) || (net && keep == NET)) {
        sv(&e.ps, "value", keep);
    } else if !ruida && net && list {
        sv(&e.ps, "value", get(&list_v[0], "name"));
    } else if ruida {
        sv(&e.ps, "value", NET);
    }
    sync_ip_field();
    show_info();
    Ok(())
}
fn scan_now() {
    run_now(async {
        let _ = scan().await;
    });
}

/// `/^COM\d/i`
fn com_port(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 4 && b[..3].eq_ignore_ascii_case(b"COM") && b[3].is_ascii_digit()
}
/// Mehrere Maschinen: Port-Feld zeigt den Anschluss der ausgewählten Maschine (WLAN: „Netzwerk“ + IP)
fn show_active_port() {
    let m = mach();
    let port = get(&m, "port");
    if !connected() || !port.is_truthy() || get(&m, "protocol") == "k40" {
        return;
    }
    let e = els();
    let p = jstr(&port);
    let options = Array::from(&get(&e.ps, "options"));
    let has = |v: &str| options.iter().any(|o| get(&o, "value") == v);
    let is_net = p.starts_with("tcp://") || (get(&m, "protocol") == "ruida" && !p.starts_with("/dev/") && !com_port(&p));
    if is_net {
        if !has(NET) {
            mcall(
                &e.ps,
                "insertAdjacentHTML",
                &["afterbegin".into(), format!("<option value=\"{NET}\">🌐 {}</option>", esc_html(&t("m.ruidaNet"))).into()],
            );
        }
        sv(&e.ps, "value", NET);
        sync_ip_field();
        if e.ip.is_truthy() {
            sv(&e.ip, "value", p.strip_prefix("tcp://").unwrap_or(&p));
            display(&e.ip, "");
        }
    } else {
        if !has(&p) {
            mcall(
                &e.ps,
                "insertAdjacentHTML",
                &["beforeend".into(), format!("<option value=\"{}\">{}</option>", esc_html(&p), esc_html(&p)).into()],
            );
        }
        sv(&e.ps, "value", p.as_str());
        sync_ip_field();
    }
}

// ------------------------------------------------------------------ Verbinden

fn show_info() {
    let info = byid("machine-info");
    if !info.is_truthy() {
        return;
    }
    let m = mach();
    let e = els();
    if connected() {
        let bi = get(&m, "info");
        let fw = get(&m, "firmware");
        let board = if get(&bi, "version").is_truthy() {
            let d = get(&bi, "date");
            tv(
                "m.boardLine",
                &[
                    ("name", or(get(&bi, "name"), fw.clone())),
                    ("v", get(&bi, "version")),
                    ("d", if d.is_truthy() { hc("fmtBuildDate", &[d]) } else { "–".into() }),
                ],
            )
        } else {
            String::new()
        };
        let host_l = if get(&bi, "host").is_truthy() { format!("\n{}", tv("m.hostLine", &[("h", get(&bi, "host"))])) } else { String::new() };
        let text = if fw.is_truthy() {
            tv("m.infoConnected", &[("fw", fw), ("v", get(&m, "version")), ("port", get(&m, "port"))])
                + &(if board.is_empty() { String::new() } else { format!("\n{board}") })
                + &host_l
        } else {
            tv("m.infoWaiting", &[("port", get(&m, "port"))])
        };
        sv(&info, "textContent", text);
    } else if hb("isK40Machine") {
        sv(&info, "textContent", t("m.k40Hint"));
    } else if hb("isRuidaMachine") {
        let h = t(if gs(&e.ps, "value") == NET { "m.ruidaNetHint" } else { "m.ruidaUsbHint" });
        sv(&info, "textContent", format!("{h}\n{}", t("m.ruidaOther")));
    } else if gs(&e.ps, "value") == NET {
        sv(&info, "textContent", t("m.netHint"));
    } else {
        let v = get(&e.ps, "value");
        let p = arr(&st(|s| s.ports.clone())).into_iter().find(|x| get(x, "name") == v);
        let hint = match &p {
            Some(p) => hc("chipHint", &[get(&host().0, "t"), get(p, "chip")]),
            None => "".into(),
        };
        let text: JsValue = match &p {
            Some(p) if hint.is_truthy() => tv("m.infoChip", &[("chip", get(p, "chip")), ("hint", hint)]).into(),
            _ => "".into(),
        };
        sv(&info, "textContent", text);
    }
}

fn set_connected_ui(on: bool) {
    let e = els();
    sv(&get(&host().0, "state"), "isDeviceConnected", on);
    sv(&e.cb, "innerHTML", if on { format!("⏏ {}", t("m.disconnect")) } else { format!("🔌 {}", t("rp.connect")) });
    toggle(&e.cb, "btn-danger-outline", on.into());
    sv(&e.ps, "disabled", on);
    sv(&e.bs, "disabled", on);
    if e.ip.is_truthy() {
        sv(&e.ip, "disabled", on);
    }
    let fb = byid("net-find-btn");
    if fb.is_truthy() {
        sv(&fb, "disabled", on);
    }
    if on {
        hide_find();
    }
    sync_wifi_btn();
    let dot = byid("header-conn-dot");
    let txt = byid("header-conn-text");
    if dot.is_truthy() {
        toggle(&dot, "online", on.into());
    }
    let others = jnum(&hc("connectedCount", &[])) - if on { 1.0 } else { 0.0 };
    if dot.is_truthy() && others > 0.0 {
        class_op(&dot, "add", "online");
    }
    if txt.is_truthy() {
        let m = mach();
        let fw = get(&m, "firmware");
        let head = if on {
            if fw.is_truthy() {
                jtrim(&format!("{} {}", jstr(&fw), jstr(&get(&m, "version"))))
            } else {
                t("nav.online")
            }
        } else if others > 0.0 {
            t("ms.notConnected")
        } else {
            t("nav.offline")
        };
        let tail = if others > 0.0 { format!(" (+{})", jstr(&others.into())) } else { String::new() };
        sv(&txt, "textContent", head + &tail);
    }
    if !on {
        set_state_badge(&"Offline".into());
    }
    show_info();
    update_buttons();
}

fn connect_failed(port: &str, e: &JsValue) -> String {
    tv("m.connectFailed", &[("port", port.into()), ("e", why_text(e).into())])
}

async fn connect_click() {
    let e = els();
    let m = mach();
    if connected() {
        if get(&get(&m, "job"), "active").is_truthy() && !mcall(&win(), "confirm", &[t("m.confirmDisconnect").into()]).is_truthy() {
            return;
        }
        if acall("disconnect", &[]).await.is_err() {
            return;
        }
        log(&t("m.disconnected"));
        set_connected_ui(connected()); // war noch eine andere Maschine verbunden, ist jetzt sie ausgewählt
        return;
    }
    if hb("isK40Machine") {
        let v = or(get(&e.ps, "value"), "k40:0".into());
        let part = jstr(&v).split(':').nth(1).map(String::from).unwrap_or_default();
        let index = js_sys::parse_int(&nz(part, "0"), 10);
        let index = if index.is_nan() { 0.0 } else { index };
        log(&t("m.connectingK40"));
        sv(&e.cb, "disabled", true);
        match acall("connectK40", &[index.into()]).await {
            Ok(_) => set_connected_ui(true),
            Err(err) => {
                log(&connect_failed("K40 USB", &err));
                set_connected_ui(false);
            }
        }
        sv(&e.cb, "disabled", false);
        return;
    }
    if hb("isRuidaMachine") {
        let net = gs(&e.ps, "value") == NET;
        let target = if net { jtrim(&jstr(&or(get(&e.ip, "value"), "".into()))) } else { gs(&e.ps, "value") };
        if target.is_empty() {
            log(&t(if net { "m.ruidaNoIp" } else { "m.choosePort" }));
            return;
        }
        log(&tv("m.connectingRuida", &[("target", target.as_str().into())]));
        sv(&e.cb, "disabled", true);
        match acall("connectRuida", &[target.as_str().into()]).await {
            Ok(_) => {
                lset(KEY_LAST_RUIDA, &gs(&e.ps, "value"));
                if gs(&e.ps, "value") == NET {
                    lset(KEY_RUIDA_IP, &target);
                }
                set_connected_ui(true);
            }
            Err(err) => {
                log(&connect_failed(&target, &err));
                log(&t("m.ruidaConnectHelp"));
                set_connected_ui(false);
            }
        }
        sv(&e.cb, "disabled", false);
        return;
    }
    let mut port = gs(&e.ps, "value");
    if port == NET {
        // GRBL über Netzwerk
        let raw = jtrim(&jstr(&or(get(&e.ip, "value"), "".into())));
        let addr = raw.strip_prefix("tcp://").unwrap_or(&raw).to_string();
        if addr.is_empty() {
            log(&t("m.ruidaNoIp"));
            return;
        }
        lset(KEY_NET_GRBL, &addr);
        lset(KEY_LAST, NET);
        port = format!("tcp://{addr}");
    }
    if port.is_empty() {
        log(&t("m.choosePort"));
        let _ = scan().await;
        return;
    }
    if do_connect(&port).await {
        return;
    }
    // Netzwerk-Maschine nicht erreichbar: oft hat der Router ihr eine neue Adresse gegeben -> suchen
    if port.starts_with("tcp://") && e.ip.is_truthy() {
        sv(&e.cb, "disabled", true);
        let old_addr = port[6..].to_string();
        log(&t("net.autoSearch"));
        let r = match acall("netScan", &[hints()]).await {
            Ok(r) if !r.is_null() && !r.is_undefined() => r,
            _ => {
                sv(&e.cb, "disabled", false);
                return;
            }
        };
        let devs = or(get(&r, "devices"), Array::new().into());
        remember_found(&devs);
        let grbl: Vec<JsValue> = grbl_of(&devs).into_iter().filter(|d| addr_of(d) != old_addr).collect();
        // dieselbe Maschine wie beim letzten Mal bevorzugen (gleiche Firmware/gleicher Name)
        let before = known_devices().into_iter().find(|d| addr_of(d) == old_addr || get(d, "ip") == old_addr.as_str());
        // Hat die Maschine einen eigenen Namen, zählt NUR der – sonst landet man bei mehreren gleichen Boards an der falschen
        let named: JsValue = match &before {
            Some(b) if get(b, "host").is_truthy() && !hc("isDefaultHost", &[get(b, "host")]).is_truthy() => get(b, "host"),
            _ => "".into(),
        };
        let same: Vec<JsValue> = if named.is_truthy() {
            grbl.iter().filter(|d| get(d, "host") == named).cloned().collect()
        } else if let Some(b) = &before {
            grbl.iter()
                .filter(|d| {
                    (get(d, "firmware").is_truthy() && get(d, "firmware") == get(b, "firmware"))
                        || (get(d, "name").is_truthy() && get(d, "name") == get(b, "name"))
                })
                .cloned()
                .collect()
        } else {
            vec![]
        };
        let pick_dev = if same.len() == 1 {
            Some(same[0].clone())
        } else if !named.is_truthy() && grbl.len() == 1 {
            Some(grbl[0].clone())
        } else {
            None
        };
        if let Some(d) = pick_dev {
            let addr = addr_of(&d);
            sv(&e.ip, "value", addr.as_str());
            lset(KEY_NET_GRBL, &addr);
            log(&tv("net.autoFound", &[("addr", addr.as_str().into())]));
            sv(&e.cb, "disabled", false);
            do_connect(&format!("tcp://{addr}")).await;
        } else {
            log(&t(if grbl.is_empty() { "net.autoNone" } else { "net.autoMany" }));
            sv(&e.cb, "disabled", false);
            if !grbl.is_empty() {
                run_now(find_devices());
            }
        }
    }
}

/// Verbinden; true = hat geklappt
async fn do_connect(port: &str) -> bool {
    let e = els();
    log(&tv("m.connecting", &[("port", port.into()), ("baud", get(&e.bs, "value"))]));
    let res: Result<(), JsValue> = async {
        let b = js_sys::parse_int(&gs(&e.bs, "value"), 10);
        let baud = if b.is_nan() || b == 0.0 { 115200.0 } else { b };
        if hb("isMarlinMachine") {
            let laser = get(&hc("currentMachine", &[]), "kind") == "laser";
            acall("connectMarlin", &[port.into(), baud.into(), laser.into()]).await?;
        } else {
            acall("connect", &[port.into(), baud.into()]).await?;
            // Meldet sich keine GRBL-Firmware, läuft evtl. etwas anderes (z. B. Estlcam auf einem Arduino)
            set_timeout(
                || {
                    let m = mach();
                    if connected() && get(&m, "protocol") == "grbl" && !get(&m, "firmware").is_truthy() {
                        log(&t("m.noGrblAnswer"));
                    }
                },
                4500.0,
            );
        }
        Ok(())
    }
    .await;
    match res {
        Ok(()) => {
            if !port.starts_with("tcp://") {
                lset(KEY_LAST, port);
            }
            set_connected_ui(true);
            true
        }
        Err(err) => {
            log(&if jstr(&err) == "already-connected" {
                format!("[{}] {}.", t("ms.title"), why_text(&err))
            } else {
                connect_failed(port, &err)
            });
            set_connected_ui(false);
            false
        }
    }
}

// ------------------------------------------------------------------ Status-Anzeige

fn set_state_badge(s: &JsValue) {
    let el = byid("machine-state");
    if !el.is_truthy() {
        return;
    }
    let key = format!("m.state.{}", jstr(s));
    let tk = t(&key);
    let label: JsValue = if tk == key { s.clone() } else { tk.into() };
    let tc = get(&get(&mach(), "job"), "toolChange").is_truthy() && *s == "Idle";
    sv(&el, "textContent", if tc { t("m.state.ToolChange").into() } else { label });
    let cls = if tc { "m-state-hold".to_string() } else { jstr(&hc("slotStateClass", &[s.clone()])) };
    sv(&el, "className", format!("m-state {cls}"));
}

// Position zeigen: mm mit 2 Stellen, Zoll mit 4 (die Werte selbst bleiben mm)
fn fmt(v: f64) -> JsValue {
    hc("fmtLen", &[(js_sys::Math::round(v * 100.0) / 100.0).into(), 2.into()])
}
fn show_pos() {
    let lp = get(&host().0, "liveMachinePos");
    for (id, k) in [("pos-x", "x"), ("pos-y", "y"), ("pos-z", "z")] {
        let el = byid(id);
        if el.is_truthy() {
            sv(&el, "textContent", fmt(jnum(&get(&lp, k))));
        }
    }
    let un = byid("dro-unit");
    if un.is_truthy() {
        sv(&un, "textContent", hc("unitName", &[]));
    }
}
fn update_buttons() {
    let can = hb("canCommand");
    let alarm = get(&status(), "state") == "Alarm";
    for b in qsa(&get(&win(), "document"), "#m-home, #m-zero-home, #m-zero-xy, #m-zero-z, #m-goto-zero") {
        sv(&b, "disabled", !can || (alarm && !matches!(gs(&b, "id").as_str(), "m-home" | "m-zero-home")));
    }
    let unlock = byid("m-unlock");
    if unlock.is_truthy() {
        sv(&unlock, "disabled", !connected());
        toggle(&unlock, "m-attention", alarm.into());
    }
    let reset = byid("m-reset");
    if reset.is_truthy() {
        sv(&reset, "disabled", !connected());
    }
}

fn on_machine(ev: &JsValue) {
    let d = or(get(ev, "detail"), Object::new().into());
    let ty = jstr(&get(&d, "type"));
    let data = get(&d, "data");
    let m = mach();
    match ty.as_str() {
        "status" => {
            let s = get(&m, "status");
            let lp = get(&host().0, "liveMachinePos");
            let wpos = get(&s, "wpos");
            sv(&lp, "x", at(&wpos, 0));
            sv(&lp, "y", at(&wpos, 1));
            sv(&lp, "z", at(&wpos, 2));
            show_pos();
            let mp = byid("machine-mpos");
            // ausgelöste Eingänge zeigt ui/pinLeds.ts als Lämpchen
            if mp.is_truthy() {
                let mpos = get(&s, "mpos");
                let f = |i| fmt(jnum(&at(&mpos, i)));
                sv(&mp, "textContent", tv("m.mpos", &[("x", f(0)), ("y", f(1)), ("z", f(2))]));
            }
            extax::show(&get(&s, "ext"));
            let fs = byid("machine-fs");
            if fs.is_truthy() {
                let state = get(&s, "state");
                let text = if state == "Run" || state == "Jog" {
                    let feed = jnum(&get(&s, "feed"));
                    let f = if hb("isInch") {
                        jstr(&hc("fmtFeed", &[feed.into()]))
                    } else {
                        format!("F{}", jstr(&js_sys::Math::round(feed).into()))
                    };
                    format!("{f} S{}", jstr(&js_sys::Math::round(jnum(&get(&s, "spindle"))).into()))
                } else {
                    String::new()
                };
                sv(&fs, "textContent", text);
            }
            // Vorschub-/Spindel-Override zeigt ui/spindlePanel.ts (mit Schiebereglern)
            let ov = format!("{}%", jstr(&at(&get(&s, "ov"), 1)));
            for b in qsa(&get(&win(), "document"), "[data-rt^=rapid]") {
                toggle(&b, "active", (gs(&b, "textContent") == ov).into());
            }
            set_state_badge(&get(&s, "state"));
            let al = byid("machine-alarm");
            if al.is_truthy() {
                let show = get(&s, "state") == "Alarm";
                display(&al, if show { "" } else { "none" });
                // Alarm 1 kommt bei harten Endschaltern auch, wenn man im Stillstand einen Schalter drückt → Hinweis auf den Test
                if show {
                    let la = get(&m, "lastAlarm");
                    let txt = if la.is_truthy() { jstr(&hc("alarmText", &[la.clone()])) } else { t("m.alarmGeneric") };
                    let extra = if la == 1 { format!("<br>{}", t("pin.alarm1Hint")) } else { String::new() };
                    sv(&al, "innerHTML", format!("⚠ {txt}<br><b>{}</b>{extra}", t("m.alarmHelp")));
                }
            }
            update_buttons();
            redraw();
        }
        "info" => show_info(),
        "welcome" | "connected" => set_connected_ui(true),
        "disconnected" => set_connected_ui(false),
        "alarm" => {
            let al = byid("machine-alarm");
            if al.is_truthy() {
                display(&al, "");
                let txt = jstr(&hc("alarmText", &[get(&data, "code")]));
                sv(&al, "innerHTML", format!("⚠ {txt}<br><b>{}</b>", t("m.alarmHelp")));
            }
        }
        "job-progress" | "job-done" | "job-toolchange" => {
            update_buttons();
            set_state_badge(&or(get(&status(), "state"), "Offline".into()));
        }
        _ => {}
    }
}

// ------------------------------------------------------------------ Mehrere Maschinen

// Liste aller Verbindungen: anklicken = auswählen (Befehle und Jobs gehen an die ausgewählte),
// „+“ = weiteren Platz zum Verbinden („Alle stoppen“ bedient das Fenster selbst)
fn render_slots() {
    let sb = els().slots;
    if !sb.is_truthy() {
        return;
    }
    let n = jnum(&hc("connectedCount", &[]));
    if n == 0.0 {
        display(&sb, "none");
        sv(&sb, "innerHTML", "");
        return;
    }
    display(&sb, "");
    // Liste samt Beschriftung aus Rust (src-wasm/connlist.rs). „Alle stoppen“ ist Pflicht, wenn zwei oder mehr verbunden sind
    let slots: Array = arr(&hc("machineSlots", &[]))
        .iter()
        .map(|s| {
            let info = get(s, "info");
            obj(&[
                ("id", get(s, "id")),
                ("active", get(s, "active")),
                ("connected", get(s, "connected")),
                ("state", get(s, "state")),
                ("mode", get(s, "mode")),
                ("port", get(s, "port")),
                ("firmware", get(s, "firmware")),
                ("info", obj(&[("host", get(&info, "host")), ("name", get(&info, "name"))])),
                ("job", get(s, "job")),
            ])
        })
        .collect();
    let html = hc("slotsHtml", &[get(&host().0, "t"), obj(&[("canAdd", get(&mach(), "connected")), ("slots", slots.into())])]);
    sv(&sb, "innerHTML", html);
    for b in qsa(&sb, ".m-slot") {
        let b2 = b.clone();
        listen(&b, "click", move |_| {
            let _ = call("selectMachine", &[dataset(&b2, "id")]);
        });
    }
    let add = mcall(&sb, "querySelector", &["#m-slot-add".into()]);
    listen(&add, "click", |_| {
        run_now(async {
            if acall("newMachineSlot", &[]).await.is_err() {
                return;
            }
            log(&t("ms.addHint"));
            scan_now();
        })
    });
}

// ------------------------------------------------------------------ Steuerknöpfe

/// Nur mit Maschine; Fehler kommen als Meldung in die Konsole
fn guard<F, Fut>(f: F) -> impl FnMut(JsValue) + 'static
where
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = Result<(), JsValue>> + 'static,
{
    move |_| {
        if !connected() {
            log(&t("conn.connectFirst"));
            return;
        }
        let fut = f();
        run_now(async move {
            if let Err(e) = fut.await {
                log(&err_line(&e));
            }
        });
    }
}
/// während eines Antast-Ablaufs keine Fahrten und kein Nullpunkt dazwischen
fn no_probe<F, Fut>(f: F) -> impl FnMut(JsValue) + 'static
where
    F: Fn() -> Fut + Clone + 'static,
    Fut: Future<Output = Result<(), JsValue>> + 'static,
{
    guard(move || {
        let f = f.clone();
        async move {
            if hb("probeRunning") {
                log(&t("pr.running"));
                return Ok(());
            }
            f().await
        }
    })
}
async fn send(line: &str) -> Result<(), JsValue> {
    acall("send", &[line.into()]).await.map(|_| ())
}

// ------------------------------------------------------------------ Nullfahrt: Referenzfahrt, dann dort X/Y = 0

thread_local! {
    static ZERO_HOME: Cell<bool> = const { Cell::new(false) };
}
/// $H abwarten und erst, wenn das Board sie bestätigt hat und die Maschine wirklich steht, X/Y dort auf 0 setzen.
/// Bei allem anderen (Stopp, Alarm, getrennt, gefahren, andere Maschine) bleibt der Nullpunkt, wie er war. Z wird nie gesetzt.
async fn zero_home() -> Result<(), JsValue> {
    if hb("isLathe") {
        log(&t("lathe.noMove"));
        return Ok(());
    }
    if !is_grbl() || ZERO_HOME.get() {
        return Ok(());
    }
    if zero_home_job() {
        log(&t("m.why.job running"));
        return Ok(());
    }
    ZERO_HOME.set(true);
    let r = zero_home_run().await;
    ZERO_HOME.set(false);
    log(&t(if r { "m.zeroHomeDone" } else { "m.zeroHomeFail" }));
    Ok(())
}
fn zero_home_job() -> bool {
    get(&get(&mach(), "job"), "active").is_truthy() || get(&get(&host().0, "streamState"), "isRunning").is_truthy()
}
async fn zero_home_run() -> bool {
    let id = hc("activeMachineId", &[]);
    let ok = |a: Result<JsValue, JsValue>| a.is_ok_and(|a| get(&a, "ok").is_truthy());
    if !ok(acall("sendAndWait", &["$H".into(), ZERO_HOME_TIMEOUT.into()]).await) {
        return false;
    }
    let mut waited = 0.0;
    loop {
        let same = connected() && id == hc("activeMachineId", &[]) && !zero_home_job() && !hb("probeRunning");
        match zero_home_step(same, &jstr(&get(&status(), "state")), waited) {
            ZeroHome::Stop => return false,
            ZeroHome::Zero => break,
            ZeroHome::Wait => {}
        }
        sleep(100.0).await;
        waited += 100.0;
    }
    ok(acall("sendAndWait", &[hc("zeroCommand", &["XY".into()])]).await)
}

// ------------------------------------------------------------------ Bettgröße aus $130/$131

async fn sync_bed() -> Result<(), JsValue> {
    let m = mach();
    let w = byid("bed-w");
    let h = byid("bed-h");
    if get(&m, "protocol") == "ruida" {
        let b = get(&m, "ruidaBed");
        if !b.is_truthy() {
            log(&t("conn.ruidaNoBed"));
            return Ok(());
        }
        sv(&w, "value", fixed(jnum(&get(&b, "w")), 0));
        sv(&h, "value", fixed(jnum(&get(&b, "h")), 0));
        log(&tv("conn.syncedX", &[("v", get(&w, "value"))]));
        log(&tv("conn.syncedY", &[("v", get(&h, "value"))]));
        dispatch(&w, new_event("Event", "input"));
        dispatch(&h, new_event("Event", "input"));
        redraw();
        return Ok(());
    }
    log(&t("conn.readingLimits"));
    if !mcall(&get(&m, "settings"), "has", &["$130".into()]).is_truthy() {
        acall("sendAndWait", &["$$".into(), 5000.into(), true.into()]).await?;
    }
    let pf = |k: &str| js_sys::parse_float(&jstr(&or(setting(k), "".into())));
    let x = pf("$130");
    let y = pf("$131");
    if x > 0.0 && w.is_truthy() {
        sv(&w, "value", fixed(x, 0));
        log(&tv("conn.syncedX", &[("v", get(&w, "value"))]));
        dispatch(&w, new_event("Event", "input"));
    }
    if y > 0.0 && h.is_truthy() {
        sv(&h, "value", fixed(y, 0));
        log(&tv("conn.syncedY", &[("v", get(&h, "value"))]));
        dispatch(&h, new_event("Event", "input"));
    }
    redraw();
    Ok(())
}

// ------------------------------------------------------------------ Beim Verbinden: Bett auslesen, Referenzfahrt

fn checked(el: &JsValue) -> bool {
    get(el, "checked").is_truthy()
}
fn save_auto() {
    let e = els();
    if let Ok(s) = JSON::stringify(&obj(&[("bed", checked(&e.auto_bed).into()), ("home", checked(&e.auto_home).into())])) {
        lset(AUTO_KEY, &String::from(s));
    }
}
fn is_grbl() -> bool {
    let m = mach();
    get(&m, "protocol") == "grbl" && get(&m, "firmware") != "Marlin"
}
// Referenzfahrt nie ungefragt (Issue #15): nur bei neuer Verbindung, nach Rückfrage, danach alles noch einmal prüfen (connectHome.ts)
fn home_ctx(switched: bool) -> JsValue {
    let m = mach();
    obj(&[
        ("wanted", checked(&els().auto_home).into()),
        ("switched", switched.into()),
        ("grbl", is_grbl().into()),
        ("connected", get(&m, "connected")),
        ("setting22", setting("$22")),
        ("state", get(&status(), "state")),
        ("jobActive", or(get(&get(&m, "job"), "active"), get(&get(&host().0, "streamState"), "isRunning"))),
    ])
}
async fn on_connect_setup(id: JsValue, switched: bool) {
    let grbl = is_grbl();
    if checked(&els().auto_bed) && (grbl || get(&mach(), "protocol") == "ruida") {
        let _ = sync_bed().await;
    }
    if id != hc("activeMachineId", &[]) {
        return;
    }
    let step = jstr(&hc("autoHomeStep", &[home_ctx(switched)]));
    if step == "skip" {
        return;
    }
    if step == "off22" {
        log(&t("conn.autoHomeOff"));
        return;
    }
    if step == "busy" {
        log(&tv("m.jogNotIdle", &[("s", get(&status(), "state"))]));
        return;
    }
    let choices = Array::of2(
        &obj(&[("key", "no".into()), ("label", t("dlg.cancel").into()), ("cancel", true.into())]),
        &obj(&[("key", "home".into()), ("label", t("conn.autoHomeStart").into()), ("primary", true.into())]),
    );
    let Ok(answer) =
        acall("askChoice", &[t("conn.autoHomeAskTitle").into(), t("conn.autoHomeAskText").into(), choices.into(), true.into()]).await
    else {
        return;
    };
    if answer != "home" {
        log(&t("conn.autoHomeNo"));
        return;
    }
    // während der Rückfrage kann sich alles geändert haben (andere Maschine, getrennt, gefahren, Haken weg)
    if id != hc("activeMachineId", &[]) {
        log(&t("conn.autoHomeGone"));
        return;
    }
    let again = jstr(&hc("autoHomeStep", &[home_ctx(false)]));
    if again == "busy" {
        log(&tv("m.jogNotIdle", &[("s", get(&status(), "state"))]));
        return;
    }
    if again != "ask" {
        log(&t("conn.autoHomeGone"));
        return;
    }
    log(&t("conn.autoHoming"));
    if let Err(e) = send("$H").await {
        log(&format!("{} {}", t("log.error"), jstr(&e)));
    }
}
/// warten, bis sich das Board gemeldet hat (Firmware und erster Status), höchstens 5 s
fn connect_wait(port: JsValue, id: JsValue, tries: Rc<Cell<u32>>, switched: bool) {
    let m = mach();
    if !connected() || get(&m, "port") != port || hc("activeMachineId", &[]) != id {
        return;
    }
    let ready = get(&m, "firmware").is_truthy() && get(&status(), "state").is_truthy();
    if ready || {
        tries.set(tries.get() + 1);
        tries.get() > 25
    } {
        set_timeout(move || run_now(on_connect_setup(id, switched)), 500.0);
        return;
    }
    set_timeout(move || connect_wait(port, id, tries, switched), 200.0);
}

// ------------------------------------------------------------------ WLAN einrichten

// Knopf nur bei Boards mit WLAN (FluidNC, grblHAL, Grbl_ESP32, MKS DLC32 …)
fn sync_wifi_btn() {
    let b = byid("wifi-setup-btn");
    if b.is_truthy() {
        display(&b, if connected() && hc("wifiFirmware", &[]) != "none" { "" } else { "none" });
    }
}

// ------------------------------------------------------------------ Konsole

async fn send_command() {
    let e = els();
    let cmd = jtrim(&gs(&e.cmd, "value"));
    if cmd.is_empty() {
        return;
    }
    // Einstellung mit Zeichen, die GRBL unterwegs abfängt (z. B. WLAN-Passwort mit ! ? ~ oder Umlauten)
    if ((cmd.starts_with('$') || cmd.starts_with("[ESP")) && cmd.contains('=')) || cmd.starts_with("[ESP") {
        let rest: JsValue = JsString::from(cmd.as_str()).replace_by_pattern(&RegExp::new(r"^[^=\]]*[=\]]", ""), "").into();
        let r = hc("analyze", &[rest]);
        let rt = get(&r, "realtime");
        let na = get(&r, "nonAscii");
        if get(&rt, "length").is_truthy() || get(&na, "length").is_truthy() {
            let c = Array::from(&rt).concat(&Array::from(&na)).join(" ");
            log(&tv("wifi.consoleWarn", &[("c", c.into())]));
            if hc("wifiFirmware", &[]) != "none" {
                hc("openWifiSetup", &[get(&host().0, "log")]);
            }
            return;
        }
    }
    sv(&e.cmd, "value", "");
    if !connected() {
        log(&format!("> {cmd}"));
        log(&t("m.demoCmd"));
        return;
    }
    // Echtzeit-Kürzel in der Konsole
    if cmd == "?" || cmd == "!" || cmd == "~" {
        log(&format!("> {cmd}"));
        let _ = acall("realtime", &[(cmd.as_bytes()[0] as f64).into()]).await;
        return;
    }
    // eine einzelne Einstellung abgefragt ($73, nicht $$): die Antwort in der Konsole zeigen
    if let Some(asked) = RegExp::new(r"^\$([^=\s$]+)$", "").exec(&cmd) {
        hc("echoSettingReply", &[format!("${}", jstr(&asked.get(1))).into()]);
    }
    match send(&cmd).await {
        Ok(()) => {
            hc("noteManualLine", &[cmd.as_str().into()]);
        }
        Err(err) => log(&err_line(&err)),
    }
}

// ------------------------------------------------------------------ Manuelles Fahren

fn prefs() -> JsValue {
    st(|s| s.prefs.clone())
}
fn prefs_hold() -> bool {
    get(&prefs(), "hold").is_truthy()
}
fn save_prefs() {
    if let Ok(s) = JSON::stringify(&prefs()) {
        lset(PREFS_KEY, &String::from(s));
    }
}
fn level_feed(p: &JsValue) -> JsValue {
    idx(&get(p, "feeds"), &get(p, "level"))
}
fn show_prefs() {
    let e = els();
    let p = prefs();
    if e.slider.is_truthy() {
        sv(&e.slider, "value", jstr(&level_feed(&p)));
    }
    if e.fdisp.is_truthy() {
        let src = if e.slider.is_truthy() { get(&e.slider, "value") } else { level_feed(&p) };
        let src = if src.is_null() || src.is_undefined() { level_feed(&p) } else { src };
        sv(&e.fdisp, "textContent", hc("fmtFeed", &[jnum(&src).into()]));
    }
    for b in &e.levels {
        toggle(b, "active", (dataset(b, "level") == get(&p, "level")).into());
    }
    if e.hold.is_truthy() {
        sv(&e.hold, "checked", get(&p, "hold"));
    }
    let js = byid("jog-steps");
    if js.is_truthy() {
        toggle(&js, "jog-steps-off", get(&p, "hold"));
    }
    let pad = byid("jog-pad");
    if pad.is_truthy() {
        toggle(&pad, "jog-hold-mode", get(&p, "hold"));
    }
    sync_hold_note();
}
// Haltemodus an, aber die Steuerung kann ihn nicht (Marlin, Ruida, K40): Hinweis statt stiller Knöpfe
fn sync_hold_note() {
    let note = byid("jog-hold-note");
    if note.is_truthy() {
        let m = mach();
        let show = prefs_hold() && connected() && !hc("holdSupported", &[get(&m, "protocol"), get(&m, "firmware")]).is_truthy();
        display(&note, if show { "" } else { "none" });
    }
}
fn label_steps() {
    let e = els();
    let mm = hc("jogStepsMm", &[]);
    let names = hc("jogStepLabels", &[]);
    // gewählt bleibt der größte Schritt, der nicht größer ist als der bisherige (nie unbemerkt ein größerer Sprung)
    let had = e.steps.iter().any(|b| class_has(b, "active"));
    let pick = hc("jogStepIndex", &[st(|s| s.active_step.clone())]);
    for (i, b) in e.steps.iter().enumerate() {
        let mi = at(&mm, i as u32);
        if mi.is_undefined() {
            continue;
        }
        sv(&get(b, "dataset"), "step", jstr(&mi));
        sv(b, "textContent", at(&names, i as u32));
        toggle(b, "active", (had && JsValue::from(i as f64) == pick).into());
    }
    if had {
        let v = idx(&mm, &pick);
        st(|s| s.active_step = v);
    }
    show_prefs();
}
fn distance() -> JsValue {
    let e = els();
    let v = js_sys::parse_float(&jstr(&or(get(&e.custom, "value"), "".into())));
    if v > 0.0 {
        v.into()
    } else {
        st(|s| s.active_step.clone())
    }
}
fn feed() -> JsValue {
    let e = els();
    if e.slider.is_truthy() {
        js_sys::parse_int(&gs(&e.slider, "value"), 10).into()
    } else {
        1000.into()
    }
}
fn press(btn: &JsValue) {
    if !prefs_hold() || class_has(btn, "holding") {
        return;
    }
    let dir = hc("dirFromCmd", &[or(dataset(btn, "cmd"), "".into())]);
    let b2 = btn.clone();
    let on_end = fn0(move || {
        class_op(&b2, "remove", "holding");
        JsValue::UNDEFINED
    });
    if hc("holdPress", &[dir, st(|s| s.feed_fn.clone()), on_end]).is_truthy() {
        class_op(btn, "add", "holding");
    }
}
const AXES: [&str; 3] = ["X", "Y", "Z"];
fn axis(i: &JsValue) -> JsValue {
    match i.as_f64() {
        Some(v) if v == 0.0 || v == 1.0 || v == 2.0 => AXES[v as usize].into(),
        _ => JsValue::UNDEFINED,
    }
}
/// Demo-Fahren ohne Maschine – vorher handleJogClick in src/jogSimulator.ts (gleiche Prüfungen, gleiche Meldungen).
/// Nur die angezeigte Position ändert sich; gesendet wird nichts.
/// host: t, log, liveMachinePos, fmtLen
#[wasm_bindgen]
pub fn demo_jog(host: JsValue, btn: JsValue, get_distance: JsValue, get_feed: JsValue, redraw_fn: JsValue) {
    demo_jog_with(&Host(host), &btn, &get_distance, &get_feed, &redraw_fn);
}
fn demo_jog_with(h: &Host, btn: &JsValue, get_distance: &JsValue, get_feed: &JsValue, redraw_fn: &JsValue) {
    let call0 = |f: &JsValue| f.dyn_ref::<Function>().map(|f| f.call0(&JsValue::NULL).unwrap_or(JsValue::UNDEFINED)).unwrap_or(JsValue::UNDEFINED);
    let cmd = or(mcall(btn, "getAttribute", &["data-cmd".into()]), "".into());
    let cmd = JsString::from(jstr(&cmd));
    if cmd.length() == 0 {
        return;
    }
    let distance = jnum(&call0(get_distance));
    let feed = call0(get_feed);
    let parts: Vec<JsString> = cmd.split(" ").iter().map(|p| JsString::from(jstr(&p))).collect();
    let bed = |id: &str, dflt: f64| {
        let el = byid(id);
        if el.is_truthy() {
            js_sys::parse_float(&gs(&el, "value"))
        } else {
            dflt
        }
    };
    let max_w = bed("bed-w", 300.0);
    let max_h = bed("bed-h", 300.0);
    let live = get(&h.0, "liveMachinePos");
    let (mut x, mut y, mut z) = (jnum(&get(&live, "x")), jnum(&get(&live, "y")), jnum(&get(&live, "z")));
    let split = |p: &JsString| (String::from(p.char_at(0)), js_sys::parse_int(&String::from(p.substring(1, p.length())), 10));
    for p in &parts {
        let (a, dir) = split(p);
        match a.as_str() {
            "X" => x += dir * distance,
            "Y" => y += dir * distance,
            "Z" => z += dir * distance,
            _ => {}
        }
    }
    if x < 0.0 || x > max_w {
        h.log(&h.tv("jog.blockedAxis", &[("axis", "X".into()), ("v", fixed(x, 1).into())]));
        return;
    }
    if y < 0.0 || y > max_h {
        h.log(&h.tv("jog.blockedAxis", &[("axis", "Y".into()), ("v", fixed(y, 1).into())]));
        return;
    }
    if z < -50.0 || z > 100.0 {
        h.log(&h.t("jog.blockedZ"));
        return;
    }
    sv(&live, "x", x);
    sv(&live, "y", y);
    sv(&live, "z", z);
    let axes: Vec<String> = parts
        .iter()
        .map(|p| {
            let (a, dir) = split(p);
            format!("{a}{}", fixed(dir * distance, 3))
        })
        .collect();
    let jog = format!("$J=G91 G21 F{} {}", jstr(&feed), axes.join(" "));
    h.log(&format!("> {jog}"));
    for (id, k) in [("pos-x", "x"), ("pos-y", "y"), ("pos-z", "z")] {
        let el = byid(id);
        if el.is_truthy() {
            sv(&el, "textContent", h.call("fmtLen", &[get(&live, k), 2.into()]));
        }
    }
    let _ = redraw_fn.dyn_ref::<Function>().map(|f| f.call0(&JsValue::NULL));
    h.log(&h.t("m.demoJog"));
}
// Achsen A, B, C und Fahren mit der Tastatur
#[path = "extax.rs"]
mod extax;
#[path = "keyjog.rs"]
mod keyjog;

async fn jog_click(btn: JsValue) {
    if prefs_hold() {
        return; // im Haltemodus fährt nur das Gedrückthalten
    }
    if !connected() {
        // Demo: Position nur anzeigen
        let (d, f, r) = st(|s| (s.distance_fn.clone(), s.feed_fn.clone(), s.redraw_fn.clone()));
        demo_jog_with(&host(), &btn, &d, &f, &r);
        return;
    }
    if !hb("canCommand") {
        log(&t("m.why.job running"));
        return;
    }
    if hb("probeRunning") {
        log(&t("pr.running"));
        return;
    }
    let s = status();
    let st_v = get(&s, "state");
    if st_v == "Alarm" {
        log(&t("m.unlockFirst"));
        return;
    }
    if st_v != "Idle" && st_v != "Jog" {
        log(&tv("m.jogNotIdle", &[("s", st_v)]));
        return;
    }
    let d = jnum(&distance());
    let want = Array::of3(&0.into(), &0.into(), &0.into());
    for p in jstr(&or(dataset(&btn, "cmd"), "".into())).split(' ') {
        let i = match p.chars().next() {
            Some('X') => 0,
            Some('Y') => 1,
            Some('Z') => 2,
            _ => continue,
        };
        want.set(i, (js_sys::parse_int(&p[1..], 10) * d).into());
    }
    // nicht über das Bett hinaus (jogLimit.ts); läuft noch ein Schritt, zählt dessen Ziel statt der gemeldeten Position.
    // Mit eigenem Nullpunkt gilt die Bett-Grenze nicht (jogBed), referenziert dann die Verfahrwege $130–$132 (travelBox)
    let jog_end = st(|s| s.jog_end.clone());
    let from = if st_v == "Jog" && jog_end.is_truthy() { jog_end } else { mcall(&get(&s, "wpos"), "slice", &[0.into(), 3.into()]) };
    // nur Rust rechnet die Grenzen (jogRulesRust.ts); ohne Antwort wird nicht gefahren
    let bx = hc("travelBox", &[hc("travelEnv", &[])]);
    let bed = hc("jogBed", &[hc("bedSizeMm", &[]), get(&s, "mpos"), get(&s, "wpos"), bx.clone()]);
    let r = if bed.is_truthy() { hc("clampJog", &[from.clone(), want.into(), bed.clone()]) } else { JsValue::NULL };
    if !r.is_truthy() || !bx.is_truthy() {
        log(&t("jog.noRust"));
        return;
    }
    let delta = get(&r, "delta");
    for i in arr(&get(&r, "clamped")) {
        let key = if idx(&delta, &i).is_truthy() { "jog.toEdge" } else { "jog.atEdge" };
        let b = if i.is_truthy() { get(&bed, "h") } else { get(&bed, "w") };
        log(&tv(key, &[("axis", axis(&i)), ("b", b)]));
    }
    for (i, rr) in arr(&bx).iter().enumerate() {
        let iv = JsValue::from(i as f64);
        if !rr.is_truthy() || !idx(&delta, &iv).is_truthy() {
            continue;
        }
        let dv = hc("clampAxis", &[idx(&from, &iv), idx(&delta, &iv), at(rr, 0), at(rr, 1)]);
        if dv != idx(&delta, &iv) {
            let _ = Reflect::set(&delta, &iv, &dv);
            log(&tv("hj.travelEdge", &[("axis", axis(&iv))]));
        }
    }
    let axes: Vec<String> = arr(&delta)
        .iter()
        .enumerate()
        .filter(|(_, v)| v.is_truthy())
        .map(|(i, v)| format!("{}{}", jstr(&axis(&JsValue::from(i as f64))), fixed(jnum(v), 3)))
        .collect();
    if axes.is_empty() {
        return;
    }
    let end: Array = arr(&from)
        .iter()
        .enumerate()
        .map(|(i, v)| JsValue::from(jnum(v) + jnum(&at(&delta, i as u32))))
        .collect();
    st(|s| s.jog_end = end.into());
    let line = format!("$J=G21 G91 {} F{}", axes.join(" "), jstr(&feed()));
    if let Err(e) = send(&line).await {
        st(|s| s.jog_end = JsValue::NULL);
        log(&format!("{} {}", t("log.error"), jstr(&e)));
    }
}

// ------------------------------------------------------------------ Start

/// Reiter „Maschine“ verbinden (einmal beim Start). `host` trägt die Funktionen des Fensters.
#[wasm_bindgen]
pub fn conn_init(host_v: JsValue) {
    HOST.with(|h| *h.borrow_mut() = Some(Host(host_v)));
    let doc = get(&win(), "document");
    let e = Els {
        ps: byid("port-select"),
        bs: byid("baud-select"),
        cb: byid("connect-btn"),
        cmd: byid("cmd-input"),
        ip: byid("ruida-ip"),
        find: byid("net-find-list"),
        slots: byid("m-slots"),
        auto_bed: byid("conn-auto-bed"),
        auto_home: byid("conn-auto-home"),
        custom: byid("jog-step-custom"),
        // nur die Schritt-Knöpfe: die Tempo-Stufen tragen dieselbe Klasse, sind aber keine Schritte
        steps: qsa(&doc, "#jog-steps .btn-step"),
        slider: byid("jog-feed-slider"),
        fdisp: byid("jog-feed-display"),
        hold: byid("jog-hold"),
        levels: qsa(&doc, ".jog-level"),
    };
    st(|s| {
        s.els = Some(e.clone());
        s.ports = Array::new().into();
        s.ip_for = String::new();
        s.finding = false;
        s.active_step = 1.into();
        s.jog_end = JsValue::NULL;
        s.feed_fn = fn0(feed);
        s.distance_fn = fn0(distance);
        s.redraw_fn = fn0(|| {
            redraw();
            JsValue::UNDEFINED
        });
    });
    let w = win();
    let ev_name = jstr(&get(&host().0, "MACHINE_EVENT"));

    // ---------------- Ports ----------------
    listen(&w, "cnc-protocol-changed", |_| st(|s| s.ip_for = String::new()));
    let fb = byid("net-find-btn");
    listen(&fb, "click", |_| run_now(find_devices()));
    listen(&w, "cnc-protocol-changed", |_| {
        if !connected() {
            scan_now();
        }
    });
    listen(&byid("scan-btn"), "click", |_| scan_now());
    // USB-Suche: nur auf Knopfdruck; der Fund wird eingetragen und ganz normal verbunden
    listen(&byid("usb-find-btn"), "click", |_| {
        if hb("isMarlinMachine") {
            log(&t("usb.grblOnly"));
            return;
        }
        if hb("isRuidaMachine") {
            run_now(async {
                let _ = ruida_usb().await;
            });
            return;
        }
        if arr(&hc("machineSlots", &[])).iter().any(|s| get(&get(s, "job"), "active").is_truthy()) {
            log(&t("usb.jobRunning"));
            return;
        }
        let e = els();
        let bauds: Array = Array::from(&get(&e.bs, "options"))
            .iter()
            .map(|o| js_sys::parse_int(&gs(&o, "value"), 10))
            .filter(|b| *b > 0.0)
            .map(JsValue::from)
            .collect();
        let use_hit = Closure::<dyn FnMut(JsValue) -> Promise>::new(|hit: JsValue| {
            promise_now(async move {
                if get(&get(&mach(), "job"), "active").is_truthy() {
                    log(&t("usb.jobRunning"));
                    return Ok(JsValue::UNDEFINED);
                }
                if connected() {
                    acall("newMachineSlot", &[]).await?; // die verbundene Maschine bleibt, wie sie ist
                }
                scan().await?;
                let e = els();
                sv(&e.ps, "value", get(&hit, "port"));
                sv(&e.bs, "value", jstr(&get(&hit, "baud")));
                dispatch(&e.bs, new_event("Event", "change"));
                mcall(&e.cb, "click", &[]);
                Ok(JsValue::UNDEFINED)
            })
        })
        .into_js_value();
        hc("openPortScanDialog", &[bauds.into(), get(&host().0, "log"), use_hit]);
    });
    listen(&e.ps, "focus", |_| {
        if !connected() {
            scan_now();
        }
    });
    scan_now();

    // ---------------- Verbinden ----------------
    listen(&e.ps, "change", |_| {
        sync_ip_field();
        show_info();
    });
    listen(&e.cb, "click", |_| run_now(connect_click()));

    // ---------------- Status-Anzeige ----------------
    show_pos();
    listen(&w, "cnc-unit-changed", |_| show_pos());
    listen(&w, &ev_name, |ev| on_machine(&ev));

    // ---------------- Mehrere Maschinen ----------------
    listen(&w, &ev_name, |ev| {
        let ty = get(&get(&ev, "detail"), "type");
        if ty == "slots" || ty == "switched" {
            render_slots();
        }
        if ty == "switched" {
            show_active_port();
            set_connected_ui(connected());
            if connected() {
                set_state_badge(&or(get(&status(), "state"), "Idle".into()));
            }
        }
    });

    // ---------------- Steuerknöpfe ----------------
    // (Reset bleibt im Fenster)
    listen(&byid("m-unlock"), "click", guard(|| async { acall("releaseMachine", &[]).await.map(|_| ()) }));
    listen(&byid("m-home"), "click", no_probe(|| send("$H")));
    listen(&byid("m-zero-home"), "click", no_probe(zero_home));
    listen(
        &byid("m-zero-xy"),
        "click",
        no_probe(|| async {
            if hb("isLathe") {
                log(&t("lathe.noMove"));
                return Ok(());
            }
            send(&jstr(&hc("zeroCommand", &["XY".into()]))).await
        }),
    );
    listen(&byid("m-zero-z"), "click", no_probe(|| async { send(&jstr(&hc("zeroCommand", &["Z".into()]))).await }));
    listen(
        &byid("m-goto-zero"),
        "click",
        no_probe(|| async {
            if hb("isLathe") {
                log(&t("lathe.noMove")); // X0 ist dort die Drehmitte
                return Ok(());
            }
            // erst Z hoch (falls Z unter 5 mm steht), dann XY auf 0
            if jnum(&at(&get(&status(), "wpos"), 2)) < 5.0 {
                send("G21 G90 G0 Z5").await?;
            }
            send("G21 G90 G0 X0 Y0").await
        }),
    );
    for b in qsa(&doc, "[data-rt]") {
        let b2 = b.clone();
        listen(
            &b,
            "click",
            guard(move || {
                let code = get(&get(&host().0, "RT"), &jstr(&dataset(&b2, "rt")));
                async move { acall("realtime", &[code]).await.map(|_| ()) }
            }),
        );
    }

    // ---------------- Bettgröße aus $130/$131 ----------------
    listen(&byid("btn-sync-bed"), "click", guard(sync_bed));

    // ---------------- Beim Verbinden: Bett auslesen, Referenzfahrt ----------------
    // Nur einmal je Verbindung („connected“) – nicht nach jedem Reset des Boards (der schickt auch eine Startmeldung)
    if let Ok(a) = JSON::parse(&nz(lget(AUTO_KEY), "{}")) {
        if !a.is_null() && !a.is_undefined() {
            let bed = get(&a, "bed");
            let home = get(&a, "home");
            if e.auto_bed.is_truthy() && bed.as_bool().is_some() {
                sv(&e.auto_bed, "checked", bed);
            }
            if e.auto_home.is_truthy() && home.as_bool().is_some() {
                sv(&e.auto_home, "checked", home);
            }
        }
    }
    listen(&e.auto_bed, "change", |_| save_auto());
    listen(&e.auto_home, "change", |_| save_auto());
    listen(&w, &ev_name, |ev| {
        let d = get(&ev, "detail");
        if get(&d, "type") != "connected" {
            return;
        }
        // Wechsel zu einer schon verbundenen Maschine: Bett wie bisher auslesen, aber keine Referenzfahrt
        let switched = get(&get(&d, "data"), "switched") == JsValue::TRUE;
        let port = get(&mach(), "port");
        let id = hc("activeMachineId", &[]);
        connect_wait(port, id, Rc::new(Cell::new(0)), switched);
    });

    // ---------------- WLAN einrichten ----------------
    listen(&w, &ev_name, |_| sync_wifi_btn());
    listen(&byid("wifi-setup-btn"), "click", |_| {
        hc("openWifiSetup", &[get(&host().0, "log")]);
    });

    // ---------------- Konsole ----------------
    listen(&byid("send-cmd-btn"), "click", |_| run_now(send_command()));
    listen(&e.cmd, "keypress", |ev| {
        if get(&ev, "key") == "Enter" {
            run_now(send_command());
        }
    });

    // ---------------- Manuelles Fahren ----------------
    // Tempo-Stufen und „fahren, solange gedrückt“ – werden gemerkt; nur Rust prüft die Werte (jogRulesRust.ts),
    // ohne Antwort gelten die Startwerte
    let mut p = hc("defaultPrefs", &[]);
    if let Ok(raw) = JSON::parse(&nz(lget(PREFS_KEY), "null")) {
        let v = hc("normalizePrefs", &[raw]);
        if v.is_truthy() {
            p = v;
        }
    }
    st(|s| s.prefs = p);
    listen(&w, &ev_name, |_| sync_hold_note());
    listen(&e.slider, "input", |_| {
        let e = els();
        if e.fdisp.is_truthy() {
            sv(&e.fdisp, "textContent", hc("fmtFeed", &[jnum(&get(&e.slider, "value")).into()]));
        }
        let before = prefs();
        let f = js_sys::parse_int(&gs(&e.slider, "value"), 10);
        // nur Rust (jogRulesRust.ts); ohne brauchbare Antwort bleibt alles, wie es war
        let v = hc("setLevelFeed", &[before, f.into()]);
        st(|s| s.prefs = v);
        save_prefs();
    });
    for b in &e.levels {
        let b2 = b.clone();
        listen(b, "click", move |_| {
            let level = or(dataset(&b2, "level"), "medium".into());
            let np = Object::assign(&Object::assign(&Object::new(), prefs().unchecked_ref::<Object>()), obj(&[("level", level)]).unchecked_ref::<Object>());
            st(|s| s.prefs = np.into());
            save_prefs();
            show_prefs();
        });
    }
    listen(&e.hold, "change", |_| {
        hc("holdRelease", &[]);
        let hold = get(&els().hold, "checked");
        let np = Object::assign(&Object::assign(&Object::new(), prefs().unchecked_ref::<Object>()), obj(&[("hold", hold)]).unchecked_ref::<Object>());
        st(|s| s.prefs = np.into());
        save_prefs();
        show_prefs();
    });
    show_prefs();
    for b in &e.steps {
        let b2 = b.clone();
        listen(b, "click", move |_| {
            let e = els();
            for x in &e.steps {
                class_op(x, "remove", "active");
            }
            class_op(&b2, "add", "active");
            let v = js_sys::parse_float(&jstr(&or(dataset(&b2, "step"), "1".into())));
            st(|s| s.active_step = v.into());
            if e.custom.is_truthy() {
                sv(&e.custom, "value", "");
            }
        });
    }
    // Zoll gewählt: die Knöpfe heißen 0.001 / 0.01 / 0.1 / 1 in. In data-step und activeStep stehen immer Millimeter,
    // und der gewählte Knopf bestimmt den Schritt neu – nie bleibt ein alter mm-Wert unter einer Zoll-Beschriftung stehen
    label_steps();
    listen(&w, "cnc-unit-changed", |_| label_steps());
    listen(&e.custom, "input", |_| {
        let e = els();
        let v = js_sys::parse_float(&gs(&e.custom, "value"));
        if v > 0.0 {
            for x in &e.steps {
                class_op(x, "remove", "active");
            }
            st(|s| s.active_step = v.into());
        }
    });
    for btn in qsa(&doc, ".btn-jog[data-cmd]") {
        // ---- Haltemodus: fahren, solange gedrückt (holdJog.ts). Loslassen hält das Fenster selbst an. ----
        let b2 = btn.clone();
        listen(&btn, "pointerdown", move |ev| {
            if !prefs_hold() || get(&ev, "button") != 0 {
                return;
            }
            mcall(&ev, "preventDefault", &[]); // kein Markieren, kein Scrollen
            press(&b2);
        });
        // Tastatur: Leertaste/Enter halten fährt (Loslassen oder Fokus weg: im Fenster)
        let b3 = btn.clone();
        listen(&btn, "keydown", move |ev| {
            let k = get(&ev, "key");
            if !prefs_hold() || (k != " " && k != "Enter") {
                return;
            }
            mcall(&ev, "preventDefault", &[]);
            if !get(&ev, "repeat").is_truthy() {
                press(&b3);
            }
        });
        let b4 = btn.clone();
        listen(&btn, "click", move |_| run_now(jog_click(b4.clone())));
    }

    keyjog::init();
    // Tooltips der neuen Knöpfe beim Sprachwechsel mitziehen
    listen(&w, "cnc-language-changed", |_| {
        set_connected_ui(connected());
        scan_now();
    });
    set_connected_ui(false);
}
