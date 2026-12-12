//! KLEINE TEILE OBEN UND IM BIBLIOTHEKS-REITER ALS RUST-TEIL (Schalter „Rust“):
//! - ❤️ Unterstützen (`supportTip.ts`): kleines Fenster unter dem Knopf, Hinweis nach dem 5./25./100. fertigen Job
//! - Sprachauswahl (`languageMenu.ts`): wechseln; Sprachpaket laden und Vorlage speichern bleiben im Fenster (Dateidialog)
//! - Umschalter der Bibliotheken (`libraryTab.ts`): Ansicht, grüner Punkt, Hinweis „andere Maschine“, Knopfleiste
//! Gezeichnet wird mit den Teilen aus `smallw.rs`; Namen (eigene Sprachpakete) kommen nur als Text hinein.
//! Hier wird nichts an die Maschine geschickt.
use js_sys::{Array, Function, Object, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into()).unwrap().unchecked_into()
}
/// `o[k]` wie in JS – auch bei Text und Zahlen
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
/// `String(v)` wie in JS
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        global_fn("String")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}
fn arr(v: JsValue) -> Array {
    v.dyn_into().unwrap_or_default()
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn later(ms: i32, f: impl FnOnce() + 'static) {
    let c = Closure::once_into_js(f);
    let _ = web_sys::window()
        .unwrap()
        .set_timeout_with_callback_and_timeout_and_arguments_0(c.unchecked_ref(), ms);
}
fn store_get(k: &str) -> String {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(k).ok().flatten())
        .unwrap_or_default()
}
fn store_set(k: &str, v: &str) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(k, v);
    }
}
fn json(v: &serde_json::Value) -> String {
    v.to_string()
}

struct Host(JsValue);

impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        let Ok(f) = get(&self.0, name).dyn_into::<Function>() else {
            return JsValue::UNDEFINED;
        };
        let a = Array::new();
        for x in args {
            a.push(x);
        }
        Reflect::apply(&f, &self.0, &a).unwrap_or(JsValue::UNDEFINED)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        let o = Object::new();
        for (k, x) in v {
            let _ = Reflect::set(&o, &(*k).into(), x);
        }
        jstr(&self.call("t", &[key.into(), o.into()]))
    }
    fn s(&self, k: &str) -> String {
        jstr(&get(&self.0, k))
    }
}

// ---------------------------------------------------------------- ❤️ Unterstützen

const KEY_JOBS: &str = "cnc_craft_jobs_done";
const KEY_OFF: &str = "cnc_craft_support_tip_off";
const MILESTONES: [f64; 3] = [5.0, 25.0, 100.0];

fn open_url(h: &Host, which: &str) {
    let url = if which == "kofi" { h.s("kofi") } else { h.s("sponsors") };
    h.call("openUrl", &[url.into()]);
}

/// Kleines Fenster unter dem ❤️-Knopf auf- bzw. zuklappen
fn toggle_popover(h: &Rc<Host>) {
    let d = doc();
    if let Some(old) = d.get_element_by_id("support-pop") {
        old.remove();
        return;
    }
    let btn = d.get_element_by_id("support-btn");
    let pop: HtmlElement = d.create_element("div").unwrap().unchecked_into();
    pop.set_id("support-pop");
    pop.set_class_name("support-pop");
    let data = serde_json::json!({
        "title": h.t("about.support"), "text": h.t("about.supportText"), "kofi": h.t("about.supportBtn"),
        "sponsors": h.t("support.sponsors"), "free": h.t("support.free"),
    });
    let _ = crate::smallw::mount_support_pop(pop.clone(), &json(&data));
    let _ = d.body().unwrap().append_child(&pop);
    if let Some(b) = &btn {
        let r = b.get_bounding_client_rect();
        let w = web_sys::window()
            .unwrap()
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let st = pop.style();
        let _ = st.set_property("top", &format!("{}px", jstr(&(r.bottom() + 8.0).into())));
        let _ = st.set_property("right", &format!("{}px", jstr(&f64::max(8.0, w - r.right()).into())));
    }
    let list = pop.query_selector_all("button[data-url]").unwrap();
    for i in 0..list.length() {
        let b: Element = list.get(i).unwrap().unchecked_into();
        let (hh, p2, which) = (h.clone(), pop.clone(), b.get_attribute("data-url").unwrap_or_default());
        on(&b, "click", move |_: web_sys::MouseEvent| {
            open_url(&hh, &which);
            p2.remove();
        });
    }
    // Klick daneben oder Esc schließt
    let p2 = pop.clone();
    later(0, move || {
        let slot: Rc<RefCell<Option<Function>>> = Rc::new(RefCell::new(None));
        let s2 = slot.clone();
        let away = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |e: web_sys::MouseEvent| {
            let target = e.target();
            let node = target.as_ref().and_then(|t| t.dyn_ref::<web_sys::Node>().cloned());
            let inside = p2.contains(node.as_ref());
            let is_btn = match (&target, &btn) {
                (Some(t), Some(b)) => JsValue::from(t.clone()) == JsValue::from(b.clone()),
                _ => false,
            };
            if !inside && !is_btn {
                p2.remove();
                if let Some(f) = s2.borrow().as_ref() {
                    let _ = doc().remove_event_listener_with_callback_and_bool("mousedown", f, true);
                }
            }
        })
        .into_js_value();
        let f: Function = away.unchecked_into();
        let _ = doc().add_event_listener_with_callback_and_bool("mousedown", &f, true);
        *slot.borrow_mut() = Some(f);
    });
    pop.set_tab_index(-1);
    let p3 = pop.clone();
    on(&pop, "keydown", move |e: web_sys::KeyboardEvent| {
        if e.key() == "Escape" {
            p3.remove();
        }
    });
}

/// Hinweis unten rechts nach einem Meilenstein
fn support_toast(h: &Rc<Host>, jobs: f64) {
    let d = doc();
    if store_get(KEY_OFF) == "1" || d.get_element_by_id("support-toast").is_some() {
        return;
    }
    let el: HtmlElement = d.create_element("div").unwrap().unchecked_into();
    el.set_id("support-toast");
    el.set_class_name("support-toast");
    let data = serde_json::json!({
        "close": h.t("upd.close"), "title": h.tv("support.milestone", &[("n", jobs.into())]), "text": h.t("support.toastText"),
        "kofi": h.t("about.supportBtn"), "never": h.t("support.never"),
    });
    let _ = crate::smallw::mount_support_toast(el.clone(), &json(&data));
    let _ = d.body().unwrap().append_child(&el);
    let q = |sel: &str| -> HtmlElement { el.query_selector(sel).unwrap().unwrap().unchecked_into() };
    let e2 = el.clone();
    let close = Closure::<dyn Fn()>::new(move || e2.remove()).into_js_value();
    q(".support-x").set_onclick(Some(close.unchecked_ref()));
    let (hh, c2) = (h.clone(), close.clone());
    let kofi = Closure::<dyn Fn()>::new(move || {
        open_url(&hh, "kofi");
        let _ = c2.unchecked_ref::<Function>().call0(&JsValue::NULL);
    })
    .into_js_value();
    q("[data-act=kofi]").set_onclick(Some(kofi.unchecked_ref()));
    let c3 = close.clone();
    let never = Closure::<dyn Fn()>::new(move || {
        store_set(KEY_OFF, "1");
        let _ = c3.unchecked_ref::<Function>().call0(&JsValue::NULL);
    })
    .into_js_value();
    q("[data-act=never]").set_onclick(Some(never.unchecked_ref()));
    let c4 = close.clone();
    // verschwindet von selbst
    later(30000, move || {
        let _ = c4.unchecked_ref::<Function>().call0(&JsValue::NULL);
    });
}

/// ❤️ verdrahten. host = { t, openUrl(url), kofi, sponsors, machineEvent }
#[wasm_bindgen]
pub fn support_init(host: JsValue) {
    let h = Rc::new(Host(host));
    if let Some(b) = doc().get_element_by_id("support-btn") {
        let hh = h.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| toggle_popover(&hh));
    }
    let hh = h.clone();
    on(&web_sys::window().unwrap(), &h.s("machineEvent"), move |e: web_sys::Event| {
        let detail = get(&e, "detail");
        let (ty, data) = (get(&detail, "type"), get(&detail, "data"));
        if jstr(&ty) != "job-done" || !ty.is_string() || !data.is_truthy() || get(&data, "aborted").is_truthy() || get(&data, "check").is_truthy() {
            return;
        }
        let p = js_sys::parse_int(&store_get(KEY_JOBS), 10);
        let n = (if p.is_nan() || p == 0.0 { 0.0 } else { p }) + 1.0;
        store_set(KEY_JOBS, &jstr(&n.into()));
        if MILESTONES.contains(&n) {
            let h3 = hh.clone();
            later(1500, move || support_toast(&h3, n));
        }
    });
}

// ---------------------------------------------------------------- Sprachauswahl

const LOAD: &str = "__load__";
const TEMPLATE: &str = "__template__";

struct Lang {
    h: Host,
    el: HtmlElement,
}

impl Lang {
    fn render(self: &Rc<Self>) {
        let h = &self.h;
        let cur = jstr(&h.call("current", &[]));
        let langs: Vec<serde_json::Value> = arr(h.call("langs", &[]))
            .iter()
            .map(|l| {
                let complete = get(&l, "complete");
                let pct = if complete.as_f64().map(|c| c < 100.0).unwrap_or(false) {
                    format!(" ({}%)", jstr(&complete))
                } else {
                    String::new()
                };
                let code = jstr(&get(&l, "code"));
                serde_json::json!({ "code": code, "label": format!("{}{}", jstr(&get(&l, "name")), pct), "sel": code == cur })
            })
            .collect();
        let data = serde_json::json!({
            "globe": h.s("globe"), "tip": h.t("lang.tip"), "langs": langs,
            "loadV": LOAD, "load": h.t("lang.load"), "templateV": TEMPLATE, "template": h.t("lang.template"),
        });
        let _ = crate::smallw::mount_lang_menu(self.el.clone(), &json(&data));
        let Some(sel) = self.el.query_selector("#lang-select").ok().flatten() else {
            return;
        };
        let sel: web_sys::HtmlSelectElement = sel.unchecked_into();
        let (me, s2) = (self.clone(), sel.clone());
        on(&sel, "change", move |_: web_sys::Event| {
            let v = s2.value();
            s2.set_value(&jstr(&me.h.call("current", &[])));
            if v == LOAD {
                let m2 = me.clone();
                let again = Closure::<dyn Fn()>::new(move || m2.render()).into_js_value();
                me.h.call("loadPack", &[again]);
            } else if v == TEMPLATE {
                me.h.call("saveTemplate", &[]);
            } else {
                me.h.call("setLanguage", &[v.into()]);
                me.render();
            }
        });
    }
}

/// Sprachauswahl in `el` (#language-menu). host = { t, globe, langs(), current(), setLanguage(code), loadPack(render), saveTemplate() }
#[wasm_bindgen]
pub fn lang_menu_init(el: HtmlElement, host: JsValue) {
    Rc::new(Lang { h: Host(host), el }).render();
}

// ---------------------------------------------------------------- Bibliotheks-Umschalter

fn kind_of(mode: &str) -> &'static str {
    match mode {
        "laser" => "laser",
        "plasma" => "plasma",
        "lathe" => "lathe",
        _ => "tools",
    }
}
fn mode_of(kind: &str) -> &'static str {
    match kind {
        "laser" => "laser",
        "plasma" => "plasma",
        "lathe" => "lathe",
        _ => "mill",
    }
}
fn icon(kind: &str) -> &'static str {
    match kind {
        "laser" => "🔦",
        "plasma" => "🔥",
        "lathe" => "🔩",
        _ => "🛠️",
    }
}

struct Lib {
    h: Host,
    view: RefCell<String>,
}

impl Lib {
    fn kinds(&self) -> Vec<String> {
        arr(get(&self.h.0, "kinds")).iter().map(|k| jstr(&k)).collect()
    }
    fn mode(&self) -> String {
        jstr(&self.h.call("mode", &[]))
    }
    fn show(self: &Rc<Self>, kind: &str) {
        *self.view.borrow_mut() = kind.to_string();
        if let Some(tab) = doc().get_element_by_id("tab-program") {
            let _ = tab.set_attribute("data-view", kind);
        }
        self.sync_switch();
        self.sync_tips();
        self.sync_note();
    }
    fn render_switch(self: &Rc<Self>) {
        let Some(sw) = doc().get_element_by_id("lib-switch") else {
            return;
        };
        let h = &self.h;
        let list: Vec<serde_json::Value> = self
            .kinds()
            .iter()
            .map(|k| {
                serde_json::json!({ "kind": k, "tip": h.t(&format!("lib.sw.tip.{k}")),
                    "text": format!("{} {}", icon(k), h.t(&format!("mode.{}", mode_of(k)))) })
            })
            .collect();
        let _ = crate::smallw::mount_lib_switch(sw.clone().unchecked_into(), &json(&serde_json::Value::Array(list)));
        let btns = sw.query_selector_all("button").unwrap();
        for i in 0..btns.length() {
            let b: Element = btns.get(i).unwrap().unchecked_into();
            let (me, k) = (self.clone(), b.get_attribute("data-kind").unwrap_or_default());
            on(&b, "click", move |_: web_sys::MouseEvent| me.show(&k));
        }
        self.sync_switch();
    }
    fn sync_switch(&self) {
        let active = kind_of(&self.mode());
        let view = self.view.borrow().clone();
        let btns = doc().query_selector_all("#lib-switch button").unwrap();
        for i in 0..btns.length() {
            let b: Element = btns.get(i).unwrap().unchecked_into();
            let k = b.get_attribute("data-kind").unwrap_or_default();
            let _ = b.class_list().toggle_with_force("active", k == view);
            let _ = b.set_attribute("aria-selected", if k == view { "true" } else { "false" });
            // grüner Punkt = Maschinen-Modus, mit dem gerade gearbeitet wird
            if let Ok(Some(dot)) = b.query_selector(".lib-sw-dot") {
                dot.remove();
            }
            if k == active {
                let dot = doc().create_element("span").unwrap();
                dot.set_class_name("lib-sw-dot");
                let _ = dot.set_attribute("data-tip", &self.h.t("lib.sw.activeMode"));
                let _ = b.append_child(&dot);
            }
        }
    }
    /// Hinweis, wenn eine andere Bibliothek als der aktive Modus gezeigt wird
    fn sync_note(self: &Rc<Self>) {
        let Some(note) = doc().get_element_by_id("lib-mode-note") else {
            return;
        };
        let note: HtmlElement = note.unchecked_into();
        let mode = self.mode();
        let view = self.view.borrow().clone();
        if kind_of(&mode) == view {
            let _ = note.style().set_property("display", "none");
            note.set_inner_html("");
            return;
        }
        let _ = note.style().set_property("display", "");
        let h = &self.h;
        let target = mode_of(&view);
        let data = serde_json::json!({
            "note": h.tv("lib.sw.note", &[("lib", h.t(&format!("lib.sw.name.{view}")).into()), ("mode", h.t(&format!("mode.{mode}")).into())]),
            "apply": format!("{} {}", icon(&view), h.tv("lib.sw.apply", &[("mode", h.t(&format!("mode.{target}")).into())])),
        });
        let _ = crate::smallw::mount_lib_note(note.clone(), &json(&data));
        if let Ok(Some(b)) = note.query_selector("#lib-sw-apply") {
            let me = self.clone();
            let f = Closure::<dyn Fn()>::new(move || {
                let v = me.view.borrow().clone();
                me.h.call("setMode", &[mode_of(&v).into()]);
            })
            .into_js_value();
            b.unchecked_into::<HtmlElement>().set_onclick(Some(f.unchecked_ref()));
        }
    }
    fn render_bar(self: &Rc<Self>) {
        let Some(bar) = doc().get_element_by_id("lib-bar") else {
            return;
        };
        let h = &self.h;
        let kinds = self.kinds();
        let per = |base: &str| kinds.iter().map(|k| h.t(&format!("{base}{k}"))).collect::<Vec<_>>();
        let data = serde_json::json!({
            "kinds": kinds, "export": per("lib.io.export."), "import": per("lib.io.import."),
            "backup": h.t("lib.io.backup"), "backupTip": h.t("lib.io.backupTip"), "restore": h.t("lib.io.restore"),
            "restoreTip": h.t("lib.io.restoreTip"), "sync": h.t("sync.btn"),
        });
        let _ = crate::smallw::mount_lib_bar(bar.clone().unchecked_into(), &json(&data));
        self.sync_tips();
        for (id, all, act) in [
            ("#lib-export", false, "exportLib"),
            ("#lib-import", false, "importLib"),
            ("#lib-backup", true, "exportLib"),
            ("#lib-restore", true, "importLib"),
            ("#lib-sync", false, "openSync"),
        ] {
            let Ok(Some(b)) = bar.query_selector(id) else {
                continue;
            };
            let me = self.clone();
            let f = Closure::<dyn Fn()>::new(move || {
                if act == "openSync" {
                    me.h.call("openSync", &[]);
                    return;
                }
                let list = if all {
                    Array::from(&get(&me.h.0, "kinds"))
                } else {
                    Array::of1(&me.view.borrow().as_str().into())
                };
                me.h.call(act, &[list.into()]);
            })
            .into_js_value();
            b.unchecked_into::<HtmlElement>().set_onclick(Some(f.unchecked_ref()));
        }
        self.sync_sync_tip();
    }
    /// Hinweis am Sync-Knopf: Ordner + letzter Abgleich
    fn sync_sync_tip(&self) {
        if let Some(b) = doc().get_element_by_id("lib-sync") {
            let tip = format!("{} · {}", self.h.t("sync.btnTip"), jstr(&self.h.call("syncStatus", &[])));
            let _ = b.set_attribute("data-tip", &tip);
        }
    }
    /// Tooltips der Einzel-Knöpfe passend zur gezeigten Bibliothek
    fn sync_tips(&self) {
        let view = self.view.borrow().clone();
        let list = doc().query_selector_all("#lib-bar [data-tip-kind]").unwrap();
        for i in 0..list.length() {
            let b: Element = list.get(i).unwrap().unchecked_into();
            let base = b.get_attribute("data-tip-kind").unwrap_or_else(|| "undefined".into());
            let _ = b.set_attribute("data-tip", &self.h.t(&format!("{base}{view}")));
        }
    }
}

/// Bibliotheks-Reiter verdrahten. host = { t, kinds, mode(), setMode(m), exportLib(kinds), importLib(kinds), openSync(),
/// syncStatus(), initPages(), rebuildPages(), ev: { mode, sync } }
#[wasm_bindgen]
pub fn lib_tab_init(host: JsValue) {
    let me = Rc::new(Lib {
        h: Host(host),
        view: RefCell::new("tools".into()),
    });
    me.render_switch();
    me.render_bar();
    me.h.call("initPages", &[]);
    me.show(kind_of(&me.mode()));
    let w = web_sys::window().unwrap();
    let ev = get(&me.h.0, "ev");
    let m2 = me.clone();
    on(&w, &jstr(&get(&ev, "mode")), move |_: web_sys::Event| m2.show(kind_of(&m2.mode())));
    let m3 = me.clone();
    on(&w, &jstr(&get(&ev, "sync")), move |_: web_sys::Event| m3.sync_sync_tip());
    let m4 = me.clone();
    on(&w, "cnc-language-changed", move |_: web_sys::Event| {
        m4.render_switch();
        m4.render_bar();
        m4.sync_note();
        m4.h.call("rebuildPages", &[]);
    });
}
