//! MATERIAL-PLATTE ALS RUST-TEIL (Schalter „Rust“) – wie `initStockPanel` in `src/ui/stockPanel.ts`:
//! Abschnitt „Material (Rohteil)“: Größe, Dicke, Lage, Abstand, Anzeige, „Zeichnung als geschnitten markieren“,
//! „Letzte Markierung zurück“, „Neue Platte“, Reststücke (Platte unter einem Namen ablegen und wieder auflegen) und nach
//! einem Job an der Maschine die verbrauchte Fläche markieren. Rust hält die Felder, Knöpfe, Fragen und die Reststück-Liste
//! (`remnants.rs`); die Platte selbst (stock.ts: Raster, Markieren aus dem G-Code, Zeichnen) ruft es über den host.
use crate::jsmath::js_round;
use crate::remnants::{clean_remnants, drop_remnant, free_area, put_remnant, to_json, Remnant};
use js_sys::{Array, Function, Object, Reflect};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlButtonElement, HtmlElement, HtmlInputElement, HtmlSelectElement};

const REM_KEY: &str = "cnc_craft_remnants";
const STOCK_CHANGED: &str = "cnc-stock-changed";
const MODE_CHANGED: &str = "cnc-machine-mode-changed";
/// Millimeter → Zeichen-Einheiten, wie `MM_TO_PIXEL` in shapeTransform.ts
const MM_TO_PIXEL: f64 = 2.0;

fn win() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn doc() -> web_sys::Document {
    win().document().unwrap()
}
fn by_id<T: JsCast>(id: &str) -> Option<T> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into::<T>().ok())
}
/// `o[k]` wie in JS – auch bei Text und Zahlen (`"x".length`), die Reflect.get ablehnt
fn get(o: &JsValue, k: &str) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    // Object(o): Text/Zahl in ein Objekt packen (Object::from wäre nur ein Umtaufen)
    let target = if o.is_object() || o.is_function() {
        o.clone()
    } else {
        let f: Function = Reflect::get(&js_sys::global(), &"Object".into()).unwrap().unchecked_into();
        f.call1(&JsValue::NULL, o).unwrap_or(JsValue::UNDEFINED)
    };
    Reflect::get(&target, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
fn num(o: &JsValue, k: &str) -> f64 {
    get(o, k).as_f64().unwrap_or(f64::NAN)
}
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}
fn click(id: &str, f: impl FnMut(web_sys::MouseEvent) + 'static) {
    if let Some(el) = doc().get_element_by_id(id) {
        on(&el, "click", f);
    }
}
/// `String(v)` wie in JS
fn jstr(v: &JsValue) -> String {
    if let Some(s) = v.as_string() {
        return s;
    }
    let f: Function = Reflect::get(&js_sys::global(), &"String".into()).unwrap().unchecked_into();
    f.call1(&JsValue::NULL, v).ok().and_then(|s| s.as_string()).unwrap_or_default()
}
/// `n.toFixed(d)`
fn fixed(n: &JsValue, d: u8) -> JsValue {
    match n.dyn_ref::<js_sys::Number>() {
        Some(x) => x.to_fixed(d).map(JsValue::from).unwrap_or(JsValue::UNDEFINED),
        None => js_sys::Number::from(n.as_f64().unwrap_or(f64::NAN))
            .to_fixed(d)
            .map(JsValue::from)
            .unwrap_or(JsValue::UNDEFINED),
    }
}
fn confirm(msg: &str) -> bool {
    win().confirm_with_message(msg).unwrap_or(false)
}
/// Objekt für t(…, vars)
fn vars(kv: &[(&str, JsValue)]) -> Object {
    let o = Object::new();
    for (k, v) in kv {
        let _ = Reflect::set(&o, &(*k).into(), v);
    }
    o
}
fn date_ok(d: &str) -> bool {
    !js_sys::Date::parse(d).is_nan()
}
fn locale_cmp(a: &str, b: &str) -> Ordering {
    js_sys::JsString::from(a).locale_compare(b, &Array::new(), &Object::new()).cmp(&0)
}
fn active_is(el: &HtmlElement) -> bool {
    doc().active_element().is_some_and(|a| &a == AsRef::<web_sys::Element>::as_ref(el))
}
/// Datum und Uhrzeit wie `toLocaleDateString() + " " + toLocaleTimeString([], {hour, minute: "2-digit"})`
fn fmt_date(iso: &JsValue) -> String {
    let d = js_sys::Date::new(iso);
    if d.get_time().is_nan() {
        return String::new();
    }
    let call = |name: &str, args: &Array| {
        Reflect::get(&d, &name.into())
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok())
            .and_then(|f| Reflect::apply(&f, &d, args).ok())
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    };
    let opts = vars(&[("hour", "2-digit".into()), ("minute", "2-digit".into())]);
    format!(
        "{} {}",
        call("toLocaleDateString", &Array::new()),
        call("toLocaleTimeString", &Array::of2(&Array::new(), &opts))
    )
}

/// host: Platte (stock.ts) und Programm – siehe stockPanel.ts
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
        jstr(&self.call("t", &[key.into(), vars(v).into()]))
    }
    fn log(&self, s: &str) {
        self.call("log", &[s.into()]);
    }
    fn stock(&self) -> JsValue {
        self.call("getStock", &[])
    }
    fn used(&self) -> bool {
        self.call("hasUsedArea", &[]).is_truthy()
    }
    fn mode(&self) -> String {
        jstr(&self.call("mode", &[]))
    }
    fn opts(&self) -> JsValue {
        get(&self.0, "stockOptions")
    }
    fn state(&self) -> JsValue {
        self.call("state", &[])
    }
    /// alle Reststücke aus dem Speicher (bereinigt)
    fn remnants(&self) -> Vec<Remnant> {
        let raw = win()
            .local_storage()
            .ok()
            .flatten()
            .and_then(|s| s.get_item(REM_KEY).ok().flatten())
            .unwrap_or_else(|| "[]".into());
        // JSON.parse des Browsers (gleiche Zahlen, gleiche Fehler), dann wie cleanRemnants
        let Ok(v) = js_sys::JSON::parse(&raw) else { return Vec::new() };
        let Some(s) = js_sys::JSON::stringify(&v).ok().and_then(|s| s.as_string()) else {
            return Vec::new();
        };
        serde_json::from_str::<Value>(&s)
            .map(|v| clean_remnants(&v, &date_ok))
            .unwrap_or_default()
    }
    fn mine(&self) -> Vec<Remnant> {
        let m = self.mode();
        self.remnants().into_iter().filter(|r| r.mode == m).collect()
    }
    fn picked(&self) -> Option<Remnant> {
        let v = by_id::<HtmlSelectElement>("rem-list")?.value();
        self.mine().into_iter().find(|r| r.name == v)
    }
}

fn store_remnants(list: &[Remnant]) -> bool {
    win()
        .local_storage()
        .ok()
        .flatten()
        .is_some_and(|s| s.set_item(REM_KEY, &to_json(list)).is_ok())
}

/// Reststück als JS-Objekt (für loadPlateSnapshot)
fn rem_js(r: &Remnant) -> JsValue {
    js_sys::JSON::parse(&r.to_json()).unwrap_or(JsValue::NULL)
}

fn refresh_remnants(h: &Host) {
    let Some(sel) = by_id::<HtmlSelectElement>("rem-list") else {
        return;
    };
    let keep = sel.value();
    let list = h.mine();
    let opts: Vec<Value> = if list.is_empty() {
        vec![json!({ "v": "", "l": h.t("rem.none") })]
    } else {
        list.iter()
            .map(|r| {
                let item = h.tv(
                    "rem.item",
                    &[
                        ("w", r.w.into()),
                        ("h", r.h.into()),
                        ("a", fixed(&JsValue::from_f64(free_area(r)), 2)),
                    ],
                );
                json!({ "v": r.name, "l": format!("{} · {}", r.name, item) })
            })
            .collect()
    };
    let _ = crate::jobw::mount_options(sel.clone().unchecked_into(), &Value::Array(opts).to_string());
    if list.iter().any(|r| r.name == keep) {
        sel.set_value(&keep);
    }
    for id in ["rem-load", "rem-delete"] {
        if let Some(b) = by_id::<HtmlButtonElement>(id) {
            b.set_disabled(list.is_empty());
        }
    }
}

fn refresh(h: &Host) {
    let s = h.stock();
    if let Some(st) = by_id::<HtmlElement>("stock-status") {
        let jobs: Array = get(&s, "jobs").dyn_into().unwrap_or_default();
        let last = (jobs.length() > 0).then(|| jobs.get(jobs.length() - 1));
        let txt = if h.used() {
            let mut t = h.tv(
                "stock.status",
                &[
                    ("w", get(&s, "w")),
                    ("h", get(&s, "h")),
                    ("p", fixed(&h.call("usedPercent", &[s.clone()]), 1)),
                    ("n", jobs.length().into()),
                ],
            );
            if let Some(l) = last.filter(|l| l.is_truthy()) {
                t += &format!(" · {}", fmt_date(&get(&l, "date")));
            }
            t
        } else {
            h.tv("stock.statusFree", &[("w", get(&s, "w")), ("h", get(&s, "h"))])
        };
        st.set_text_content(Some(&txt));
    }
    let thick = get(&s, "thick");
    for (id, v) in [
        ("stock-w", get(&s, "w")),
        ("stock-h", get(&s, "h")),
        ("stock-thick", if thick.is_truthy() { thick.clone() } else { "".into() }),
        ("stock-x", get(&s, "x")),
        ("stock-y", get(&s, "y")),
    ] {
        if let Some(i) = by_id::<HtmlInputElement>(id) {
            if !active_is(&i) {
                i.set_value(&jstr(&v));
            }
        }
    }
    if let Some(b) = by_id::<HtmlButtonElement>("stock-through") {
        b.set_disabled(!(thick.as_f64().unwrap_or(f64::NAN) > 0.0));
    }
    let o = h.opts();
    if let Some(i) = by_id::<HtmlInputElement>("stock-margin") {
        i.set_value(&jstr(&get(&o, "margin")));
    }
    if let Some(i) = by_id::<HtmlInputElement>("stock-show") {
        i.set_checked(get(&o, "show").is_truthy());
    }
    if let Some(i) = by_id::<HtmlInputElement>("stock-skip-used") {
        i.set_checked(get(&o, "skipUsed").is_truthy());
    }
    // auch ohne gespeicherten Schritt klickbar, solange etwas markiert ist: dann fragt der Knopf, ob alles frei werden soll
    if let Some(b) = by_id::<HtmlButtonElement>("stock-undo") {
        b.set_disabled(!get(&s, "undo").is_truthy() && !h.used());
    }
    refresh_remnants(h);
}

/// Versprechen abwarten (Fehler wie bei einem async-Klick in JS: nichts weiter)
async fn wait(p: JsValue) -> Option<JsValue> {
    wasm_bindgen_futures::JsFuture::from(p.dyn_into::<js_sys::Promise>().ok()?)
        .await
        .ok()
}

/// Wert eines Feldes als Zahl wie `parseFloat`
fn pf(id: &str) -> f64 {
    by_id::<HtmlInputElement>(id)
        .map(|i| js_sys::parse_float(&i.value()))
        .unwrap_or(f64::NAN)
}

/// Verdrahten. host: {t(key, vars?), log(s), state(), mode(), getStock(mode?, bed?), hasUsedArea(), usedPercent(s?),
/// newPlate(), undoLastMark(), markFromGcode(lines, label, width, upTo?, mode?, bed?), cutWidthFor(shapes),
/// setStockPose(p), newOwnPlate(w, h), resetPlate(), plateSnapshot(), loadPlateSnapshot(r, name), stockOptions,
/// saveStockOptions(), groupBounds(shapes), updateDimensionInputs(null), checkpoint(), redraw(), gcode(shapes) →
/// Versprechen {gcode, none}, place() (Auswahl auf freie Stelle), ask() (liegt die Platte noch drauf?)}
#[wasm_bindgen]
pub fn stock_panel_init(host: JsValue) -> Result<(), JsValue> {
    let h = Rc::new(Host(host));

    // ---- Reststücke ----
    {
        let h = h.clone();
        click("rem-save", move |_| {
            let inp = by_id::<HtmlInputElement>("rem-name");
            let name = crate::gcodelint::js_trim(&inp.as_ref().map(|i| i.value()).unwrap_or_default()).to_string();
            if name.is_empty() {
                h.log(&h.t("rem.needName"));
                if let Some(i) = &inp {
                    let _ = i.focus();
                }
                return;
            }
            let all = h.remnants();
            let mode = h.mode();
            if all.iter().any(|r| r.name == name && r.mode == mode)
                && !confirm(&h.tv("rem.confirmReplace", &[("name", name.as_str().into())]))
            {
                return;
            }
            let snap: Value = js_sys::JSON::stringify(&h.call("plateSnapshot", &[]))
                .ok()
                .and_then(|s| s.as_string())
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(Value::Null);
            if !snap.is_object() {
                h.log(&h.t("rust.missing"));
                return;
            }
            let mut r = json!({ "name": name, "mode": mode });
            if let (Some(o), Some(sn)) = (r.as_object_mut(), snap.as_object()) {
                for (k, v) in sn {
                    o.insert(k.clone(), v.clone());
                }
                o.insert("date".into(), Value::String(js_sys::Date::new_0().to_iso_string().into()));
            }
            let Some(next) = put_remnant(&all, &r, &date_ok, &locale_cmp) else {
                h.log(&h.t("rem.full"));
                return;
            };
            if !store_remnants(&next) {
                h.log(&h.t("rem.full"));
                return;
            }
            if let Some(i) = &inp {
                i.set_value("");
            }
            refresh_remnants(&h);
            if let Some(sel) = by_id::<HtmlSelectElement>("rem-list") {
                sel.set_value(&name);
            }
            h.log(&h.tv("rem.saved", &[("name", name.as_str().into())]));
        });
    }
    {
        let h = h.clone();
        click("rem-load", move |_| {
            let Some(r) = h.picked() else { return };
            if h.used() && !confirm(&h.tv("rem.confirmLoad", &[("name", r.name.as_str().into())])) {
                return;
            }
            if !h.call("loadPlateSnapshot", &[rem_js(&r), r.name.as_str().into()]).is_truthy() {
                h.log(&h.tv("rem.bad", &[("name", r.name.as_str().into())]));
                return;
            }
            h.log(&h.tv(
                "rem.loaded",
                &[
                    ("name", r.name.as_str().into()),
                    ("w", r.w.into()),
                    ("h", r.h.into()),
                    ("p", fixed(&JsValue::from_f64(r.percent), 1)),
                ],
            ));
        });
    }
    {
        let h = h.clone();
        click("rem-delete", move |_| {
            let Some(r) = h.picked() else { return };
            if !confirm(&h.tv("rem.confirmDelete", &[("name", r.name.as_str().into())])) {
                return;
            }
            store_remnants(&drop_remnant(&h.remnants(), &r.name, &r.mode));
            refresh_remnants(&h);
            h.log(&h.tv("rem.deleted", &[("name", r.name.as_str().into())]));
        });
    }

    // ---- Größe ----
    let resize = {
        let h = h.clone();
        Rc::new(move || {
            let (w, hh) = (pf("stock-w"), pf("stock-h"));
            let s = h.stock();
            if !(w > 0.0 && hh > 0.0) || (w == num(&s, "w") && hh == num(&s, "h")) {
                refresh(&h);
                return;
            }
            if h.used() && !confirm(&h.t("stock.confirmResize")) {
                refresh(&h);
                return;
            }
            h.call("newOwnPlate", &[w.into(), hh.into()]);
            h.log(&h.tv("stock.resized", &[("w", w.into()), ("h", hh.into())]));
        })
    };
    // ---- Dicke und Lage (die verbrauchte Fläche bleibt) ----
    for (id, key) in [("stock-thick", "thick"), ("stock-x", "x"), ("stock-y", "y")] {
        let Some(inp) = by_id::<HtmlInputElement>(id) else { continue };
        let (h, inp2) = (h.clone(), inp.clone());
        on(&inp, "change", move |_: web_sys::Event| {
            let raw = crate::gcodelint::js_trim(&inp2.value()).to_string();
            let v = if raw.is_empty() { 0.0 } else { js_sys::parse_float(&raw) };
            if v.is_finite() {
                // Math.max(0, v): -0 wird 0
                let v = if key == "thick" {
                    if v > 0.0 {
                        v
                    } else {
                        0.0
                    }
                } else {
                    v
                };
                h.call("setStockPose", &[vars(&[(key, v.into())]).into()]);
            }
            refresh(&h);
        });
    }
    {
        let h = h.clone();
        click("stock-fit", move |_| {
            let shapes: Array = get(&h.state(), "shapes").dyn_into().unwrap_or_default();
            let free: Array = shapes.iter().filter(|sh| !get(sh, "keepOut").is_truthy()).collect();
            let b = h.call("groupBounds", &[free.into()]);
            if !b.is_truthy() {
                h.log(&h.t("gcw.noObjects"));
                return;
            }
            if h.used() && !confirm(&h.t("stock.confirmResize")) {
                return;
            }
            let mm = |v: f64| js_round((v / MM_TO_PIXEL) * 100.0) / 100.0;
            let (x, y) = (mm(num(&b, "minX")), mm(num(&b, "minY")));
            let (w, hh) = (mm(num(&b, "maxX")) - x, mm(num(&b, "maxY")) - y);
            if !(w > 0.0 && hh > 0.0) {
                return;
            }
            h.call(
                "newOwnPlate",
                &[(js_round(w * 100.0) / 100.0).into(), (js_round(hh * 100.0) / 100.0).into()],
            );
            h.call("setStockPose", &[vars(&[("x", x.into()), ("y", y.into())]).into()]);
            let s = h.stock();
            h.log(&h.tv("stock.resized", &[("w", get(&s, "w")), ("h", get(&s, "h"))]));
        });
    }
    {
        let h = h.clone();
        click("stock-reset", move |_| {
            if h.used() && !confirm(&h.t("stock.confirmNew")) {
                return;
            }
            h.call("resetPlate", &[]);
            let s = h.stock();
            h.log(&h.tv("stock.resized", &[("w", get(&s, "w")), ("h", get(&s, "h"))]));
        });
    }
    {
        let h = h.clone();
        click("stock-through", move |_| {
            let (st, s) = (h.state(), h.stock());
            let ids: Array = get(&st, "selectedShapeIds").dyn_into().unwrap_or_default();
            let shapes: Array = get(&st, "shapes").dyn_into().unwrap_or_default();
            let sel: Vec<JsValue> = shapes
                .iter()
                .filter(|sh| {
                    ids.includes(&get(sh, "id"), 0)
                        && !get(sh, "keepOut").is_truthy()
                        && get(sh, "type").as_string().as_deref() != Some("image")
                })
                .collect();
            if sel.is_empty() {
                h.log(&h.t("stock.throughSelect"));
                return;
            }
            let thick = num(&s, "thick");
            if !(thick > 0.0) {
                return;
            }
            for sh in &sel {
                let _ = Reflect::set(sh, &"millingDepth".into(), &JsValue::from_f64(-thick));
            }
            h.call("updateDimensionInputs", &[JsValue::NULL]);
            h.call("checkpoint", &[]);
            h.call("redraw", &[]);
            h.log(&h.tv("stock.throughDone", &[("n", sel.len().into()), ("t", get(&s, "thick"))]));
        });
    }
    for id in ["stock-w", "stock-h"] {
        if let Some(i) = by_id::<HtmlInputElement>(id) {
            let resize = resize.clone();
            on(&i, "change", move |_: web_sys::Event| resize());
        }
    }
    if let Some(i) = by_id::<HtmlInputElement>("stock-margin") {
        let (h, i2) = (h.clone(), i.clone());
        on(&i, "change", move |_: web_sys::Event| {
            let v = js_sys::parse_float(&i2.value());
            let o = h.opts();
            if v.is_finite() && v >= 0.0 {
                let _ = Reflect::set(&o, &"margin".into(), &v.into());
            }
            h.call("saveStockOptions", &[]);
        });
    }
    for (id, key) in [("stock-show", "show"), ("stock-skip-used", "skipUsed")] {
        let Some(i) = by_id::<HtmlInputElement>(id) else { continue };
        let (h, i2) = (h.clone(), i.clone());
        on(&i, "change", move |_: web_sys::Event| {
            let _ = Reflect::set(&h.opts(), &key.into(), &i2.checked().into());
            h.call("saveStockOptions", &[]);
        });
    }

    // ---- Knöpfe ----
    {
        let h = h.clone();
        click("stock-mark", move |_| {
            let h = h.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let shapes = get(&h.state(), "shapes");
                if get(&shapes, "length").as_f64().unwrap_or(0.0) == 0.0 {
                    h.log(&h.t("gcw.noObjects"));
                    return;
                }
                let Some(res) = wait(h.call("gcode", &[shapes.clone()])).await else {
                    return;
                };
                let g = get(&res, "gcode");
                if !g.is_truthy() {
                    h.log(&jstr(&get(&res, "none")));
                    return;
                }
                let lines = js_sys::JsString::from(jstr(&g)).split("\n");
                let width = h.call("cutWidthFor", &[shapes]);
                let Some(added) = wait(h.call("markFromGcode", &[lines.into(), h.t("stock.designLabel").into(), width])).await else {
                    return;
                };
                let total = fixed(&h.call("usedPercent", &[]), 1);
                h.log(&h.tv("stock.marked", &[("p", fixed(&added, 1)), ("total", total)]));
            });
        });
    }
    {
        let h = h.clone();
        click("stock-undo", move |_| {
            if h.call("undoLastMark", &[]).is_truthy() {
                h.log(&h.t("stock.undone"));
                return;
            }
            // ältere Markierungen ohne gespeicherten Schritt: nur ganz freigeben geht
            if h.used() && confirm(&h.t("stock.undoAllConfirm")) {
                h.call("newPlate", &[]);
                h.log(&h.t("stock.newDone"));
                return;
            }
            if !h.used() {
                h.log(&h.t("stock.undoNone"));
            }
        });
    }
    {
        let h = h.clone();
        click("stock-new", move |_| {
            if h.used() && !confirm(&h.t("stock.confirmNew")) {
                return;
            }
            h.call("newPlate", &[]);
            h.log(&h.t("stock.newDone"));
        });
    }
    {
        let h = h.clone();
        click("btn-place-free", move |_| {
            h.call("place", &[]);
        });
    }

    // ---- Job an der Maschine fertig → Fläche markieren ----
    {
        let h = h.clone();
        on(&win(), "cnc-job-done", move |e: web_sys::CustomEvent| {
            let d = e.detail();
            let d = if d.is_truthy() { d } else { Object::new().into() };
            let lines = get(&d, "lines");
            if !lines.is_truthy() || !get(&lines, "length").is_truthy() {
                return;
            }
            if get(&d, "simulated").is_truthy() {
                h.log(&h.t("stock.demoNotMarked"));
                return;
            }
            let st = h.state();
            let shapes = if st.is_truthy() { get(&st, "shapes") } else { JsValue::UNDEFINED };
            let width = h.call("cutWidthFor", &[if shapes.is_truthy() { shapes } else { Array::new().into() }]);
            let (mode, bed) = (get(&d, "mode"), get(&d, "bed"));
            let label = get(&d, "label");
            let label = if label.is_truthy() { jstr(&label) } else { "Job".to_string() };
            let h = h.clone();
            if get(&d, "aborted").is_truthy() {
                let line = get(&d, "line");
                let total = get(&lines, "length");
                if !(line.as_f64().unwrap_or(f64::NAN) > 0.0
                    && confirm(&h.tv("stock.confirmPartial", &[("n", line.clone()), ("total", total)])))
                {
                    return;
                }
                let label = format!("{} ({})", label, h.t("stock.partial"));
                wasm_bindgen_futures::spawn_local(async move {
                    let p = h.call("markFromGcode", &[lines, label.into(), width, line, mode.clone(), bed.clone()]);
                    let Some(added) = wait(p).await else { return };
                    let total = fixed(&h.call("usedPercent", &[h.call("getStock", &[mode, bed])]), 1);
                    h.log(&h.tv("stock.marked", &[("p", fixed(&added, 1)), ("total", total)]));
                });
                return;
            }
            wasm_bindgen_futures::spawn_local(async move {
                let p = h.call(
                    "markFromGcode",
                    &[lines, label.into(), width, f64::INFINITY.into(), mode.clone(), bed.clone()],
                );
                let Some(added) = wait(p).await else { return };
                let total = fixed(&h.call("usedPercent", &[h.call("getStock", &[mode, bed])]), 1);
                h.log(&h.tv("stock.markedJob", &[("p", fixed(&added, 1)), ("total", total)]));
            });
        });
    }

    for name in [STOCK_CHANGED, "cnc-language-changed"] {
        let h = h.clone();
        on(&win(), name, move |_: web_sys::Event| refresh(&h));
    }
    {
        let h = h.clone();
        on(&win(), MODE_CHANGED, move |_: web_sys::Event| {
            refresh(&h);
            h.call("ask", &[]);
        });
    }
    refresh(&h);
    // Beim Start fragen (kurz warten, bis alles gezeichnet ist)
    {
        let h = h.clone();
        let f = Closure::once_into_js(move || {
            h.call("ask", &[]);
        });
        let _ = win().set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 400);
    }
    Ok(())
}
