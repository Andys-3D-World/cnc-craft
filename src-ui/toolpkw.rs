//! WERKZEUG-AUSWAHL IM CAM-BEREICH – BEDIENUNG ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/toolPicker.ts`:
//! Auswahlfeld (Werkzeug der gewählten Formen bzw. Standard-Werkzeug), Restmaterial-Werkzeug, Info, Geltungsbereich,
//! ✎/＋ und die Liste der Werkzeuge im Auftrag (Klick = Formen mit diesem Werkzeug wählen).
//! Werkzeuge, Namen und Reihenfolge liefert weiter die Werkzeug-Bibliothek über `host`. Gezeichnet wird mit `jobw.rs`.
//! Werkzeugnamen sind fremder Text: nur als Text bzw. über die Leptos-Listen. Hier wird nichts an die Maschine geschickt.
use js_sys::{Array, Function, Object, Reflect, Set};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

const DEFAULT: &str = "__default__";
const MIXED: &str = "__mixed__";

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
/// `v || ""` als Text
fn or_empty(v: &JsValue) -> String {
    if v.is_truthy() {
        jstr(v)
    } else {
        String::new()
    }
}
fn arr(v: JsValue) -> Array {
    v.dyn_into().unwrap_or_default()
}
fn obj(pairs: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in pairs {
        set(&o, k, v);
    }
    o.into()
}
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}
fn mcall(o: &JsValue, name: &str, args: &[JsValue]) -> JsValue {
    let Ok(f) = get(o, name).dyn_into::<Function>() else {
        return JsValue::UNDEFINED;
    };
    let a = Array::new();
    for x in args {
        a.push(x);
    }
    Reflect::apply(&f, o, &a).unwrap_or(JsValue::UNDEFINED)
}
fn json(v: &JsValue) -> String {
    js_sys::JSON::stringify(v).map(String::from).unwrap_or_default()
}
fn by_id(id: &str) -> Option<Element> {
    web_sys::window()?.document()?.get_element_by_id(id)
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
    fn tool(&self, id: &JsValue) -> JsValue {
        self.call("getTool", &[id.clone()])
    }
    fn label(&self, tool: &JsValue) -> JsValue {
        self.call("toolLabel", &[tool.clone()])
    }
    fn active(&self) -> JsValue {
        self.call("activeTool", &[])
    }
}

struct Tp {
    h: Host,
    last_sig: RefCell<JsValue>,
}

impl Tp {
    fn state(&self) -> JsValue {
        get(&js_sys::global(), "cncState")
    }
    fn selected(&self) -> Vec<JsValue> {
        let st = self.state();
        if !st.is_truthy() {
            return Vec::new();
        }
        let ids = Set::new(&get(&st, "selectedShapeIds"));
        arr(get(&st, "shapes")).iter().filter(|s| ids.has(&get(s, "id"))).collect()
    }
    fn redraw(&self) {
        self.h.call("redraw", &[]);
    }

    /// Werkzeug, das gerade im Feld steht (für ✎)
    fn current_shown(&self) -> JsValue {
        let shapes = self.selected();
        if shapes.is_empty() {
            return self.h.active();
        }
        let ids = Set::new(&JsValue::UNDEFINED);
        for s in &shapes {
            ids.add(&get(&self.h.call("toolForShape", &[s.clone()]), "id"));
        }
        if ids.size() != 1 {
            return JsValue::NULL;
        }
        let first = ids.values().next().ok().map(|r| get(&r, "value")).unwrap_or(JsValue::UNDEFINED);
        self.h.tool(&first)
    }

    fn opt(v: &str, l: &JsValue) -> JsValue {
        obj(&[("v", v.into()), ("l", l.clone())])
    }
    fn mixed(&self) -> JsValue {
        obj(&[("v", MIXED.into()), ("l", self.h.t("tool.mixed").into()), ("dis", true.into())])
    }
    fn draw_options(sel: &Element, list: &Array) {
        let _ = crate::jobw::mount_options(sel.clone().unchecked_into(), &json(list));
    }

    /// Auswahlfeld, Info und Auftragsliste; macht nur etwas, wenn sich Auswahl/Werkzeuge geändert haben
    fn refresh(&self, force: bool) {
        let h = &self.h;
        let st = self.state();
        let Some(sel) = by_id("cam-tool-select") else {
            return;
        };
        if !st.is_truthy() {
            return;
        }
        let all = arr(get(&st, "shapes"));
        let def = h.active();
        // Änderungs-Check in einem Rutsch (JSON.stringify mit Schlüssel-Liste) – Form für Form über die Grenze zu
        // JavaScript wäre bei Tausenden Formen zehnmal langsamer. Merkt jede Änderung, die die bisherige Fassung merkt
        let keys = Array::of3(&"toolId".into(), &"millingMode".into(), &"restToolId".into());
        let what = Array::of4(&get(&st, "selectedShapeIds"), &all.length().into(), &all, &get(&def, "id"));
        let sig: JsValue = js_sys::JSON::stringify_with_replacer(&what, &keys)
            .map(JsValue::from)
            .unwrap_or(JsValue::NULL);
        if !force && sig == *self.last_sig.borrow() {
            return;
        }
        *self.last_sig.borrow_mut() = sig;
        let shapes = self.selected();

        let tools = arr(h.call("getTools", &[]));
        // ---- Auswahlfeld ----
        let value: String;
        let shown: JsValue;
        let opts = Array::new();
        if !shapes.is_empty() {
            let own = Set::new(&JsValue::UNDEFINED);
            for s in &shapes {
                let id = get(s, "toolId");
                own.add(&if h.tool(&id).is_truthy() { id } else { "".into() });
            }
            if own.size() > 1 {
                value = MIXED.into();
                shown = JsValue::NULL;
            } else {
                let only = own.values().next().ok().map(|r| get(&r, "value")).unwrap_or(JsValue::UNDEFINED);
                value = if only.is_truthy() { jstr(&only) } else { DEFAULT.into() };
                shown = if only.is_truthy() { h.tool(&only) } else { def.clone() };
            }
            if value == MIXED {
                opts.push(&self.mixed());
            }
            let name = if def.is_truthy() { h.label(&def) } else { "–".into() };
            opts.push(&Self::opt(DEFAULT, &h.tv("tool.useDefault", &[("name", name)]).into()));
        } else {
            value = or_empty(&get(&def, "id"));
            shown = def.clone();
        }
        for tl in tools.iter() {
            opts.push(&Self::opt(&jstr(&get(&tl, "id")), &h.label(&tl)));
        }
        Self::draw_options(&sel, &opts);
        set(&sel, "value", &value.into());

        // ---- Restmaterial ----
        if let Some(rest) = by_id("cam-rest-select") {
            if !shapes.is_empty() {
                let ids = Set::new(&JsValue::UNDEFINED);
                for s in &shapes {
                    let id = get(s, "restToolId");
                    ids.add(&if h.tool(&id).is_truthy() { id } else { "".into() });
                }
                let rv = if ids.size() > 1 {
                    JsValue::from(MIXED)
                } else {
                    ids.values().next().ok().map(|r| get(&r, "value")).unwrap_or(JsValue::UNDEFINED)
                };
                let list = Array::new();
                if rv.as_string().as_deref() == Some(MIXED) {
                    list.push(&self.mixed());
                }
                list.push(&Self::opt("", &h.t("tool.restNone").into()));
                for tl in tools.iter() {
                    list.push(&Self::opt(&jstr(&get(&tl, "id")), &h.label(&tl)));
                }
                Self::draw_options(&rest, &list);
                set(&rest, "value", &rv);
            }
        }

        // ---- Info + Geltungsbereich ----
        if let Some(info) = by_id("cam-tool-info") {
            let text = if shown.is_truthy() {
                jstr(&h.call("toolInfo", &[shown.clone()]))
            } else {
                h.t("tool.mixedInfo")
            };
            info.set_text_content(Some(&text));
        }
        if let Some(scope) = by_id("cam-tool-scope") {
            let text = if !shapes.is_empty() {
                h.tv("tool.scopeSelection", &[("n", (shapes.len() as f64).into())])
            } else {
                h.t("tool.scopeDefault")
            };
            scope.set_text_content(Some(&text));
        }
        if let Some(sw) = by_id("cam-tool-swatch") {
            let bg = if shown.is_truthy() {
                jstr(&h.call("toolColor", &[shown.clone()]))
            } else {
                "conic-gradient(#ff9f43 0 33%, #c084fc 0 66%, #a3e635 0)".into()
            };
            let _ = sw.unchecked_ref::<HtmlElement>().style().set_property("background", &bg);
        }
        if let Some(edit) = by_id("cam-tool-edit") {
            set(&edit, "disabled", &(!shown.is_truthy()).into());
        }
        self.render_summary();
    }

    /// Werkzeuge im Auftrag (Reiter „Fräsen“)
    fn render_summary(&self) {
        let h = &self.h;
        let st = self.state();
        let Some(bx) = by_id("cam-tool-summary") else {
            return;
        };
        if !st.is_truthy() {
            return;
        }
        let groups = arr(h.call("orderToolGroups", &[get(&st, "shapes")]));
        let rows: Array = groups
            .iter()
            .map(|g| {
                let tool = get(&g, "tool");
                let has = tool.is_truthy();
                JsValue::from(obj(&[
                    ("id", if has { get(&tool, "id") } else { "".into() }),
                    ("tip", if has { h.t("tool.selectByTool").into() } else { JsValue::NULL }),
                    (
                        "color",
                        if has {
                            h.call("toolColor", &[tool.clone()])
                        } else {
                            "var(--accent-color)".into()
                        },
                    ),
                    ("name", if has { h.label(&tool) } else { "–".into() }),
                    ("count", h.tv("tool.shapeCount", &[("n", get(&get(&g, "shapes"), "length"))]).into()),
                ]))
            })
            .collect();
        let hint = if groups.length() > 1 {
            h.tv("tool.changesHint", &[("n", (groups.length() as f64 - 1.0).into())])
        } else {
            String::new()
        };
        let data = obj(&[("none", h.t("tool.noShapes").into()), ("rows", rows.into()), ("hint", hint.into())]);
        let _ = crate::jobw::mount_tool_summary(bx.unchecked_into(), &json(&data));
    }
}

/// Werkzeug-Auswahl verdrahten; gibt `refresh(force)` zurück (aus der Zeichenschleife gerufen).
/// host: siehe `initToolPicker` in toolPicker.ts
#[wasm_bindgen]
pub fn tool_picker_init(host: JsValue) -> JsValue {
    let me = Rc::new(Tp {
        h: Host(host),
        last_sig: RefCell::new(JsValue::NULL),
    });
    let refresh = Closure::<dyn Fn(JsValue)>::new({
        let m = me.clone();
        move |force: JsValue| m.refresh(force.is_truthy())
    })
    .into_js_value();
    let Some(sel) = by_id("cam-tool-select") else {
        return refresh;
    };
    {
        let (m, s) = (me.clone(), sel.clone());
        on(&sel, "change", move |_: web_sys::Event| {
            let v = jstr(&get(&s, "value"));
            let shapes = m.selected();
            if !shapes.is_empty() {
                if v == MIXED {
                    return;
                }
                for sh in &shapes {
                    if v == DEFAULT {
                        let _ = Reflect::delete_property(sh.unchecked_ref::<Object>(), &"toolId".into());
                    } else {
                        set(sh, "toolId", &v.clone().into());
                    }
                }
                m.redraw();
            } else if v != DEFAULT && v != MIXED {
                m.h.call("setActiveTool", &[v.into()]);
            }
            let _ = s.unchecked_ref::<HtmlElement>().blur();
            m.refresh(true);
        });
    }
    // Restmaterial: zweites, kleineres Werkzeug für Ecken und enge Stellen (Taschen, Löcher)
    if let Some(rest) = by_id("cam-rest-select") {
        let (m, r) = (me.clone(), rest.clone());
        on(&rest, "change", move |_: web_sys::Event| {
            let v = jstr(&get(&r, "value"));
            if v == MIXED {
                return;
            }
            for sh in m.selected() {
                if v.is_empty() {
                    let _ = Reflect::delete_property(sh.unchecked_ref::<Object>(), &"restToolId".into());
                } else {
                    set(&sh, "restToolId", &v.clone().into());
                }
            }
            let _ = r.unchecked_ref::<HtmlElement>().blur();
            m.refresh(true);
            m.redraw();
        });
    }
    let after = {
        let m = me.clone();
        move || {
            m.refresh(true);
            m.redraw();
        }
    };
    if let Some(edit) = by_id("cam-tool-edit") {
        let m = me.clone();
        let after = after.clone();
        on(&edit, "click", move |_: web_sys::MouseEvent| {
            let tool = m.current_shown();
            if tool.is_truthy() {
                let a = after.clone();
                let done = Closure::<dyn Fn()>::new(move || a()).into_js_value();
                m.h.call("openToolDialog", &[tool, done]);
            }
        });
    }
    if let Some(add) = by_id("cam-tool-new") {
        let m = me.clone();
        on(&add, "click", move |_: web_sys::MouseEvent| {
            let m2 = m.clone();
            let done = Closure::<dyn Fn(JsValue)>::new(move |tool: JsValue| {
                if !tool.is_truthy() {
                    return;
                }
                // neues Werkzeug gleich benutzen: für die Auswahl, sonst als Standard
                let shapes = m2.selected();
                let id = get(&tool, "id");
                if !shapes.is_empty() {
                    for s in &shapes {
                        set(s, "toolId", &id);
                    }
                } else {
                    m2.h.call("setActiveTool", &[id]);
                }
                m2.refresh(true);
                m2.redraw();
            })
            .into_js_value();
            m.h.call("openToolDialog", &[JsValue::NULL, done]);
        });
    }
    if let Some(sum) = by_id("cam-tool-summary") {
        let m = me.clone();
        on(&sum, "click", move |e: web_sys::MouseEvent| {
            let Some(row) = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|t| t.closest("[data-tool-id]").ok().flatten())
            else {
                return;
            };
            let id = row.get_attribute("data-tool-id").unwrap_or_default();
            if id.is_empty() {
                return;
            }
            let st = m.state();
            let idv = JsValue::from(id);
            let ids: Array = arr(get(&st, "shapes"))
                .iter()
                .filter(|s| get(&m.h.call("toolForShape", &[s.clone()]), "id") == idv)
                .map(|s| get(&s, "id"))
                .collect();
            set(&st, "selectedShapeIds", &ids);
            // zum Reiter „Objekt“ wechseln, dort sieht man die Auswahl
            if let Some(tab) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.query_selector(r#".rp-tab[data-rp="rp-object"]"#).ok().flatten())
            {
                tab.unchecked_ref::<HtmlElement>().click();
            }
            m.redraw();
        });
    }
    let w = web_sys::window().unwrap();
    let ev = jstr(&get(&me.h.0, "toolsChanged"));
    on(&w, &ev, move |_: web_sys::Event| after());
    let m = me.clone();
    on(&w, "cnc-language-changed", move |_: web_sys::Event| m.refresh(true));
    me.refresh(true);
    refresh
}
