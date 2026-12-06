//! ZEICHNUNG EXPORTIEREN – ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/exportMenu.ts`:
//! Auswahl (ohne Auswahl: alles) als SVG, DXF, PDF oder PLT speichern. Die Formen werden hier in neutrale Elemente in mm
//! umgewandelt (Ebene: Laser-Ebene, Bearbeitungsart oder „plasma“); Kurven, Schreiben und Speichern laufen über `host`
//! (vexport.rs bzw. der Speicher-Dialog). Den Pfad aus dem Dialog nie verändern – der Dialog gibt genau diesen frei.
use js_sys::{Array, Function, Object, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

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
/// `v || alt`
fn or(v: JsValue, alt: &str) -> JsValue {
    if v.is_truthy() {
        v
    } else {
        alt.into()
    }
}

struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        mtry(&self.0, name, args).unwrap_or(JsValue::UNDEFINED)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), obj(v)]))
    }
}

/// Formen -> Export-Elemente (mm, Y oben)
fn items(h: &Host, all: &Array) -> Array {
    let k = 1.0 / num(&get(&h.0, "K"));
    let laser = h.call("isLaser", &[]).is_truthy();
    let plasma = h.call("isPlasma", &[]).is_truthy();
    let out = Array::new();
    // Sperrzonen sind kein Teil
    for s in all.iter().filter(|s| !get(s, "keepOut").is_truthy()) {
        let (layer, color) = if plasma {
            (JsValue::from("plasma"), JsValue::from("#ff4040"))
        } else if laser {
            let l = h.call("layerForShape", &[s.clone()]);
            (or(get(&l, "name"), "0"), or(get(&l, "color"), "#ff4040"))
        } else {
            let mode = get(&s, "millingMode");
            (or(mode.clone(), "outside"), h.call("modeColor", &[mode]))
        };
        let group = get(&s, "groupId");
        let base = |kind: &str| {
            let o = Object::new();
            set(&o, "layer", &layer);
            set(&o, "color", &color);
            if group.is_truthy() {
                set(&o, "group", &jstr(&group).into());
            }
            set(&o, "kind", &kind.into());
            o
        };
        let ty = jstr(&get(&s, "type"));
        let arc = if ty == "arc" {
            h.call("arcGeometry", &[s.clone()])
        } else {
            JsValue::UNDEFINED
        };
        if ty == "circle" {
            let o = base("circle");
            set(&o, "cx", &(num(&get(&s, "x")) * k).into());
            set(&o, "cy", &(num(&get(&s, "y")) * k).into());
            set(&o, "r", &(num(&get(&s, "w")).abs() * k).into());
            out.push(&o);
        } else if ty == "arc" && arc.is_truthy() {
            let o = base("arc");
            set(&o, "cx", &(num(&get(&arc, "cx")) * k).into());
            set(&o, "cy", &(num(&get(&arc, "cy")) * k).into());
            set(&o, "r", &(num(&get(&arc, "r")) * k).into());
            set(&o, "start", &get(&arc, "start"));
            set(&o, "sweep", &get(&arc, "sweep"));
            out.push(&o);
        } else if ty == "image" {
            let p = get(&s, "points");
            let p = if p.is_truthy() { arr(p) } else { Array::new() };
            if p.length() == 4 && get(&get(&s, "img"), "src").is_string() {
                let o = base("image");
                set(&o, "src", &get(&get(&s, "img"), "src"));
                let corners: Array = p
                    .iter()
                    .map(|q| obj(&[("x", (num(&get(&q, "x")) * k).into()), ("y", (num(&get(&q, "y")) * k).into())]))
                    .collect();
                set(&o, "corners", &corners);
                out.push(&o);
            }
        } else {
            for p in arr(h.call("shapeToPaths", &[s.clone()])).iter() {
                let pts = arr(get(&p, "pts"));
                if pts.length() < 2 {
                    continue;
                }
                let o = base("path");
                set(&o, "closed", &get(&p, "closed"));
                let mm: Array = pts
                    .iter()
                    .map(|q| obj(&[("x", (num(&get(&q, "x")) * k).into()), ("y", (num(&get(&q, "y")) * k).into())]))
                    .collect();
                set(&o, "pts", &mm);
                out.push(&o);
            }
        }
    }
    out
}

/// Export-Elemente der Formen (wie shapesToItems in exportMenu.ts)
#[wasm_bindgen]
pub fn export_shape_items(host: JsValue, shapes: JsValue) -> JsValue {
    items(&Host(host), &arr(shapes)).into()
}

async fn run(h: Host, format: String, all: bool, log: Function) {
    let say = |s: &str| {
        let _ = log.call1(&JsValue::NULL, &s.into());
    };
    let sel = arr(h.call("selectedShapes", &[]));
    let shapes = if !all && sel.length() > 0 {
        sel
    } else {
        arr(get(&h.call("app", &[]), "shapes"))
    };
    let raw = items(&h, &shapes);
    let curved = arr(h.call("curveItems", &[raw.clone().into()]));
    if curved.length() == 0 {
        say(&h.t("exp.empty"));
        return;
    }
    let name = get(&get(&h.0, "names"), &format);
    let res: Result<(), JsValue> = async {
        let filters = Array::of1(&obj(&[
            ("name", name.clone()),
            ("extensions", Array::of1(&format.as_str().into()).into()),
        ]));
        let opts = obj(&[
            ("title", h.tv("exp.saveTitle", &[("fmt", name.clone())]).into()),
            ("defaultPath", format!("cnc-craft.{format}").into()),
            ("filters", filters.into()),
        ]);
        let p = JsFuture::from(js_sys::Promise::resolve(&mtry(&h.0, "save", &[opts])?)).await?;
        if !p.is_truthy() {
            return Ok(());
        }
        // in der App schreibt Rust die Datei (vexport.rs, vector_export), ohne Rust das Fenster
        let w = mtry(&h.0, "write", &[format.as_str().into(), raw.clone().into(), curved.clone().into()])?;
        let r = JsFuture::from(js_sys::Promise::resolve(&w)).await?;
        let path = jstr(&p);
        JsFuture::from(js_sys::Promise::resolve(&mtry(
            &h.0,
            "writeFile",
            &[path.as_str().into(), get(&r, "data")],
        )?))
        .await?;
        say(&h.tv("exp.saved", &[("n", shapes.length().into()), ("p", path.as_str().into())]));
        let skipped = get(&r, "skippedImages");
        if skipped.is_truthy() {
            say(&h.tv("exp.skippedImages", &[("n", skipped), ("fmt", name.clone())]));
        }
        Ok(())
    }
    .await;
    if let Err(e) = res {
        say(&format!("{} {}", h.t("log.error"), jstr(&e)));
    }
}

/// Auswahl bzw. alles im gewählten Format speichern (all = true: immer alles); gibt ein Promise zurück
#[wasm_bindgen]
pub fn export_drawing(host: JsValue, format: String, all: bool, log: JsValue) -> js_sys::Promise {
    let log: Function = log.unchecked_into();
    wasm_bindgen_futures::future_to_promise(async move {
        run(Host(host), format, all, log).await;
        Ok(JsValue::UNDEFINED)
    })
}
