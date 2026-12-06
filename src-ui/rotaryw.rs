//! DREHACHSEN-ABSCHNITT ALS RUST-TEIL (Schalter „Rust“) – wie `initRotaryPanel` in `src/ui/rotaryPanel.ts`:
//! an/aus, Lage (entlang X oder Y), Drehrichtung, Anschluss (Y/X oder A), Art (Rollen/Futter), Form und Maße,
//! Umfang-Hinweis und die Prüfung gegen die verbundene Steuerung. Die Einstellung selbst bleibt in `rotary.ts`
//! (setRotary speichert und meldet die Änderung); Rust liest das Objekt `rotary` und ruft setRotary.
use js_sys::{Function, Object, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Document, HtmlElement};

const ROTARY_CHANGED: &str = "cnc-rotary-changed";
const MACHINE_EVENT: &str = "cnc-machine";

fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into())
        .ok()
        .and_then(|f| f.dyn_into().ok())
        .expect("global function")
}
/// Wert lesen – auch an einfachen Werten (Text, Zahl), wie JS es tut
fn get(o: &JsValue, k: &str) -> JsValue {
    if o.is_undefined() || o.is_null() {
        return JsValue::UNDEFINED;
    }
    let obj = if o.is_object() || o.is_function() {
        o.clone()
    } else {
        global_fn("Object").call1(&JsValue::NULL, o).unwrap_or(JsValue::UNDEFINED)
    };
    Reflect::get(&obj, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
/// JS `String(v)`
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
fn vars(pairs: &[(&str, JsValue)]) -> Object {
    let o = Object::new();
    for (k, v) in pairs {
        let _ = Reflect::set(&o, &(*k).into(), v);
    }
    o
}

#[derive(Clone)]
struct Ctx {
    host: JsValue,
    doc: Document,
}

impl Ctx {
    fn rotary(&self) -> JsValue {
        get(&self.host, "rotary")
    }
    fn r(&self, k: &str) -> JsValue {
        get(&self.rotary(), k)
    }
    fn rs(&self, k: &str) -> String {
        jstr(&self.r(k))
    }
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        let f = get(&self.host, name);
        let Some(f) = f.dyn_ref::<Function>() else {
            return JsValue::UNDEFINED;
        };
        let a = js_sys::Array::new();
        for v in args {
            a.push(v);
        }
        Reflect::apply(f, &JsValue::NULL, &a).unwrap_or(JsValue::UNDEFINED)
    }
    fn tr(&self, key: &str, v: Option<Object>) -> String {
        let r = match v {
            Some(v) => self.call("t", &[key.into(), v.into()]),
            None => self.call("t", &[key.into()]),
        };
        jstr(&r)
    }
    fn el(&self, id: &str) -> Option<HtmlElement> {
        self.doc.get_element_by_id(id).and_then(|e| e.dyn_into().ok())
    }
    fn show(&self, e: &HtmlElement, yes: bool) {
        let _ = e.style().set_property("display", if yes { "" } else { "none" });
    }
    fn text(&self, id: &str, s: &str) {
        if let Some(e) = self.el(id) {
            e.set_text_content(Some(s));
        }
    }
    /// Feld setzen, außer es hat gerade den Fokus (wie `set` in rotaryPanel.ts)
    fn set(&self, id: &str, v: &str) {
        if let Some(e) = self.el(id) {
            let active = self.doc.active_element();
            if active.as_ref().map(|a| AsRef::<web_sys::Element>::as_ref(&e) == a) != Some(true) {
                let _ = Reflect::set(&e, &"value".into(), &v.into());
            }
        }
    }
    fn set_rotary(&self, k: &str, v: JsValue) {
        self.call("set", &[vars(&[(k, v)]).into()]);
    }
    fn circ_fixed(&self) -> String {
        let c = self.call("circumference", &[]);
        js_sys::Number::from(c.as_f64().unwrap_or(f64::NAN))
            .to_fixed(1)
            .map(|s| String::from(s))
            .unwrap_or_default()
    }

    fn sync(&self) {
        let on = self.r("on").is_truthy();
        if let Some(e) = self.el("rot-on") {
            let _ = Reflect::set(&e, &"checked".into(), &on.into());
        }
        if let Some(b) = self.el("rot-body") {
            self.show(&b, on);
        }
        self.set("rot-axis", &self.rs("axis"));
        self.set("rot-kind", &self.rs("kind"));
        self.set("rot-along", &self.rs("along"));
        if let Some(e) = self.el("rot-reverse") {
            let _ = Reflect::set(&e, &"checked".into(), &self.r("reverse"));
        }
        // Achse entlang Y: die Drehachse steckt am X-Anschluss (statt Y)
        let along_y = self.rs("along") == "y";
        let port = if along_y { "x" } else { "y" };
        if self.el("rot-axis-port").is_some() {
            self.text("rot-axis-port", &self.tr(&format!("rot.axis.{port}"), None));
        }
        if self.el("rot-mpr-label").is_some() {
            self.text("rot-mpr-label", &self.tr(if port == "x" { "rot.mprX" } else { "rot.mpr" }, None));
        }
        if self.el("rot-hint").is_some() {
            self.text("rot-hint", &self.tr(if along_y { "rot.hint.y" } else { "rot.hint" }, None));
        }
        if self.el("rot-millhint").is_some() {
            self.text(
                "rot-millhint",
                &self.tr(if along_y { "rot.millHint.y" } else { "rot.millHint" }, None),
            );
        }
        let shape = self.rs("shape");
        self.set("rot-shape", &shape);
        for (id, k) in [
            ("rot-w", "width"),
            ("rot-h", "height"),
            ("rot-sides", "sides"),
            ("rot-flats", "flats"),
            ("rot-d0", "d0"),
            ("rot-d1", "d1"),
            ("rot-len", "coneLen"),
        ] {
            self.set(id, &self.rs(k));
        }
        for v in ["round", "rect", "poly", "cone"] {
            if let Ok(list) = self.doc.query_selector_all(&format!(".rot-only-{v}")) {
                for i in 0..list.length() {
                    if let Some(e) = list.get(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                        self.show(&e, shape == v);
                    }
                }
            }
        }
        if let Some(sh) = self.el("rot-shapehint") {
            let b = if along_y { "X" } else { "Y" };
            self.show(&sh, shape != "round");
            let text = if shape == "round" {
                String::new()
            } else {
                let prism = self.call("isPrism", &[self.rotary()]).is_truthy();
                self.tr(
                    if prism { "rot.hint.prism" } else { "rot.hint.cone" },
                    Some(vars(&[("b", b.into()), ("a", (if along_y { "Y" } else { "X" }).into())])),
                )
            };
            sh.set_text_content(Some(&text));
        }
        self.set("rot-dia", &self.rs("diameter"));
        self.set("rot-roller", &self.rs("rollerDia"));
        self.set("rot-mpr", &self.rs("mmPerRot"));
        if let Some(rr) = self.el("rot-roller-row") {
            self.show(&rr, self.rs("kind") == "roller" && shape == "round");
        }
        if let Some(mr) = self.el("rot-mpr-row") {
            self.show(&mr, self.rs("axis") == "y");
        }
        if let Some(info) = self.el("rot-info") {
            let c = self.circ_fixed();
            let s = if shape == "round" {
                self.tr("rot.info", Some(vars(&[("c", c.into()), ("d", self.r("diameter"))])))
            } else {
                let name = self.tr(&format!("rot.shape.{shape}"), None);
                self.tr("rot.info2", Some(vars(&[("name", name.into()), ("c", c.into())])))
            };
            info.set_text_content(Some(&s));
        }
        // passt das zur verbundenen Steuerung? (ohne Verbindung: Hinweis, wofür die A-Achse geht)
        if let Some(ck) = self.el("rot-check") {
            let c = self.call("check", &[]);
            let (block, warn) = (get(&c, "block"), get(&c, "warn"));
            let text = if block.is_truthy() {
                jstr(&block)
            } else if warn.is_truthy() {
                jstr(&warn)
            } else if self.rs("axis") == "a" {
                self.tr("rot.aNote", None)
            } else {
                String::new()
            };
            let shown = if text.is_empty() {
                String::new()
            } else {
                format!("{}{}", if block.is_truthy() { "⛔ " } else { "⚠ " }, text)
            };
            ck.set_text_content(Some(&shown));
            ck.set_class_name(&format!(
                "rot-check{}",
                if block.is_truthy() {
                    " block"
                } else if warn.is_truthy() {
                    " warn"
                } else {
                    ""
                }
            ));
            self.show(&ck, !text.is_empty());
        }
    }
}

/// Drehachsen-Abschnitt verdrahten. host = { rotary, set(p), t(k, v?), circumference(), check(), isPrism(s), preview(), redraw() }
#[wasm_bindgen]
pub fn rotary_panel_init(host: JsValue) {
    let win = web_sys::window().unwrap();
    let ctx = Ctx {
        host,
        doc: win.document().unwrap(),
    };
    let value = |e: &web_sys::Event| -> JsValue { e.target().map(|t| get(&t, "value")).unwrap_or(JsValue::UNDEFINED) };
    let checked = |e: &web_sys::Event| -> JsValue { e.target().map(|t| get(&t, "checked")).unwrap_or(JsValue::UNDEFINED) };
    if let Some(el) = ctx.el("rot-on") {
        let c = ctx.clone();
        on(&el, "change", move |e: web_sys::Event| c.set_rotary("on", checked(&e)));
    }
    if let Some(el) = ctx.el("rot-axis") {
        let c = ctx.clone();
        on(&el, "change", move |e: web_sys::Event| {
            c.set_rotary("axis", (if jstr(&value(&e)) == "a" { "a" } else { "y" }).into())
        });
    }
    if let Some(el) = ctx.el("rot-along") {
        let c = ctx.clone();
        on(&el, "change", move |e: web_sys::Event| {
            c.set_rotary("along", (if jstr(&value(&e)) == "y" { "y" } else { "x" }).into())
        });
    }
    if let Some(el) = ctx.el("rot-reverse") {
        let c = ctx.clone();
        on(&el, "change", move |e: web_sys::Event| c.set_rotary("reverse", checked(&e)));
    }
    if let Some(el) = ctx.el("rot-kind") {
        let c = ctx.clone();
        on(&el, "change", move |e: web_sys::Event| {
            c.set_rotary("kind", (if jstr(&value(&e)) == "chuck" { "chuck" } else { "roller" }).into())
        });
    }
    if let Some(el) = ctx.el("rot-shape") {
        let c = ctx.clone();
        on(&el, "change", move |e: web_sys::Event| c.set_rotary("shape", value(&e)));
    }
    for (id, key) in [
        ("rot-dia", "diameter"),
        ("rot-roller", "rollerDia"),
        ("rot-mpr", "mmPerRot"),
        ("rot-w", "width"),
        ("rot-h", "height"),
        ("rot-sides", "sides"),
        ("rot-flats", "flats"),
        ("rot-d0", "d0"),
        ("rot-d1", "d1"),
        ("rot-len", "coneLen"),
    ] {
        if let Some(el) = ctx.el(id) {
            let c = ctx.clone();
            on(&el, "change", move |_: web_sys::Event| {
                // parseFloat(value || "")
                let raw = c.el(id).map(|e| jstr(&get(&e, "value"))).unwrap_or_default();
                let v = js_sys::parse_float(&raw);
                if v > 0.0 {
                    c.set_rotary(key, v.into());
                } else {
                    c.sync();
                }
            });
        }
    }
    if let Some(el) = ctx.el("rot-preview") {
        let c = ctx.clone();
        on(&el, "click", move |_: web_sys::Event| {
            c.call("preview", &[]);
        });
    }
    let c = ctx.clone();
    on(&win, ROTARY_CHANGED, move |_: web_sys::Event| {
        c.sync();
        c.call("redraw", &[]);
    });
    let c = ctx.clone();
    on(&win, "cnc-language-changed", move |_: web_sys::Event| c.sync());
    // Verbinden / Trennen / Einstellungen gelesen: Hinweis neu prüfen
    let c = ctx.clone();
    on(&win, MACHINE_EVENT, move |e: web_sys::Event| {
        let ty = jstr(&get(&get(&e, "detail"), "type"));
        if ["connected", "disconnected", "welcome", "setting", "switched"].contains(&ty.as_str()) {
            c.sync();
        }
    });
    ctx.sync();
}
