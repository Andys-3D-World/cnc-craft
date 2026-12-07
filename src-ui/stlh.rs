//! STL FÜR DEN 3D-DRUCK (Extras → STL exportieren): ABLAUF IN RUST – vorher src/ui/stlExportDialog.ts.
//!
//! Die Auswahl (ohne Auswahl: alles) wird zu einem Körper. Die Formen sind in Gruppen eingeteilt – Laser: je Ebene,
//! Fräse: je Bearbeitungsart, Plasma: eine Gruppe. Jede Gruppe ist Grundkörper (Höhe), Vertiefung (Tiefe), Erhebung
//! (Höhe) oder bleibt weg. Vorschlag: Laser-Schnitt = Grundkörper, Füllen/Gravieren = Vertiefung; Fräse: außen/innen =
//! Grundkörper, Tasche/V-Carve/Bohren = Vertiefung mit der Frästiefe. Das Fenster ist stl.rs; Körper, 3D-Vorschau und
//! STL-Daten rechnen view3d/solid (über host). Gespeichert wird über den Dialog (Pfad danach nie verändern).
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Object, Promise, Reflect, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

const KEY: &str = "cnc_craft_stl";
const KINDS: [&str; 4] = ["body", "recess", "raise", "skip"];

fn def_value(kind: &JsValue) -> JsValue {
    match kind.as_string().as_deref() {
        Some("body") => 3.into(),
        Some("recess") => 0.6.into(),
        Some("raise") => 1.into(),
        Some("skip") => 0.into(),
        _ => JsValue::UNDEFINED,
    }
}
fn mill_name(m: &str) -> Option<&'static str> {
    match m {
        "on-line" => Some("mode.engrave"),
        "pocket" => Some("mode.pocket"),
        "vcarve" => Some("mode.vcarve"),
        "drill" => Some("mode.drill"),
        _ => None,
    }
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}
fn stored() -> R<JsValue> {
    let s = storage().and_then(|ls| ls.get_item(KEY).ok().flatten()).filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
    JSON::parse(&s)
}

struct Group {
    key: String,
    name: JsValue,
    color: JsValue,
    kind: JsValue,
    value: JsValue,
    shapes: Array,
}

/// Formen in Gruppen einteilen, mit Vorschlag für die Art
fn make_groups(g: &G, shapes: &Array) -> R<Vec<Group>> {
    let mut list: Vec<Group> = Vec::new();
    for s in shapes.iter() {
        if !g.c("isClosedShape", &[s.clone()])?.is_truthy() {
            continue;
        }
        let (key, name, mut color, mut kind, mut value): (String, JsValue, JsValue, JsValue, JsValue);
        color = "#999".into();
        kind = "body".into();
        value = 3.into();
        if g.c("isPlasma", &[])?.is_truthy() {
            key = "P".into();
            name = g.t("stl.all")?;
        } else if g.c("isLaser", &[])?.is_truthy() {
            let l = g.c("layerForShape", &[s.clone()])?;
            let has = l.is_truthy();
            let lv = |k: &str| if l.is_null() || l.is_undefined() { JsValue::UNDEFINED } else { get(&l, k) };
            let id = lv("id");
            key = format!("L:{}", if id.is_truthy() { jstr(&id) } else { "-".into() });
            let n = lv("name");
            name = if n.is_truthy() { n } else { "–".into() };
            let c = lv("color");
            if c.is_truthy() {
                color = c;
            }
            let mode = lv("mode");
            let cut = has && mode != JsValue::from("fill") && jnum(&lv("power")) >= 70.0;
            kind = (if cut {
                "body"
            } else if has && mode != JsValue::from("line") {
                "recess"
            } else {
                "skip"
            })
            .into();
            value = def_value(&kind);
        } else {
            let mm = get(&s, "millingMode");
            let m = jstr(&if mm.is_truthy() { mm } else { "outside".into() });
            // außen + innen gehören zusammen, sonst würde ein Loch zu einem eigenen Körper statt frei zu bleiben
            let cut = m == "outside" || m == "inside";
            key = format!("M:{}", if cut { "cut" } else { &m });
            name = if cut {
                format!("{} / {}", jstr(&g.t("mode.part")?), jstr(&g.t("mode.hole")?)).into()
            } else if let Some(k) = mill_name(&m) {
                g.t(k)?
            } else {
                m.clone().into()
            };
            kind = (if cut {
                "body"
            } else if m == "pocket" || m == "vcarve" || m == "drill" {
                "recess"
            } else {
                "skip"
            })
            .into();
            value = if kind == JsValue::from("recess") {
                let d = Math::abs(jnum(&get(&s, "millingDepth")));
                if d == 0.0 || d.is_nan() { 0.6.into() } else { d.into() }
            } else {
                def_value(&kind)
            };
        }
        match list.iter_mut().find(|x| x.key == key) {
            Some(gr) => {
                gr.shapes.push(&s);
            }
            None => {
                let shapes = Array::new();
                shapes.push(&s);
                list.push(Group { key, name, color, kind, value, shapes });
            }
        }
    }
    // zuletzt benutzte Einstellungen je Gruppe
    let mem = (|| -> R<JsValue> {
        let gr = pget(&stored()?, "groups")?;
        Ok(if gr.is_truthy() { gr } else { Object::new().into() })
    })()
    .unwrap_or_else(|_| Object::new().into());
    for gr in list.iter_mut() {
        let m = pget(&mem, &gr.key)?;
        if !m.is_truthy() {
            continue;
        }
        let k = pget(&m, "kind")?;
        let v = jnum(&pget(&m, "value")?);
        if k.as_string().is_some_and(|s| KINDS.contains(&s.as_str())) && v.is_finite() && v >= 0.0 {
            gr.kind = k;
            gr.value = v.into();
        }
    }
    Ok(list)
}

/// Rechnen, Anzeige-Text, Merken und Speichern – für das Fenster
struct Builder {
    g: G,
    groups: Vec<Group>,
    viewer: JsValue,
    shells: JsValue,
    last_parts: JsValue,
    first: bool,
    log: JsValue,
}

impl Builder {
    fn viewer_ok(&self) -> bool {
        !self.viewer.is_null() && !self.viewer.is_undefined() && get(&self.viewer, "ok").is_truthy()
    }
    fn attach(&mut self, cv: JsValue) -> R<()> {
        let ctor: js_sys::Function = self.g.v("Viewer3D").dyn_into()?;
        self.viewer = Reflect::construct(&ctor, &[cv].iter().collect())?;
        Ok(())
    }
    /// kinds/vals = Auswahl und Text je Gruppe; gibt Info-Text und Dreiecke
    fn build(&mut self, kinds: &JsValue, vals: &JsValue) -> R<JsValue> {
        let g = self.g.clone();
        for (i, gr) in self.groups.iter_mut().enumerate() {
            gr.kind = at(kinds, i as u32)?;
            let v = js_sys::parse_float(&jstr(&at(vals, i as u32)?));
            gr.value = if v.is_finite() && v >= 0.0 { v.into() } else { def_value(&gr.kind) };
        }
        let parts = Array::new();
        for gr in self.groups.iter().filter(|gr| gr.kind != JsValue::from("skip")) {
            parts.push(&obj(&[("kind", gr.kind.clone()), ("value", gr.value.clone()), ("shapes", gr.shapes.clone().into())]));
        }
        self.last_parts = parts.into();
        self.shells = g.c("buildSolid", &[self.last_parts.clone()])?;
        if self.viewer_ok() {
            let meshes = g.c("shellMeshes", &[self.shells.clone()])?;
            mc(&self.viewer, "setMeshes", &[meshes, (!self.first).into()])?;
        }
        self.first = false;
        let b = g.c("shellBounds", &[self.shells.clone()])?;
        let mut n = 0.0;
        for s in items(&self.shells)?.iter() {
            n += len(&pget(&s, "tris")?)? / 9.0;
        }
        let info = if !self.viewer_ok() {
            g.t("v3d.noGl")?
        } else if b.is_truthy() {
            let d = |a: &str, z: &str| -> R<JsValue> { mc(&(jnum(&pget(&b, a)?) - jnum(&pget(&b, z)?)).into(), "toFixed", &[1.into()]) };
            g.tw("stl.info", &[("w", d("x1", "x0")?), ("d", d("y1", "y0")?), ("h", d("z1", "z0")?), ("n", n.into())])?
        } else {
            g.t("stl.empty")?
        };
        Ok(obj(&[("info", info), ("n", n.into())]))
    }
    fn destroy(&self) -> R<()> {
        if !self.viewer.is_null() && !self.viewer.is_undefined() {
            mc(&self.viewer, "destroy", &[])?;
        }
        Ok(())
    }
}

/// Speichern-Dialog, dann STL schreiben; done() nach Erfolg
fn save(b: Rc<RefCell<Builder>>, done: JsValue) -> Promise {
    future_to_promise(async move {
        let (g, log, last_parts, shells) = {
            let s = b.borrow();
            if len(&s.shells)? == 0.0 {
                return Ok(JsValue::UNDEFINED);
            }
            // zuletzt benutzte Einstellungen je Gruppe
            let o = (|| -> R<JsValue> {
                let o = stored()?;
                Ok(if o.is_truthy() { o } else { Object::new().into() })
            })()
            .unwrap_or_else(|_| Object::new().into());
            let old = pget(&o, "groups")?;
            let src: JsValue = if old.is_truthy() { old } else { Object::new().into() };
            let gr = Object::assign(&Object::new(), src.unchecked_ref());
            Reflect::set(&o, &"groups".into(), &gr)?;
            for x in s.groups.iter() {
                Reflect::set(&gr, &x.key.clone().into(), &obj(&[("kind", x.kind.clone()), ("value", x.value.clone())]))?;
            }
            if let (Some(ls), Ok(j)) = (storage(), stringify(&o)) {
                let _ = ls.set_item(KEY, &j);
            }
            (s.g.clone(), s.log.clone(), s.last_parts.clone(), s.shells.clone())
        };
        let r: R<()> = async {
            let filters: Array = [obj(&[("name", "STL".into()), ("extensions", ["stl"].iter().map(|s| JsValue::from(*s)).collect::<Array>().into())])]
                .iter()
                .collect();
            let opts = obj(&[("title", g.t("stl.saveTitle")?), ("defaultPath", "cnc-craft.stl".into()), ("filters", filters.into())]);
            let p = JsFuture::from(Promise::resolve(&g.c("save", &[opts])?)).await?;
            if !p.is_truthy() {
                return Ok(());
            }
            // in the app the triangles come from Rust (solid.rs, solid_check), without Rust from the window
            let job = obj(&[("op", "solid".into()), ("parts", g.c("partsForRust", &[last_parts])?)]);
            let out = JsFuture::from(Promise::resolve(&g.c("solidInRust", &[job, shells])?)).await?;
            let data = g.c("stlBinary", &[out])?;
            let path = jstr(&p);
            JsFuture::from(Promise::resolve(&g.c("writeFile", &[path.clone().into(), data.clone()])?)).await?;
            let n = (len(&data)? - 84.0) / 50.0;
            fcall(&log, &JsValue::NULL, &[g.tw("stl.saved", &[("n", n.into()), ("p", path.into())])?], "log")?;
            fcall(&done, &JsValue::NULL, &[], "done")?;
            Ok(())
        }
        .await;
        if let Err(e) = r {
            let msg = format!("{} {}", jstr(&g.t("log.error")?), jstr(&e));
            fcall(&log, &JsValue::NULL, &[msg.into()], "log")?;
        }
        Ok(JsValue::UNDEFINED)
    })
}

/// Das Objekt, das das Fenster (stl.rs) ruft: build(kinds, vals), save(done), close()
fn window_host(b: Rc<RefCell<Builder>>) -> JsValue {
    let attached = Rc::new(RefCell::new(false));
    let b1 = b.clone();
    let build = Closure::<dyn Fn(String, String) -> R<String>>::new(move |kinds: String, vals: String| {
        let cv = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("stl-cv"));
        let Some(cv) = cv else { return Ok("{}".into()) };
        if !*attached.borrow() {
            *attached.borrow_mut() = true;
            b1.borrow_mut().attach(cv.into())?;
        }
        let r = b1.borrow_mut().build(&JSON::parse(&kinds)?, &JSON::parse(&vals)?)?;
        stringify(&r)
    })
    .into_js_value();
    let b2 = b.clone();
    let save_f = Closure::<dyn Fn(JsValue) -> Promise>::new(move |done: JsValue| save(b2.clone(), done)).into_js_value();
    let close = Closure::<dyn Fn() -> R<()>>::new(move || b.borrow().destroy()).into_js_value();
    obj(&[("build", build), ("save", save_f), ("close", close)])
}

/// host: { t, keysWithPrefix, app, selectedShapes, isClosedShape, layerForShape, isLaser, isPlasma, Viewer3D, buildSolid,
/// shellMeshes, stlBinary, shellBounds, solidInRust, partsForRust, save, writeFile }
#[wasm_bindgen]
pub fn stl_export_open(host: JsValue, log: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let sel = items(&g.c("selectedShapes", &[])?)?;
    let shapes = if sel.length() > 0 { sel.clone() } else { items(&pget(&g.c("app", &[])?, "shapes")?)? };
    let groups = make_groups(&g, &shapes)?;
    if groups.is_empty() {
        fcall(&log, &JsValue::NULL, &[g.t("stl.none")?], "log")?;
        return Ok(());
    }
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("stlx-dialog-overlay")) {
        e.remove();
    }
    let texts = Object::new();
    let keys = items(&g.c("keysWithPrefix", &["stl.kind.".into()])?)?;
    for k in ["stlx.title", "stl.kindHint", "stl.save", "dlg.close"] {
        keys.push(&k.into());
    }
    for k in keys.iter() {
        Reflect::set(&texts, &k, &g.c("t", &[k.clone()])?)?;
    }
    let total: u32 = groups.iter().map(|x| x.shapes.length()).sum();
    let desc = g.tw(if sel.length() > 0 { "stl.descSel" } else { "stl.descAll" }, &[("n", total.into())])?;
    let gl = Array::new();
    for x in &groups {
        gl.push(&obj(&[
            ("name", x.name.clone()),
            ("color", x.color.clone()),
            ("n", x.shapes.length().into()),
            ("kind", x.kind.clone()),
            ("value", jstr(&x.value).into()),
        ]));
    }
    let init = stringify(&obj(&[("desc", desc), ("groups", gl.into())]))?;
    let b = Rc::new(RefCell::new(Builder {
        g,
        groups,
        viewer: JsValue::NULL,
        shells: Array::new().into(),
        last_parts: Array::new().into(),
        first: true,
        log,
    }));
    crate::stl::open_stl_export(&stringify(&texts.into())?, &init, window_host(b))
}

/// Ohne Fenster (für den Vergleich mit der alten Fassung): Gruppen als JSON und ein Rechner { build(kinds, vals, cv?), save(done), close() }
#[wasm_bindgen]
pub fn stl_export_test(host: JsValue, shapes: JsValue, log: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    let groups = make_groups(&g, &items(&shapes)?)?;
    let gl = Array::new();
    for x in &groups {
        gl.push(&obj(&[
            ("key", x.key.clone().into()),
            ("name", x.name.clone()),
            ("color", x.color.clone()),
            ("kind", x.kind.clone()),
            ("value", x.value.clone()),
            ("n", x.shapes.length().into()),
        ]));
    }
    let b = Rc::new(RefCell::new(Builder { g, groups, viewer: JsValue::NULL, shells: Array::new().into(), last_parts: Array::new().into(), first: true, log }));
    let b1 = b.clone();
    let attach = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |cv: JsValue| b1.borrow_mut().attach(cv)).into_js_value();
    let b2 = b.clone();
    let build = Closure::<dyn Fn(JsValue, JsValue) -> R<JsValue>>::new(move |k: JsValue, v: JsValue| b2.borrow_mut().build(&k, &v)).into_js_value();
    let b3 = b.clone();
    let save_f = Closure::<dyn Fn(JsValue) -> Promise>::new(move |done: JsValue| save(b3.clone(), done)).into_js_value();
    let close = Closure::<dyn Fn() -> R<()>>::new(move || b.borrow().destroy()).into_js_value();
    Ok(obj(&[("groups", stringify(&gl.into())?.into()), ("attach", attach), ("build", build), ("save", save_f), ("close", close)]))
}
