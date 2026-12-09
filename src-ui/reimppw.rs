//! ZEICHNUNG NEU EINLESEN – BEDIENUNG ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/reimportPanel.ts`:
//! Auswahl der Zeichnung, Fenster mit dem, was sich ändern würde (geändert, neu, weg, unklar, gleich), Klicks darauf,
//! Häkchen und Zuordnungen, „Zeichnung aktualisieren“ und die Farben auf der Zeichenfläche.
//! Planen und Ausführen rechnet weiter Rust (reimport.rs) über `makePlan`/`applyInRust`; Inhalt zeichnet `reimpw.rs`.
//! Datei- und Ebenennamen sind fremder Text: nur als Text bzw. mit `esc`. Hier wird nichts an die Maschine geschickt.
use js_sys::{Array, Function, Map, Object, Reflect, Set};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{Element, HtmlElement};

const COL_CHANGED: &str = "#ffa53a";
const COL_NEW: &str = "#34d17b";
const COL_GONE: &str = "#ff5a5a";
const COL_UNCLEAR: &str = "#b48cff";
/// 3D-Modelle werden nach jeder Änderung in andere Dreiecke geschnitten
const MESH_TOL: f64 = 0.1;
const MAX_ROWS: u32 = 80;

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
fn geti(o: &JsValue, i: &JsValue) -> JsValue {
    get(o, &jstr(i))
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
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}
fn mcall(o: &JsValue, name: &str, args: &[JsValue]) -> JsValue {
    mtry(o, name, args).unwrap_or(JsValue::UNDEFINED)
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
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
/// `String(v)` für Schlüssel wie `cluster + "|" + nu`
fn key(a: &JsValue, b: &JsValue) -> String {
    format!("{}|{}", jstr(a), jstr(b))
}
fn json(v: &JsValue) -> String {
    js_sys::JSON::stringify(v).map(String::from).unwrap_or_default()
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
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
    fn k(&self) -> f64 {
        num(&get(&self.0, "K"))
    }
    fn short(&self, v: f64, d: i32) -> JsValue {
        self.call("fmtLenShort", &[v.into(), d.into()])
    }
    fn unit_name(&self) -> JsValue {
        self.call("unitName", &[])
    }
}

struct Re {
    h: Host,
    inp: RefCell<JsValue>,
    panel: RefCell<JsValue>,
    plan: RefCell<JsValue>,
    ch: RefCell<JsValue>,
    sheets: RefCell<Array>,
    sig: RefCell<String>,
    unit: RefCell<String>,
    /// Eintrag unter der Maus / angeklickt
    hot: Cell<f64>,
    placed: RefCell<Map>,
    cand_no: RefCell<Map>,
    plan_run: Cell<u32>,
    planning: Cell<i32>,
    later: RefCell<JsValue>,
}

impl Re {
    fn inp(&self) -> JsValue {
        self.inp.borrow().clone()
    }
    fn panel(&self) -> JsValue {
        self.panel.borrow().clone()
    }
    fn plan(&self) -> JsValue {
        self.plan.borrow().clone()
    }
    fn ch(&self) -> JsValue {
        self.ch.borrow().clone()
    }
    fn sheets(&self) -> Array {
        self.sheets.borrow().clone()
    }
    fn set_of(&self, name: &str) -> Set {
        get(&self.ch(), name).unchecked_into()
    }
    fn signature(&self, l: &Array) -> String {
        let out: Array = l
            .iter()
            .map(|x| JsValue::from(Array::of3(&get(&x, "bed"), &get(&x, "hidden"), &get(&x, "shapes"))))
            .collect();
        json(&out)
    }
    fn redraw_inp(&self) {
        let inp = self.inp();
        if inp.is_truthy() {
            mcall(&inp, "redraw", &[]);
        }
    }

    fn place(&self, cluster: &JsValue, nu: &JsValue) -> JsValue {
        let k = JsValue::from(key(cluster, nu));
        let s = self.placed.borrow().get(&k);
        if s.is_truthy() {
            return s;
        }
        let s = self.h.call("placedShape", &[self.plan(), cluster.clone(), nu.clone()]);
        // ohne Antwort aus Rust nichts merken (beim nächsten Bild noch einmal fragen)
        if s.is_truthy() {
            self.placed.borrow().set(&k, &s);
        }
        s
    }

    /// neu planen; false = inzwischen ein neuerer Plan unterwegs oder das Fenster zu
    async fn compute(self: &Rc<Self>, keep: bool) -> bool {
        let h = &self.h;
        self.plan_run.set(self.plan_run.get() + 1);
        let my = self.plan_run.get();
        let lists = arr(h.call("sheetLists", &[]));
        let inp = self.inp();
        let opt = obj(&[("source", get(&inp, "source")), ("unit", self.unit.borrow().as_str().into())]);
        if get(&inp, "mesh").is_truthy() {
            set(&opt, "tol", &MESH_TOL.into());
        }
        self.planning.set(self.planning.get() + 1);
        let pr = h.call("makePlan", &[lists.clone().into(), get(&inp, "shapes"), opt]);
        let fresh = JsFuture::from(pr.unchecked_into::<js_sys::Promise>()).await;
        self.planning.set(self.planning.get() - 1);
        let Ok(fresh) = fresh else {
            return false;
        };
        if my != self.plan_run.get() || !self.inp().is_truthy() {
            return false;
        }
        let (old_plan, old_ch, old_sheets) = (self.plan(), self.ch(), self.sheets());
        let cluster_key = |p: &JsValue, l: &Array, i: &JsValue| -> String {
            let c = geti(&get(p, "clusters"), i);
            let x = if c.is_truthy() { geti(l, &get(&c, "list")) } else { c.clone() };
            if !x.is_truthy() {
                return String::new();
            }
            let a = Array::of2(&get(&x, "bed"), &get(&x, "side"));
            for id in arr(get(&c, "ids")).iter() {
                a.push(&id);
            }
            String::from(a.join("|"))
        };
        *self.sheets.borrow_mut() = lists.clone();
        *self.sig.borrow_mut() = self.signature(&lists);
        *self.plan.borrow_mut() = fresh.clone();
        let ch = h.call("defaultChoices", &[fresh.clone()]);
        *self.ch.borrow_mut() = ch.clone();
        let plan = fresh;
        if keep && old_plan.is_truthy() && old_ch.is_truthy() {
            // was gewählt war, bleibt, soweit es das noch gibt
            for k in ["changed", "added", "gone", "openNew"] {
                set(&ch, k, &get(&old_ch, k));
            }
            let item_key = |p: &JsValue, l: &Array, i: &JsValue| -> String {
                let old_id = get(i, "oldId");
                let mid = if old_id.is_null() || old_id.is_undefined() {
                    cluster_key(p, l, &get(i, "cluster"))
                } else {
                    jstr(&old_id)
                };
                let last = if old_id.is_truthy() { String::new() } else { jstr(&get(i, "nu")) };
                format!("{}|{mid}|{last}", jstr(&get(i, "kind")))
            };
            let old_off: Set = get(&old_ch, "off").unchecked_into();
            let off: std::collections::HashSet<String> = arr(get(&old_plan, "items"))
                .iter()
                .filter(|i| old_off.has(&get(i, "id")))
                .map(|i| item_key(&old_plan, &old_sheets, &i))
                .collect();
            let ch_off: Set = get(&ch, "off").unchecked_into();
            for i in arr(get(&plan, "items")).iter() {
                if off.contains(&item_key(&plan, &lists, &i)) {
                    ch_off.add(&get(&i, "id"));
                }
            }
            let old_skip: Set = get(&old_ch, "skip").unchecked_into();
            let mut skipped = std::collections::HashSet::new();
            old_skip.for_each(&mut |v, _, _| {
                skipped.insert(cluster_key(&old_plan, &old_sheets, &v));
            });
            let ch_skip: Set = get(&ch, "skip").unchecked_into();
            for i in 0..arr(get(&plan, "clusters")).length() {
                if skipped.contains(&cluster_key(&plan, &lists, &i.into())) {
                    ch_skip.add(&i.into());
                }
            }
            let old_unclear: Map = get(&old_ch, "unclear").unchecked_into();
            let ch_unclear: Map = get(&ch, "unclear").unchecked_into();
            let old_items = arr(get(&old_plan, "items"));
            for i in arr(get(&plan, "items")).iter() {
                if jstr(&get(&i, "kind")) != "unclear" {
                    continue;
                }
                let was = old_items
                    .iter()
                    .find(|x| jstr(&get(x, "kind")) == "unclear" && get(x, "oldId") == get(&i, "oldId"));
                let v = match was {
                    Some(w) => old_unclear.get(&get(&w, "id")),
                    None => JsValue::UNDEFINED,
                };
                let cands = get(&i, "cands");
                let has = !v.is_undefined() && cands.is_truthy() && arr(cands).includes(&v, 0);
                if v.as_string().as_deref() == Some("gone") || has {
                    ch_unclear.set(&get(&i, "id"), &v);
                }
            }
        }
        *self.placed.borrow_mut() = Map::new();
        let cand = Map::new();
        for i in arr(get(&plan, "items")).iter() {
            if jstr(&get(&i, "kind")) != "unclear" {
                continue;
            }
            for c in arr(get(&i, "cands")).iter() {
                let k = JsValue::from(key(&get(&i, "cluster"), &c));
                if !cand.has(&k) {
                    cand.set(&k, &(cand.size() as f64 + 1.0).into());
                }
            }
        }
        *self.cand_no.borrow_mut() = cand;
        self.hot.set(-1.0);
        true
    }

    /// Wurde die Zeichnung seit dem Plan geändert? Dann neu planen
    async fn refresh_if_stale(self: &Rc<Self>) -> bool {
        if !self.inp().is_truthy() || !self.panel().is_truthy() || self.planning.get() != 0 {
            return false;
        }
        if self.signature(&arr(self.h.call("sheetLists", &[]))) == *self.sig.borrow() {
            return false;
        }
        if !self.compute(true).await || !self.panel().is_truthy() {
            return false;
        }
        if !arr(get(&self.plan(), "items")).iter().any(|i| get(&i, "oldId").is_truthy()) {
            mcall(&self.panel(), "close", &[]);
            return true;
        }
        self.render();
        true
    }

    fn old_of(&self, i: &JsValue) -> JsValue {
        let l = geti(&self.sheets(), &get(i, "list"));
        let id = get(i, "oldId");
        arr(get(&l, "shapes"))
            .iter()
            .find(|s| get(s, "id") == id)
            .unwrap_or(JsValue::UNDEFINED)
    }

    /// „Kreis Ø 5 mm“, „Kontur 40 × 20 mm“
    fn name_of(&self, s: &JsValue, i: Option<&JsValue>) -> String {
        let h = &self.h;
        if !s.is_truthy() {
            return String::new();
        }
        let circle = jstr(&get(s, "type")) == "circle";
        let closed = h.call("isClosedShape", &[s.clone()]).is_truthy();
        let ck = if closed { "reimp.s.closed" } else { "reimp.s.open" };
        if let Some(i) = i {
            let b = get(i, "box");
            if b.is_truthy() && !circle {
                return h.tv(
                    ck,
                    &[
                        ("w", h.short(num(&get(&b, "0")), 2)),
                        ("h", h.short(num(&get(&b, "1")), 2)),
                        ("u", h.unit_name()),
                    ],
                );
            }
        }
        if circle {
            return h.tv(
                "reimp.s.circle",
                &[("d", h.short((2.0 * num(&get(s, "w")).abs()) / h.k(), 2)), ("u", h.unit_name())],
            );
        }
        let b = h.call("shapeBounds", &[s.clone()]);
        let (w, hh) = if b.is_truthy() {
            (
                h.short((num(&get(&b, "maxX")) - num(&get(&b, "minX"))) / h.k(), 2),
                h.short((num(&get(&b, "maxY")) - num(&get(&b, "minY"))) / h.k(), 2),
            )
        } else {
            ("".into(), "".into())
        };
        h.tv(ck, &[("w", w), ("h", hh), ("u", h.unit_name())])
    }
    fn pos_of(&self, s: &JsValue) -> String {
        let h = &self.h;
        let b = if s.is_truthy() {
            h.call("shapeBounds", &[s.clone()])
        } else {
            JsValue::UNDEFINED
        };
        if !b.is_truthy() {
            return String::new();
        }
        let k = h.k();
        h.tv(
            "reimp.at",
            &[
                ("x", h.short((num(&get(&b, "minX")) + num(&get(&b, "maxX"))) / 2.0 / k, 1)),
                ("y", h.short((num(&get(&b, "minY")) + num(&get(&b, "maxY"))) / 2.0 / k, 1)),
            ],
        )
    }
    fn what_of(&self, i: &JsValue) -> String {
        let h = &self.h;
        let mut a: Vec<String> = Vec::new();
        let pair = |w: f64, hh: f64| format!("{} × {}", jstr(&h.short(w, 2)), jstr(&h.short(hh, 2)));
        let round = jstr(&get(&self.old_of(i), "type")) == "circle";
        let (size, bx) = (get(i, "size"), get(i, "box"));
        let resized = !round && size.is_truthy() && bx.is_truthy();
        let n = |v: &JsValue, k: &str| num(&get(v, k));
        if resized {
            a.push(h.tv(
                "reimp.w.size",
                &[
                    ("a", pair(n(&bx, "0"), n(&bx, "1")).into()),
                    ("b", pair(n(&bx, "2"), n(&bx, "3")).into()),
                    ("u", h.unit_name()),
                ],
            ));
        } else if size.is_truthy() {
            a.push(h.tv(
                "reimp.w.size",
                &[
                    ("a", h.short(n(&size, "0"), 2)),
                    ("b", h.short(n(&size, "1"), 2)),
                    ("u", h.unit_name()),
                ],
            ));
        }
        // eine Kontur, die auf einer Seite gewachsen ist, hat eine andere Mitte: das ist kein Verschieben
        let moved = get(i, "moved");
        if !moved.is_undefined() && !resized {
            a.push(h.tv("reimp.w.moved", &[("d", h.call("fmtLenU", &[moved, 2.into()]))]));
        }
        let depth = get(i, "depth");
        if depth.is_truthy() {
            a.push(h.tv(
                "reimp.w.depth",
                &[
                    ("a", h.short(n(&depth, "0"), 2)),
                    ("b", h.short(n(&depth, "1"), 2)),
                    ("u", h.unit_name()),
                ],
            ));
        }
        let kind = jstr(&get(i, "kind"));
        if kind == "changed" && a.is_empty() {
            a.push(h.t("reimp.w.form"));
        }
        if kind == "new" && get(i, "part").is_truthy() {
            a.push(h.t("reimp.w.part"));
        }
        a.join(", ")
    }
    fn place_name(&self, l: &JsValue) -> String {
        let h = &self.h;
        let side = get(l, "side");
        let extra = if side.is_truthy() {
            format!(" · {}", h.t(if jstr(&side) == "front" { "two.front" } else { "two.back" }))
        } else {
            String::new()
        };
        format!("{}{extra}", jstr(&h.call("bedName", &[get(l, "bed")])))
    }

    // ------------------------------------------------------------ Fenster

    async fn open_panel(self: &Rc<Self>, o: JsValue) {
        let h = &self.h;
        let p = self.panel();
        if p.is_truthy() {
            mcall(&p, "close", &[]);
        }
        *self.inp.borrow_mut() = o.clone();
        *self.unit.borrow_mut() = "before".into();
        *self.ch.borrow_mut() = JsValue::NULL;
        *self.plan.borrow_mut() = JsValue::NULL;
        if !self.compute(false).await || self.inp() != o {
            return;
        }
        if !arr(get(&self.plan(), "items")).iter().any(|i| get(&i, "oldId").is_truthy()) {
            mcall(&o, "log", &[h.t("reimp.none").into()]);
            *self.inp.borrow_mut() = JsValue::NULL;
            return;
        }
        let me = self.clone();
        let on_ok = Closure::<dyn Fn() -> JsValue>::new(move || {
            let m = me.clone();
            wasm_bindgen_futures::future_to_promise(async move { Ok(JsValue::from_bool(m.apply().await)) }).into()
        })
        .into_js_value();
        let me = self.clone();
        let on_close = Closure::<dyn Fn()>::new(move || {
            *me.panel.borrow_mut() = JsValue::NULL;
            *me.inp.borrow_mut() = JsValue::NULL;
            *me.plan.borrow_mut() = JsValue::NULL;
            *me.ch.borrow_mut() = JsValue::NULL;
            *me.sheets.borrow_mut() = Array::new();
            *me.placed.borrow_mut() = Map::new();
            let w = web_sys::window().unwrap();
            let f = me.later.borrow().clone();
            for e in ["mouseup", "keyup", "click"] {
                let _ = w.remove_event_listener_with_callback_and_bool(e, f.unchecked_ref(), true);
            }
        })
        .into_js_value();
        let noop = Closure::<dyn Fn()>::new(|| {}).into_js_value();
        let opts = obj(&[
            ("id", "reimport-panel".into()),
            ("ico", "reimport".into()),
            ("title", h.t("reimp.title").into()),
            ("ok", format!("✔ {}", h.t("reimp.apply")).into()),
            ("redraw", get(&o, "redraw")),
            (
                "body",
                r#"<div id="ri-body" style="display:flex;flex-direction:column;gap:9px;font-size:0.82rem;"></div>"#.into(),
            ),
            ("rust", obj(&[("body", "reimport".into()), ("data", Object::new().into())])),
            ("onChange", noop),
            ("onOk", on_ok),
            ("onClose", on_close),
        ]);
        let p = h.call("openToolPanel", &[opts]);
        *self.panel.borrow_mut() = p.clone();
        let w = web_sys::window().unwrap();
        let f = self.later.borrow().clone();
        for e in ["mouseup", "keyup", "click"] {
            let _ = w.add_event_listener_with_callback_and_bool(e, f.unchecked_ref(), true);
        }
        let Some(body) = get(&p, "el")
            .dyn_into::<Element>()
            .ok()
            .and_then(|e| e.query_selector("#ri-body").ok().flatten())
        else {
            return;
        };
        let me = self.clone();
        on(&body, "change", move |e: web_sys::Event| me.on_change(e));
        let me = self.clone();
        on(&body, "click", move |e: web_sys::MouseEvent| {
            let Some(el) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            let Some(el) = el.closest("[data-show],[data-cshow],[data-new]").ok().flatten() else {
                return;
            };
            if !me.plan().is_truthy() {
                return;
            }
            if el.has_attribute("data-new") {
                let f = get(&me.inp(), "asNew");
                let p = me.panel();
                if p.is_truthy() {
                    mcall(&p, "close", &[]);
                }
                if let Ok(f) = f.dyn_into::<Function>() {
                    let _ = f.call0(&JsValue::NULL);
                }
                return;
            }
            let m = me.clone();
            spawn_local(async move {
                if let Some(id) = el.get_attribute("data-show") {
                    let id = num(&id.into());
                    let it = arr(get(&m.plan(), "items")).iter().find(|i| num(&get(i, "id")) == id);
                    m.show(it).await;
                }
                if let Some(c) = el.get_attribute("data-cshow") {
                    m.show_cluster(num(&c.into())).await;
                }
                m.redraw_inp();
            });
        });
        self.render();
        mcall(&o, "redraw", &[]);
    }

    fn on_change(self: &Rc<Self>, e: web_sys::Event) {
        // Häkchen (input) oder Auswahl-Liste (select): beide über ihre Eigenschaften lesen
        let Some(el) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let (ch, plan) = (self.ch(), self.plan());
        if !ch.is_truthy() || !plan.is_truthy() {
            return;
        }
        let is_on = get(&el, "checked").is_truthy();
        let checked: JsValue = is_on.into();
        let attr = |k: &str| el.get_attribute(&format!("data-{k}"));
        match attr("kind").as_deref() {
            Some("changed") => set(&ch, "changed", &checked),
            Some("new") => set(&ch, "added", &checked),
            Some("gone") => set(&ch, "gone", &checked),
            _ => {}
        }
        if attr("open").is_some() {
            set(&ch, "openNew", &checked);
        }
        if let Some(c) = attr("cluster") {
            let s = self.set_of("skip");
            let v = JsValue::from(num(&c.into()));
            if is_on {
                s.delete(&v);
            } else {
                s.add(&v);
            }
        }
        if let Some(c) = attr("one") {
            let s = self.set_of("off");
            let v = JsValue::from(num(&c.into()));
            if is_on {
                s.delete(&v);
            } else {
                s.add(&v);
            }
        }
        let item = attr("item");
        let unit = attr("unit");
        if item.is_none() && unit.is_none() {
            self.render();
            self.redraw_inp();
            return;
        }
        let me = self.clone();
        let value = jstr(&get(&el, "value"));
        spawn_local(async move {
            if let Some(it) = item {
                let id = num(&it.into());
                let m: Map = get(&me.ch(), "unclear").unchecked_into();
                if value.is_empty() {
                    m.delete(&id.into());
                } else {
                    let v: JsValue = if value == "gone" {
                        "gone".into()
                    } else {
                        num(&value.clone().into()).into()
                    };
                    m.set(&id.into(), &v);
                }
                let found = arr(get(&me.plan(), "items")).iter().find(|i| num(&get(i, "id")) == id);
                me.show(found).await;
            }
            if unit.is_some() {
                *me.unit.borrow_mut() = if value == "file" { "file".into() } else { "before".into() };
                if !me.compute(true).await {
                    return;
                }
            }
            me.render();
            me.redraw_inp();
        });
    }

    fn go_to(&self, l: &JsValue) {
        let h = &self.h;
        if num(&get(l, "bed")) != num(&h.call("activeBed", &[])) {
            h.call("switchBed", &[get(l, "bed")]);
        }
        let side = get(l, "side");
        if side.is_truthy() && jstr(&h.call("viewSide", &[])) != jstr(&side) {
            h.call("showSide", &[side]);
        }
        // die Listen wurden getauscht, nicht geändert
        if self.inp().is_truthy() {
            let l = arr(h.call("sheetLists", &[]));
            *self.sig.borrow_mut() = self.signature(&l);
            *self.sheets.borrow_mut() = l;
        }
    }

    /// Eintrag zeigen: sein Bett, seine Form gewählt
    async fn show(self: &Rc<Self>, i: Option<JsValue>) {
        let Some(mut i) = i else {
            return;
        };
        let sheets = self.sheets();
        let l = geti(&sheets, &get(&i, "list"));
        let (bed, side) = (get(&l, "bed"), get(&l, "side"));
        let before = sheets;
        self.go_to(&l);
        // nach dem Wechsel kann die Reihenfolge der Listen anders sein (gezeigte Seite zuerst): dann neu planen
        let now = self.sheets();
        let differs = before.iter().enumerate().any(|(k, b)| {
            let n = now.get(k as u32);
            get(&b, "bed") != get(&n, "bed") || get(&b, "side") != get(&n, "side")
        });
        if differs {
            let (id, nu) = (get(&i, "oldId"), get(&i, "nu"));
            if !self.compute(true).await {
                return;
            }
            self.render();
            let sh = self.sheets();
            let found = arr(get(&self.plan(), "items")).iter().find(|x| {
                if id.is_truthy() {
                    get(x, "oldId") == id
                } else {
                    let xl = geti(&sh, &get(x, "list"));
                    get(x, "nu") == nu && get(&xl, "bed") == bed && get(&xl, "side") == side
                }
            });
            let Some(f) = found else {
                return;
            };
            i = f;
        }
        self.hot.set(num(&get(&i, "id")));
        let old = get(&i, "oldId");
        let sel: Array = if old.is_truthy() { Array::of1(&old) } else { Array::new() };
        set(&self.h.call("app", &[]), "selectedShapeIds", &sel);
        self.h.call("updateDims", &[]);
    }

    async fn show_cluster(self: &Rc<Self>, c: f64) {
        let cl = geti(&get(&self.plan(), "clusters"), &c.into());
        if !cl.is_truthy() {
            return;
        }
        let ids = arr(get(&cl, "ids"));
        self.go_to(&geti(&self.sheets(), &get(&cl, "list")));
        if !self.compute(true).await {
            return;
        }
        self.render();
        let st = self.h.call("app", &[]);
        let sel: Array = arr(get(&st, "shapes"))
            .iter()
            .filter(|s| ids.includes(&get(s, "id"), 0))
            .map(|s| get(&s, "id"))
            .collect();
        set(&st, "selectedShapeIds", &sel);
        self.h.call("updateDims", &[]);
    }

    fn counts(&self, only: Option<&dyn Fn(&JsValue) -> bool>) -> JsValue {
        let p = self.plan();
        match only {
            None => self.h.call("countKinds", &[p]),
            Some(f) => {
                let items: Array = arr(get(&p, "items")).iter().filter(|i| f(i)).collect();
                self.h.call("countKinds", &[obj(&[("items", items.into())])])
            }
        }
    }

    /// Bausteine des Fensters (wie `blocks` in reimportPanel.ts), als JS-Liste für `mount_reimport`
    fn blocks(&self) -> Array {
        let h = &self.h;
        let (p, c, inp) = (self.plan(), self.ch(), self.inp());
        let sheets = self.sheets();
        let skip = self.set_of("skip");
        let off = self.set_of("off");
        let unclear_map: Map = get(&c, "unclear").unchecked_into();
        let on = |i: &JsValue| !skip.has(&get(i, "cluster"));
        let n = self.counts(None);
        let nk = |k: &str| num(&get(&n, k));
        let out = Array::new();
        let name = get(&inp, "name");
        let other = if jstr(&name) != jstr(&get(&inp, "source")) {
            h.tv("reimp.otherName", &[("name", get(&inp, "source"))])
        } else {
            String::new()
        };
        out.push(&obj(&[("k", "head".into()), ("name", name), ("other", other.into())]));
        let uf = get(&p, "unitFactor");
        if uf.is_truthy() {
            let ufn = num(&uf);
            let fmt = |v: f64| jstr(&(js_sys::Math::round(v * 1000.0) / 1000.0).into());
            let f = if ufn >= 1.0 {
                format!("× {}", fmt(ufn))
            } else {
                format!("÷ {}", fmt(1.0 / ufn))
            };
            out.push(&obj(&[
                ("k", "unit".into()),
                ("warn", h.tv("reimp.unit", &[("f", f.as_str().into())]).into()),
                ("sel", self.unit.borrow().as_str().into()),
                ("before", h.t("reimp.unitBefore").into()),
                ("file", h.tv("reimp.unitFile", &[("f", f.as_str().into())]).into()),
            ]));
        }
        if get(&p, "different").is_truthy() {
            out.push(&obj(&[
                ("k", "different".into()),
                ("text", h.t("reimp.different").into()),
                ("btn", h.t("reimp.asNew").into()),
            ]));
        }
        // Übersicht
        let rows = Array::new();
        for (kind, ck, col) in [
            ("changed", "changed", COL_CHANGED),
            ("new", "added", COL_NEW),
            ("gone", "gone", COL_GONE),
        ] {
            if nk(kind) == 0.0 || nk(kind).is_nan() {
                continue;
            }
            rows.push(&obj(&[
                ("kind", kind.into()),
                ("on", get(&c, ck)),
                ("col", col.into()),
                ("label", h.t(&format!("reimp.k.{kind}")).into()),
                ("n", get(&n, kind)),
            ]));
        }
        let lines = Array::new();
        for (col, k, v) in [
            (COL_UNCLEAR, "reimp.k.unclear", "unclear"),
            ("#8a8a99", "reimp.k.edited", "edited"),
            ("transparent;border:1px solid #8a8a99;box-sizing:border-box", "reimp.k.same", "same"),
        ] {
            let val = get(&n, v);
            if val.is_truthy() {
                lines.push(&obj(&[("col", col.into()), ("label", h.t(k).into()), ("n", val)]));
            }
        }
        out.push(&obj(&[("k", "sum".into()), ("rows", rows.into()), ("lines", lines.into())]));
        if !(get(&n, "changed").is_truthy() || get(&n, "new").is_truthy() || get(&n, "gone").is_truthy() || get(&n, "unclear").is_truthy())
        {
            out.push(&obj(&[("k", "note".into()), ("text", h.t("reimp.nothing").into())]));
        }
        // gesetzte Teile
        let clusters = arr(get(&p, "clusters"));
        if clusters.length() > 1 {
            let rows: Array = clusters
                .iter()
                .enumerate()
                .map(|(i, cl)| {
                    let fi = i as f64;
                    let k = self.counts(Some(&|x: &JsValue| num(&get(x, "cluster")) == fi));
                    let part = |key: &str, t: &str| {
                        let v = get(&k, key);
                        if v.is_truthy() {
                            h.tv(t, &[("n", v)])
                        } else {
                            String::new()
                        }
                    };
                    let what = [
                        part("changed", "reimp.n.changed"),
                        part("new", "reimp.n.new"),
                        part("gone", "reimp.n.gone"),
                        part("unclear", "reimp.n.unclear"),
                    ]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                    let what = if what.is_empty() { h.t("reimp.n.same") } else { what };
                    let label = format!(
                        "{} · {}",
                        self.place_name(&geti(&sheets, &get(&cl, "list"))),
                        h.tv("reimp.n.shapes", &[("n", get(&get(&cl, "ids"), "length"))])
                    );
                    JsValue::from(obj(&[
                        ("on", (!skip.has(&fi.into())).into()),
                        ("label", label.into()),
                        ("what", what.into()),
                    ]))
                })
                .collect();
            out.push(&obj(&[
                ("k", "places".into()),
                ("open", (clusters.length() <= 6).into()),
                ("title", h.tv("reimp.places", &[("n", clusters.length().into())]).into()),
                ("rows", rows.into()),
            ]));
        }
        // unklare: wählen
        let items = arr(get(&p, "items"));
        let cand_no = self.cand_no.borrow().clone();
        let unclear: Vec<JsValue> = items.iter().filter(|i| jstr(&get(i, "kind")) == "unclear" && on(i)).collect();
        if !unclear.is_empty() {
            let rows: Array = unclear
                .iter()
                .take(MAX_ROWS as usize)
                .map(|i| {
                    let s = self.old_of(i);
                    let v = unclear_map.get(&get(i, "id"));
                    let cluster = get(i, "cluster");
                    let opts: Array = arr(get(i, "cands"))
                        .iter()
                        .map(|k| {
                            let f = self.place(&cluster, &k);
                            let label = format!(
                                "{}: {} {}",
                                jstr(&cand_no.get(&key(&cluster, &k).into())),
                                self.name_of(&f, None),
                                self.pos_of(&f)
                            );
                            JsValue::from(obj(&[("v", jstr(&k).into()), ("label", label.into()), ("sel", (v == k).into())]))
                        })
                        .collect();
                    if num(&cluster) >= 0.0 {
                        opts.push(&obj(&[
                            ("v", "gone".into()),
                            ("label", h.t("reimp.remove").into()),
                            ("sel", (v.as_string().as_deref() == Some("gone")).into()),
                        ]));
                    }
                    let conflict = if get(i, "conflict").is_truthy() {
                        h.t("reimp.conflict")
                    } else {
                        String::new()
                    };
                    JsValue::from(obj(&[
                        ("id", get(i, "id")),
                        ("label", format!("{} {}", self.name_of(&s, None), self.pos_of(&s)).into()),
                        ("conflict", conflict.into()),
                        ("leave", h.t("reimp.leave").into()),
                        ("opts", opts.into()),
                    ]))
                })
                .collect();
            out.push(&obj(&[
                ("k", "unclear".into()),
                ("col", COL_UNCLEAR.into()),
                ("hint", h.t("reimp.unclearHint").into()),
                ("rows", rows.into()),
            ]));
        }
        let open_new = arr(get(&p, "openNew"));
        if open_new.length() > 0 {
            out.push(&obj(&[
                ("k", "openNew".into()),
                ("on", get(&c, "openNew")),
                ("text", h.tv("reimp.openNew", &[("n", open_new.length().into())]).into()),
            ]));
        }
        // Liste der Änderungen
        let mut list: Vec<JsValue> = items
            .iter()
            .filter(|i| matches!(jstr(&get(i, "kind")).as_str(), "changed" | "new" | "gone" | "edited") && on(i))
            .collect();
        if !list.is_empty() {
            let layers = Set::new(&JsValue::UNDEFINED);
            let fresh = arr(get(&p, "fresh"));
            let mut srcs: Vec<JsValue> = fresh.iter().collect();
            srcs.extend(list.iter().map(|i| self.old_of(i)));
            for s in srcs {
                let l = get(&h.call("cleanImp", &[get(&s, "imp")]), "l");
                if l.is_truthy() {
                    layers.add(&l);
                }
            }
            let order = |k: &str| match k {
                "changed" => 0.0,
                "new" => 1.0,
                "gone" => 2.0,
                _ => 3.0,
            };
            list.sort_by(|a, b| {
                let d = order(&jstr(&get(a, "kind"))) - order(&jstr(&get(b, "kind")));
                let d = if d != 0.0 { d } else { num(&get(a, "list")) - num(&get(b, "list")) };
                d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
            });
            let more = if list.len() as u32 > MAX_ROWS {
                h.tv("reimp.more", &[("n", (list.len() as f64 - MAX_ROWS as f64).into())])
            } else {
                String::new()
            };
            let beds = num(&h.call("bedCount", &[]));
            let rows: Array = list
                .iter()
                .take(MAX_ROWS as usize)
                .map(|i| {
                    let old = get(i, "oldId");
                    let nu = get(i, "nu");
                    let s = if old.is_truthy() {
                        self.old_of(i)
                    } else {
                        self.place(&get(i, "cluster"), &nu)
                    };
                    let layer = if layers.size() > 1 {
                        let imp = if !nu.is_undefined() {
                            get(&geti(&fresh, &nu), "imp")
                        } else {
                            get(&s, "imp")
                        };
                        get(&h.call("cleanImp", &[imp]), "l")
                    } else {
                        JsValue::from("")
                    };
                    let sheet = geti(&sheets, &get(i, "list"));
                    let more = [
                        self.what_of(i),
                        if layer.is_truthy() {
                            h.tv("reimp.layer", &[("name", layer)])
                        } else {
                            String::new()
                        },
                        if beds > 1.0 || get(&sheet, "side").is_truthy() {
                            self.place_name(&sheet)
                        } else {
                            String::new()
                        },
                    ]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                    let kind = jstr(&get(i, "kind"));
                    let kind_on = match kind.as_str() {
                        "changed" => get(&c, "changed"),
                        "new" => get(&c, "added"),
                        _ => get(&c, "gone"),
                    };
                    let on_v = if kind_on.is_truthy() {
                        JsValue::from(!off.has(&get(i, "id")))
                    } else {
                        kind_on.clone()
                    };
                    let col = match kind.as_str() {
                        "edited" => "#8a8a99",
                        "changed" => COL_CHANGED,
                        "new" => COL_NEW,
                        "gone" => COL_GONE,
                        _ => COL_UNCLEAR,
                    };
                    JsValue::from(obj(&[
                        ("id", get(i, "id")),
                        ("edited", (kind == "edited").into()),
                        ("on", on_v),
                        ("dis", (!kind_on.is_truthy()).into()),
                        ("col", col.into()),
                        ("hot", (self.hot.get() == num(&get(i, "id"))).into()),
                        ("name", self.name_of(&s, Some(i)).into()),
                        ("more", more.into()),
                    ]))
                })
                .collect();
            out.push(&obj(&[("k", "list".into()), ("more", more.into()), ("rows", rows.into())]));
        }
        // Hinweise
        let all_exact = items
            .iter()
            .all(|i| jstr(&get(&i, "kind")) != "gone" || get(&geti(&clusters, &get(&i, "cluster")), "exact").is_truthy());
        if get(&n, "gone").is_truthy() && !all_exact {
            out.push(&obj(&[("k", "warn".into()), ("text", h.t("reimp.goneOld").into())]));
        }
        let moved = clusters.iter().filter(|x| get(x, "movedInFile").is_truthy()).count();
        if moved > 0 {
            out.push(&obj(&[
                ("k", "note".into()),
                ("text", h.tv("reimp.movedInFile", &[("n", (moved as f64).into())]).into()),
            ]));
        }
        if clusters.iter().any(|x| get(&x, "ambiguous").is_truthy()) && (get(&n, "unclear").is_truthy() || open_new.length() > 0) {
            out.push(&obj(&[("k", "warn".into()), ("text", h.t("reimp.ambiguous").into())]));
        }
        if items.iter().any(|i| num(&get(&i, "cluster")) < 0.0) {
            out.push(&obj(&[("k", "warn".into()), ("text", h.t("reimp.lost").into())]));
        }
        let splits = Set::new(&JsValue::UNDEFINED);
        for x in clusters.iter() {
            let b = get(&geti(&sheets, &get(&x, "list")), "bed");
            let sp = h.call("bedSplit", &[b.clone()]);
            if sp.is_truthy() && num(&get(&h.call("pieceBeds", &[get(&sp, "id")]), "length")) > 0.0 {
                splits.add(&b);
            }
        }
        if splits.size() > 0 && nk("changed") + nk("new") + nk("gone") != 0.0 {
            let mut names = Vec::new();
            splits.for_each(&mut |b, _, _| names.push(jstr(&h.call("bedName", &[b]))));
            out.push(&obj(&[
                ("k", "warn".into()),
                ("text", h.tv("reimp.pieces", &[("beds", names.join(", ").into())]).into()),
            ]));
        }
        let ids = Set::new(&JsValue::UNDEFINED);
        for x in clusters.iter() {
            for id in arr(get(&x, "ids")).iter() {
                ids.add(&id);
            }
        }
        let linked = sheets.iter().any(|l| {
            arr(get(&l, "shapes"))
                .iter()
                .any(|s| h.call("isLinked", &[s.clone()]).is_truthy() && ids.has(&get(&get(&s, "link"), "of")))
        });
        if linked {
            out.push(&obj(&[("k", "note".into()), ("text", h.t("reimp.links").into())]));
        }
        let note = h.t("log.note");
        for w in arr(get(&inp, "warnings")).iter() {
            out.push(&obj(&[("k", "note".into()), ("text", format!("{note} {}", jstr(&w)).into())]));
        }
        out
    }

    fn render(&self) {
        let (panel, plan, ch, inp) = (self.panel(), self.plan(), self.ch(), self.inp());
        if !panel.is_truthy() || !plan.is_truthy() || !ch.is_truthy() || !inp.is_truthy() {
            return;
        }
        let Ok(el) = get(&panel, "el").dyn_into::<Element>() else {
            return;
        };
        let Some(body) = el.query_selector("#ri-body").ok().flatten() else {
            return;
        };
        let list = self.blocks();
        let divs = |b: &Element| {
            let l = b.query_selector_all("div").unwrap();
            (0..l.length())
                .map(|i| l.get(i).unwrap().unchecked_into::<Element>())
                .collect::<Vec<_>>()
        };
        let top: Vec<i32> = divs(&body).iter().map(|d| d.scroll_top()).collect();
        let _ = crate::reimpw::mount_reimport(body.clone().unchecked_into(), &json(&list));
        for (i, d) in divs(&body).iter().enumerate() {
            if let Some(t) = top.get(i) {
                if *t != 0 {
                    d.set_scroll_top(*t);
                }
            }
        }
        let work = self.todo();
        if let Some(ok) = el.query_selector(".tp-ok").ok().flatten() {
            set(&ok, "disabled", &(get(&plan, "different").is_truthy() && work == 0.0).into());
        }
        let h = &self.h;
        let text = if work != 0.0 {
            h.tv("reimp.will", &[("n", work.into())])
        } else {
            h.t("reimp.willNone")
        };
        mcall(&panel, "info", &[text.into()]);
    }

    /// Wie viele Formen der Knopf ändern würde
    fn todo(&self) -> f64 {
        let (plan, c) = (self.plan(), self.ch());
        if !plan.is_truthy() || !c.is_truthy() {
            return 0.0;
        }
        let (skip, off) = (self.set_of("skip"), self.set_of("off"));
        let unclear: Map = get(&c, "unclear").unchecked_into();
        let items = arr(get(&plan, "items"));
        let a = items
            .iter()
            .filter(|i| {
                let kind = jstr(&get(i, "kind"));
                !skip.has(&get(i, "cluster"))
                    && !off.has(&get(i, "id"))
                    && num(&get(i, "cluster")) >= 0.0
                    && ((kind == "changed" && get(&c, "changed").is_truthy())
                        || (kind == "new" && get(&c, "added").is_truthy())
                        || (kind == "gone" && get(&c, "gone").is_truthy())
                        || (kind == "unclear" && unclear.has(&get(i, "id"))))
            })
            .count();
        let b = if get(&c, "openNew").is_truthy() {
            arr(get(&plan, "openNew"))
                .iter()
                .filter(|o| {
                    let cl = get(o, "cluster");
                    !skip.has(&cl)
                        && !items
                            .iter()
                            .any(|i| get(&i, "cluster") == cl && unclear.get(&get(&i, "id")) == get(o, "nu"))
                })
                .count()
        } else {
            0
        };
        (a + b) as f64
    }

    /// Knopf: ausführen (false = Fenster bleibt offen)
    async fn apply(self: &Rc<Self>) -> bool {
        let h = &self.h;
        if !self.inp().is_truthy() || !self.plan().is_truthy() || !self.ch().is_truthy() || !self.panel().is_truthy() {
            return true;
        }
        if self.planning.get() != 0 {
            return false; // ein neuer Plan ist unterwegs
        }
        let info = |key: &str| {
            let p = self.panel();
            if p.is_truthy() {
                mcall(&p, "info", &[h.t(key).into(), true.into()]);
            }
        };
        if self.refresh_if_stale().await {
            info("reimp.stale");
            return false;
        }
        let (i0, p0, c0) = (self.inp(), self.plan(), self.ch());
        if !i0.is_truthy() || !p0.is_truthy() || !c0.is_truthy() || !self.panel().is_truthy() {
            return true;
        }
        let log = |s: &str| {
            mcall(&i0, "log", &[s.into()]);
        };
        if get(&p0, "different").is_truthy() && !h.call("confirm", &[h.t("reimp.differentConfirm").into()]).is_truthy() {
            return false;
        }
        let sheets = self.sheets();
        let lists: Array = sheets.iter().map(|l| get(&l, "shapes")).collect();
        let r = match mtry(&h.0, "applyInRust", &[lists.into(), p0.clone(), c0.clone(), get(&i0, "source")]) {
            Ok(r) => r,
            Err(_) => {
                mcall(&self.panel(), "info", &[h.t("reimp.noRust").into(), true.into()]);
                return false;
            }
        };
        if !self.panel().is_truthy() || self.inp() != i0 || self.plan() != p0 {
            return false;
        }
        if self.signature(&arr(h.call("sheetLists", &[]))) != *self.sig.borrow() {
            info("reimp.stale");
            return false;
        }
        let changed = arr(get(&r, "changed"));
        if !changed.iter().any(|x| x.is_truthy()) {
            log(&h.t("reimp.doneNone"));
            return true;
        }
        let done = get(&r, "done");
        let any = num(&get(&done, "changed")) + num(&get(&done, "added")) + num(&get(&done, "removed")) > 0.0;
        let mut split: Vec<String> = Vec::new();
        for (k, l) in sheets.iter().enumerate() {
            if !changed.get(k as u32).is_truthy() || !any {
                continue;
            }
            let sp = h.call("bedSplit", &[get(&l, "bed")]);
            if sp.is_truthy() && num(&get(&h.call("pieceBeds", &[get(&sp, "id")]), "length")) > 0.0 {
                split.push(jstr(&h.call("bedName", &[get(&l, "bed")])));
            }
        }
        h.call("replaceSheets", &[sheets.into(), get(&r, "lists"), changed.into()]);
        let here = Set::new(&get(&r, "touched"));
        let st = h.call("app", &[]);
        let sel: Array = arr(get(&st, "shapes"))
            .iter()
            .filter(|s| here.has(&get(s, "id")))
            .map(|s| get(&s, "id"))
            .collect();
        set(&st, "selectedShapeIds", &sel);
        h.call("updateDims", &[]);
        let text = if !any {
            h.t("reimp.doneNone")
        } else {
            h.tv(
                "reimp.done",
                &[
                    ("name", get(&self.inp(), "name")),
                    ("c", get(&done, "changed")),
                    ("a", get(&done, "added")),
                    ("g", get(&done, "removed")),
                ],
            )
        };
        log(&text);
        if !split.is_empty() {
            let mut uniq: Vec<String> = Vec::new();
            for s in split {
                if !uniq.contains(&s) {
                    uniq.push(s);
                }
            }
            log(&h.tv("reimp.pieces", &[("beds", uniq.join(", ").into())]));
        }
        true
    }

    // ------------------------------------------------------------ Auswahl der Zeichnung

    fn open_choice(self: &Rc<Self>, log: JsValue) {
        let h = &self.h;
        let all = arr(h.call("knownSources", &[]));
        if all.length() == 0 {
            let _ = log.unchecked_ref::<Function>().call1(&JsValue::NULL, &h.t("reimp.none").into());
            return;
        }
        let sel = Set::new(&JsValue::UNDEFINED);
        for s in arr(h.call("selectedShapes", &[])).iter() {
            if h.call("canReimport", &[s.clone()]).is_truthy() {
                sel.add(&get(&s, "source"));
            }
        }
        if sel.size() == 1 {
            let first = sel.values().next().ok().map(|r| get(&r, "value")).unwrap_or(JsValue::UNDEFINED);
            h.call("reimportWithDialog", &[first]);
            return;
        }
        if all.length() == 1 {
            h.call("reimportWithDialog", &[get(&all.get(0), "name")]);
            return;
        }
        let d = doc();
        if let Some(old) = d.get_element_by_id("reimp-overlay") {
            old.remove();
        }
        let list: Vec<JsValue> = if sel.size() > 0 {
            all.iter().filter(|s| sel.has(&get(s, "name"))).collect()
        } else {
            all.iter().collect()
        };
        let ov: HtmlElement = d.create_element("div").unwrap().unchecked_into();
        ov.set_id("reimp-overlay");
        ov.set_class_name("dlg-overlay");
        let btns: String = list
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let beds: Vec<String> = arr(get(s, "beds")).iter().map(|b| jstr(&h.call("bedName", &[b]))).collect();
                let info = h.tv("reimp.sourceInfo", &[("n", get(s, "n")), ("beds", beds.join(", ").into())]);
                format!(
                    r#"<button type="button" class="imguse-btn" data-i="{i}"><b>{}</b><span>{}</span></button>"#,
                    esc(&jstr(&get(s, "name"))),
                    esc(&info)
                )
            })
            .collect();
        ov.set_inner_html(&format!(
            r#"
    <div class="dlg-box" role="dialog" style="width:440px;">
      <h3>{}{}</h3>
      <div class="dlg-hint">{}</div>
      {btns}
      <div class="dlg-buttons"><button type="button" class="btn-secondary" data-i="">{}</button></div>
    </div>"#,
            jstr(&h.call("icon", &["reimport".into(), 18.into()])),
            h.t("reimp.title"),
            h.t("reimp.which"),
            h.t("dlg.cancel")
        ));
        let _ = d.body().unwrap().append_child(&ov);
        let names: Rc<Vec<JsValue>> = Rc::new(list.iter().map(|s| get(s, "name")).collect());
        let done = {
            let (me, ov) = (self.clone(), ov.clone());
            Rc::new(move |name: Option<JsValue>| {
                ov.remove();
                if let Some(n) = name {
                    me.h.call("reimportWithDialog", &[n]);
                }
            })
        };
        let bs = ov.query_selector_all("[data-i]").unwrap();
        for k in 0..bs.length() {
            let b: Element = bs.get(k).unwrap().unchecked_into();
            let (done, names, i) = (done.clone(), names.clone(), b.get_attribute("data-i").unwrap_or_default());
            on(&b, "click", move |_: web_sys::MouseEvent| {
                done(if i.is_empty() {
                    None
                } else {
                    names.get(num(&i.clone().into()) as usize).cloned()
                })
            });
        }
        let (done2, ov2) = (done.clone(), ov.clone());
        on(&ov, "mousedown", move |e: web_sys::MouseEvent| {
            if e.target().map(JsValue::from) == Some(JsValue::from(ov2.clone())) {
                done2(None);
            }
        });
        let done3 = done.clone();
        on(&ov, "keydown", move |e: web_sys::KeyboardEvent| {
            e.stop_propagation();
            if e.key() == "Escape" {
                done3(None);
            }
        });
        if let Some(b) = ov.query_selector(".imguse-btn").ok().flatten() {
            let _ = b.unchecked_into::<HtmlElement>().focus();
        }
    }

    // ------------------------------------------------------------ Zeichenfläche

    fn draw(&self, ctx: &JsValue) {
        let (panel, plan, c) = (self.panel(), self.plan(), self.ch());
        if !panel.is_truthy() || !plan.is_truthy() || !c.is_truthy() {
            return;
        }
        let h = &self.h;
        let active = num(&h.call("activeBed", &[]));
        let li = self
            .sheets()
            .iter()
            .position(|l| num(&get(&l, "bed")) == active && !get(&l, "hidden").is_truthy())
            .map(|i| i as f64);
        let Some(li) = li else {
            return;
        };
        let st = h.call("app", &[]);
        let now = Map::new();
        for s in arr(get(&st, "shapes")).iter() {
            now.set(&get(&s, "id"), &s);
        }
        let cx: &web_sys::CanvasRenderingContext2d = ctx.unchecked_ref();
        let screen = |x: f64, y: f64| {
            let q = h.call("toScreen", &[x.into(), y.into()]);
            (num(&get(&q, "x")), num(&get(&q, "y")))
        };
        let trace = |s: &JsValue| {
            for p in arr(h.call("shapeToPaths", &[s.clone()])).iter() {
                let pts = arr(get(&p, "pts"));
                if pts.length() < 2 {
                    continue;
                }
                cx.begin_path();
                for (i, q) in pts.iter().enumerate() {
                    let (x, y) = screen(num(&get(&q, "x")), num(&get(&q, "y")));
                    if i > 0 {
                        cx.line_to(x, y);
                    } else {
                        cx.move_to(x, y);
                    }
                }
                if get(&p, "closed").is_truthy() {
                    cx.close_path();
                }
                cx.stroke();
            }
        };
        let pen = |col: &str, w: f64, dash: &[f64]| {
            set(ctx, "strokeStyle", &col.into());
            set(ctx, "lineWidth", &w.into());
            let a: Array = dash.iter().map(|v| JsValue::from(*v)).collect();
            mcall(ctx, "setLineDash", &[a.into()]);
        };
        let (skip, off) = (self.set_of("skip"), self.set_of("off"));
        let unclear: Map = get(&c, "unclear").unchecked_into();
        cx.save();
        set(ctx, "lineJoin", &"round".into());
        for i in arr(get(&plan, "items")).iter() {
            if num(&get(&i, "list")) != li || skip.has(&get(&i, "cluster")) || off.has(&get(&i, "id")) {
                continue;
            }
            let old = get(&i, "oldId");
            let s = if old.is_truthy() { now.get(&old) } else { JsValue::NULL };
            let s = if s.is_undefined() { JsValue::NULL } else { s };
            let thick = if self.hot.get() == num(&get(&i, "id")) { 4.0 } else { 2.4 };
            let cluster = get(&i, "cluster");
            match jstr(&get(&i, "kind")).as_str() {
                "changed" if get(&c, "changed").is_truthy() => {
                    if get(&i, "depthOnly").is_truthy() {
                        if s.is_truthy() {
                            pen(COL_CHANGED, thick, &[]);
                            trace(&s);
                        }
                        continue;
                    }
                    if s.is_truthy() {
                        pen(COL_CHANGED, 1.3, &[5.0, 4.0]);
                        trace(&s);
                    }
                    pen(COL_CHANGED, thick, &[]);
                    trace(&self.place(&cluster, &get(&i, "nu")));
                }
                "new" if get(&c, "added").is_truthy() => {
                    pen(COL_NEW, thick, &[]);
                    trace(&self.place(&cluster, &get(&i, "nu")));
                }
                "gone" if s.is_truthy() => {
                    let gone = get(&c, "gone").is_truthy();
                    pen(COL_GONE, thick, if gone { &[] } else { &[3.0, 4.0] });
                    trace(&s);
                    if gone {
                        self.cross(ctx, &s);
                    }
                }
                "unclear" if s.is_truthy() => {
                    pen(COL_UNCLEAR, thick, &[]);
                    trace(&s);
                    let v = unclear.get(&get(&i, "id"));
                    for k in arr(get(&i, "cands")).iter() {
                        let chosen = v == k;
                        pen(COL_UNCLEAR, if chosen { 3.0 } else { 1.4 }, if chosen { &[] } else { &[4.0, 4.0] });
                        trace(&self.place(&cluster, &k));
                    }
                }
                _ => {}
            }
        }
        mcall(ctx, "setLineDash", &[Array::new().into()]);
        set(ctx, "font", &"600 11px system-ui, sans-serif".into());
        set(ctx, "textAlign", &"center".into());
        set(ctx, "textBaseline", &"middle".into());
        let clusters = get(&plan, "clusters");
        let cand = self.cand_no.borrow().clone();
        let mut entries: Vec<(String, JsValue)> = Vec::new();
        cand.for_each(&mut |v, k| entries.push((jstr(&k), v)));
        for (k, no) in entries {
            let mut parts = k.split('|').map(|x| num(&x.into()));
            let (cl, nu) = (parts.next().unwrap_or(f64::NAN), parts.next().unwrap_or(f64::NAN));
            let clo = geti(&clusters, &cl.into());
            if num(&get(&clo, "list")) != li || skip.has(&cl.into()) {
                continue;
            }
            let b = h.call("groupBounds", &[Array::of1(&self.place(&cl.into(), &nu.into())).into()]);
            if !b.is_truthy() {
                continue;
            }
            let (x, y) = screen(
                (num(&get(&b, "minX")) + num(&get(&b, "maxX"))) / 2.0,
                (num(&get(&b, "minY")) + num(&get(&b, "maxY"))) / 2.0,
            );
            set(ctx, "fillStyle", &COL_UNCLEAR.into());
            cx.begin_path();
            mcall(
                ctx,
                "arc",
                &[x.into(), y.into(), 9.into(), 0.into(), (std::f64::consts::PI * 2.0).into()],
            );
            mcall(ctx, "fill", &[]);
            set(ctx, "fillStyle", &"#1b1030".into());
            mcall(ctx, "fillText", &[jstr(&no).into(), x.into(), (y + 0.5).into()]);
        }
        cx.restore();
    }

    /// Rotes Kreuz über einer Form, die wegfällt
    fn cross(&self, ctx: &JsValue, s: &JsValue) {
        let h = &self.h;
        let b = h.call("shapeBounds", &[s.clone()]);
        if !b.is_truthy() {
            return;
        }
        let sc = |x: f64, y: f64| {
            let q = h.call("toScreen", &[x.into(), y.into()]);
            (num(&get(&q, "x")), num(&get(&q, "y")))
        };
        let a = sc(num(&get(&b, "minX")), num(&get(&b, "minY")));
        let z = sc(num(&get(&b, "maxX")), num(&get(&b, "maxY")));
        let cx: &web_sys::CanvasRenderingContext2d = ctx.unchecked_ref();
        cx.begin_path();
        cx.move_to(a.0, a.1);
        cx.line_to(z.0, z.1);
        cx.move_to(a.0, z.1);
        cx.line_to(z.0, a.1);
        set(ctx, "globalAlpha", &0.55.into());
        cx.stroke();
        set(ctx, "globalAlpha", &1.into());
    }
}

/// „Zeichnung neu einlesen“ verdrahten; gibt { open(log), openPanel(input), draw(ctx) } zurück.
/// host: siehe `reimportHost` in reimportPanel.ts
#[wasm_bindgen]
pub fn reimport_init(host: JsValue) -> JsValue {
    let me = Rc::new(Re {
        h: Host(host),
        inp: RefCell::new(JsValue::NULL),
        panel: RefCell::new(JsValue::NULL),
        plan: RefCell::new(JsValue::NULL),
        ch: RefCell::new(JsValue::NULL),
        sheets: RefCell::new(Array::new()),
        sig: RefCell::new(String::new()),
        unit: RefCell::new("before".into()),
        hot: Cell::new(-1.0),
        placed: RefCell::new(Map::new()),
        cand_no: RefCell::new(Map::new()),
        plan_run: Cell::new(0),
        planning: Cell::new(0),
        later: RefCell::new(JsValue::UNDEFINED),
    });
    let m = me.clone();
    let later = Closure::<dyn Fn()>::new(move || {
        if !m.panel().is_truthy() {
            return;
        }
        let m2 = m.clone();
        let f = Closure::once_into_js(move || {
            spawn_local(async move {
                if m2.refresh_if_stale().await {
                    m2.redraw_inp();
                }
            });
        });
        let _ = web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 0);
    })
    .into_js_value();
    *me.later.borrow_mut() = later;
    let m = me.clone();
    let open = Closure::<dyn Fn(JsValue)>::new(move |log: JsValue| m.open_choice(log)).into_js_value();
    let m = me.clone();
    let open_panel = Closure::<dyn Fn(JsValue) -> JsValue>::new(move |o: JsValue| {
        let m2 = m.clone();
        wasm_bindgen_futures::future_to_promise(async move {
            m2.open_panel(o).await;
            Ok(JsValue::UNDEFINED)
        })
        .into()
    })
    .into_js_value();
    let m = me.clone();
    let draw = Closure::<dyn Fn(JsValue)>::new(move |ctx: JsValue| m.draw(&ctx)).into_js_value();
    obj(&[("open", open), ("openPanel", open_panel), ("draw", draw)])
}
