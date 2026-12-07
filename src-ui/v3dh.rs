//! 3D-ANSICHT: ABLAUF IN RUST – vorher src/ui/view3dDialog.ts.
//!
//! So sieht das Ergebnis aus: ausgeschnittene Teile aus Holz, Acryl … oder die Gravur auf dem runden Teil (Drehachse).
//! Fräse zusätzlich (Standard): „Fräsergebnis“ – Materialabtrag aus dem echten G-Code mit der Form der Fräser. Hier:
//! welche Ansichten es gibt, gemerkte Einstellungen, Dicke, Info-Zeilen und der Ablauf beim Neuaufbau (eine neue
//! Rechnung bricht die alte ab). Das Fenster ist view3d.rs; Szenen, Fräs-Simulation und 3D-Bild bleiben in view3d/*.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Function, Math, Object, Promise, Reflect, RegExp, JSON};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, spawn_local, JsFuture};

const KEY: &str = "cnc_craft_view3d";

thread_local! {
    /// zuletzt berechnetes Fräsergebnis (gleicher G-Code -> nicht neu rechnen)
    static CARVE_CACHE: RefCell<Option<(String, JsValue)>> = const { RefCell::new(None) };
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}

fn mode_label(md: &str) -> &'static str {
    match md {
        "parts" => "v3d.modeParts",
        "cylinder" => "v3d.modeCyl",
        "cylCarve" => "v3d.modeCylCarve",
        _ => "v3d.modeCarve",
    }
}

/// `Math.max(0, ...list.map(s => Math.abs(Number(s.millingDepth) || 0)))`
fn deepest<'a>(list: impl Iterator<Item = &'a JsValue>) -> f64 {
    list.fold(0.0, |m, s| {
        let n = jnum(&get(s, "millingDepth"));
        let d = Math::abs(if n == 0.0 || n.is_nan() { 0.0 } else { n });
        Math::max(m, d)
    })
}

/// `T + 1e-3` wie in JS (Text wird angehängt)
fn plus_milli(t: &JsValue) -> f64 {
    match t.as_string() {
        Some(s) => jnum(&format!("{s}0.001").into()),
        None => jnum(t) + 1e-3,
    }
}

type Tell = Rc<dyn Fn(JsValue)>;

struct V3d {
    g: G,
    shapes: Array,
    o: JsValue,
    modes: Vec<&'static str>,
    mode: RefCell<String>,
    flat_note: String,
    viewer: RefCell<JsValue>,
    run: Cell<u32>,
    closed: Cell<bool>,
}

impl V3d {
    fn ov(&self, k: &str) -> JsValue {
        get(&self.o, k)
    }
    fn rot(&self, k: &str) -> JsValue {
        get(&self.g.v("rotary"), k)
    }
    fn save(&self) {
        if let (Some(ls), Ok(s)) = (storage(), stringify(&self.o)) {
            let _ = ls.set_item(KEY, &s);
        }
    }
    /// Fräsergebnis: Materialdicke = Tiefe der Durchschnitte (außen/innen), sonst tiefste Stelle + 5 mm
    fn auto_carve_t(&self) -> R<JsValue> {
        let all: Vec<JsValue> = self.shapes.iter().collect();
        let through = deepest(all.iter().filter(|s| {
            let m = get(s, "millingMode");
            m == JsValue::from("outside") || m == JsValue::from("inside")
        }));
        let v = if through > 0.0 { through } else { Math::max(3.0, deepest(all.iter()) + 5.0) };
        Ok(jnum(&mc(&v.into(), "toFixed", &[2.into()])?).into())
    }
    fn carve_t(&self) -> R<JsValue> {
        let c = self.ov("carveT");
        if jnum(&c) > 0.0 {
            Ok(c)
        } else {
            self.auto_carve_t()
        }
    }
    fn alive(&self, my: u32) -> bool {
        my == self.run.get() && !self.closed.get()
    }
    fn viewer_ok(&self) -> bool {
        let v = self.viewer.borrow();
        !v.is_null() && !v.is_undefined() && get(&v, "ok").is_truthy()
    }
    fn set_meshes(&self, meshes: JsValue, keep: bool) -> R<()> {
        let v = self.viewer.borrow().clone();
        mc(&v, "setMeshes", &[meshes, keep.into()]).map(|_| ())
    }
    fn attach(&self, cv: JsValue) -> R<()> {
        let ctor: Function = self.g.v("Viewer3D").dyn_into()?;
        let v = Reflect::construct(&ctor, &[cv].iter().collect())?;
        set(&v, "spin", self.ov("spin"));
        *self.viewer.borrow_mut() = v;
        Ok(())
    }
    fn carve_info(&self, res: &JsValue) -> R<JsValue> {
        let d = mc(&(-jnum(&pget(res, "minZ")?)).into(), "toFixed", &[2.into()])?;
        let c = mc(&pget(res, "cell")?, "toFixed", &[2.into()])?;
        self.g.tw("v3d.carveInfo", &[("d", d), ("c", c)])
    }

    async fn build(self: Rc<Self>, keep: bool, tell: Tell) -> R<()> {
        let g = self.g.clone();
        let my = self.run.get() + 1;
        self.run.set(my);
        let mats = g.v("MATERIALS");
        let material = self.ov("material");
        let m = items(&mats)?.iter().find(|x| get(x, "id") == material).unwrap_or_else(|| at(&mats, 0).unwrap_or(JsValue::UNDEFINED));
        let mode = self.mode.borrow().clone();
        let carving = mode == "carve" || mode == "cylCarve";
        let thick = if mode == "carve" { self.carve_t()? } else { self.ov("thickness") };
        let hint = format!("{}{}", jstr(&g.t(if carving { "v3d.hintCarve" } else { "v3d.hint" })?), self.flat_note);
        let layout = obj(&[("mode", mode.clone().into()), ("sheet", self.ov("sheet")), ("thick", jstr(&thick).into()), ("hint", hint.into())]);
        tell(obj(&[("layout", layout)]));
        let info = |s: JsValue| tell(obj(&[("info", s)]));
        if !self.viewer_ok() {
            info(g.t("v3d.noGl")?);
            return Ok(());
        }
        if self.shapes.length() == 0 {
            info(g.t("v3d.empty")?);
            return Ok(());
        }
        let diam = self.rot("diameter");
        if mode == "cylinder" {
            let sc = g.c("cylinderScene", &[self.shapes.clone().into(), m, diam.clone(), self.rot("along")])?;
            self.set_meshes(sc, keep)?;
            let c = mc(&(std::f64::consts::PI * jnum(&diam)).into(), "toFixed", &[1.into()])?;
            let s = g.tw("rot.info", &[("c", c), ("d", diam)])?;
            info(mc(&s, "replace", &[RegExp::new(" – .*$", "").into(), "".into()])?);
        } else if carving {
            // G-Code wie für die Maschine (ohne Drehachse), Fräser je Abschnitt in derselben Reihenfolge wie im G-Code
            let p = g.c("generateGcodeFull", &[self.shapes.clone().into(), obj(&[("flat", true.into()), ("preview", true.into())])])?;
            let made = JsFuture::from(Promise::resolve(&p)).await?;
            if !self.alive(my) {
                return Ok(());
            }
            let gc = pget(&made, "gcode")?;
            if !gc.is_truthy() {
                self.set_meshes(Array::new().into(), keep)?;
                info(pget(&made, "none")?);
                return Ok(());
            }
            // Fräser je Abschnitt, wie cam.ts sie eingesetzt hat
            let tools = pget(&made, "sectionTools")?;
            let key = format!("{}|{}", jstr(&gc), JSON::stringify(&tools).ok().and_then(|s| s.as_string()).unwrap_or_else(|| "undefined".into()));
            let hit = CARVE_CACHE.with(|c| c.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, r)| r.clone()));
            let res = match hit {
                Some(r) => r,
                None => {
                    info(g.tw("v3d.carving", &[("p", 0.into())])?);
                    let me = self.clone();
                    let t2 = tell.clone();
                    let progress = Closure::<dyn Fn(f64) -> bool>::new(move |f: f64| {
                        if !me.alive(my) {
                            return false;
                        }
                        if let Ok(s) = me.g.tw("v3d.carving", &[("p", Math::round(f * 100.0).into())]) {
                            t2(obj(&[("info", s)]));
                        }
                        true
                    });
                    let lines = mc(&gc, "split", &["\n".into()])?;
                    let p = g.c("carve", &[lines, tools, progress.as_ref().clone()])?;
                    let r = JsFuture::from(Promise::resolve(&p)).await?;
                    drop(progress);
                    if !self.alive(my) {
                        return Ok(());
                    }
                    CARVE_CACHE.with(|c| *c.borrow_mut() = Some((key, r.clone())));
                    r
                }
            };
            if !res.is_truthy() {
                self.set_meshes(Array::new().into(), keep)?;
                info(g.t("v3d.carveEmpty")?);
                return Ok(());
            }
            if mode == "cylCarve" {
                let r2 = if self.rot("along") == JsValue::from("y") {
                    g.c("carveAlongY", &[res.clone(), (std::f64::consts::PI * jnum(&diam)).into()])?
                } else {
                    res.clone()
                };
                self.set_meshes(g.c("cylinderCarveScene", &[r2, m, diam])?, keep)?;
                info(self.carve_info(&res)?);
                return Ok(());
            }
            let t = self.carve_t()?;
            // Gewindegänge zeigt das Höhenraster nicht – als eigenes Netz dazu (threadMesh.ts)
            let base = pget(&m, "base")?;
            let col: Array = (0..3).map(|i| JsValue::from(jnum(&get(&base, &i.to_string())) / 255.0 * 0.8)).collect();
            let a = items(&g.c("carveScene", &[res.clone(), m.clone(), t.clone()])?)?;
            let b = items(&g.c("threadMeshes", &[pget(&made, "threads")?, t.clone(), col.into()])?)?;
            self.set_meshes(a.concat(&b).into(), keep)?;
            let mut s = jstr(&self.carve_info(&res)?);
            if -jnum(&pget(&res, "minZ")?) > plus_milli(&t) {
                s += &format!(" · {}", jstr(&g.tw("v3d.carveThrough", &[("t", t)])?));
            }
            info(s.into());
        } else {
            let opts = obj(&[("thickness", self.ov("thickness")), ("sheet", self.ov("sheet")), ("lift", self.ov("lift"))]);
            let r = g.c("partsScene", &[self.shapes.clone().into(), m, opts])?;
            self.set_meshes(pget(&r, "meshes")?, keep)?;
            let parts = pget(&r, "parts")?;
            info(if parts.is_truthy() {
                g.tw("v3d.parts", &[("n", parts), ("t", self.ov("thickness"))])?
            } else {
                g.tw("v3d.noCut", &[("t", self.ov("thickness"))])?
            });
        }
        Ok(())
    }
}

fn setup(g: G, want: &str) -> R<Rc<V3d>> {
    let st = web_sys::window().map(|w| get(&w, "cncState")).unwrap_or(JsValue::UNDEFINED);
    let sh = if st.is_null() || st.is_undefined() { JsValue::UNDEFINED } else { get(&st, "shapes") };
    let shapes: Array = if sh.is_truthy() { items(&sh)? } else { Array::new() };
    let laser = g.c("isLaser", &[])?.is_truthy();
    let mv = g.c("materialView", &[])?;
    let mid = if mv.is_null() || mv.is_undefined() { JsValue::UNDEFINED } else { get(&mv, "id") };
    let o: JsValue = obj(&[
        ("material", if mid.is_truthy() { mid } else { "birch".into() }),
        ("thickness", (if laser { 3 } else { 6 }).into()),
        ("sheet", false.into()),
        ("lift", 12.into()),
        ("spin", false.into()),
        ("carveT", 0.into()),
    ]);
    let raw = storage().and_then(|ls| ls.get_item(KEY).ok().flatten()).filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
    let o: JsValue = match JSON::parse(&raw) {
        Ok(p) => Object::assign(&Object::assign(&Object::new(), o.unchecked_ref()), &Object::from(p)).into(),
        Err(_) => o,
    };
    if !laser {
        // Fräse: Dicke = tiefste Schnitttiefe (falls vorhanden)
        let all: Vec<JsValue> = shapes.iter().collect();
        let deep = deepest(all.iter());
        if deep > 0.0 {
            set(&o, "thickness", deep);
        }
    }
    let rot = g.v("rotary");
    let plasma = g.c("isPlasma", &[])?.is_truthy();
    let lathe = g.c("isLathe", &[])?.is_truthy();
    let shape = get(&rot, "shape");
    let rot_on = get(&rot, "on").is_truthy() && !plasma && !lathe;
    // Die Vorschau auf dem Teil kennt nur runde Rohteile – bei anderen Formen abgewickelt zeigen (mit Hinweis)
    let can_cyl = rot_on && shape == JsValue::from("round");
    let flat_note = if rot_on && shape != JsValue::from("round") {
        let name = g.t(&format!("rot.shape.{}", jstr(&shape)))?;
        format!(" {}", jstr(&g.tw("rot.previewFlat", &[("name", name)])?))
    } else {
        String::new()
    };
    let mill = g.c("isMill", &[])?.is_truthy();
    // Fräse mit Drehachse: Fräsergebnis auf dem runden Teil zuerst
    let modes: Vec<&'static str> = match (mill, can_cyl) {
        (true, true) => vec!["cylCarve", "cylinder", "carve"],
        (true, false) => vec!["carve", "parts"],
        (false, true) => vec!["parts", "cylinder"],
        (false, false) => vec!["parts"],
    };
    let mode = if want == "auto" {
        if can_cyl {
            modes.iter().find(|m| **m != "parts").copied().unwrap_or(modes[0])
        } else {
            modes[0]
        }
    } else if want == "cylinder" && mill && can_cyl {
        "cylCarve"
    } else {
        modes.iter().find(|m| **m == want).copied().unwrap_or(modes[0])
    };
    Ok(Rc::new(V3d {
        g,
        shapes,
        o,
        modes,
        mode: RefCell::new(mode.into()),
        flat_note,
        viewer: RefCell::new(JsValue::NULL),
        run: Cell::new(0),
        closed: Cell::new(false),
    }))
}

/// Eingaben aus dem Fenster (ohne build/bind): material, thick, sheet, lift, spin, mode, close; `rebuild(keep)` baut neu
fn ctl(v: &Rc<V3d>, rebuild: Rc<dyn Fn(bool)>) -> JsValue {
    let h: JsValue = Object::new().into();
    let (a, rb) = (v.clone(), rebuild.clone());
    set(
        &h,
        "material",
        Closure::<dyn Fn(JsValue)>::new(move |x: JsValue| {
            set(&a.o, "material", x);
            a.save();
            rb(true);
        })
        .into_js_value(),
    );
    let (a, rb) = (v.clone(), rebuild.clone());
    // false = ungültig, nichts neu bauen
    set(
        &h,
        "thick",
        Closure::<dyn Fn(String)>::new(move |text: String| {
            let x = js_sys::parse_float(&text);
            if !(x > 0.0) {
                return;
            }
            set(&a.o, if *a.mode.borrow() == "carve" { "carveT" } else { "thickness" }, x);
            a.save();
            rb(true);
        })
        .into_js_value(),
    );
    let (a, rb) = (v.clone(), rebuild.clone());
    set(
        &h,
        "sheet",
        Closure::<dyn Fn(JsValue)>::new(move |b: JsValue| {
            set(&a.o, "sheet", b);
            a.save();
            rb(true);
        })
        .into_js_value(),
    );
    let (a, rb) = (v.clone(), rebuild.clone());
    set(
        &h,
        "lift",
        Closure::<dyn Fn(String)>::new(move |text: String| {
            let x = js_sys::parse_float(&text);
            set(&a.o, "lift", if x == 0.0 || x.is_nan() { 0.0 } else { x });
            a.save();
            rb(true);
        })
        .into_js_value(),
    );
    let a = v.clone();
    set(
        &h,
        "spin",
        Closure::<dyn Fn(JsValue)>::new(move |b: JsValue| {
            set(&a.o, "spin", b.clone());
            let vw = a.viewer.borrow().clone();
            if vw.is_truthy() {
                set(&vw, "spin", b);
            }
            a.save();
        })
        .into_js_value(),
    );
    let (a, rb) = (v.clone(), rebuild);
    set(
        &h,
        "mode",
        Closure::<dyn Fn(String)>::new(move |x: String| {
            let m = a.modes.iter().find(|m| **m == x).copied().unwrap_or(a.modes[0]);
            *a.mode.borrow_mut() = m.into();
            rb(false);
        })
        .into_js_value(),
    );
    let a = v.clone();
    set(
        &h,
        "close",
        Closure::<dyn Fn() -> R<()>>::new(move || {
            a.closed.set(true);
            let vw = a.viewer.borrow().clone();
            if !vw.is_null() && !vw.is_undefined() {
                mc(&vw, "destroy", &[])?;
            }
            Ok(())
        })
        .into_js_value(),
    );
    h
}

/// host: { t, keysWithPrefix, Viewer3D, partsScene, cylinderScene, carveScene, cylinderCarveScene, carveAlongY, carve,
/// generateGcodeFull, threadMeshes, MATERIALS, MATERIAL_GROUPS, materialView, rotary, isLaser, isLathe, isMill, isPlasma }
#[wasm_bindgen]
pub fn v3d_open(host: JsValue, want: String) -> Result<(), JsValue> {
    let g = G(host);
    let v = setup(g.clone(), &want)?;
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("v3d-dialog-overlay")) {
        e.remove();
    }
    let texts = Object::new();
    let keys = items(&g.c("keysWithPrefix", &["v3d.".into()])?)?;
    for k in ["rot.material", "rot.spin", "dlg.close"] {
        keys.push(&k.into());
    }
    for k in keys.iter() {
        Reflect::set(&texts, &k, &g.c("t", &[k.clone()])?)?;
    }
    // Ansicht und Info gehen an das Fenster (auch später, während das Fräsergebnis rechnet)
    let cb: Rc<RefCell<Option<Function>>> = Rc::new(RefCell::new(None));
    let c1 = cb.clone();
    let tell: Tell = Rc::new(move |m: JsValue| {
        if let (Some(f), Ok(s)) = (c1.borrow().as_ref(), stringify(&m)) {
            let _ = f.call1(&JsValue::NULL, &s.into());
        }
    });
    let attached = Rc::new(Cell::new(false));
    let v1 = v.clone();
    let build: Rc<dyn Fn(bool)> = Rc::new(move |keep: bool| {
        let Some(cv) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("v3d-cv")) else { return };
        if !attached.get() {
            attached.set(true);
            if v1.attach(cv.into()).is_err() {
                return;
            }
        }
        let (v2, t2) = (v1.clone(), tell.clone());
        spawn_local(async move {
            let _ = v2.build(keep, t2).await;
        });
    });
    let h = ctl(&v, build.clone());
    let b2 = build.clone();
    set(&h, "build", Closure::<dyn Fn(bool)>::new(move |k: bool| b2(k)).into_js_value());
    let c2 = cb.clone();
    set(
        &h,
        "bind",
        Closure::<dyn Fn(JsValue)>::new(move |f: JsValue| {
            *c2.borrow_mut() = f.dyn_into::<Function>().ok();
        })
        .into_js_value(),
    );
    let modes = Array::new();
    if v.modes.len() > 1 {
        for md in &v.modes {
            modes.push(&obj(&[("v", (*md).into()), ("label", g.t(mode_label(md))?)]));
        }
    }
    let groups = Array::new();
    let mats = items(&g.v("MATERIALS"))?;
    for gr in items(&g.v("MATERIAL_GROUPS"))?.iter() {
        let list = Array::new();
        for m in mats.iter().filter(|m| get(m, "group") == gr) {
            let id = pget(&m, "id")?;
            list.push(&obj(&[("id", id.clone()), ("label", g.t(&format!("mat3d.{}", jstr(&id)))?)]));
        }
        groups.push(&obj(&[("label", g.t(&format!("mat3d.g.{}", jstr(&gr)))?), ("items", list.into())]));
    }
    let init = obj(&[
        ("modes", modes.into()),
        ("mode", v.mode.borrow().clone().into()),
        ("material", v.ov("material")),
        ("sheet", v.ov("sheet")),
        ("lift", jstr(&v.ov("lift")).into()),
        ("spin", v.ov("spin")),
        ("groups", groups.into()),
    ]);
    crate::view3d::open_view3d(&stringify(&texts.into())?, &stringify(&init)?, h)
}

/// Ohne Fenster (für den Vergleich mit der alten Fassung): { modes, mode(), o(), attach(cv), build(keep) → Promise, … }
#[wasm_bindgen]
pub fn v3d_test(host: JsValue, want: String, tell: Function) -> Result<JsValue, JsValue> {
    let v = setup(G(host), &want)?;
    let tell: Tell = Rc::new(move |m: JsValue| {
        if let Ok(s) = stringify(&m) {
            let _ = tell.call1(&JsValue::NULL, &s.into());
        }
    });
    let h = ctl(&v, Rc::new(|_| {}));
    let modes: Array = v.modes.iter().map(|m| JsValue::from(*m)).collect();
    set(&h, "modes", modes);
    let a = v.clone();
    set(&h, "mode_", Closure::<dyn Fn() -> String>::new(move || a.mode.borrow().clone()).into_js_value());
    let a = v.clone();
    set(&h, "o", Closure::<dyn Fn() -> R<String>>::new(move || stringify(&a.o)).into_js_value());
    let a = v.clone();
    set(&h, "attach", Closure::<dyn Fn(JsValue) -> R<()>>::new(move |cv| a.attach(cv)).into_js_value());
    let a = v.clone();
    set(
        &h,
        "build",
        Closure::<dyn Fn(bool) -> Promise>::new(move |keep: bool| {
            let (v2, t2) = (a.clone(), tell.clone());
            future_to_promise(async move { v2.build(keep, t2).await.map(|_| JsValue::UNDEFINED) })
        })
        .into_js_value(),
    );
    Ok(h)
}
