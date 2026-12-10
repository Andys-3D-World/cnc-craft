//! MASCHINEN-ASSISTENT: ABLAUF IN RUST – vorher src/ui/machineWizard.ts.
//!
//! Gemerkte Maschine je Art laden/speichern, beim Start und beim Wechsel der Art einstellen (Bettgröße, Baudrate,
//! Nullpunkt, Laser S-Max/M4), Zeile „Maschine: …“, das Fenster (welche Marken und Modelle passen, vorgeschlagene
//! Werte, Übernehmen) und auf Wunsch $32/$30 an die Maschine schreiben. Das Fenster selbst zeichnet mwz.rs.
//! Die gewählte Maschine (`saved`) liegt weiter im TS-Teil, weil andere Teile sie sofort lesen (currentMachine …).
//! host: t, keysWithPrefix, BRANDS, PROFILES, getMachineMode, setMachineMode, MODE_CHANGED, setLaserSettings,
//! laserSettings(), hasUsedArea, newPlate, getStock, machine, sendAndWait, syncRuidaOptions, openUrl, selectBundledGrbl,
//! fmtLenShort, unitName, getSaved(), setSaved(m), log(s), redraw().
use crate::edcmd::{doc, global_fn, jstr};
use crate::fixw::obj;
use crate::gglue::*;
use js_sys::{Array, Object, Promise, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const KEY: &str = "cnc_craft_machine_profile";
const KINDS: [&str; 5] = ["laser", "mill", "plasma", "lathe", "plotter"];
const ORIGINS: [&str; 4] = ["bottom-left", "bottom-right", "top-left", "top-right"];
const K40_BOARDS: [&str; 8] = ["M2", "M3", "B2", "M1", "B1", "M", "B", "A"];

fn js_string(v: &JsValue) -> String {
    fcall(&global_fn("String").into(), &JsValue::NULL, &[v.clone()], "String").map(|s| jstr(&s)).unwrap_or_default()
}
/// Number(v) wie in JS (+v)
fn num(v: &JsValue) -> f64 {
    fcall(&global_fn("Number").into(), &JsValue::NULL, &[v.clone()], "Number").ok().and_then(|n| n.as_f64()).unwrap_or(f64::NAN)
}
fn parse_float(v: &JsValue) -> f64 {
    fcall(&global_fn("parseFloat").into(), &JsValue::NULL, &[v.clone()], "parseFloat").ok().and_then(|n| n.as_f64()).unwrap_or(f64::NAN)
}
fn parse_int(v: &JsValue) -> f64 {
    fcall(&global_fn("parseInt").into(), &JsValue::NULL, &[v.clone(), 10.into()], "parseInt").ok().and_then(|n| n.as_f64()).unwrap_or(f64::NAN)
}
/// a || b
fn or(a: JsValue, b: JsValue) -> JsValue {
    if a.is_truthy() {
        a
    } else {
        b
    }
}
fn by_id(id: &str) -> JsValue {
    mc(&doc(), "getElementById", &[id.into()]).unwrap_or(JsValue::NULL)
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}
fn win() -> JsValue {
    web_sys::window().map(JsValue::from).unwrap_or(JsValue::UNDEFINED)
}
fn some(v: &JsValue) -> bool {
    !v.is_null() && !v.is_undefined()
}
/// v?.k
fn opt(v: &JsValue, k: &str) -> JsValue {
    if some(v) {
        pget(v, k).unwrap_or(JsValue::UNDEFINED)
    } else {
        JsValue::UNDEFINED
    }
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

struct H(G);
impl H {
    fn t(&self, k: &str) -> R<JsValue> {
        self.0.t(k)
    }
    fn ts(&self, k: &str) -> String {
        self.0.t(k).map(|v| js_string(&v)).unwrap_or_default()
    }
    fn saved(&self) -> JsValue {
        self.0.c("getSaved", &[]).unwrap_or(JsValue::NULL)
    }
    fn set_saved(&self, m: &JsValue) -> R<()> {
        self.0.c("setSaved", &[m.clone()]).map(|_| ())
    }
    fn log(&self, m: JsValue) -> R<()> {
        self.0.c("log", &[m]).map(|_| ())
    }
    fn mode(&self) -> R<JsValue> {
        self.0.c("getMachineMode", &[])
    }
    fn profiles(&self) -> Array {
        self.0.v("PROFILES").unchecked_into()
    }
    fn brands(&self) -> Array {
        self.0.v("BRANDS").unchecked_into()
    }
    /// PROFILES.find(p => p.id === id) || null
    fn profile_by_id(&self, id: &JsValue) -> Option<JsValue> {
        self.profiles().iter().find(|p| pget(p, "id").map(|x| x == *id).unwrap_or(false))
    }
    fn profiles_of(&self, brand: &JsValue) -> Vec<JsValue> {
        self.profiles().iter().filter(|p| pget(p, "brand").map(|x| x == *brand).unwrap_or(false)).collect()
    }
    fn brand_name(&self, id: &JsValue) -> R<JsValue> {
        let b = self.brands().iter().find(|x| pget(x, "id").map(|v| v == *id).unwrap_or(false));
        let Some(b) = b else { return Ok(id.clone()) };
        let nk = pget(&b, "nameKey")?;
        if nk.is_truthy() {
            return self.0.c("t", &[nk]);
        }
        Ok(or(pget(&b, "name")?, id.clone()))
    }
    fn model_name(&self, p: &JsValue) -> R<JsValue> {
        let mk = pget(p, "modelKey")?;
        if mk.is_truthy() {
            return self.0.c("t", &[mk]);
        }
        Ok(or(pget(p, "model")?, pget(p, "id")?))
    }
    fn profile_name(&self, p: &JsValue) -> R<String> {
        let model = js_string(&self.model_name(p)?);
        if pget(p, "brand")? == JsValue::from("custom") {
            return Ok(model);
        }
        Ok(format!("{} {}", js_string(&self.brand_name(&pget(p, "brand")?)?), model))
    }
    fn connected(&self) -> bool {
        pget(&self.0.v("machine"), "connected").map(|v| v.is_truthy()).unwrap_or(false)
    }
}

fn key_for(mode: &JsValue) -> String {
    format!("{KEY}_{}", js_string(mode))
}

/// Gemerkte Maschine für eine Art (alte Einzel-Speicherung wird übernommen, wenn die Art passt); null bei Fehlern
fn load(mode: &JsValue) -> JsValue {
    load_r(mode).unwrap_or(JsValue::NULL)
}
fn load_r(mode: &JsValue) -> R<JsValue> {
    let st = storage().ok_or_else(|| terr("storage"))?;
    let mut raw = st.get_item(&key_for(mode)).map_err(|_| terr("storage"))?.filter(|s| !s.is_empty());
    if raw.is_none() {
        let old = st.get_item(KEY).map_err(|_| terr("storage"))?.filter(|s| !s.is_empty());
        if let Some(o) = old {
            if pget(&JSON::parse(&o)?, "kind")? == *mode {
                raw = Some(o);
            }
        }
    }
    let Some(raw) = raw else { return Ok(JsValue::NULL) };
    let d = JSON::parse(&raw)?;
    let w = num(&pget(&d, "w")?);
    let h = num(&pget(&d, "h")?);
    if !(w > 0.0 && h > 0.0) {
        return Ok(JsValue::NULL);
    }
    let kind = pget(&d, "kind")?;
    let kind = if KINDS.iter().any(|k| JsValue::from(*k) == kind) { kind } else { "mill".into() };
    let z = num(&pget(&d, "z")?);
    let baud = num(&pget(&d, "baud")?);
    let smax = num(&pget(&d, "sMax")?);
    let origin = pget(&d, "origin")?;
    let origin = if ["top-left", "top-right", "bottom-left", "bottom-right"].iter().any(|k| JsValue::from(*k) == origin) { origin } else { "bottom-left".into() };
    let proto = pget(&d, "protocol")?;
    let proto = if ["ruida", "marlin", "k40"].iter().any(|k| JsValue::from(*k) == proto) { proto } else { "grbl".into() };
    let board = pget(&d, "board")?;
    let net = pget(&d, "net")?;
    Ok(obj(&[
        ("id", js_string(&or(pget(&d, "id")?, "".into())).into()),
        ("name", js_string(&or(pget(&d, "name")?, "".into())).into()),
        ("kind", kind),
        ("w", w.into()),
        ("h", h.into()),
        ("z", if z > 0.0 { z.into() } else { JsValue::UNDEFINED }),
        ("baud", if baud > 0.0 { baud.into() } else { 115200.into() }),
        ("sMax", if smax > 0.0 { smax.into() } else { 1000.into() }),
        ("dynamic", (pget(&d, "dynamic")? != JsValue::FALSE).into()),
        ("origin", origin),
        ("protocol", proto),
        ("board", if board.is_string() { board } else { JsValue::UNDEFINED }),
        ("net", if net.is_string() { net } else { JsValue::UNDEFINED }),
    ]))
}

fn store(h: &H) {
    let s = h.saved();
    if !s.is_truthy() {
        return;
    }
    let r = (|| -> R<()> {
        let k = key_for(&pget(&s, "kind")?);
        let j = jstr(&JSON::stringify(&s)?.into());
        storage().ok_or_else(|| terr("storage"))?.set_item(&k, &j).map_err(|_| terr("storage"))
    })();
    let _ = r;
}

/// window.dispatchEvent(new CustomEvent(name, { detail }))
fn custom_event(name: &str, detail: &JsValue) -> R<()> {
    let init = obj(&[("detail", detail.clone())]);
    let ev = js_sys::Reflect::construct(&global_fn("CustomEvent"), &Array::of2(&name.into(), &init))?;
    mc(&win(), "dispatchEvent", &[ev]).map(|_| ())
}
fn protocol_is(h: &H, p: &str) -> bool {
    opt(&h.saved(), "protocol") == JsValue::from(p)
}
fn apply_protocol_class(h: &H) -> R<()> {
    let cl = pget(&pget(&doc(), "body")?, "classList")?;
    let ruida = protocol_is(h, "ruida");
    mc(&cl, "toggle", &["proto-ruida".into(), ruida.into()])?;
    mc(&cl, "toggle", &["proto-marlin".into(), protocol_is(h, "marlin").into()])?;
    mc(&cl, "toggle", &["proto-k40".into(), protocol_is(h, "k40").into()])?;
    custom_event("cnc-protocol-changed", &obj(&[("ruida", protocol_is(h, "ruida").into())]))?;
    Ok(())
}

/// Baudrate in die Auswahl setzen (fehlende Werte werden ergänzt)
fn set_baud(baud: &JsValue) -> R<()> {
    let sel = by_id("baud-select");
    if !sel.is_truthy() || pget(&sel, "disabled")?.is_truthy() {
        return Ok(());
    }
    let v = js_string(baud);
    let opts = Array::from(&pget(&sel, "options")?);
    if !opts.iter().any(|o| pget(&o, "value").map(|x| x == JsValue::from(v.as_str())).unwrap_or(false)) {
        let o = mc(&doc(), "createElement", &["option".into()])?;
        set(&o, "value", v.as_str());
        set(&o, "textContent", format!("{v} Baud"));
        mc(&sel, "appendChild", &[o])?;
    }
    set(&sel, "value", v.as_str());
    Ok(())
}
fn set_origin(origin: &JsValue) -> R<()> {
    let r = mc(&doc(), "querySelector", &[format!("input[name=\"origin-select\"][value=\"{}\"]", js_string(origin)).into()])?;
    if r.is_truthy() {
        set(&r, "checked", true);
    }
    Ok(())
}
fn set_bed(w: &JsValue, hh: &JsValue, fire: bool) -> R<()> {
    for (id, v) in [("bed-w", w), ("bed-h", hh)] {
        let el = by_id(id);
        if el.is_truthy() {
            set(&el, "value", js_string(v));
            if fire {
                mc(&el, "dispatchEvent", &[web_sys::Event::new("input")?.into()])?;
            }
        }
    }
    Ok(())
}
/// Laser-Werte setzen und die Felder nachziehen
fn set_laser(h: &H, m: &JsValue) -> R<()> {
    h.0.c("setLaserSettings", &[obj(&[("sMax", pget(m, "sMax")?), ("dynamic", pget(m, "dynamic")?)])])?;
    let ls = h.0.c("laserSettings", &[])?;
    let smax = by_id("laser-smax");
    let dynb = by_id("laser-dynamic");
    if smax.is_truthy() {
        set(&smax, "value", js_string(&pget(&ls, "sMax")?));
    }
    if dynb.is_truthy() {
        set(&dynb, "checked", pget(&ls, "dynamic")?);
    }
    Ok(())
}
fn sync_ruida(h: &H) -> R<()> {
    // läuft weiter wie bisher ohne Warten (Promise wird nicht abgewartet)
    h.0.c("syncRuidaOptions", &[]).map(|_| ())
}
fn redraw(h: &H) -> R<()> {
    h.0.c("redraw", &[]).map(|_| ())
}

/// Zeile „Maschine: …“ in beiden Reitern
fn refresh_line(h: &H) -> R<()> {
    let s = h.saved();
    let text = if s.is_truthy() {
        let name = match h.profile_by_id(&pget(&s, "id")?) {
            Some(p) => h.profile_name(&p)?,
            None => js_string(&pget(&s, "name")?),
        };
        let cur = js_string(&h.0.tw("mw.current", &[("name", esc(&name).into())])?);
        let fw = js_string(&h.0.c("fmtLenShort", &[pget(&s, "w")?, 1.into()])?);
        let fh = js_string(&h.0.c("fmtLenShort", &[pget(&s, "h")?, 1.into()])?);
        let un = js_string(&h.0.c("unitName", &[])?);
        format!("{cur} · {fw} × {fh} {un}")
    } else {
        format!("<span class=\"mw-none\">{}</span>", h.ts("mw.none"))
    };
    let list = mc(&doc(), "querySelectorAll", &[".mw-current".into()])?;
    for el in Array::from(&list).iter() {
        set(&el, "innerHTML", text.as_str());
    }
    Ok(())
}

/// Art gewechselt (Fräse/Laser/Plasma): die dazu gemerkte Maschine einstellen
fn switch_to_mode(h: &H, mode: &JsValue) -> R<()> {
    let cur = h.saved();
    if cur.is_truthy() && pget(&cur, "kind")? == *mode {
        return Ok(()); // schon die richtige (z. B. gerade im Assistenten gewählt)
    }
    let before = or(opt(&cur, "protocol"), "grbl".into());
    let s = load(mode);
    h.set_saved(&s)?;
    apply_protocol_class(h)?;
    if s.is_truthy() {
        set_bed(&pget(&s, "w")?, &pget(&s, "h")?, true)?;
        set_baud(&pget(&s, "baud")?)?;
        set_origin(&pget(&s, "origin")?)?;
        if pget(&s, "kind")? == JsValue::from("laser") {
            set_laser(h, &s)?;
        }
        let net = pget(&s, "net")?;
        if net.is_truthy() {
            if let Some(st) = storage() {
                let _ = st.set_item("cnc_craft_net_addr", &js_string(&net));
            }
        }
        let mode_name = h.0.c("t", &[format!("mode.{}", js_string(mode)).into()])?;
        h.log(h.0.tw("mw.switched", &[("mode", mode_name), ("name", pget(&s, "name")?)])?)?;
    }
    let s = h.saved();
    if h.connected() && or(opt(&s, "protocol"), "grbl".into()) != before {
        h.log(h.t("mw.reconnect")?)?;
    }
    refresh_line(h)?;
    sync_ruida(h)?;
    redraw(h)
}

/// Gespeicherte Maschine beim Start einstellen (vor allem anderen, das die Bettgröße liest)
#[wasm_bindgen]
pub fn mw_restore(host: JsValue) -> Result<(), JsValue> {
    let h = H(G(host));
    let s = load(&h.mode()?);
    h.set_saved(&s)?;
    apply_protocol_class(&h)?;
    if !s.is_truthy() {
        return Ok(());
    }
    set_bed(&pget(&s, "w")?, &pget(&s, "h")?, false)?;
    set_baud(&pget(&s, "baud")?)?;
    set_origin(&pget(&s, "origin")?)
}

/// Zeile „Maschine: …“ neu schreiben
#[wasm_bindgen]
pub fn mw_line(host: JsValue) -> Result<(), JsValue> {
    refresh_line(&H(G(host)))
}

fn listen(target: &JsValue, ev: &str, f: impl Fn(JsValue) + 'static) -> R<()> {
    if !target.is_truthy() {
        return Ok(());
    }
    let cb = Closure::<dyn Fn(JsValue)>::new(f).into_js_value();
    mc(target, "addEventListener", &[ev.into(), cb]).map(|_| ())
}

/// Knöpfe, Felder und Ereignisse anbinden
#[wasm_bindgen]
pub fn mw_init(host: JsValue) -> Result<(), JsValue> {
    let h = Rc::new(H(G(host)));
    {
        let h2 = h.clone();
        let ev = jstr(&h.0.v("MODE_CHANGED"));
        listen(&win(), &ev, move |_| {
            if let Ok(m) = h2.mode() {
                let _ = switch_to_mode(&h2, &m);
            }
        })?;
    }
    for b in Array::from(&mc(&doc(), "querySelectorAll", &[".mw-open".into()])?).iter() {
        let h2 = h.clone();
        listen(&b, "click", move |_| open(&h2, false))?;
    }
    // Bettgröße von Hand geändert (oder von der Maschine übernommen) → merken
    let remember = {
        let h2 = h.clone();
        Rc::new(move || -> R<()> {
            let w = parse_float(&or(opt(&by_id("bed-w"), "value"), "".into()));
            let hh = parse_float(&or(opt(&by_id("bed-h"), "value"), "".into()));
            if !(w > 0.0 && hh > 0.0) {
                return Ok(());
            }
            let s = h2.saved();
            if !s.is_truthy() {
                return Ok(());
            }
            if pget(&s, "w")? == JsValue::from(w) && pget(&s, "h")? == JsValue::from(hh) {
                return Ok(());
            }
            set(&s, "w", w);
            set(&s, "h", hh);
            store(&h2);
            refresh_line(&h2)?;
            sync_ruida(&h2)
        })
    };
    for id in ["bed-w", "bed-h"] {
        for ev in ["change", "input"] {
            let r = remember.clone();
            listen(&by_id(id), ev, move |_| {
                let _ = r();
            })?;
        }
    }
    for r in Array::from(&mc(&doc(), "querySelectorAll", &["input[name=\"origin-select\"]".into()])?).iter() {
        let h2 = h.clone();
        let r2 = r.clone();
        listen(&r, "change", move |_| {
            let s = h2.saved();
            if s.is_truthy() && pget(&r2, "checked").map(|v| v.is_truthy()).unwrap_or(false) {
                set(&s, "origin", pget(&r2, "value").unwrap_or(JsValue::UNDEFINED));
                store(&h2);
                let _ = sync_ruida(&h2);
            }
        })?;
    }
    {
        let h2 = h.clone();
        listen(&by_id("baud-select"), "change", move |_| {
            let b = parse_int(&opt(&by_id("baud-select"), "value"));
            let s = h2.saved();
            if s.is_truthy() && b > 0.0 && pget(&s, "baud").map(|v| v != JsValue::from(b)).unwrap_or(true) {
                set(&s, "baud", b);
                store(&h2);
            }
        })?;
    }
    {
        let h2 = h.clone();
        listen(&win(), "cnc-language-changed", move |_| {
            let _ = refresh_line(&h2);
        })?;
    }
    refresh_line(&h)
}

/// Erster Start ohne gewählte Maschine: Assistent einmal von selbst öffnen
#[wasm_bindgen]
pub fn mw_welcome(host: JsValue) -> Result<(), JsValue> {
    const FIRST_KEY: &str = "cnc_craft_first_start_done";
    let h = Rc::new(H(G(host)));
    let Some(st) = storage() else { return Ok(()) };
    match st.get_item(FIRST_KEY) {
        Ok(Some(v)) if !v.is_empty() => return Ok(()),
        Ok(_) => {}
        Err(_) => return Ok(()),
    }
    if mc(&doc(), "querySelector", &[".dlg-overlay".into()])?.is_truthy() {
        return Ok(());
    }
    if st.set_item(FIRST_KEY, "1").is_err() {
        return Ok(());
    }
    if KINDS.iter().any(|k| load(&JsValue::from(*k)).is_truthy()) {
        return Ok(());
    }
    open(&h, true);
    Ok(())
}

/// Assistent öffnen (Knopf 🧭)
#[wasm_bindgen]
pub fn mw_open(host: JsValue, welcome: bool) {
    open(&Rc::new(H(G(host))), welcome);
}

// ---------------------------------------------------------------------
// Fenster
// ---------------------------------------------------------------------

struct Wiz {
    kind: JsValue,
    brand: JsValue,
    current: JsValue,
    filter: String,
    welcome: bool,
}

fn wiz_start(h: &H, welcome: bool) -> R<Wiz> {
    // nur Maschinen der aktuellen Art zeigen (oben umschaltbar)
    let kind = h.mode()?;
    let of_kind = |p: &JsValue| pget(p, "kind").map(|k| k == kind).unwrap_or(false);
    let start = h.profile_by_id(&opt(&h.saved(), "id"));
    let start = start.filter(|p| of_kind(p));
    let brand = match &start {
        Some(p) => pget(p, "brand")?,
        None => "custom".into(),
    };
    let current = match start {
        Some(p) => p,
        None => h
            .profiles()
            .iter()
            .find(|p| pget(p, "brand").map(|b| b == brand).unwrap_or(false) && of_kind(p))
            .or_else(|| h.profiles().iter().find(|p| of_kind(p)))
            .ok_or_else(|| terr("kein Profil"))?,
    };
    Ok(Wiz { kind, brand, current, filter: String::new(), welcome })
}
fn wiz_matches(h: &H, st: &Wiz, p: &JsValue) -> R<bool> {
    if pget(p, "kind")? != st.kind {
        return Ok(false);
    }
    if st.filter.is_empty() {
        return Ok(true);
    }
    let s = format!("{} {}", js_string(&h.brand_name(&pget(p, "brand")?)?), js_string(&h.model_name(p)?)).to_lowercase();
    Ok(st.filter.split(crate::flinsp::js_ws).filter(|w| !w.is_empty()).all(|w| s.contains(w)))
}
/// Listen für die Anzeige; Marke und Modell rücken nach, wenn sie gerade nicht passen
fn wiz_lists(h: &H, st: &mut Wiz) -> R<(Vec<JsValue>, Vec<JsValue>)> {
    let profiles = h.profiles();
    let mut brands = vec![];
    for b in h.brands().iter() {
        let id = pget(&b, "id")?;
        let mut any = false;
        for p in profiles.iter() {
            if pget(&p, "brand")? == id && wiz_matches(h, st, &p)? {
                any = true;
                break;
            }
        }
        if any {
            brands.push(b);
        }
    }
    if !brands.iter().any(|b| pget(b, "id").map(|i| i == st.brand).unwrap_or(false)) && !brands.is_empty() {
        st.brand = pget(&brands[0], "id")?;
    }
    let mut models = vec![];
    for p in h.profiles_of(&st.brand) {
        if wiz_matches(h, st, &p)? {
            models.push(p);
        }
    }
    let cid = pget(&st.current, "id")?;
    if !models.iter().any(|p| pget(p, "id").map(|i| i == cid).unwrap_or(false)) && !models.is_empty() {
        st.current = models[0].clone();
    }
    Ok((brands, models))
}
fn wiz_tab(h: &H, st: &mut Wiz, kind: JsValue) -> R<()> {
    st.kind = kind.clone();
    let mine = load(&kind);
    let sp = if mine.is_truthy() { h.profile_by_id(&pget(&mine, "id")?) } else { None };
    let sp = sp.filter(|p| pget(p, "kind").map(|k| k == kind).unwrap_or(false));
    st.current = match sp {
        Some(p) => p,
        None => h
            .profiles()
            .iter()
            .find(|x| pget(x, "brand").map(|b| b == JsValue::from("custom")).unwrap_or(false) && pget(x, "kind").map(|k| k == kind).unwrap_or(false))
            .or_else(|| h.profiles().iter().find(|x| pget(x, "kind").map(|k| k == kind).unwrap_or(false)))
            .ok_or_else(|| terr("Cannot read properties of undefined (reading 'brand')"))?,
    };
    st.brand = pget(&st.current, "brand")?;
    Ok(())
}
fn wiz_brand(h: &H, st: &mut Wiz, id: JsValue) -> R<()> {
    st.brand = id;
    let mut first = None;
    for p in h.profiles_of(&st.brand) {
        if wiz_matches(h, st, &p)? {
            first = Some(p);
            break;
        }
    }
    if let Some(p) = first {
        st.current = p;
    }
    Ok(())
}
struct Vals {
    w: JsValue,
    h: JsValue,
    z: JsValue,
    baud: JsValue,
    s_max: JsValue,
    dynamic: JsValue,
    origin: JsValue,
    bauds: Vec<f64>,
    board: JsValue,
    can_send: bool,
}
/// Werte für die Felder: gespeicherte (von Hand angepasste) Werte vorschlagen, wenn es dieselbe Maschine ist
fn wiz_vals(p: &JsValue) -> R<Vals> {
    let mine = load(&pget(p, "kind")?);
    let v = if mine.is_truthy() && pget(&mine, "id")? == pget(p, "id")? { mine } else { JsValue::NULL };
    let pv = |k: &str| pget(p, k).unwrap_or(JsValue::UNDEFINED);
    let vv = |k: &str| opt(&v, k);
    let baud = or(vv("baud"), pv("baud"));
    let mut bauds = vec![9600.0, 57600.0, 115200.0, 230400.0, 250000.0];
    if let Some(b) = baud.as_f64() {
        if !bauds.iter().any(|x| *x == b || (x.is_nan() && b.is_nan())) {
            bauds.push(b);
        }
    }
    bauds.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let st = pv("support");
    Ok(Vals {
        w: or(vv("w"), pv("w")),
        h: or(vv("h"), pv("h")),
        z: or(or(vv("z"), pv("z")), 0.into()),
        baud,
        s_max: or(vv("sMax"), pv("sMax")),
        dynamic: if v.is_truthy() { vv("dynamic") } else { pv("dynamic") },
        origin: or(vv("origin"), pv("origin")),
        bauds,
        board: or(or(vv("board"), pv("board")), "M2".into()),
        can_send: st == JsValue::from("ok") || st == JsValue::from("check"),
    })
}
fn k40_label(b: &str) -> String {
    match b {
        "M2" => "M2 Nano".into(),
        "M3" => "M3 Nano".into(),
        _ => b.into(),
    }
}
fn kind_icon(k: &str) -> &'static str {
    match k {
        "laser" => "🔦",
        "mill" => "🛠️",
        "plasma" => "🔥",
        "lathe" => "🔩",
        _ => "✂️",
    }
}
fn origin_key(o: &str) -> &'static str {
    match o {
        "top-left" => "rp.originTL",
        "top-right" => "rp.originTR",
        "bottom-left" => "rp.originBL",
        _ => "rp.originBR",
    }
}
fn write_hint(h: &H, kind: &JsValue, s_max: &JsValue) -> R<JsValue> {
    if *kind == JsValue::from("laser") {
        h.0.tw("mw.writeLaser", &[("s", s_max.clone())])
    } else {
        h.t("mw.writeMill")
    }
}
fn arr(v: Vec<JsValue>) -> JsValue {
    v.into_iter().collect::<Array>().into()
}
/// Alles, was das Rust-Fenster zeichnet: Texte aus den Sprachpaketen (stehen als HTML da), Namen als Text
fn wiz_model(h: &H, st: &mut Wiz) -> R<JsValue> {
    let (brands, models) = wiz_lists(h, st)?;
    let p = st.current.clone();
    let val = wiz_vals(&p)?;
    let tp = |k: &str| -> R<JsValue> { Ok(obj(&[("k", k.into()), ("v", h.t(k)?)])) };
    let mut tabs = vec![];
    for k in KINDS {
        tabs.push(obj(&[
            ("kind", k.into()),
            ("label", format!("{} {}", kind_icon(k), h.ts(&format!("mode.{k}"))).into()),
            ("active", (JsValue::from(k) == st.kind).into()),
        ]));
    }
    let mut bl = vec![];
    for b in &brands {
        let id = pget(b, "id")?;
        bl.push(obj(&[
            ("id", id.clone()),
            ("label", format!("{} {}", js_string(&pget(b, "icon")?), js_string(&h.brand_name(&id)?)).into()),
            ("active", (id == st.brand).into()),
        ]));
    }
    let pid = pget(&p, "id")?;
    let mut ml = vec![];
    for m in &models {
        let id = pget(m, "id")?;
        ml.push(obj(&[
            ("id", id.clone()),
            ("name", h.model_name(m)?),
            ("support", pget(m, "support")?),
            ("active", (id == pid).into()),
        ]));
    }
    let support = pget(&p, "support")?;
    let notes = pget(&p, "notes")?;
    let notes: Vec<JsValue> = if notes.is_truthy() { items(&notes)?.iter().map(|k| h.0.c("t", &[k])).collect::<R<_>>()? } else { vec![] };
    let kind = pget(&p, "kind")?;
    let s_max_s = js_string(&val.s_max);
    let bauds: Vec<JsValue> = val
        .bauds
        .iter()
        .map(|b| {
            let s = js_string(&JsValue::from(*b));
            obj(&[("v", s.as_str().into()), ("label", s.as_str().into()), ("sel", (JsValue::from(*b) == val.baud).into())])
        })
        .collect();
    let mut origins = vec![];
    for o in ORIGINS {
        origins.push(obj(&[("v", o.into()), ("label", h.t(origin_key(o))?), ("sel", (JsValue::from(o) == val.origin).into())]));
    }
    let k40 = if pget(&p, "protocol")? == JsValue::from("k40") {
        arr(K40_BOARDS.iter().map(|b| obj(&[("v", (*b).into()), ("label", k40_label(b).into()), ("sel", (val.board == JsValue::from(*b)).into())])).collect())
    } else {
        JsValue::NULL
    };
    let connected = h.connected();
    let write = if pget(&p, "grbl")?.is_truthy() {
        obj(&[
            ("label", h.t("mw.writeGrbl")?),
            ("hint", write_hint(h, &kind, &s_max_s.as_str().into())?),
            ("off", (!connected).into()),
            ("title", if connected { "".into() } else { h.t("mw.writeOffline")? }),
        ])
    } else {
        JsValue::NULL
    };
    let src = pget(&p, "src")?;
    let d = obj(&[
        ("name", h.profile_name(&p)?.into()),
        ("support", support.clone()),
        ("supText", h.0.c("t", &[format!("mw.sup.{}", js_string(&support)).into()])?),
        ("notes", arr(notes)),
        ("noSend", if val.can_send { JsValue::NULL } else { h.t("mw.noSend")? }),
        ("laser", (kind == JsValue::from("laser")).into()),
        ("w", js_string(&val.w).into()),
        ("h", js_string(&val.h).into()),
        ("z", js_string(&val.z).into()),
        ("sMax", s_max_s.as_str().into()),
        ("dyn", val.dynamic.clone()),
        ("bauds", arr(bauds)),
        ("origins", arr(origins)),
        ("k40", k40),
        ("flash", if pget(&p, "action")? == JsValue::from("flash-grbl") { h.t("mw.flashGrbl")? } else { JsValue::NULL }),
        ("write", write),
        ("verify", h.0.tw("mw.verify", &[("btn", h.t("rp.syncBed")?)])?),
        ("src", if src.is_truthy() { obj(&[("url", src), ("label", h.t("mw.source")?)]) } else { JsValue::NULL }),
        ("sMaxTip", tp("laser.sMaxTip")?),
        ("dynTip", tp("laser.dynamicTip")?),
    ]);
    let no = support == JsValue::from("no");
    Ok(obj(&[
        ("tabs", arr(tabs)),
        ("brands", arr(bl)),
        ("models", arr(ml)),
        ("d", d),
        ("applyOff", no.into()),
        ("applyTitle", if no { h.t("mw.noSend")? } else { "".into() }),
    ]))
}

struct Open {
    h: Rc<H>,
    st: RefCell<Wiz>,
    push: RefCell<Option<JsValue>>,
}

fn model_json(o: &Open) -> R<String> {
    let m = wiz_model(&o.h, &mut o.st.borrow_mut())?;
    Ok(jstr(&JSON::stringify(&m)?.into()))
}
fn again(o: &Open) -> R<()> {
    let p = o.push.borrow().clone();
    if let Some(f) = p {
        let j = model_json(o)?;
        fcall(&f, &JsValue::NULL, &[j.into()], "push")?;
    }
    Ok(())
}
fn close(o: &Open) {
    *o.push.borrow_mut() = None;
    crate::mwz::close_machine_wizard();
}

fn open(h: &Rc<H>, welcome: bool) {
    let r = (|| -> R<()> {
        let ov = by_id("mw-overlay");
        if ov.is_truthy() {
            mc(&ov, "remove", &[])?;
        }
        let o = Rc::new(Open { h: h.clone(), st: RefCell::new(wiz_start(h, welcome)?), push: RefCell::new(None) });
        let texts = Object::new();
        let mut keys: Vec<JsValue> = items(&h.0.c("keysWithPrefix", &["mw.".into()])?)?.iter().collect();
        keys.push("mw.welcomeTitle".into());
        keys.push("mw.title".into());
        for k in keys {
            let v = h.0.c("t", &[k.clone()])?;
            js_sys::Reflect::set(&texts, &k, &v)?;
        }
        let texts = jstr(&JSON::stringify(&texts)?.into());
        let first = model_json(&o)?;
        let f1 = |o: &Rc<Open>, f: fn(&Rc<Open>, JsValue) -> R<JsValue>| -> JsValue {
            let o = o.clone();
            Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |a: JsValue| f(&o, a)).into_js_value()
        };
        let host = obj(&[
            ("bind", f1(&o, |o, cb| {
                *o.push.borrow_mut() = Some(cb);
                Ok(JsValue::UNDEFINED)
            })),
            ("tab", f1(&o, |o, k| {
                wiz_tab(&o.h, &mut o.st.borrow_mut(), k)?;
                again(o).map(|_| JsValue::UNDEFINED)
            })),
            ("brand", f1(&o, |o, id| {
                wiz_brand(&o.h, &mut o.st.borrow_mut(), id)?;
                again(o).map(|_| JsValue::UNDEFINED)
            })),
            ("model", f1(&o, |o, id| {
                let p = o.h.profile_by_id(&id);
                if let Some(p) = p {
                    o.st.borrow_mut().current = p;
                }
                again(o).map(|_| JsValue::UNDEFINED)
            })),
            ("search", f1(&o, |o, v| {
                o.st.borrow_mut().filter = jstr(&v).trim_matches(crate::flinsp::js_ws).to_lowercase();
                again(o).map(|_| JsValue::UNDEFINED)
            })),
            ("hint", f1(&o, |o, s| {
                let kind = pget(&o.st.borrow().current, "kind")?;
                write_hint(&o.h, &kind, &s)
            })),
            ("flash", f1(&o, |o, _| {
                wiz_flash(o)?;
                Ok(JsValue::UNDEFINED)
            })),
            ("src", f1(&o, |o, url| {
                let p = Promise::resolve(&o.h.0.c("openUrl", &[url.clone()])?);
                let o2 = o.clone();
                let cb = Closure::<dyn FnMut(JsValue)>::new(move |_: JsValue| {
                    let _ = o2.h.log(url.clone());
                });
                let _ = p.catch(&cb);
                cb.forget();
                Ok(JsValue::UNDEFINED)
            })),
            ("apply", f1(&o, |o, _| {
                let o2 = o.clone();
                let _ = crate::edcmd::go(wiz_apply(o2));
                Ok(JsValue::UNDEFINED)
            })),
            ("close", f1(&o, |o, _| {
                close(o);
                Ok(JsValue::UNDEFINED)
            })),
        ]);
        crate::mwz::open_machine_wizard(&texts, welcome, &first, host)
    })();
    let _ = r;
}

fn wiz_flash(o: &Rc<Open>) -> R<()> {
    let id = pget(&o.st.borrow().current, "id")?;
    mc(&by_id("mw-apply"), "click", &[])?; // Maschine übernehmen …
    let tab = mc(&doc(), "querySelector", &[".tab-navigation [data-tab=\"tab-flash\"]".into()])?;
    if tab.is_truthy() {
        mc(&tab, "click", &[])?; // … zum Flashen
    }
    let nano = id == JsValue::from("estlcam-nano") || id == JsValue::from("nano-shield-v4");
    o.h.0.c("selectBundledGrbl", &[if nano { "arduino-nano" } else { "arduino-uno" }.into()])?;
    Ok(())
}

/// Übernehmen: Felder lesen (über feld.value, damit die Zoll-Schicht umrechnet), schließen, einstellen
async fn wiz_apply(o: Rc<Open>) -> R<()> {
    let h = o.h.clone();
    let p = o.st.borrow().current.clone();
    let welcome = o.st.borrow().welcome;
    let numf = |id: &str, def: JsValue| -> JsValue {
        let n = parse_float(&or(opt(&by_id(id), "value"), "".into()));
        if n > 0.0 {
            n.into()
        } else {
            def
        }
    };
    let round = |v: JsValue| -> JsValue { js_sys::Math::round(num(&v)).into() };
    let kind = pget(&p, "kind")?;
    let z = if kind != JsValue::from("laser") {
        let z = numf("mw-z", or(pget(&p, "z")?, 0.into()));
        or(z, JsValue::UNDEFINED)
    } else {
        JsValue::UNDEFINED
    };
    let baud = or(parse_int(&pget(&by_id("mw-baud"), "value")?).into(), pget(&p, "baud")?);
    let board_el = by_id("mw-board");
    let result = obj(&[
        ("id", pget(&p, "id")?),
        ("name", h.profile_name(&p)?.into()),
        ("kind", kind.clone()),
        ("w", round(numf("mw-w", pget(&p, "w")?))),
        ("h", round(numf("mw-h", pget(&p, "h")?))),
        ("z", z),
        ("baud", baud),
        ("sMax", round(numf("mw-smax", pget(&p, "sMax")?))),
        ("dynamic", pget(&by_id("mw-dyn"), "checked")?),
        ("origin", pget(&by_id("mw-origin"), "value")?),
        ("protocol", or(pget(&p, "protocol")?, "grbl".into())),
        ("board", or(opt(&board_el, "value"), pget(&p, "board")?)),
        ("net", pget(&p, "net")?),
    ]);
    let wb = by_id("mw-write");
    let write = opt(&wb, "checked").is_truthy() && h.connected();
    close(&o);
    apply_machine(&h, result, write).await?;
    // Erster Start: als Nächstes kommt das Verbinden
    if welcome {
        let t = mc(&doc(), "querySelector", &[".rp-tab[data-rp=\"rp-machine\"]".into()])?;
        if t.is_truthy() {
            mc(&t, "click", &[])?;
        }
    }
    Ok(())
}

/// Maschine übernehmen: alles im Programm einstellen und speichern; auf Wunsch $32/$30 schreiben
async fn apply_machine(h: &H, m: JsValue, write: bool) -> R<()> {
    let proto_changed = or(opt(&h.saved(), "protocol"), "grbl".into()) != or(pget(&m, "protocol")?, "grbl".into());
    h.set_saved(&m)?;
    store(h);
    let net = pget(&m, "net")?;
    if net.is_truthy() {
        // Netzwerk-Adresse vorbelegen (z. B. xTool F1 über USB-Netzwerk)
        if let Some(st) = storage() {
            if st.set_item("cnc_craft_net_addr", &js_string(&net)).is_ok() {
                let _ = st.set_item("cnc_craft_last_port", "__net__");
            }
        }
    }
    apply_protocol_class(h)?;
    if proto_changed && h.connected() {
        h.log(h.t("mw.reconnect")?)?;
    }
    let kind = pget(&m, "kind")?;
    h.0.c("setMachineMode", &[kind.clone()])?;
    set_bed(&pget(&m, "w")?, &pget(&m, "h")?, true)?;
    set_baud(&pget(&m, "baud")?)?;
    set_origin(&pget(&m, "origin")?)?;
    if kind == JsValue::from("laser") {
        set_laser(h, &m)?;
    }
    // Platte an die neue Größe anpassen, wenn darauf noch nichts markiert ist
    let st = h.0.c("getStock", &[kind.clone()])?;
    if !h.0.c("hasUsedArea", &[kind.clone()])?.is_truthy()
        && !pget(&st, "own")?.is_truthy()
        && (pget(&st, "w")? != pget(&m, "w")? || pget(&st, "h")? != pget(&m, "h")?)
    {
        h.0.c("newPlate", &[pget(&m, "w")?, pget(&m, "h")?])?;
    }
    refresh_line(h)?;
    sync_ruida(h)?;
    h.log(h.0.tw("mw.applied", &[("name", pget(&m, "name")?), ("w", pget(&m, "w")?), ("h", pget(&m, "h")?)])?)?;
    redraw(h)?;
    mc(&win(), "dispatchEvent", &[web_sys::Event::new("cnc-redraw")?.into()])?;
    custom_event("cnc-machine-profile-changed", &m)?;

    if write {
        let lines: Vec<(&str, String)> = if kind == JsValue::from("laser") {
            vec![("$32", "1".into()), ("$30", js_string(&pget(&m, "sMax")?))]
        } else {
            vec![("$32", "0".into())]
        };
        // FluidNC nimmt $32/$30 nicht an (Fehler 162, nur lesbar): gar nicht erst schicken, sondern sagen, wo es geht (Issue #16)
        if pget(&h.0.v("machine"), "firmware")? == JsValue::from("FluidNC") {
            let keys = lines.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ");
            h.log(h.0.tw("mw.fluidnc", &[("keys", keys.as_str().into())])?)?;
            return Ok(());
        }
        for (key, v) in lines {
            let ack = JsFuture::from(Promise::resolve(&h.0.c("sendAndWait", &[format!("{key}={v}").into(), 4000.into(), false.into()])?)).await?;
            if pget(&ack, "ok")?.is_truthy() {
                mc(&pget(&h.0.v("machine"), "settings")?, "set", &[key.into(), v.as_str().into()])?;
                h.log(h.0.tw("mw.wrote", &[("key", key.into()), ("v", v.as_str().into())])?)?;
            } else {
                let code = pget(&ack, "code")?;
                let e = if some(&code) { js_string(&code) } else { "?".into() };
                h.log(h.0.tw("mw.writeFail", &[("key", key.into()), ("e", e.into())])?)?;
            }
        }
    }
    Ok(())
}
