//! ZWEISEITIG FRÄSEN: ABLAUF IN RUST – vorher src/ui/twoSidedPanel.ts.
//!
//! Fenster „Einrichten“ (Rohteil, Wenderichtung, Z-Nullpunkt, Passstifte, Live-Vorschau), die Statuszeile im Reiter
//! Fräsen und das Bild auf der Zeichenfläche (Rohteil, Wendelinie, Stifte, andere Seite blass). Gerechnet wird weiter in
//! twoSided/twoSidedJob (Rust als WebAssembly); den Inhalt des Fensters zeichnen twow.rs und toolpw.rs, die Knöpfe im
//! Reiter twosidedw.rs. Hier wird nichts an die Maschine geschickt.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Object, Set};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

thread_local! {
    /// was die Statuszeile zuletzt zeigte
    static SHOWN: RefCell<String> = const { RefCell::new(String::new()) };
    /// die verdeckte Seite, gespiegelt (Liste, Schlüssel, Formen)
    static GHOST: RefCell<Option<(JsValue, String, JsValue)>> = const { RefCell::new(None) };
}

fn js(v: f64) -> String {
    jstr(&v.into())
}
fn n(o: &JsValue, k: &str) -> R<f64> {
    Ok(jnum(&pget(o, k)?))
}
/// `String(+v.toFixed(3))`
fn f3(v: &JsValue) -> R<JsValue> {
    Ok(js(jnum(&mc(v, "toFixed", &[3.into()])?)).into())
}
fn is_finite(v: &JsValue) -> bool {
    v.as_f64().is_some_and(f64::is_finite)
}
fn doc() -> web_sys::Document {
    web_sys::window().and_then(|w| w.document()).expect("document")
}

fn side_name(g: &G, side: &JsValue) -> R<JsValue> {
    g.t(if *side == JsValue::from("front") { "two.front" } else { "two.back" })
}
fn turn_name(g: &G, s: &JsValue) -> R<JsValue> {
    g.t(if pget(s, "flip")? == JsValue::from("lr") { "two.turnLr" } else { "two.turnFb" })
}
fn part_count(list: &JsValue) -> R<f64> {
    let set = Set::new(&JsValue::UNDEFINED);
    let f = Closure::<dyn Fn(JsValue) -> JsValue>::new(|s: JsValue| {
        let v = get(&s, "groupId");
        if v.is_truthy() {
            v
        } else {
            get(&s, "id")
        }
    });
    let ids = mc(list, "map", &[f.as_ref().clone()])?;
    drop(f);
    for s in items(&ids)?.iter() {
        set.add(&s);
    }
    Ok(set.size() as f64)
}

/// Einstellungen übernehmen. Ändert sich die Wendelinie, wandern die Rückseiten-Formen mit (gleiche Stelle am Teil)
fn apply_setup(g: &G, next: &JsValue) -> R<()> {
    let old = g.c("bedSetup", &[])?;
    if old.is_truthy() && next.is_truthy() {
        let (a, b) = (g.c("flipLine", &[old.clone()])?, g.c("flipLine", &[next.clone()])?);
        if pget(&a, "along")? != pget(&b, "along")? || (n(&a, "at")? - n(&b, "at")?).abs() > 1e-9 {
            let back = g.c("sideShapes", &["back".into()])?;
            for s in items(&back)?.iter() {
                g.c("remapBackShape", &[s, old.clone(), next.clone()])?;
            }
            // Rückgängig würde die Formen ohne die Einstellung zurückdrehen – der Verlauf der Rückseite beginnt neu
            if len(&back)? != 0.0 {
                if g.c("viewSide", &[])? == JsValue::from("back") {
                    g.c("putHistory", &[JsValue::NULL])?;
                } else {
                    g.c("setHiddenShapes", &[back])?;
                }
            }
        }
    }
    g.c("setBedSetup", &[next.clone()])?;
    Ok(())
}

fn clone_setup(g: &G, s: &JsValue) -> R<JsValue> {
    g.c("cloneSetup", &[s.clone()])
}

fn fit_stock(g: &G, s: &JsValue) -> R<()> {
    let bed = g.c("bedSizeMm", &[])?;
    let b = g.c("groupBounds", &[pget(&g.c("app", &[])?, "shapes")?])?;
    let (bw, bh) = (n(&bed, "w")?, n(&bed, "h")?);
    let ok = b.is_truthy() && ["minX", "minY", "maxX", "maxY"].iter().all(|k| is_finite(&get(&b, k)));
    if !ok {
        set(
            s,
            "stock",
            obj(&[
                ("x", 20.into()),
                ("y", 20.into()),
                ("w", Math::max(10.0, Math::min(200.0, bw - 40.0)).into()),
                ("h", Math::max(10.0, Math::min(150.0, bh - 40.0)).into()),
            ]),
        );
        return Ok(());
    }
    let k = jnum(&g.v("MM_TO_PIXEL"));
    let m = 20.0;
    let r = |v: f64| Math::round(v * 10.0) / 10.0;
    let x0 = Math::max(0.0, n(&b, "minX")? / k - m);
    let y0 = Math::max(0.0, n(&b, "minY")? / k - m);
    let x1 = Math::min(bw, n(&b, "maxX")? / k + m);
    let y1 = Math::min(bh, n(&b, "maxY")? / k + m);
    set(
        s,
        "stock",
        obj(&[("x", r(x0).into()), ("y", r(y0).into()), ("w", r(Math::max(10.0, x1 - x0)).into()), ("h", r(Math::max(10.0, y1 - y0)).into())]),
    );
    Ok(())
}

/// Erstes Einrichten: Rohteil um die Zeichnung (20 mm Rand), innerhalb des Betts
fn first_setup(g: &G) -> R<JsValue> {
    let s = g.c("defaultSetup", &[])?;
    set(&s, "on", true);
    fit_stock(g, &s)?;
    let pins = g.c("defaultPins", &[s.clone(), g.c("partBoxes", &[s.clone()])?])?;
    set(&s, "pins", pins);
    Ok(s)
}

// =====================================================================
// FENSTER „EINRICHTEN“
// =====================================================================

struct Dlg {
    g: G,
    cur: JsValue,
    before: JsValue,
    kept: Cell<bool>,
    panel: RefCell<JsValue>,
}

impl Dlg {
    fn pin_data(&self) -> R<JsValue> {
        let pins = Array::new();
        for q in items(&pget(&self.cur, "pins")?)?.iter() {
            pins.push(&Array::of2(&f3(&pget(&q, "x")?)?, &f3(&pget(&q, "y")?)?));
        }
        Ok(obj(&[("pins", pins.into()), ("del", self.g.t("two.pinDel")?)]))
    }
    fn show_pins(&self, p: &JsValue) -> R<()> {
        let el: web_sys::HtmlElement = mc(p, "$", &["#two-pins".into()])?.dyn_into().map_err(|_| terr("#two-pins missing"))?;
        crate::twow::mount_two_pins(el, &stringify(&self.pin_data()?)?)
    }
    fn apply_cur(&self) -> R<()> {
        apply_setup(&self.g, &clone_setup(&self.g, &self.cur)?)
    }
    fn read_pins(&self, p: &JsValue) -> R<Array> {
        let el: web_sys::Element = pget(p, "el")?.unchecked_into();
        let xs = el.query_selector_all(".two-px")?;
        let ys = el.query_selector_all(".two-py")?;
        let out = Array::new();
        for i in 0..xs.length() {
            let pf = |v: JsValue| jnum(&crate::edcmd::global_fn("parseFloat").call1(&JsValue::NULL, &v).unwrap_or(JsValue::UNDEFINED));
            let x = pf(get(&xs.item(i).map(JsValue::from).unwrap_or_default(), "value"));
            let yel = ys.item(i).map(JsValue::from).unwrap_or(JsValue::UNDEFINED);
            let y = pf(pget(&yel, "value")?);
            if x.is_finite() && y.is_finite() {
                out.push(&obj(&[("x", x.into()), ("y", y.into())]));
            }
        }
        Ok(out)
    }
    fn on_change(&self, p: &JsValue) -> R<()> {
        let (g, cur) = (&self.g, &self.cur);
        let line_before = g.c("flipLine", &[cur.clone()])?;
        let dia_before = pget(cur, "pinDia")?;
        let q = |s: &str| mc(p, "$", &[s.into()]);
        let num = |s: &str, k: f64| -> R<f64> { Ok(jnum(&mc(p, "num", &[s.into(), k.into()])?)) };
        set(cur, "on", mc(p, "check", &["#two-on".into()])?);
        set(cur, "flip", if pget(&q("#two-flip")?, "value")? == JsValue::from("fb") { "fb" } else { "lr" });
        let st = pget(cur, "stock")?;
        let stock = obj(&[
            ("x", num("#two-sx", n(&st, "x")?)?.into()),
            ("y", num("#two-sy", n(&st, "y")?)?.into()),
            ("w", Math::max(1.0, num("#two-sw", n(&st, "w")?)?).into()),
            ("h", Math::max(1.0, num("#two-sh", n(&st, "h")?)?).into()),
        ]);
        set(cur, "stock", stock);
        set(cur, "thickness", Math::max(0.1, num("#two-t", n(cur, "thickness")?)?));
        set(cur, "zRef", if pget(&q("#two-zref")?, "value")? == JsValue::from("top") { "top" } else { "spoil" });
        set(cur, "pinsOn", mc(p, "check", &["#two-pins-on".into()])?);
        set(cur, "pinDia", Math::max(0.5, num("#two-pd", n(cur, "pinDia")?)?));
        set(cur, "pinDepth", Math::max(0.0, num("#two-pz", n(cur, "pinDepth")?)?));
        let tid = pget(&q("#two-ptool")?, "value")?;
        set(cur, "pinToolId", if tid.is_truthy() { tid } else { JsValue::UNDEFINED });
        let typed = self.read_pins(p)?;
        let now = Array::new();
        for q in items(&pget(cur, "pins")?)?.iter() {
            let r3 = |k: &str| -> R<JsValue> { Ok(jnum(&mc(&pget(&q, k)?, "toFixed", &[3.into()])?).into()) };
            now.push(&obj(&[("x", r3("x")?), ("y", r3("y")?)]));
        }
        if stringify(&typed.clone().into())? != stringify(&now.into())? {
            set(cur, "pins", typed);
            set(cur, "pinsAuto", false);
        }
        let line = g.c("flipLine", &[cur.clone()])?;
        let moved = pget(&line, "along")? != pget(&line_before, "along")?
            || (n(&line, "at")? - n(&line_before, "at")?).abs() > 1e-9
            || pget(cur, "pinDia")? != dia_before;
        self.apply_cur()?;
        // Stifte folgen dem Rohteil, solange sie niemand von Hand gesetzt hat
        if pget(cur, "pinsAuto")?.is_truthy() && moved {
            set(cur, "pins", g.c("defaultPins", &[cur.clone(), g.c("partBoxes", &[cur.clone()])?])?);
            self.show_pins(p)?;
            self.apply_cur()?;
        }
        let lr = pget(cur, "flip")? == JsValue::from("lr");
        set(&q("#two-flip-note")?, "textContent", g.t(if lr { "two.flipNote.lr" } else { "two.flipNote.fb" })?);
        let spoil = pget(cur, "zRef")? == JsValue::from("spoil");
        set(&q("#two-z-note")?, "textContent", g.tw(if spoil { "two.zNote.spoil" } else { "two.zNote.top" }, &[("t", pget(cur, "thickness")?)])?);
        let bed = g.c("bedSizeMm", &[])?;
        let st = pget(cur, "stock")?;
        let on = pget(cur, "on")?.is_truthy();
        let warn = if on {
            items(&g.c("pinWarnings", &[cur.clone()])?)?.concat(&items(&g.c("depthWarnings", &[cur.clone()])?)?)
        } else {
            Array::new()
        };
        let (sx, sy, sw, sh) = (n(&st, "x")?, n(&st, "y")?, n(&st, "w")?, n(&st, "h")?);
        if on && (sx < 0.0 || sy < 0.0 || sx + sw > n(&bed, "w")? || sy + sh > n(&bed, "h")?) {
            warn.unshift(&g.t("two.w.stockOffBed")?);
        }
        set(&q("#two-warn")?, "textContent", warn.join("\n"));
        let info = if on { g.tw("two.info", &[("turn", turn_name(g, cur)?)])? } else { g.t("two.infoOff")? };
        mc(p, "info", &[info])?;
        Ok(())
    }
    fn on_ok(&self) -> R<()> {
        self.kept.set(true);
        self.apply_cur()?;
        let (g, cur) = (&self.g, &self.cur);
        let msg = if pget(cur, "on")?.is_truthy() {
            let st = pget(cur, "stock")?;
            let np = if pget(cur, "pinsOn")?.is_truthy() { len(&pget(cur, "pins")?)? } else { 0.0 };
            g.tw(
                "two.applied",
                &[("w", pget(&st, "w")?), ("h", pget(&st, "h")?), ("t", pget(cur, "thickness")?), ("turn", turn_name(g, cur)?), ("n", np.into())],
            )?
        } else {
            g.t("two.off")?
        };
        g.c("log", &[msg])?;
        Ok(())
    }
    fn on_close(&self) -> R<()> {
        if !self.kept.get() {
            apply_setup(&self.g, &self.before)?;
        }
        refresh(&self.g, true)
    }
    fn fire(&self) {
        let el: web_sys::EventTarget = get(&self.panel.borrow(), "el").unchecked_into();
        let ctor: js_sys::Function = get(&js_sys::global().into(), "Event").unchecked_into();
        if let Ok(e) = js_sys::Reflect::construct(&ctor, &Array::of2(&"change".into(), &obj(&[("bubbles", true.into())]))) {
            let _ = el.dispatch_event(e.unchecked_ref());
        }
    }
    fn on_click(&self, e: &web_sys::MouseEvent) -> R<()> {
        let Some(b) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|t| t.closest("button").ok().flatten()) else {
            return Ok(());
        };
        let (g, cur) = (&self.g, &self.cur);
        let panel = self.panel.borrow().clone();
        let id = b.id();
        if id == "two-fit" {
            fit_stock(g, cur)?;
            let st = pget(cur, "stock")?;
            for k in ["x", "y", "w", "h"] {
                let el = mc(&panel, "$", &[format!("#two-s{k}").into()])?;
                set(&el, "value", jstr(&pget(&st, k)?));
            }
            self.fire();
        } else if id == "two-pin-auto" {
            set(cur, "pinsAuto", true);
            set(cur, "pins", g.c("defaultPins", &[cur.clone(), g.c("partBoxes", &[cur.clone()])?])?);
            self.show_pins(&panel)?;
            self.apply_cur()?;
            self.fire();
        } else if id == "two-pin-add" {
            let pins = pget(cur, "pins")?;
            if len(&pins)? >= jnum(&g.v("MAX_PINS")) {
                return Ok(());
            }
            // neuer Stift mit seinem gespiegelten Partner beginnt in der Mitte der Wendelinie – dort passt er immer
            let l = g.c("flipLine", &[cur.clone()])?;
            let st = pget(cur, "stock")?;
            let p = if pget(&l, "along")? == JsValue::from("y") {
                obj(&[("x", pget(&l, "at")?), ("y", (n(&st, "y")? + n(&st, "h")? / 2.0).into())])
            } else {
                obj(&[("x", (n(&st, "x")? + n(&st, "w")? / 2.0).into()), ("y", pget(&l, "at")?)])
            };
            mc(&pins, "push", &[p])?;
            set(cur, "pinsAuto", false);
            self.show_pins(&panel)?;
            self.apply_cur()?;
            self.fire();
        } else if b.class_list().contains("two-pin-del") {
            let i = jnum(&get(&get(&b.clone().into(), "dataset"), "i"));
            mc(&pget(cur, "pins")?, "splice", &[i.into(), 1.into()])?;
            set(cur, "pinsAuto", false);
            self.show_pins(&panel)?;
            self.apply_cur()?;
            self.fire();
        }
        Ok(())
    }
}

fn open_dialog(g: &G) -> R<()> {
    let bs = g.c("bedSetup", &[])?;
    let before = if bs.is_truthy() { clone_setup(g, &g.c("bedSetup", &[])?)? } else { JsValue::NULL };
    let cur = if before.is_truthy() { clone_setup(g, &before)? } else { first_setup(g)? };
    if !before.is_truthy() {
        apply_setup(g, &clone_setup(g, &cur)?)?;
    }
    let d = Rc::new(Dlg { g: G(g.0.clone()), cur: cur.clone(), before, kept: Cell::new(false), panel: RefCell::new(JsValue::UNDEFINED) });
    let tools = g.c("getTools", &[])?;
    let tx = Object::new();
    for k in items(&g.c("keysWithPrefix", &["two.".into()])?)?.iter() {
        let _ = js_sys::Reflect::set(&tx, &k, &g.c("t", &[k.clone()])?);
    }
    let st = pget(&cur, "stock")?;
    let v = Array::new();
    for x in [pget(&st, "x")?, pget(&st, "y")?, pget(&st, "w")?, pget(&st, "h")?, pget(&cur, "thickness")?, pget(&cur, "pinDia")?, pget(&cur, "pinDepth")?] {
        v.push(&f3(&x)?);
    }
    let at = g.v("activeTool");
    let tool_std = g.tw("two.pinToolStd", &[("name", if at.is_truthy() { pget(&at, "name")? } else { "–".into() })])?;
    let tl = Array::new();
    let ptid = pget(&cur, "pinToolId")?;
    for t in items(&tools)?.iter() {
        let id = pget(&t, "id")?;
        let label = format!("{} (Ø {})", jstr(&pget(&t, "name")?), jstr(&g.c("cutDiameter", &[t.clone()])?));
        tl.push(&Array::of3(&id, &label.into(), &(id == ptid).into()));
    }
    let pd = d.pin_data()?;
    let data = obj(&[
        ("tx", tx.into()),
        ("on", pget(&cur, "on")?),
        ("flip", pget(&cur, "flip")?),
        ("zRef", pget(&cur, "zRef")?),
        ("pinsOn", pget(&cur, "pinsOn")?),
        ("v", v.into()),
        ("toolStd", tool_std),
        ("tools", tl.into()),
        ("pins", get(&pd, "pins")),
        ("del", get(&pd, "del")),
    ]);
    let host = g.0.clone();
    let d1 = d.clone();
    let on_change = Closure::<dyn Fn(JsValue) -> Result<(), JsValue>>::new(move |p: JsValue| d1.on_change(&p)).into_js_value();
    let d2 = d.clone();
    let on_ok = Closure::<dyn Fn(JsValue) -> Result<(), JsValue>>::new(move |_p: JsValue| d2.on_ok()).into_js_value();
    let d3 = d.clone();
    let on_close = Closure::<dyn Fn() -> Result<(), JsValue>>::new(move || d3.on_close()).into_js_value();
    let h2 = host.clone();
    let redraw = Closure::<dyn Fn() -> Result<JsValue, JsValue>>::new(move || G(h2.clone()).c("redraw", &[])).into_js_value();
    let opts = obj(&[
        ("id", "two-sided-panel".into()),
        ("ico", "mirrorH".into()),
        ("title", g.t("two.title")?),
        ("ok", format!("✔ {}", jstr(&g.t("two.apply")?)).into()),
        ("redraw", redraw),
        ("rust", obj(&[("body", "twoSided".into()), ("data", data)])),
        ("onChange", on_change),
        ("onOk", on_ok),
        ("onClose", on_close),
    ]);
    let panel = g.c("openToolPanel", &[opts])?;
    *d.panel.borrow_mut() = panel.clone();
    let el: web_sys::EventTarget = pget(&panel, "el")?.unchecked_into();
    let d4 = d.clone();
    let click = Closure::<dyn Fn(web_sys::MouseEvent) -> Result<(), JsValue>>::new(move |e: web_sys::MouseEvent| d4.on_click(&e)).into_js_value();
    el.add_event_listener_with_callback("click", click.unchecked_ref())?;
    Ok(())
}

// =====================================================================
// ABSCHNITT IM REITER FRÄSEN
// =====================================================================

/// Abschnitt auffrischen – wird bei jedem Neuzeichnen aufgerufen, tut nur etwas, wenn sich etwas geändert hat
fn refresh(g: &G, force: bool) -> R<()> {
    let d = doc();
    let Some(st) = d.get_element_by_id("two-status") else {
        return Ok(());
    };
    let s = g.c("bedSetup", &[])?;
    let on = g.c("twoSidedOn", &[])?.is_truthy();
    let side = g.c("viewSide", &[])?;
    let front = if on { part_count(&g.c("sideShapes", &["front".into()])?)? } else { 0.0 };
    let sig = stringify(
        &[s.clone(), side.clone(), front.into(), part_count(&g.c("sideShapes", &["back".into()])?)?.into(), g.c("unitName", &[])?]
            .into_iter()
            .collect::<Array>()
            .into(),
    )?;
    if !force && SHOWN.with(|x| *x.borrow() == sig) {
        return Ok(());
    }
    SHOWN.with(|x| *x.borrow_mut() = sig);
    if let Some(tools) = d.get_element_by_id("two-tools") {
        let _ = tools.unchecked_ref::<web_sys::HtmlElement>().style().set_property("display", if on { "flex" } else { "none" });
    }
    if !s.is_truthy() || !on {
        // ausgeschaltet: Formen der Rückseite gehen nicht verloren – sagen, dass sie noch da sind
        let kept = part_count(&g.c("hiddenShapes", &[])?)?;
        let text = if kept != 0.0 { g.tw("two.statusOffKept", &[("n", kept.into())])? } else { g.t("two.statusOff")? };
        st.set_text_content(Some(&jstr(&text)));
        return Ok(());
    }
    let stock = pget(&s, "stock")?;
    let fl = |v: JsValue, k: u8| g.c("fmtLenShort", &[v, k.into()]);
    let pins = if pget(&s, "pinsOn")?.is_truthy() { len(&pget(&s, "pins")?)? } else { 0.0 };
    let text = g.tw(
        "two.status",
        &[
            ("w", fl(pget(&stock, "w")?, 1)?),
            ("h", fl(pget(&stock, "h")?, 1)?),
            ("t", fl(pget(&s, "thickness")?, 2)?),
            ("u", g.c("unitName", &[])?),
            ("turn", turn_name(g, &s)?),
            ("pins", pins.into()),
            ("f", part_count(&g.c("sideShapes", &["front".into()])?)?.into()),
            ("b", part_count(&g.c("sideShapes", &["back".into()])?)?.into()),
            ("side", side_name(g, &side)?),
        ],
    )?;
    st.set_text_content(Some(&jstr(&text)));
    let is_front = side == JsValue::from("front");
    let is_back = side == JsValue::from("back");
    for (id, here) in [("two-show-front", is_front), ("two-show-back", is_back)] {
        if let Some(b) = d.get_element_by_id(id) {
            let _ = b.class_list().toggle_with_force("btn-primary", here);
            let _ = b.class_list().toggle_with_force("btn-secondary", !here);
        }
    }
    Ok(())
}

// =====================================================================
// ZEICHENFLÄCHE: Rohteil, Wendelinie, Stifte, andere Seite blass
// =====================================================================

/// Die verdeckte Seite, gespiegelt in die gezeigte (nur neu gerechnet, wenn sich Liste oder Wendelinie ändern)
fn ghost_shapes(g: &G, s: &JsValue, l: &JsValue) -> R<JsValue> {
    let src = g.c("hiddenShapes", &[])?;
    let key = format!("{}:{}:{}", jstr(&pget(l, "along")?), jstr(&pget(l, "at")?), js(len(&src)?));
    let hit = GHOST.with(|x| x.borrow().as_ref().is_some_and(|(a, k, _)| *a == src && *k == key));
    if !hit {
        let out = Array::new();
        for x in items(&src)?.iter() {
            out.push(&g.c("mirrorShape", &[g.c("cloneShape", &[x])?, s.clone()])?);
        }
        GHOST.with(|x| *x.borrow_mut() = Some((src, key, out.into())));
    }
    Ok(GHOST.with(|x| x.borrow().as_ref().map(|(_, _, s)| s.clone()).unwrap_or_default()))
}

fn draw(g: &G, ctx: &JsValue) -> R<()> {
    let s = g.c("activeSetup", &[])?;
    if !s.is_truthy() {
        return Ok(());
    }
    let st = g.c("app", &[])?;
    let scale = n(&st, "scale")?;
    let k = jnum(&g.v("MM_TO_PIXEL"));
    let bh = n(&g.c("bedSizeMm", &[])?, "h")? * k;
    let (ox, oy) = (n(&st, "offsetX")?, n(&st, "offsetY")?);
    let sx = move |x: f64| x * scale + ox;
    let sy = move |y: f64| (bh - y) * scale + oy;
    let side = g.c("viewSide", &[])?;
    let light = g.c("isLight", &[])?.is_truthy();
    let c = |m: &str, a: &[JsValue]| mc(ctx, m, a);
    let dash = |v: &[f64]| -> R<JsValue> { c("setLineDash", &[v.iter().map(|&x| JsValue::from(x)).collect::<Array>().into()]) };
    // ohne Antwort aus Rust nichts malen (vor save, damit die Zeichenfläche heil bleibt)
    let l = g.c("flipLine", &[s.clone()])?;
    if !l.is_truthy() {
        return Ok(());
    }
    let Ok(other) = ghost_shapes(g, &s, &l) else {
        return Ok(());
    };
    c("save", &[])?;
    set(ctx, "lineJoin", "round");
    // andere Seite: blass und gestrichelt (liegt unter dem Teil – nur zum Ausrichten)
    if len(&other)? != 0.0 {
        set(ctx, "strokeStyle", if light { "rgba(60,90,160,0.45)" } else { "rgba(130,170,255,0.4)" });
        set(ctx, "lineWidth", 1);
        dash(&[5.0, 4.0])?;
        c("beginPath", &[])?;
        let fx = Closure::<dyn Fn(f64) -> f64>::new(sx);
        let fy = Closure::<dyn Fn(f64) -> f64>::new(sy);
        for x in items(&other)?.iter() {
            g.c("tracePath", &[ctx.clone(), x, fx.as_ref().clone(), fy.as_ref().clone(), scale.into()])?;
        }
        drop((fx, fy));
        c("stroke", &[])?;
    }
    // Rohteil
    let stock = pget(&s, "stock")?;
    let (stx, sty, stw, sth) = (n(&stock, "x")?, n(&stock, "y")?, n(&stock, "w")?, n(&stock, "h")?);
    let (x0, x1, y0, y1) = (sx(stx * k), sx((stx + stw) * k), sy((sty + sth) * k), sy(sty * k));
    dash(&[8.0, 4.0])?;
    set(ctx, "strokeStyle", if light { "rgba(120,80,20,0.75)" } else { "rgba(230,180,110,0.75)" });
    set(ctx, "lineWidth", 1.4);
    c("strokeRect", &[x0.into(), y0.into(), (x1 - x0).into(), (y1 - y0).into()])?;
    // Wendelinie (Strich-Punkt), ein Stück über das Rohteil hinaus
    let over = 14.0;
    let at = n(&l, "at")?;
    dash(&[12.0, 4.0, 2.0, 4.0])?;
    set(ctx, "strokeStyle", "#ffb454");
    c("beginPath", &[])?;
    if pget(&l, "along")? == JsValue::from("y") {
        c("moveTo", &[sx(at * k).into(), (y0 - over).into()])?;
        c("lineTo", &[sx(at * k).into(), (y1 + over).into()])?;
    } else {
        c("moveTo", &[(x0 - over).into(), sy(at * k).into()])?;
        c("lineTo", &[(x1 + over).into(), sy(at * k).into()])?;
    }
    c("stroke", &[])?;
    dash(&[])?;
    // Stifte: in der Rückseiten-Ansicht dort, wo die Löcher des gewendeten Rohteils liegen
    if pget(&s, "pinsOn")?.is_truthy() {
        let r = Math::max(3.0, (n(&s, "pinDia")? / 2.0) * k * scale);
        set(ctx, "font", "600 11px system-ui, sans-serif");
        set(ctx, "textAlign", "left");
        let back = side == JsValue::from("back");
        for (i, p) in items(&pget(&s, "pins")?)?.iter().enumerate() {
            let q = if back { g.c("mirrorPoint", &[p, s.clone()])? } else { p };
            if !q.is_truthy() {
                continue;
            }
            let (cx, cy) = (sx(n(&q, "x")? * k), sy(n(&q, "y")? * k));
            set(ctx, "fillStyle", "rgba(255,180,84,0.25)");
            set(ctx, "strokeStyle", "#ffb454");
            set(ctx, "lineWidth", 1.4);
            c("beginPath", &[])?;
            c("arc", &[cx.into(), cy.into(), r.into(), 0.into(), (std::f64::consts::PI * 2.0).into()])?;
            c("fill", &[])?;
            c("stroke", &[])?;
            c("beginPath", &[])?;
            c("moveTo", &[(cx - r - 3.0).into(), cy.into()])?;
            c("lineTo", &[(cx + r + 3.0).into(), cy.into()])?;
            c("moveTo", &[cx.into(), (cy - r - 3.0).into()])?;
            c("lineTo", &[cx.into(), (cy + r + 3.0).into()])?;
            c("stroke", &[])?;
            set(ctx, "fillStyle", "#ffb454");
            c("fillText", &[js((i + 1) as f64).into(), (cx + r + 5.0).into(), (cy - r - 2.0).into()])?;
        }
    }
    // Beschriftung: welche Seite oben liegt
    set(ctx, "font", "600 12px system-ui, sans-serif");
    set(ctx, "textAlign", "left");
    let back = side == JsValue::from("back");
    set(ctx, "fillStyle", if back { "#ffb454" } else if light { "#5a4a2a" } else { "#e6c9a0" });
    let label = g.tw(if back { "two.canvasBack" } else { "two.canvasFront" }, &[("turn", turn_name(g, &s)?)])?;
    c("fillText", &[label, x0.into(), (y1 + 16.0).into()])?;
    c("restore", &[])?;
    Ok(())
}

/// Fenster „Einrichten“ öffnen. host: siehe src/ui/twoSidedPanel.ts
#[wasm_bindgen]
pub fn two_sided_open(host: JsValue) -> Result<(), JsValue> {
    open_dialog(&G(host))
}

/// Statuszeile im Reiter Fräsen (nur bei Änderung, außer force)
#[wasm_bindgen]
pub fn two_sided_refresh(host: JsValue, force: bool) -> Result<(), JsValue> {
    refresh(&G(host), force)
}

/// Rohteil, Wendelinie, Stifte und die andere Seite auf die Zeichenfläche (ohne Zweiseitig: nichts)
#[wasm_bindgen]
pub fn two_sided_draw(host: JsValue, ctx: JsValue) -> Result<(), JsValue> {
    draw(&G(host), &ctx)
}
