//! FREQUENZUMRICHTER (VFD) per Modbus (Reiter „Maschine“, nur Fräse) – ALS RUST-TEIL (Schalter „Rust“) – wie
//! `src/ui/vfdPanel.ts`: Einstellungen laden/merken (cnc_craft_vfd), Formular füllen, Registerkarte (eigenes Profil
//! bearbeitbar), Felder prüfen, Ports anzeigen, Verbinden/Trennen, Anzeige von Ist-Drehzahl und Störung (jede Sekunde).
//! Was an den Umrichter geht (`vfd_connect`, `vfd_status`, `vfd_set_speed`, `vfd_set_direction`, `vfd_disconnect`),
//! ruft weiterhin das TypeScript über `host.invoke` (dieselben Tauri-Befehle wie bisher, src-tauri/src/vfd.rs).
//! Kleine Rechnungen (Register lesen, Felder, Fehlertexte, Anzeige) kommen über `host` aus src-wasm/vfdui.rs.
//! Die Werte bleiben ein JavaScript-Objekt, damit Laden/Merken genau wie im TypeScript bleibt (Object.assign = {...}).
use js_sys::{Array, Function, Object, Promise, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::HtmlElement;

const KEY: &str = "cnc_craft_vfd";
const CUSTOM: &str = "custom";
const UNITS: [&str; 4] = ["hz100", "hz10", "rpm", "percent100"];
/// defaults() aus vfdPanel.ts (0x2000 = 8192, 0x12 = 18, 0x22 = 34, 0x2001 = 8193, 0x2103 = 8451, 0x2100 = 8448)
const DEFAULTS: &str = r#"{"link":"rtu","port":"","baud":9600,"parity":"N","host":"","unit":1,"profile":"delta","maxRpm":24000,"maxHz":400,"rpm":12000,"custom":{"id":"custom","name":"","controlReg":8192,"cmdFwd":18,"cmdRev":34,"cmdStop":1,"speedReg":8193,"speedUnit":"hz100","actual":{"reg":8451,"read":"holding"},"actualUnit":"hz100","fault":{"reg":8448,"read":"holding"}}}"#;
const LOCKED: &str =
    "#vfd-link, #vfd-port, #vfd-scan, #vfd-baud, #vfd-parity, #vfd-host, #vfd-unit, #vfd-profile, #vfd-max-rpm, #vfd-max-hz";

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
fn json_parse(s: &str) -> JsValue {
    js_sys::JSON::parse(s).unwrap_or(JsValue::UNDEFINED)
}
fn json_str(v: &JsValue) -> Option<String> {
    js_sys::JSON::stringify(v).ok().and_then(|s| s.as_string())
}
/// Object.assign({}, a, b, …) = {...a, ...b}
fn assign(parts: &[JsValue]) -> JsValue {
    let target: JsValue = Object::new().into();
    for p in parts {
        if p.is_null() || p.is_undefined() {
            continue;
        }
        let src = if p.is_object() || p.is_function() {
            p.clone()
        } else {
            global_fn("Object").call1(&JsValue::NULL, p).unwrap_or(JsValue::UNDEFINED)
        };
        let _ = Object::assign(target.unchecked_ref::<Object>(), src.unchecked_ref::<Object>());
    }
    target
}
/// "0x" + n.toString(16).toUpperCase().padStart(4, "0")
fn hex(n: &JsValue) -> Result<String, JsValue> {
    if n.is_null() || n.is_undefined() {
        return Err(JsValue::UNDEFINED);
    }
    let s = jstr(&mtry(n, "toString", &[JsValue::from_f64(16.0)])?).to_uppercase();
    let pad = 4usize.saturating_sub(s.encode_utf16().count());
    Ok(format!("0x{}{}", "0".repeat(pad), s))
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn by_id(id: &str) -> Option<web_sys::Element> {
    doc().get_element_by_id(id)
}
fn store_get(k: &str) -> Option<String> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|ls| ls.get_item(k).ok().flatten())
}
fn store_put(k: &str, v: &str) {
    if let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = ls.set_item(k, v);
    }
}
fn listen(target: &web_sys::EventTarget, ev: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(ev, cb.as_ref().unchecked_ref());
    cb.forget();
}
/// JavaScript-trim (andere Leerzeichen als Rusts trim)
fn js_trim(s: &str) -> String {
    String::from(js_sys::JsString::from(s).trim())
}
async fn wait(p: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(Promise::resolve(&p)).await
}

struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        mtry(&self.0, name, args).unwrap_or(JsValue::UNDEFINED)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]))
    }
    fn tp(&self, key: &JsValue, p: &JsValue) -> String {
        jstr(&self.call("t", &[key.clone(), p.clone()]))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), obj(v)]))
    }
    fn log(&self, s: &str) {
        self.call("log", &[s.into()]);
    }
    fn esc(&self, v: &JsValue) -> String {
        jstr(&self.call("esc", &[v.clone()]))
    }
    /// Tauri-Befehl über das TypeScript (Versprechen)
    async fn invoke(&self, cmd: &str, args: JsValue) -> Result<JsValue, JsValue> {
        let p = mtry(&self.0, "invoke", &[cmd.into(), args])?;
        wait(p).await
    }
    fn err_text(&self, e: &JsValue) -> String {
        jstr(&self.call("errText", &[e.clone()]))
    }
}

struct St {
    s: JsValue,
    profiles: JsValue,
    connected: bool,
    poll: Option<i32>,
    poll_cb: Option<Closure<dyn FnMut()>>,
    polling: bool,
    fail: u32,
}
type S = Rc<(Host, RefCell<St>)>;

fn sv(st: &S, k: &str) -> JsValue {
    get(&st.1.borrow().s, k)
}
fn sset(st: &S, k: &str, v: &JsValue) {
    set(&st.1.borrow().s, k, v);
}
fn defaults() -> JsValue {
    json_parse(DEFAULTS)
}

fn load(st: &S) {
    let Some(raw) = store_get(KEY).filter(|r| !r.is_empty()).or(Some("{}".into())) else {
        return;
    };
    let Ok(o) = js_sys::JSON::parse(&raw) else {
        return; // kaputt -> Standard
    };
    if o.is_truthy() && o.is_object() {
        let d = defaults();
        let custom = assign(&[
            get(&d, "custom"),
            {
                let c = get(&o, "custom");
                if c.is_truthy() {
                    c
                } else {
                    Object::new().into()
                }
            },
            obj(&[("id", CUSTOM.into())]),
        ]);
        let s = assign(&[d, o, obj(&[("custom", custom)])]);
        st.1.borrow_mut().s = s;
    }
}
fn save(st: &S) {
    if let Some(j) = json_str(&st.1.borrow().s) {
        store_put(KEY, &j);
    }
}
fn is_custom(st: &S) -> bool {
    sv(st, "profile") == JsValue::from_str(CUSTOM)
}
fn profile(st: &S) -> JsValue {
    if is_custom(st) {
        return sv(st, "custom");
    }
    let want = sv(st, "profile");
    let list: Array = st.1.borrow().profiles.clone().dyn_into().unwrap_or_default();
    list.iter().find(|p| get(p, "id") == want).unwrap_or(JsValue::UNDEFINED)
}

fn set_val(id: &str, v: &JsValue) {
    if let Some(el) = by_id(id) {
        set(&el, "value", &jstr(v).into());
    }
}

/// Formular aus den Einstellungen füllen
fn fill(st: &S) {
    for (id, k) in [
        ("vfd-link", "link"),
        ("vfd-baud", "baud"),
        ("vfd-parity", "parity"),
        ("vfd-host", "host"),
        ("vfd-unit", "unit"),
        ("vfd-max-rpm", "maxRpm"),
        ("vfd-max-hz", "maxHz"),
        ("vfd-rpm", "rpm"),
    ] {
        set_val(id, &sv(st, k));
    }
    if let Some(sel) = by_id("vfd-profile") {
        let h = &st.0;
        let list: Array = st.1.borrow().profiles.clone().dyn_into().unwrap_or_default();
        let mut html = String::new();
        for p in list.iter() {
            html += &format!("<option value=\"{}\">{}</option>", h.esc(&get(&p, "id")), h.esc(&get(&p, "name")));
        }
        html += &format!("<option value=\"{}\">{}</option>", CUSTOM, h.esc(&h.t("vfd.custom").into()));
        sel.set_inner_html(&html);
        let want = sv(st, "profile");
        let opts = get(&sel, "options");
        let n = get(&opts, "length").as_f64().unwrap_or(0.0) as u32;
        let has = (0..n).any(|i| get(&Reflect::get_u32(&opts, i).unwrap_or_default(), "value") == want);
        if !has {
            let first = get(&list.get(0), "id");
            sset(st, "profile", &if first.is_truthy() { first } else { CUSTOM.into() });
        }
        set(&sel, "value", &jstr(&sv(st, "profile")).into());
    }
    fill_map(st);
    show_link(st);
}

/// Registerkarte anzeigen – bei eingebauten Profilen nur lesen, bei „Eigenes Profil“ bearbeitbar
fn fill_map(st: &S) {
    let p = profile(st);
    let Some(bx) = by_id("vfd-map") else { return };
    if !p.is_truthy() {
        return;
    }
    let edit = is_custom(st);
    let connected = st.1.borrow().connected;
    let actual = get(&p, "actual");
    let fault = get(&p, "fault");
    let or_holding = |r: JsValue| -> JsValue {
        if r.is_truthy() {
            r
        } else {
            "holding".into()
        }
    };
    let Ok(vals) = (|| -> Result<Vec<(&str, JsValue)>, JsValue> {
        Ok(vec![
            ("controlReg", hex(&get(&p, "controlReg"))?.into()),
            ("speedReg", hex(&get(&p, "speedReg"))?.into()),
            ("cmdFwd", hex(&get(&p, "cmdFwd"))?.into()),
            ("cmdRev", hex(&get(&p, "cmdRev"))?.into()),
            ("cmdStop", hex(&get(&p, "cmdStop"))?.into()),
            ("speedUnit", get(&p, "speedUnit")),
            (
                "actualReg",
                if actual.is_truthy() {
                    hex(&get(&actual, "reg"))?.into()
                } else {
                    "".into()
                },
            ),
            ("actualRead", or_holding(get(&actual, "read"))),
            ("actualUnit", get(&p, "actualUnit")),
            (
                "faultReg",
                if fault.is_truthy() {
                    hex(&get(&fault, "reg"))?.into()
                } else {
                    "".into()
                },
            ),
            ("faultRead", or_holding(get(&fault, "read"))),
        ])
    })() else {
        return;
    };
    if let Ok(list) = bx.query_selector_all("[data-r]") {
        for i in 0..list.length() {
            let Some(el) = list.item(i) else { continue };
            let r = el.unchecked_ref::<web_sys::Element>().get_attribute("data-r").unwrap_or_default();
            // vals[r] ?? ""
            let v = vals
                .iter()
                .find(|(k, _)| *k == r)
                .map(|(_, v)| v.clone())
                .unwrap_or(JsValue::UNDEFINED);
            let v = if v.is_null() || v.is_undefined() { "".into() } else { v };
            set(&el, "value", &v);
            set(&el, "disabled", &(!edit || connected).into());
        }
    }
    if let Some(copy) = by_id("vfd-copy").and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let _ = copy.style().set_property("display", if edit { "none" } else { "" });
    }
    if edit {
        set(&bx, "open", &true.into());
    }
}

/// Eingaben im eigenen Profil übernehmen. false = Pflichtfeld fehlt/ungültig
fn read_map(st: &S) -> bool {
    let Some(bx) = by_id("vfd-map") else { return true };
    if !is_custom(st) {
        return true;
    }
    let h = &st.0;
    let v = |k: &str| -> String {
        let el = bx.query_selector(&format!("[data-r=\"{k}\"]")).ok().flatten();
        let x = el.map(|e| get(&e, "value")).unwrap_or(JsValue::UNDEFINED);
        if x.is_truthy() {
            jstr(&x)
        } else {
            String::new()
        }
    };
    let reg = |s: String| -> JsValue { h.call("reg", &[s.into()]) };
    let need: Vec<JsValue> = ["controlReg", "speedReg", "cmdFwd", "cmdRev", "cmdStop"]
        .iter()
        .map(|k| reg(v(k)))
        .collect();
    let c = sv(st, "custom");
    let unit = |x: String| -> JsValue {
        if UNITS.contains(&x.as_str()) {
            x.into()
        } else {
            "hz100".into()
        }
    };
    let rd = |x: String| -> JsValue {
        if x == "input" {
            "input".into()
        } else {
            "holding".into()
        }
    };
    set(&c, "speedUnit", &unit(v("speedUnit")));
    set(&c, "actualUnit", &unit(v("actualUnit")));
    let a = reg(v("actualReg"));
    let f = reg(v("faultReg"));
    let pair = |n: JsValue, read: &str| -> JsValue {
        if n.is_null() {
            JsValue::NULL
        } else {
            obj(&[("reg", n), ("read", rd(v(read)))])
        }
    };
    set(&c, "actual", &pair(a, "actualRead"));
    set(&c, "fault", &pair(f, "faultRead"));
    if need.iter().any(|n| n.is_null()) {
        return false;
    }
    for (k, n) in ["controlReg", "speedReg", "cmdFwd", "cmdRev", "cmdStop"].iter().zip(need) {
        set(&c, k, &n);
    }
    set(&c, "name", &h.t("vfd.custom").into());
    true
}

fn show_link(st: &S) {
    let rtu = sv(st, "link") == JsValue::from_str("rtu");
    for (id, show) in [("vfd-rtu", rtu), ("vfd-tcp", !rtu)] {
        if let Some(el) = by_id(id).and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
            let _ = el.style().set_property("display", if show { "" } else { "none" });
        }
    }
}

async fn scan_ports(st: S) {
    let Some(sel) = by_id("vfd-port") else { return };
    let h = &st.0;
    let ports = wait(h.call("listPorts", &[])).await.unwrap_or(JsValue::UNDEFINED);
    let list: Array = ports.dyn_into().unwrap_or_default();
    // Namen kommen vom USB-Gerät selbst – nie ungeprüft als HTML einsetzen
    let html = if list.length() > 0 {
        list.iter()
            .map(|p| {
                let chip = get(&p, "chip");
                format!(
                    "<option value=\"{}\">{}{}</option>",
                    h.esc(&get(&p, "name")),
                    h.esc(&get(&p, "name")),
                    if chip.is_truthy() {
                        format!(" – {}", h.esc(&chip))
                    } else {
                        String::new()
                    }
                )
            })
            .collect::<String>()
    } else {
        format!("<option value=\"\">{}</option>", h.esc(&h.t("m.noPorts").into()))
    };
    sel.set_inner_html(&html);
    let port = sv(&st, "port");
    if list.iter().any(|p| get(&p, "name") == port) {
        set(&sel, "value", &jstr(&port).into());
    }
}

fn set_ui(st: &S) {
    let h = &st.0;
    let connected = st.1.borrow().connected;
    if let Some(btn) = by_id("vfd-connect") {
        let tt = |k: &str| jstr(&h.call("T", &[k.into()]));
        btn.set_inner_html(&if connected {
            format!("⏏ {}", tt("vfd.disconnect"))
        } else {
            format!("🔌 {}", tt("vfd.connect"))
        });
        btn.set_class_name(if connected {
            "btn-secondary btn-danger-outline"
        } else {
            "btn-primary"
        });
    }
    if let Some(live) = by_id("vfd-live").and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let _ = live.style().set_property("display", if connected { "" } else { "none" });
    }
    if let Some(section) = by_id("vfd-section") {
        if let Ok(list) = section.query_selector_all(LOCKED) {
            for i in 0..list.length() {
                if let Some(el) = list.item(i) {
                    set(&el, "disabled", &connected.into());
                }
            }
        }
    }
    fill_map(st);
}

fn show_status(st: &S, status: &JsValue) {
    let (Some(state), Some(fault)) = (by_id("vfd-state"), by_id("vfd-fault")) else {
        return;
    };
    let h = &st.0;
    // was angezeigt wird, entscheidet Rust (src-wasm/vfdui.rs); ohne Antwort bleibt die Störungszeile stehen
    let v = h.call("statusView", &[status.clone()]);
    let s = get(&v, "state");
    state.set_text_content(Some(&h.tp(&get(&s, "k"), &get(&s, "p"))));
    state.set_class_name(&format!("sp-state {}", if get(&v, "on").is_truthy() { "sp-on" } else { "sp-off" }));
    let f = get(&v, "fault");
    if f.is_undefined() {
        return;
    }
    fault.set_text_content(Some(&if f.is_null() {
        String::new()
    } else {
        h.tp(&get(&f, "k"), &get(&f, "p"))
    }));
    if let Ok(fe) = fault.dyn_into::<HtmlElement>() {
        let _ = fe.style().set_property(
            "color",
            if get(&v, "danger").is_truthy() {
                "var(--danger, #e5484d)"
            } else {
                ""
            },
        );
    }
}

fn start_poll(st: &S) {
    stop_poll(st);
    st.1.borrow_mut().fail = 0;
    let s2 = st.clone();
    let cb = Closure::<dyn FnMut()>::new(move || {
        {
            let b = s2.1.borrow();
            if b.polling || !b.connected {
                return;
            }
        }
        s2.1.borrow_mut().polling = true;
        let s3 = s2.clone();
        spawn_local(async move {
            match s3.0.invoke("vfd_status", JsValue::UNDEFINED).await {
                Ok(v) => {
                    show_status(&s3, &v);
                    s3.1.borrow_mut().fail = 0;
                }
                Err(e) => {
                    // einmal melden, nicht jede Sekunde
                    let n = {
                        let mut b = s3.1.borrow_mut();
                        b.fail += 1;
                        b.fail
                    };
                    if n == 3 {
                        let h = &s3.0;
                        h.log(&h.tv("vfd.log.lost", &[("e", h.err_text(&e).into())]));
                    }
                    if n >= 3 {
                        show_status(&s3, &JsValue::NULL);
                    }
                }
            }
            s3.1.borrow_mut().polling = false;
        });
    });
    let id = web_sys::window()
        .unwrap()
        .set_interval_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), 1000)
        .ok();
    let mut b = st.1.borrow_mut();
    b.poll = id;
    b.poll_cb = Some(cb);
}
fn stop_poll(st: &S) {
    let id = st.1.borrow_mut().poll.take();
    if let Some(id) = id {
        web_sys::window().unwrap().clear_interval_with_handle(id);
        st.1.borrow_mut().poll_cb = None;
    }
}

async fn do_connect(st: S) {
    let h = &st.0;
    let tcp = sv(&st, "link") == JsValue::from_str("tcp");
    let host_s = jstr(&sv(&st, "host"));
    let host_t = js_trim(&host_s);
    let host_t = host_t.as_str();
    let target: JsValue = if tcp {
        let rest = host_t.strip_prefix("tcp://").unwrap_or(host_t);
        format!("tcp://{rest}").into()
    } else {
        sv(&st, "port")
    };
    if if tcp { host_t.is_empty() } else { !sv(&st, "port").is_truthy() } {
        h.log(&h.t("vfd.log.noTarget"));
        return;
    }
    if !read_map(&st) {
        h.log(&h.t("vfd.err.custom"));
        return;
    }
    save(&st);
    let p = profile(&st);
    if !p.is_truthy() {
        h.log(&h.t("vfd.err.profile"));
        return;
    }
    h.log(&h.tv("vfd.log.connecting", &[("target", target.clone())]));
    let args = obj(&[
        ("target", target),
        ("baud", sv(&st, "baud")),
        ("parity", sv(&st, "parity")),
        ("unit", sv(&st, "unit")),
        ("profile", sv(&st, "profile")),
        ("custom", if is_custom(&st) { sv(&st, "custom") } else { JsValue::NULL }),
        ("maxRpm", sv(&st, "maxRpm")),
        ("maxHz", sv(&st, "maxHz")),
    ]);
    match h.invoke("vfd_connect", args).await {
        Ok(status) => {
            st.1.borrow_mut().connected = true;
            h.log(&h.tv("vfd.log.connected", &[("name", get(&p, "name"))]));
            show_status(&st, &status);
            start_poll(&st);
        }
        Err(e) => {
            h.log(&h.tv("vfd.log.failed", &[("e", h.err_text(&e).into())]));
            h.log(&h.t("vfd.log.help"));
        }
    }
    set_ui(&st);
}

async fn do_disconnect(st: S) {
    stop_poll(&st);
    let _ = st.0.invoke("vfd_disconnect", JsValue::UNDEFINED).await; // war schon weg
    st.1.borrow_mut().connected = false;
    st.0.log(&st.0.t("vfd.log.disconnected"));
    set_ui(&st);
}

async fn command(st: S, cmd: &'static str, args: JsValue, ok_key: &'static str, params: JsValue) {
    let h = &st.0;
    match h.invoke(cmd, args).await {
        Ok(_) => h.log(&jstr(&h.call("t", &[ok_key.into(), params]))),
        Err(e) => h.log(&h.tv("vfd.log.cmdFailed", &[("e", h.err_text(&e).into())])),
    }
}

/// Einstieg: host = { t, T, log, esc, invoke, listPorts, errText, reg, field, setRpm, statusView }
#[wasm_bindgen]
pub fn vfd_init(host: JsValue) {
    let st: S = Rc::new((
        Host(host),
        RefCell::new(St {
            s: defaults(),
            profiles: Array::new().into(),
            connected: false,
            poll: None,
            poll_cb: None,
            polling: false,
            fail: 0,
        }),
    ));
    load(&st);
    let Some(section) = by_id("vfd-section") else { return };

    {
        let st = st.clone();
        spawn_local(async move {
            let p =
                st.0.invoke("vfd_profiles", JsValue::UNDEFINED)
                    .await
                    .unwrap_or_else(|_| Array::new().into());
            st.1.borrow_mut().profiles = p;
            fill(&st);
            set_ui(&st);
            scan_ports(st.clone()).await;
        });
    }

    {
        let st = st.clone();
        listen(&section, "change", move |e| {
            let Some(el) = e.target() else { return };
            let el: JsValue = el.into();
            let id = jstr(&get(&el, "id"));
            let value = jstr(&get(&el, "value"));
            let h = &st.0;
            let field = |v: &str| h.call("field", &[id.as_str().into(), v.into(), sv(&st, "maxRpm")]);
            match id.as_str() {
                "vfd-link" => {
                    sset(&st, "link", &(if value == "tcp" { "tcp" } else { "rtu" }).into());
                    show_link(&st);
                }
                "vfd-port" => sset(&st, "port", &value.as_str().into()),
                "vfd-baud" => sset(&st, "baud", &field(&value)),
                "vfd-parity" => sset(
                    &st,
                    "parity",
                    &(if value == "E" {
                        "E"
                    } else if value == "O" {
                        "O"
                    } else {
                        "N"
                    })
                    .into(),
                ),
                "vfd-host" => sset(&st, "host", &js_trim(&value).into()),
                "vfd-unit" | "vfd-max-rpm" | "vfd-max-hz" | "vfd-rpm" => {
                    let k = match id.as_str() {
                        "vfd-unit" => "unit",
                        "vfd-max-rpm" => "maxRpm",
                        "vfd-max-hz" => "maxHz",
                        _ => "rpm",
                    };
                    let n = field(&value);
                    sset(&st, k, &n);
                    set(&el, "value", &jstr(&n).into());
                }
                "vfd-profile" => {
                    sset(&st, "profile", &value.as_str().into());
                    fill_map(&st);
                }
                _ => {
                    let has_r = el
                        .dyn_ref::<web_sys::Element>()
                        .map(|e| e.get_attribute("data-r").is_some_and(|r| !r.is_empty()));
                    if has_r == Some(true) {
                        read_map(&st);
                    }
                }
            }
            save(&st);
        });
    }

    if let Some(b) = by_id("vfd-scan") {
        let st = st.clone();
        listen(&b, "click", move |_| spawn_local(scan_ports(st.clone())));
    }
    if let Some(b) = by_id("vfd-port") {
        let st = st.clone();
        listen(&b, "focus", move |_| {
            if !st.1.borrow().connected {
                spawn_local(scan_ports(st.clone()));
            }
        });
    }
    if let Some(b) = by_id("vfd-copy") {
        let st = st.clone();
        listen(&b, "click", move |_| {
            let p = profile(&st);
            if !p.is_truthy() {
                return;
            }
            let copy = json_str(&p).map(|j| json_parse(&j)).unwrap_or(JsValue::UNDEFINED);
            let c = assign(&[copy, obj(&[("id", CUSTOM.into()), ("name", st.0.t("vfd.custom").into())])]);
            sset(&st, "custom", &c);
            sset(&st, "profile", &CUSTOM.into());
            save(&st);
            fill(&st);
        });
    }
    if let Some(b) = by_id("vfd-connect") {
        let st = st.clone();
        listen(&b, "click", move |e| {
            let Some(btn) = e.current_target() else { return };
            let btn: JsValue = btn.into();
            set(&btn, "disabled", &true.into());
            let st = st.clone();
            spawn_local(async move {
                if st.1.borrow().connected {
                    do_disconnect(st.clone()).await;
                } else {
                    do_connect(st.clone()).await;
                }
                set(&btn, "disabled", &false.into());
            });
        });
    }
    if let Some(b) = by_id("vfd-set") {
        let st = st.clone();
        listen(&b, "click", move |_| {
            let v = by_id("vfd-rpm").map(|e| get(&e, "value")).unwrap_or(JsValue::UNDEFINED);
            let v = if v.is_null() || v.is_undefined() { "".into() } else { v };
            let rpm = st.0.call("setRpm", &[v, sv(&st, "maxRpm")]);
            sset(&st, "rpm", &rpm);
            save(&st);
            spawn_local(command(
                st.clone(),
                "vfd_set_speed",
                obj(&[("rpm", rpm.clone())]),
                "vfd.log.speed",
                obj(&[("rpm", rpm)]),
            ));
        });
    }
    for (id, dir, key) in [
        ("vfd-fwd", "fwd", "vfd.log.fwd"),
        ("vfd-rev", "rev", "vfd.log.rev"),
        ("vfd-stop", "stop", "vfd.log.stop"),
    ] {
        if let Some(b) = by_id(id) {
            let st = st.clone();
            listen(&b, "click", move |_| {
                spawn_local(command(
                    st.clone(),
                    "vfd_set_direction",
                    obj(&[("direction", dir.into())]),
                    key,
                    obj(&[]),
                ));
            });
        }
    }
}
