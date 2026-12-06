//! ANTASTEN / WERKZEUGLÄNGE / HÖHENKARTE (Reiter „Maschine“) – ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/probePanel.ts`:
//! Felder lesen, prüfen und merken, „bereit?“-Prüfung, Bestätigen, Knöpfe sperren, Taster live (offen/Kontakt),
//! Höhenkarte anzeigen (Farbbild) und löschen.
//! Die Abläufe, die die Maschine fahren, bleiben im TypeScript und werden nur über `host` gerufen – dieselben wie ohne
//! Schalter: `guarded` (Wächter an, Ablauf, Wächter aus, zurück auf G90), `plateSeq`, `sensorSeq`, `mapSeq`.
use js_sys::{Array, Function, Object, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, spawn_local, JsFuture};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlElement, HtmlInputElement};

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
fn nstr(v: f64) -> String {
    jstr(&JsValue::from_f64(v))
}
fn fixed(v: f64, d: u8) -> String {
    js_sys::Number::from(v).to_fixed(d).map(String::from).unwrap_or_default()
}
fn jmax(a: f64, b: f64) -> f64 {
    js_sys::Math::max(a, b)
}
fn jmin(a: f64, b: f64) -> f64 {
    js_sys::Math::min(a, b)
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn by_id(id: &str) -> Option<HtmlElement> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into().ok())
}
fn input(id: &str) -> Option<HtmlInputElement> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into().ok())
}
fn listen(target: &web_sys::EventTarget, ev: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(ev, cb.as_ref().unchecked_ref());
    cb.forget();
}
fn set_disabled(id: &str, b: bool) {
    if let Some(el) = doc().get_element_by_id(id) {
        set(&el, "disabled", &b.into());
    }
}
async fn wait(p: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(js_sys::Promise::resolve(&p)).await
}

struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        mcall(&self.0, name, args)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), obj(v)]))
    }
    fn m(&self) -> JsValue {
        get(&self.0, "machine")
    }
    fn status(&self, k: &str) -> JsValue {
        get(&get(&self.m(), "status"), k)
    }
    fn connected(&self) -> bool {
        get(&self.m(), "connected").is_truthy()
    }
    fn grbl(&self) -> bool {
        get(&self.m(), "protocol").as_string().as_deref() == Some("grbl")
    }
    fn job_active(&self) -> bool {
        get(&get(&self.m(), "job"), "active").is_truthy()
    }
    fn s(&self) -> JsValue {
        get(&self.0, "probeSettings")
    }
    fn sv(&self, k: &str) -> f64 {
        num(&get(&self.s(), k))
    }
    fn save(&self) {
        self.call("saveProbe", &[]);
    }
    fn confirm(&self, text: String) -> bool {
        self.call("confirm", &[text.into()]).is_truthy()
    }
    fn pins_p(&self) -> bool {
        let p = self.status("pins");
        p.is_truthy() && jstr(&p).contains('P')
    }
}

const FIELDS: [(&str, &str); 14] = [
    ("pr-plate", "plate"),
    ("pr-sx", "sx"),
    ("pr-sy", "sy"),
    ("pr-sensorh", "sensorH"),
    ("pr-material", "material"),
    ("pr-travel", "travel"),
    ("pr-fast", "fast"),
    ("pr-slow", "slow"),
    ("pr-lift", "lift"),
    ("pr-mx", "mx"),
    ("pr-my", "my"),
    ("pr-mnx", "mnx"),
    ("pr-mny", "mny"),
    ("pr-hop", "hop"),
];

struct St {
    h: Host,
    busy: bool,
    map_running: bool,
    map_cancel: bool,
    live_shown: String,
    xy_refresh: JsValue,
}
type S = Rc<RefCell<St>>;

fn host(s: &S) -> Host {
    Host(s.borrow().h.0.clone())
}
fn log(s: &S, m: &str) {
    let h = host(s);
    h.call("log", &[m.into()]);
}

fn fill(h: &Host) {
    for (id, k) in FIELDS {
        if let Some(el) = input(id) {
            el.set_value(&jstr(&get(&h.s(), k)));
        }
    }
}
fn result(h: &Host) {
    if let Some(el) = by_id("pr-result") {
        el.set_text_content(Some(
            &h.tv("pr.result", &[("z", fixed(h.sv("sensorH") - h.sv("material"), 2).into())]),
        ));
    }
}

fn ready(s: &S) -> bool {
    let h = host(s);
    if !h.connected() {
        log(s, &h.t("conn.connectFirst"));
        return false;
    }
    if !h.grbl() {
        log(s, &h.t("pr.grblOnly"));
        return false;
    }
    let busy = s.borrow().busy;
    if busy
        || h.call("toolChangeBusy", &[]).is_truthy()
        || h.call("macroRunning", &[]).is_truthy()
        || h.job_active()
        || !h.call("canCommand", &[]).is_truthy()
    {
        log(s, &h.t("sp.jobRunning"));
        return false;
    }
    let st = h.status("state");
    if st.as_string().as_deref() == Some("Alarm") {
        log(s, &h.t("m.unlockFirst"));
        return false;
    }
    if st.as_string().as_deref() != Some("Idle") {
        log(s, &h.tv("m.jogNotIdle", &[("s", st)]));
        return false;
    }
    // Taster schon ausgelöst (Klemme liegt auf der Platte, Kabel kurzgeschlossen …) → würde sofort „Kontakt“ melden
    if h.pins_p() {
        log(s, &h.t("pr.alreadyTriggered"));
        return false;
    }
    true
}

/// Ablauf mit Wächter (im TypeScript); busy und Knöpfe hier
async fn run(s: S, what: JsValue) -> Result<(), JsValue> {
    s.borrow_mut().busy = true;
    refresh(&s);
    let h = host(&s);
    let r = match mtry(&h.0, "guarded", &[what]) {
        Ok(p) => wait(p).await.map(|_| ()),
        Err(e) => Err(e),
    };
    s.borrow_mut().busy = false;
    refresh(&s);
    r
}
fn run_promise(s: &S, what: JsValue) -> js_sys::Promise {
    let s = s.clone();
    future_to_promise(async move {
        run(s, what).await?;
        Ok(JsValue::UNDEFINED)
    })
}

/// Knöpfe nur, wenn es geht
fn refresh(s: &S) {
    let (h, xy, busy, map_running) = {
        let st = s.borrow();
        (Host(st.h.0.clone()), st.xy_refresh.clone(), st.busy, st.map_running)
    };
    if let Ok(f) = xy.dyn_into::<Function>() {
        let _ = f.call0(&JsValue::NULL);
    }
    let ok = h.connected() && h.grbl() && !busy && !h.call("toolChangeBusy", &[]).is_truthy() && !h.job_active();
    for id in ["pr-plate-go", "pr-sensor-go"] {
        set_disabled(id, !ok);
    }
    if let Some(go) = by_id("pr-map-go") {
        // während des Abtastens = Abbrechen
        set(&go, "disabled", &(!ok && !map_running).into());
        go.set_text_content(Some(&if map_running {
            format!("⏹ {}", h.t("hm.stop"))
        } else {
            format!("🗺 {}", h.t("hm.go"))
        }));
    }
}

/// Taster live: offen / Kontakt (aus dem Statusbericht, Pn:P)
fn live(s: &S) {
    let Some(el) = by_id("pr-live") else {
        return;
    };
    let h = host(s);
    let st = if !h.connected() || !h.grbl() {
        "off"
    } else if h.pins_p() {
        "on"
    } else {
        "open"
    };
    if s.borrow().live_shown == st {
        return;
    }
    s.borrow_mut().live_shown = st.to_string();
    el.set_class_name(&format!("pr-live pr-live-{st}"));
    el.set_text_content(Some(&match st {
        "off" => h.t("pr.liveOff"),
        "on" => format!("● {}", h.t("pr.liveOn")),
        _ => format!("○ {}", h.t("pr.liveOpen")),
    }));
}

/// Anzeige: Größe, Höhen und eine kleine Farbkarte (blau = tief, rot = hoch)
fn show_map(h: &Host, again: &JsValue) {
    let m = h.call("getHeightMap", &[]);
    let has = m.is_truthy();
    if let Some(u) = input("pr-map-use") {
        u.set_checked(h.call("heightMapEnabled", &[]).is_truthy());
        u.set_disabled(!has);
    }
    set_disabled("pr-map-clear", !has);
    let (Some(info), Some(cv)) = (by_id("pr-map-info"), doc().get_element_by_id("pr-map-view")) else {
        return;
    };
    let Ok(cv) = cv.dyn_into::<HtmlCanvasElement>() else {
        return;
    };
    if !has {
        info.set_text_content(Some(&h.t("hm.none")));
        let _ = cv.style().set_property("display", "none");
        return;
    }
    let r = h.call("heightRange", &[m.clone()]);
    let (min, max) = (num(&get(&r, "min")), num(&get(&r, "max")));
    let (nx, ny, dx, dy) = (num(&get(&m, "nx")), num(&get(&m, "ny")), num(&get(&m, "dx")), num(&get(&m, "dy")));
    let date = mcall(&js_sys::Date::new(&get(&m, "date")).into(), "toLocaleDateString", &[]);
    info.set_text_content(Some(&h.tv(
        "hm.info",
        &[
            ("nx", get(&m, "nx")),
            ("ny", get(&m, "ny")),
            ("w", fixed((nx - 1.0) * dx, 0).into()),
            ("h", fixed((ny - 1.0) * dy, 0).into()),
            ("x", fixed(num(&get(&m, "x0")), 1).into()),
            ("y", fixed(num(&get(&m, "y0")), 1).into()),
            ("min", fixed(min, 3).into()),
            ("max", fixed(max, 3).into()),
            ("date", date),
        ],
    )));
    let _ = cv.style().set_property("display", "");
    // Schalter „Rust“: über die gemeinsame Rust-Fläche (rustSmallPaint.ts), sonst wie bisher
    let sm = h.call("smallStart", &[cv.clone().into(), 1.0.into(), again.clone()]);
    let ctx: CanvasRenderingContext2d = get(&sm, "ctx").unchecked_into();
    let (w, hh) = (cv.width() as f64, cv.height() as f64);
    let span = {
        let d = max - min;
        if d == 0.0 || d.is_nan() {
            1.0
        } else {
            d
        }
    };
    let (cw, ch) = (w / nx, hh / ny);
    ctx.clear_rect(0.0, 0.0, w, hh);
    let z = get(&m, "z");
    let (nxi, nyi) = (nx as u32, ny as u32);
    for j in 0..nyi {
        for i in 0..nxi {
            let v = (num(&get(&z, &(j * nxi + i).to_string())) - min) / span;
            ctx.set_fill_style_str(&format!("hsl({}, 70%, 45%)", nstr(js_sys::Math::round(240.0 - 240.0 * v))));
            // Y nach oben wie auf der Maschine
            ctx.fill_rect(i as f64 * cw, hh - (j as f64 + 1.0) * ch, cw + 0.5, ch + 0.5);
        }
    }
    mcall(&sm, "end", &[]);
}

fn init(hv: JsValue) {
    let s: S = Rc::new(RefCell::new(St {
        h: Host(hv),
        busy: false,
        map_running: false,
        map_cancel: false,
        live_shown: String::new(),
        xy_refresh: JsValue::UNDEFINED,
    }));
    let h = host(&s);
    let lift_max = num(&get(&h.0, "LIFT_MAX"));
    let map_max = num(&get(&h.0, "MAP_MAX"));
    fill(&h);
    result(&h);
    for (id, k) in FIELDS {
        let Some(el) = input(id) else {
            continue;
        };
        let (s1, e1) = (s.clone(), el.clone());
        listen(&el, "change", move |_| {
            let h = host(&s1);
            let v = js_sys::parse_float(&e1.value());
            if v.is_finite() {
                let val = if k == "lift" { jmin(lift_max, jmax(0.0, v)) } else { v };
                set(&h.s(), k, &val.into());
                if k == "lift" && v > lift_max {
                    log(&s1, &h.tv("pr.liftMax", &[("mm", lift_max.into())]));
                }
                if k == "sx" || k == "sy" {
                    set(&h.s(), "sensorSet", &1.into());
                }
                h.save();
            }
            fill(&h);
            result(&h);
        });
    }
    h.call("initToolChangeSettings", &[get(&h.0, "log")]);

    // ---- X/Y antasten (eigenes Fenster im TypeScript; ready/run/busy von hier) ----
    let s1 = s.clone();
    let ready_cb = Closure::<dyn Fn() -> bool>::new(move || ready(&s1));
    let s2 = s.clone();
    let run_cb = Closure::<dyn Fn(JsValue) -> js_sys::Promise>::new(move |what: JsValue| run_promise(&s2, what));
    let s3 = s.clone();
    let busy_cb = Closure::<dyn Fn() -> bool>::new(move || {
        let busy = s3.borrow().busy;
        busy || host(&s3).call("toolChangeBusy", &[]).is_truthy()
    });
    let xy = h.call(
        "initXyProbe",
        &[obj(&[
            ("ready", ready_cb.into_js_value()),
            ("run", run_cb.into_js_value()),
            ("busy", busy_cb.into_js_value()),
            ("log", get(&h.0, "log")),
        ])],
    );
    s.borrow_mut().xy_refresh = xy;

    // ---- Tasterplatte ----
    if let Some(b) = by_id("pr-plate-go") {
        let s1 = s.clone();
        listen(&b, "click", move |_| {
            if !ready(&s1) {
                return;
            }
            let h = host(&s1);
            if !h.confirm(h.tv("pr.plateConfirm", &[("d", get(&h.s(), "plate"))])) {
                return;
            }
            let what: JsValue = get(&h.0, "plateSeq");
            let s2 = s1.clone();
            spawn_local(async move {
                let _ = run(s2, what).await;
            });
        });
    }

    // ---- Werkzeuglängensensor ----
    if let Some(b) = by_id("pr-here") {
        let s1 = s.clone();
        listen(&b, "click", move |_| {
            let h = host(&s1);
            if !h.connected() {
                log(&s1, &h.t("conn.connectFirst"));
                return;
            }
            let mpos = h.status("mpos");
            let sx = js_sys::parse_float(&fixed(num(&get(&mpos, "0")), 3));
            let sy = js_sys::parse_float(&fixed(num(&get(&mpos, "1")), 3));
            set(&h.s(), "sx", &sx.into());
            set(&h.s(), "sy", &sy.into());
            set(&h.s(), "sensorSet", &1.into());
            h.save();
            fill(&h);
            log(&s1, &h.tv("pr.hereDone", &[("x", sx.into()), ("y", sy.into())]));
        });
    }
    if let Some(b) = by_id("pr-sensor-go") {
        let s1 = s.clone();
        listen(&b, "click", move |_| {
            if !ready(&s1) {
                return;
            }
            let h = host(&s1);
            if !get(&h.s(), "sensorSet").is_truthy() {
                log(&s1, &h.t("pr.sensorNotSet"));
                return;
            }
            let z = h.sv("sensorH") - h.sv("material");
            if !h.confirm(h.tv(
                "pr.sensorConfirm",
                &[("x", get(&h.s(), "sx")), ("y", get(&h.s(), "sy")), ("z", fixed(z, 2).into())],
            )) {
                return;
            }
            // der Ablauf rechnet mit genau diesem z
            let seq: Function = get(&h.0, "sensorSeq").unchecked_into();
            let what = Closure::once_into_js(move || seq.call1(&JsValue::NULL, &z.into()).unwrap_or(JsValue::UNDEFINED));
            let s2 = s1.clone();
            spawn_local(async move {
                let _ = run(s2, what).await;
            });
        });
    }

    // ---- Oberfläche abtasten (Höhenkarte) ----
    if let Some(mz) = input("pr-mzero") {
        mz.set_checked(get(&h.s(), "mzero").is_truthy());
        let (s1, m1) = (s.clone(), mz.clone());
        listen(&mz, "change", move |_| {
            let h = host(&s1);
            set(&h.s(), "mzero", &(if m1.checked() { 1 } else { 0 }).into());
            h.save();
        });
    }
    if let Some(b) = by_id("pr-map-go") {
        let s1 = s.clone();
        listen(&b, "click", move |_| {
            let h = host(&s1);
            if s1.borrow().map_running {
                s1.borrow_mut().map_cancel = true;
                log(&s1, &h.t("hm.cancelling"));
                return;
            }
            if !ready(&s1) {
                return;
            }
            let nx = js_sys::Math::round(h.sv("mnx"));
            let ny = js_sys::Math::round(h.sv("mny"));
            let hop = jmin(lift_max, jmax(1.0, h.sv("hop")));
            let (mx, my) = (h.sv("mx"), h.sv("my"));
            if !(nx >= 2.0 && ny >= 2.0 && nx <= map_max && ny <= map_max && mx > 0.0 && my > 0.0 && mx <= 2000.0 && my <= 2000.0) {
                log(&s1, &h.tv("hm.badInput", &[("max", map_max.into())]));
                return;
            }
            let ok = h.confirm(h.tv(
                "hm.confirm",
                &[
                    ("n", (nx * ny).into()),
                    ("w", get(&h.s(), "mx")),
                    ("h", get(&h.s(), "my")),
                    ("hop", hop.into()),
                ],
            ));
            if !ok {
                return;
            }
            let (dx, dy) = (mx / (nx - 1.0), my / (ny - 1.0));
            {
                let mut st = s1.borrow_mut();
                st.map_cancel = false;
                st.map_running = true;
            }
            let s2 = s1.clone();
            let cancelled = Closure::<dyn Fn() -> bool>::new(move || s2.borrow().map_cancel).into_js_value();
            let seq: Function = get(&h.0, "mapSeq").unchecked_into();
            let what = Closure::once_into_js(move || {
                let a = Array::of5(&nx.into(), &ny.into(), &dx.into(), &dy.into(), &hop.into());
                a.push(&cancelled);
                Reflect::apply(&seq, &JsValue::NULL, &a).unwrap_or(JsValue::UNDEFINED)
            });
            let s3 = s1.clone();
            spawn_local(async move {
                let _ = run(s3.clone(), what).await;
                s3.borrow_mut().map_running = false;
                refresh(&s3);
            });
        });
    }
    if let Some(u) = input("pr-map-use") {
        let (s1, u1) = (s.clone(), u.clone());
        listen(&u, "change", move |_| {
            host(&s1).call("setHeightMapEnabled", &[u1.checked().into()]);
        });
    }
    if let Some(b) = by_id("pr-map-clear") {
        let s1 = s.clone();
        listen(&b, "click", move |_| {
            let h = host(&s1);
            if !h.call("getHeightMap", &[]).is_truthy() || !h.confirm(h.t("hm.clearConfirm")) {
                return;
            }
            h.call("setHeightMap", &[JsValue::NULL]);
        });
    }
    // Karte zeigen; dieselbe Funktion malt nach, wenn die Rust-Fläche scheitert
    let again: Rc<RefCell<JsValue>> = Rc::new(RefCell::new(JsValue::UNDEFINED));
    let (s1, a1) = (s.clone(), again.clone());
    let show = Closure::<dyn Fn()>::new(move || {
        let f = a1.borrow().clone();
        show_map(&host(&s1), &f);
    })
    .into_js_value();
    *again.borrow_mut() = show.clone();
    let Some(w) = web_sys::window() else {
        return;
    };
    let show_fn: Function = show.unchecked_into();
    let _ = w.add_event_listener_with_callback(&jstr(&get(&h.0, "HEIGHTMAP_CHANGED")), &show_fn);
    let _ = w.add_event_listener_with_callback("cnc-language-changed", &show_fn);
    let _ = show_fn.call0(&JsValue::NULL);

    let s1 = s.clone();
    listen(&w, &jstr(&get(&h.0, "MACHINE_EVENT")), move |e| {
        let ty = jstr(&get(&get(&e, "detail"), "type"));
        if matches!(ty.as_str(), "status" | "connected" | "disconnected" | "welcome" | "switched") {
            refresh(&s1);
            live(&s1);
        }
    });
    let s1 = s.clone();
    listen(&w, "cnc-language-changed", move |_| {
        s1.borrow_mut().live_shown.clear();
        live(&s1);
    });
    live(&s);
    refresh(&s);
}

/// Antast-Abschnitt verbinden (wie initProbePanel)
#[wasm_bindgen]
pub fn probe_init(host: JsValue) {
    init(host);
}
