//! MATERIAL-AUSWAHL IN DEN FRÄS-PARAMETERN ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/millProfilePicker.ts`:
//! Liste (Werte vom Werkzeug, eigene Profile, Materialien) und Text darunter aus der Auswahl; ein Klick gibt den gewählten
//! Formen eine Kopie der Werte (shape.cutData), das Werkzeug bleibt. Profil für einen anderen Fräser-Ø: erst nachfragen.
//! Gerechnet werden die Werte weiter in cutdata.rs (über makeCutData/calcCutData); hier wird nichts an die Maschine geschickt.
use js_sys::{Array, Function, Object, Reflect, Set};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const MIXED: &str = "__mixed__";
const OTHER: &str = "__other__";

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
/// `a ?? b`
fn or_nullish(a: JsValue, b: JsValue) -> JsValue {
    if a.is_null() || a.is_undefined() {
        b
    } else {
        a
    }
}
/// `+v` als Zahl wie in JS
fn num(v: &JsValue) -> f64 {
    global_fn("Number")
        .call1(&JsValue::NULL, v)
        .ok()
        .and_then(|n| n.as_f64())
        .unwrap_or(f64::NAN)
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
}

/// Gilt das cutData für dieses Werkzeug? (gleiche Kennung und gleicher Ø) – wie `cutDataFits`
fn cut_data_fits(cd: &JsValue, tool: &JsValue) -> bool {
    tool.is_truthy() && get(cd, "toolId") == get(tool, "id") && (num(&get(cd, "d")) - num(&get(tool, "diameter"))).abs() < 1e-3
}
/// wie `profileFitsDiameter`
fn profile_fits_diameter(p: &JsValue, d: &JsValue) -> bool {
    let pd = get(p, "diameter");
    !pd.is_truthy() || (num(&pd) - num(d)).abs() < 1e-3
}

struct Picker {
    h: Host,
    last_sig: RefCell<String>,
    /// bei welcher Auswahl wurden Werte an den Grenzen gekürzt? Der Hinweis bleibt, bis die Auswahl wechselt
    limited_for: RefCell<String>,
}

fn selection_key(shapes: &Array) -> String {
    shapes.iter().map(|s| jstr(&get(&s, "id"))).collect::<Vec<_>>().join(",")
}

impl Picker {
    fn selected(&self) -> Array {
        let st = get(&js_sys::global(), "cncState");
        if !st.is_truthy() {
            return Array::new();
        }
        let ids = Set::new(&get(&st, "selectedShapeIds"));
        arr(get(&st, "shapes")).iter().filter(|s| ids.has(&get(s, "id"))).collect()
    }
    fn clean(&self, x: &JsValue) -> JsValue {
        self.h.call("cleanCutData", &[x.clone()])
    }
    fn active_tool(&self) -> JsValue {
        self.h.call("activeTool", &[])
    }
    fn materials(&self) -> Array {
        arr(self.h.call("materials", &[]))
    }

    /// Text unter der Liste: was gerade gilt
    fn status_text(&self, shapes: &Array) -> String {
        let h = &self.h;
        let mut parts: Vec<String> = Vec::new();
        let data: Vec<(JsValue, JsValue, JsValue)> = shapes
            .iter()
            .map(|s| {
                let cd = self.clean(&get(&s, "cutData"));
                let tool = h.call("toolForShape", &[s.clone()]);
                (s, cd, tool)
            })
            .collect();
        let off = data
            .iter()
            .filter(|(_, cd, tool)| cd.is_truthy() && !cut_data_fits(cd, tool))
            .count();
        let on: Vec<&(JsValue, JsValue, JsValue)> = data
            .iter()
            .filter(|(_, cd, tool)| cd.is_truthy() && cut_data_fits(cd, tool))
            .collect();
        if off > 0 {
            parts.push(h.tv("mprof.off", &[("n", (off as f64).into())]));
        }
        if !on.is_empty() {
            let sigs = Set::new(&JsValue::UNDEFINED);
            for (_, cd, _) in &on {
                let s = ["feedrate", "rpm", "stepZ", "plungeFeed"].map(|k| jstr(&get(cd, k))).join("|");
                sigs.add(&s.into());
            }
            if sigs.size() == 1 {
                let c = &on[0].1;
                parts.push(h.tv(
                    "mprof.values",
                    &[
                        ("f", get(c, "feedrate")),
                        ("s", get(c, "rpm")),
                        ("z", get(c, "stepZ")),
                        ("p", or_nullish(get(c, "plungeFeed"), 0.into())),
                    ],
                ));
            } else {
                parts.push(h.t("mprof.valuesMixed"));
            }
            if (on.len() as f64) < shapes.length() as f64 - off as f64 {
                parts.push(h.tv("mprof.partly", &[("n", (on.len() as f64).into()), ("all", shapes.length().into())]));
            }
            parts.push(h.t("mprof.toolKept"));
        }
        if shapes.length() > 0 && *self.limited_for.borrow() == selection_key(shapes) {
            parts.push(h.t("mprof.limited"));
        }
        // Weitere Bearbeitungen mit anderem Werkzeug behalten ihre eigenen Werte
        let active = self.active_tool();
        let mut other_ops = 0usize;
        for (s, cd, _) in &on {
            for o in arr(h.call("extraOps", &[s.clone()])).iter() {
                let t = h.call("getTool", &[get(&o, "toolId")]);
                let t = if t.is_truthy() { t } else { active.clone() };
                if get(&t, "id") != get(cd, "toolId") {
                    other_ops += 1;
                }
            }
        }
        if other_ops > 0 {
            parts.push(h.tv("mprof.opsOwn", &[("n", (other_ops as f64).into())]));
        }
        parts.join(" ")
    }

    /// Auswahlliste und Text anpassen – aus der Zeichenschleife, macht nur bei Änderungen etwas
    fn refresh(&self, force: bool) {
        let d = web_sys::window().unwrap().document().unwrap();
        let Some(sel) = d.get_element_by_id("mprof-select") else {
            return;
        };
        let sel: web_sys::HtmlSelectElement = sel.unchecked_into();
        let h = &self.h;
        let shapes = self.selected();
        let active = self.active_tool();
        let sig = shapes
            .iter()
            .map(|s| {
                let tool_id = get(&s, "toolId");
                let cd = get(&s, "cutData");
                let cd = if cd.is_truthy() { cd } else { "".into() };
                let ops = get(&s, "ops");
                let ops = if ops.is_truthy() { ops } else { Array::new().into() };
                format!(
                    "{}/{}/{}/{}",
                    jstr(&get(&s, "id")),
                    if tool_id.is_truthy() { jstr(&tool_id) } else { String::new() },
                    jstr(&js_sys::JSON::stringify(&cd).map(JsValue::from).unwrap_or(JsValue::UNDEFINED)),
                    jstr(&get(&ops, "length"))
                )
            })
            .collect::<Vec<_>>()
            .join(",")
            + "|"
            + &{
                let id = get(&active, "id");
                if id.is_truthy() {
                    jstr(&id)
                } else {
                    String::new()
                }
            };
        if !force && sig == *self.last_sig.borrow() {
            return;
        }
        *self.last_sig.borrow_mut() = sig;

        let profiles = arr(h.call("profiles", &[]));
        let mats = self.materials();
        let srcs = Set::new(&JsValue::UNDEFINED);
        for s in shapes.iter() {
            let src = get(&self.clean(&get(&s, "cutData")), "src");
            srcs.add(&if src.is_truthy() { src } else { "".into() });
        }
        let only: JsValue = if srcs.size() == 1 {
            srcs.values().next().ok().map(|r| get(&r, "value")).unwrap_or(JsValue::UNDEFINED)
        } else {
            MIXED.into()
        };
        let only_s = jstr(&only);
        let known = !only.is_truthy()
            || only_s == MIXED
            || (only_s.starts_with("p:")
                && profiles
                    .iter()
                    .any(|p| JsValue::from(format!("p:{}", jstr(&get(&p, "id")))) == only))
            || (only_s.starts_with("m:") && mats.iter().any(|m| JsValue::from(format!("m:{}", jstr(&get(&m, "id")))) == only));
        let first = shapes.iter().find(|s| get(s, "cutData").is_truthy());
        let label = get(
            &self.clean(&first.map(|s| get(&s, "cutData")).unwrap_or(JsValue::UNDEFINED)),
            "label",
        );
        let label = if label.is_truthy() { jstr(&label) } else { "?".into() };
        let mut opts: Vec<serde_json::Value> = Vec::new();
        if only_s == MIXED {
            opts.push(serde_json::json!({ "v": MIXED, "l": h.t("tool.mixed"), "dis": true }));
        }
        if !known {
            opts.push(serde_json::json!({ "v": OTHER, "l": label, "dis": true }));
        }
        opts.push(serde_json::json!({ "v": "", "l": h.t("mprof.useTool") }));
        if profiles.length() > 0 {
            let items: Vec<serde_json::Value> = profiles
                .iter()
                .map(|p| {
                    let dia = get(&p, "diameter");
                    let extra = if dia.is_truthy() {
                        format!(" · {}", jstr(&h.call("fmtDia", &[dia])))
                    } else {
                        String::new()
                    };
                    serde_json::json!({ "v": format!("p:{}", jstr(&get(&p, "id"))), "l": format!("{}{}", jstr(&get(&p, "name")), extra) })
                })
                .collect();
            opts.push(serde_json::json!({ "group": h.t("mprof.own"), "items": items }));
        }
        let items: Vec<serde_json::Value> = mats
            .iter()
            .map(|m| {
                let id = get(&m, "id");
                serde_json::json!({ "v": format!("m:{}", jstr(&id)), "l": jstr(&h.call("materialName", &[id])) })
            })
            .collect();
        opts.push(serde_json::json!({ "group": h.t("mprof.builtin"), "items": items }));
        let _ = crate::jobw::mount_options(sel.clone().unchecked_into(), &serde_json::Value::Array(opts).to_string());
        sel.set_value(if known { &only_s } else { OTHER });

        if let Some(status) = d.get_element_by_id("mprof-status") {
            status.set_text_content(Some(&self.status_text(&shapes)));
        }
    }

    fn apply_choice(self: &Rc<Self>, value: &str) {
        let h = &self.h;
        let shapes = self.selected();
        if shapes.length() == 0 || value == MIXED || value == OTHER {
            return;
        }
        if value.is_empty() {
            for s in shapes.iter() {
                let _ = Reflect::delete_property(s.unchecked_ref::<Object>(), &"cutData".into());
            }
            h.call("redraw", &[]);
            return;
        }
        let is_profile = value.starts_with("p:");
        let rest = value.get(2..).unwrap_or("");
        let profile = if is_profile {
            arr(h.call("profiles", &[]))
                .iter()
                .find(|p| get(p, "id").as_string().as_deref() == Some(rest))
        } else {
            None
        };
        let mat_id = if value.starts_with("m:") { rest } else { "" };
        if is_profile && profile.is_none() {
            return;
        }
        if !is_profile
            && !self
                .materials()
                .iter()
                .any(|m| get(&m, "id").as_string().as_deref() == Some(mat_id))
        {
            return;
        }
        // Profil für einen anderen Fräser? Lieber einmal fragen – die Werte könnten den Fräser zerstören
        if let Some(p) = &profile {
            let other = Set::new(&JsValue::UNDEFINED);
            for s in shapes.iter() {
                let d = get(&h.call("toolForShape", &[s]), "diameter");
                if d.is_truthy() && !profile_fits_diameter(p, &d) {
                    other.add(&d);
                }
            }
            if other.size() > 0 {
                let list = Array::from(&other).join(", ");
                let msg = h.tv(
                    "mprof.diaConfirm",
                    &[
                        ("name", get(p, "name")),
                        ("pd", or_nullish(get(p, "diameter"), 0.into())),
                        ("d", list.into()),
                    ],
                );
                if !h.call("confirm", &[msg.into()]).is_truthy() {
                    self.refresh(true);
                    return;
                }
            }
        }
        for s in shapes.iter() {
            let tool = h.call("toolForShape", &[s.clone()]);
            if !tool.is_truthy() {
                continue;
            }
            let (v, label) = match &profile {
                Some(p) => (p.clone(), get(p, "name")),
                None => (
                    h.call("calcCutData", &[tool.clone(), mat_id.into()]),
                    h.call("materialName", &[mat_id.into()]),
                ),
            };
            let cd = h.call("makeCutData", &[tool, v, label, value.into()]);
            let data = Object::assign(&Object::new(), cd.unchecked_ref());
            let _ = Reflect::delete_property(&data, &"limited".into());
            if get(&cd, "limited").is_truthy() {
                *self.limited_for.borrow_mut() = selection_key(&shapes);
            }
            let _ = Reflect::set(&s, &"cutData".into(), &data);
        }
        h.call("redraw", &[]);
    }
}

/// Material-Auswahl verdrahten; gibt `refresh(force)` zurück (die Zeichenschleife ruft es).
/// host = { t, redraw, profiles(), materials(), materialName(id), calcCutData(tool, id), toolForShape(s), makeCutData(tool, v, label, src),
/// cleanCutData(x), extraOps(s), getTool(id), activeTool(), fmtDia(d), confirm(text), openDb(), ev: { profiles, tools } }
#[wasm_bindgen]
pub fn mill_profile_init(host: JsValue) -> JsValue {
    let me = Rc::new(Picker {
        h: Host(host),
        last_sig: RefCell::new(String::new()),
        limited_for: RefCell::new(String::new()),
    });
    let d = web_sys::window().unwrap().document().unwrap();
    let m2 = me.clone();
    let refresh = Closure::<dyn Fn(JsValue)>::new(move |force: JsValue| m2.refresh(force.is_truthy())).into_js_value();
    let Some(sel) = d.get_element_by_id("mprof-select") else {
        return refresh;
    };
    let sel: web_sys::HtmlSelectElement = sel.unchecked_into();
    let (m3, s2) = (me.clone(), sel.clone());
    on(&sel, "change", move |_: web_sys::Event| {
        m3.limited_for.borrow_mut().clear();
        m3.apply_choice(&s2.value());
        let _ = s2.blur();
        m3.refresh(true);
    });
    if let Some(b) = d.get_element_by_id("mprof-manage") {
        let m4 = me.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| {
            m4.h.call("openDb", &[]);
        });
    }
    let ev = get(&me.h.0, "ev");
    let w = web_sys::window().unwrap();
    for name in [
        jstr(&get(&ev, "profiles")),
        jstr(&get(&ev, "tools")),
        "cnc-language-changed".to_string(),
    ] {
        let m5 = me.clone();
        on(&w, &name, move |_: web_sys::Event| m5.refresh(true));
    }
    me.refresh(true);
    refresh
}
