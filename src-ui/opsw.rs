//! BEARBEITUNGEN DER AUSWAHL ALS RUST-TEIL (Schalter „Rust“) – wie `initOpsPanel` und `openAssignTools` in `src/ui/opsPanel.ts`:
//! Zeilen der weiteren Bearbeitungen lesen (Art, Werkzeug, Tiefe, Fasenbreite, Gewinde, Senkung, Fräsrichtung – mit denselben
//! Grenzen und Ersatzwerten wie bisher), auf die Formen übertragen, ✕ entfernen, ＋ hinzufügen, „Gilt für“ und das Fenster
//! „Werkzeuge zuweisen“. Die Liste zeichnet weiter `refreshOps` (src-ui/jobw.rs im Rust-Modus); „Gilt für“ bleibt dort gemerkt.
use js_sys::{Array, Function, Math, Object, Reflect};
use serde_json::{json, Value};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

const KEEP: &str = "__keep__";
/// Arten, bei denen die Fräsrichtung etwas bedeutet (Gewinde läuft immer im Gleichlauf)
const DIR_KINDS: [&str; 4] = ["outside", "inside", "pocket", "chamfer"];

fn win() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn doc() -> web_sys::Document {
    win().document().unwrap()
}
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
fn set(o: &JsValue, k: &str, v: &JsValue) {
    let _ = Reflect::set(o, &k.into(), v);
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
/// `Number(v)` wie in JS
fn jnum(v: &JsValue) -> f64 {
    global_fn("Number")
        .call1(&JsValue::NULL, v)
        .ok()
        .and_then(|n| n.as_f64())
        .unwrap_or(f64::NAN)
}
/// `a ?? b`
fn or(a: JsValue, b: JsValue) -> JsValue {
    if a.is_null() || a.is_undefined() {
        b
    } else {
        a
    }
}
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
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
    fn tv(&self, key: &str, k: &str, v: JsValue) -> String {
        let o = Object::new();
        set(&o, k, &v);
        jstr(&self.call("t", &[key.into(), o.into()]))
    }
    fn targets(&self) -> Array {
        self.call("targets", &[]).dyn_into().unwrap_or_default()
    }
    fn screws(&self) -> Array {
        get(&self.0, "screws").dyn_into().unwrap_or_default()
    }
    fn refresh(&self) {
        self.call("refresh", &[true.into()]);
    }
    fn redraw(&self) {
        self.call("redraw", &[]);
    }
    fn list(&self) -> Option<Element> {
        doc().get_element_by_id("ops-list")
    }

    /// Bearbeitungen auf die Ziel-Formen übertragen (jede Form bekommt eine eigene Kopie)
    fn apply(&self, ops: &Array) {
        for s in self.targets().iter() {
            if ops.length() > 0 {
                let copy: Array = ops
                    .iter()
                    .map(|o| JsValue::from(Object::assign(&Object::new(), o.unchecked_ref())))
                    .collect();
                set(&s, "ops", &copy);
            } else {
                let _ = Reflect::delete_property(s.unchecked_ref::<Object>(), &"ops".into());
            }
        }
        self.refresh();
        self.redraw();
    }

    /// Zeilen der Liste lesen. Felder, die bei dieser Art nicht zu sehen sind, behalten ihren bisherigen Wert
    fn read_rows(&self) -> Array {
        let out = Array::new();
        let Some(list) = self.list() else { return out };
        let Ok(rows) = list.query_selector_all(".ops-row[data-i]") else {
            return out;
        };
        let t0 = self.targets().get(0);
        let prev_all: Array = self.call("extraOps", &[t0]).dyn_into().unwrap_or_default();
        for n in 0..rows.length() {
            let Some(r) = rows.get(n).and_then(|x| x.dyn_into::<Element>().ok()) else {
                continue;
            };
            let q = |c: &str| r.query_selector(&format!(".{c}")).ok().flatten();
            let qv = |c: &str| q(c).map(|e| jstr(&get(&e, "value"))).unwrap_or_default();
            let pf = |c: &str| js_sys::parse_float(&qv(c));
            let prev = at(&prev_all, row_index(&Some(r.clone())));
            let p = |k: &str| get(&prev, k);
            let kind = {
                let v = qv("ops-kind");
                if v.is_empty() {
                    "chamfer".to_string()
                } else {
                    v
                }
            };
            let tool = qv("ops-tool");
            let (depth, cw, td, tp, tn, cd) = (
                pf("ops-depth"),
                pf("ops-cw"),
                pf("ops-td"),
                pf("ops-tp"),
                pf("ops-tn"),
                pf("ops-cd"),
            );
            let (left, spring) = (q("ops-left"), q("ops-spring"));
            let o = Object::new();
            set(&o, "kind", &kind.as_str().into());
            set(
                &o,
                "toolId",
                &if tool.is_empty() {
                    JsValue::UNDEFINED
                } else {
                    tool.as_str().into()
                },
            );
            set(
                &o,
                "depth",
                &if depth.is_finite() {
                    Math::min(0.0, depth).into()
                } else {
                    or(p("depth"), (-1).into())
                },
            );
            set(
                &o,
                "chamferW",
                &if cw.is_finite() && cw > 0.0 {
                    cw.into()
                } else {
                    or(p("chamferW"), 1.into())
                },
            );
            let dir = if DIR_KINDS.contains(&kind.as_str()) {
                let v = qv("ops-dir");
                if v == "climb" || v == "conventional" {
                    v.into()
                } else {
                    JsValue::UNDEFINED
                }
            } else {
                p("millDir")
            };
            set(&o, "millDir", &dir);
            if kind == "thread" {
                set(
                    &o,
                    "threadD",
                    &if td.is_finite() && td >= 0.0 {
                        td.into()
                    } else {
                        or(p("threadD"), 0.into())
                    },
                );
                set(
                    &o,
                    "threadLeft",
                    &match &left {
                        Some(e) => get(e, "checked"),
                        None => or(p("threadLeft"), false.into()),
                    },
                );
                set(
                    &o,
                    "threadPitch",
                    &if tp.is_finite() && tp >= 0.0 {
                        tp.into()
                    } else {
                        or(p("threadPitch"), 0.into())
                    },
                );
                set(
                    &o,
                    "threadPasses",
                    &if tn.is_finite() && tn >= 1.0 {
                        Math::min(10.0, Math::round(tn)).into()
                    } else {
                        or(p("threadPasses"), 1.into())
                    },
                );
                set(
                    &o,
                    "threadSpring",
                    &match &spring {
                        Some(e) => get(e, "checked"),
                        None => or(p("threadSpring"), false.into()),
                    },
                );
            }
            if kind == "cbore" {
                let def = get(&self.screws().get(2), "d");
                set(
                    &o,
                    "cboreD",
                    &if cd.is_finite() && cd > 0.0 {
                        cd.into()
                    } else {
                        or(p("cboreD"), def)
                    },
                );
            }
            out.push(&o);
        }
        out
    }
}

/// `Number(row?.dataset.i)` – NaN ohne Zeile
fn row_index(row: &Option<Element>) -> f64 {
    jnum(
        &row.as_ref()
            .and_then(|r| r.get_attribute("data-i"))
            .map(JsValue::from)
            .unwrap_or(JsValue::UNDEFINED),
    )
}
/// `ops[i]` mit einer JS-Zahl als Index (NaN, negativ, Komma → nichts)
fn at(ops: &Array, i: f64) -> JsValue {
    if i.is_finite() && i >= 0.0 && i.fract() == 0.0 && i < ops.length() as f64 {
        ops.get(i as u32)
    } else {
        JsValue::UNDEFINED
    }
}

/// Bearbeitungen verdrahten. host = { t, log, redraw, refresh(force), targets(), extraOps(s), screws, setFor(k), state(),
/// opKinds, kindLabel(k), tools(), toolLabel(tl), getTool(id) }
#[wasm_bindgen]
pub fn ops_panel_init(host: JsValue) {
    let h = Rc::new(Host(host));
    let Some(list) = h.list() else { return };
    {
        let h = h.clone();
        on(&list, "change", move |e: web_sys::Event| {
            let Some(el) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            let row = el.closest(".ops-row").ok().flatten();
            let value = jstr(&get(&el, "value"));
            if el.class_list().contains("ops-screw") {
                // Schraube gewählt: Ø und Tiefe eintragen
                let x = h.screws().iter().find(|c| jstr(&get(c, "id")) == value);
                let ops = h.read_rows();
                let o = at(&ops, row_index(&row));
                if let Some(x) = x {
                    if o.is_truthy() {
                        set(&o, "cboreD", &get(&x, "d"));
                        set(&o, "depth", &(-jnum(&get(&x, "depth"))).into());
                        h.apply(&ops);
                    }
                }
                return;
            }
            if el.class_list().contains("ops-kind") && value == "cbore" {
                let ops = h.read_rows();
                let o = at(&ops, row_index(&row));
                if o.is_truthy() {
                    let s = h.screws().get(2);
                    set(&o, "cboreD", &get(&s, "d"));
                    set(&o, "depth", &(-jnum(&get(&s, "depth"))).into());
                }
                h.apply(&ops);
                return;
            }
            h.apply(&h.read_rows());
        });
    }
    {
        let h = h.clone();
        on(&list, "click", move |e: web_sys::MouseEvent| {
            let Some(t) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            let Some(b) = t.closest("[data-del]").ok().flatten() else { return };
            let ops = h.read_rows();
            // ops.splice(Number(data-del), 1) – über JS, damit die Regeln für den Index gleich bleiben
            let i = jnum(&b.get_attribute("data-del").map(JsValue::from).unwrap_or(JsValue::UNDEFINED));
            if let Ok(f) = get(&ops, "splice").dyn_into::<Function>() {
                let _ = f.call2(&ops, &i.into(), &1.into());
            }
            h.apply(&ops);
        });
    }
    if let Some(b) = doc().get_element_by_id("ops-add") {
        let h = h.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| {
            let s0 = h.targets().get(0);
            if !s0.is_truthy() {
                return;
            }
            let ops = h.read_rows();
            // Vorschlag: Fase an der Kante, Tiefe wie die Form
            let d = get(&s0, "millingDepth");
            let o = Object::new();
            set(&o, "kind", &"chamfer".into());
            set(&o, "depth", &if d.as_f64().is_some() { d } else { (-2).into() });
            set(&o, "chamferW", &1.into());
            ops.push(&o);
            h.apply(&ops);
        });
    }
    if let Some(f) = doc().get_element_by_id("ops-for") {
        let (h, f2) = (h.clone(), f.clone());
        on(&f, "change", move |_: web_sys::Event| {
            h.call("setFor", &[get(&f2, "value")]);
            if let Some(e) = f2.dyn_ref::<HtmlElement>() {
                let _ = e.blur();
            }
            h.refresh();
        });
    }
    if let Some(b) = doc().get_element_by_id("cam-assign-tools") {
        let h = h.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| open_assign(&h));
    }
    for ev in ["cnc-tools-changed", "cnc-language-changed"] {
        let h = h.clone();
        on(&win(), ev, move |_: web_sys::Event| h.refresh());
    }
}

fn usable(s: &JsValue) -> bool {
    jstr(&get(s, "type")) != "image" && !get(s, "keepOut").is_truthy()
}
fn mode_of(s: &JsValue) -> String {
    let m = get(s, "millingMode");
    if m.is_truthy() {
        jstr(&m)
    } else {
        "outside".into()
    }
}

/// Fenster „Werkzeuge zuweisen“: je Bearbeitungsart ein Werkzeug für die Auswahl bzw. die ganze Zeichnung
fn open_assign(h: &Rc<Host>) {
    let st = h.call("state", &[]);
    if !st.is_truthy() {
        return;
    }
    let shapes: Array = get(&st, "shapes").dyn_into().unwrap_or_default();
    let ids: Array = get(&st, "selectedShapeIds").dyn_into().unwrap_or_default();
    let sel: Vec<JsValue> = shapes.iter().filter(|s| ids.includes(&get(s, "id"), 0) && usable(s)).collect();
    let scope: Vec<JsValue> = if sel.is_empty() { shapes.iter().collect() } else { sel.clone() }
        .into_iter()
        .filter(usable)
        .collect();
    // wie oft kommt jede Art vor (erste Bearbeitung + weitere)
    let mut count: Vec<(String, u32)> = Vec::new();
    let mut add = |k: String| match count.iter_mut().find(|(x, _)| *x == k) {
        Some(c) => c.1 += 1,
        None => count.push((k, 1)),
    };
    for s in &scope {
        add(mode_of(s));
        let extra: Array = h.call("extraOps", &[s.clone()]).dyn_into().unwrap_or_default();
        for o in extra.iter() {
            add(jstr(&get(&o, "kind")));
        }
    }
    let kinds: Vec<String> = Array::from(&get(&h.0, "opKinds"))
        .iter()
        .map(|k| jstr(&k))
        .filter(|k| count.iter().any(|(x, _)| x == k))
        .collect();
    if let Some(old) = doc().get_element_by_id("assign-overlay") {
        old.remove();
    }
    let Ok(ov) = doc().create_element("div") else { return };
    let ov: HtmlElement = ov.unchecked_into();
    ov.set_id("assign-overlay");
    ov.set_class_name("dlg-overlay");
    let tools: Array = h.call("tools", &[]).dyn_into().unwrap_or_default();
    let data = json!({
        "title": h.t("ops.assignTitle"),
        "desc": h.tv(if sel.is_empty() { "ops.assignDescAll" } else { "ops.assignDescSel" }, "n", (scope.len() as f64).into()),
        "rows": kinds.iter().map(|k| json!({
            "kind": k,
            "label": jstr(&h.call("kindLabel", &[k.as_str().into()])),
            "count": count.iter().find(|(x, _)| x == k).map(|c| c.1).unwrap_or(0).to_string(),
        })).collect::<Vec<Value>>(),
        "keepV": KEEP, "keep": h.t("ops.keep"), "toolDefault": h.t("ops.toolDefault"),
        "tools": tools.iter().map(|tl| json!([jstr(&get(&tl, "id")), jstr(&h.call("toolLabel", &[tl.clone()]))])).collect::<Vec<Value>>(),
        "none": h.t("ops.assignNone"), "cancel": h.t("dlg.cancel"), "ok": h.t("ops.assignApply"),
    });
    let _ = crate::jobdlg::mount_assign(ov.clone(), &data.to_string());
    if let Some(body) = doc().body() {
        let _ = body.append_child(&ov);
    }
    {
        let ov2 = ov.clone();
        on(&ov, "keydown", move |e: web_sys::KeyboardEvent| {
            e.stop_propagation();
            if e.key() == "Escape" {
                ov2.remove();
            }
        });
    }
    {
        let ov2 = ov.clone();
        on(&ov, "mousedown", move |e: web_sys::MouseEvent| {
            if e.target().map(|t| JsValue::from(t) == JsValue::from(&ov2)) == Some(true) {
                ov2.remove();
            }
        });
    }
    if let Ok(Some(b)) = ov.query_selector("#as-cancel") {
        let ov2 = ov.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| ov2.remove());
    }
    if let Ok(Some(b)) = ov.query_selector("#as-ok") {
        let (h, ov2) = (h.clone(), ov.clone());
        on(&b, "click", move |_: web_sys::MouseEvent| {
            let mut pick: Vec<(String, String)> = Vec::new();
            if let Ok(sels) = ov2.query_selector_all("select[data-kind]") {
                for i in 0..sels.length() {
                    let Some(s) = sels.get(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                        continue;
                    };
                    let v = jstr(&get(&s, "value"));
                    if v != KEEP {
                        let k = s.get_attribute("data-kind").unwrap_or_default();
                        match pick.iter_mut().find(|(x, _)| *x == k) {
                            Some(p) => p.1 = v,
                            None => pick.push((k, v)),
                        }
                    }
                }
            }
            let find = |k: &str| pick.iter().find(|(x, _)| x == k).map(|p| p.1.clone());
            let mut n = 0u32;
            let mut set_tool = |o: &JsValue, id: &str| {
                if !id.is_empty() && h.call("getTool", &[id.into()]).is_truthy() {
                    set(o, "toolId", &id.into());
                } else {
                    let _ = Reflect::delete_property(o.unchecked_ref::<Object>(), &"toolId".into());
                }
                n += 1;
            };
            for s in &scope {
                if let Some(id) = find(&mode_of(s)) {
                    set_tool(s, &id);
                }
                let ops = get(s, "ops");
                if Array::is_array(&ops) {
                    for o in Array::from(&ops).iter() {
                        if o.is_truthy() {
                            if let Some(id) = find(&jstr(&get(&o, "kind"))) {
                                set_tool(&o, &id);
                            }
                        }
                    }
                }
            }
            ov2.remove();
            h.call("log", &[h.tv("ops.assignDone", "n", (n as f64).into()).into()]);
            h.refresh();
            h.redraw();
        });
    }
}
