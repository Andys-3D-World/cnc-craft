//! GROSSES TEIL TEILEN – BEDIENUNG ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/splitPanel.ts`:
//! Fenster (gleichmäßig/passend teilen, Fugen-Liste, Einstellungen der gewählten Fuge, Stücke, Hinweise), Fugen auf der
//! Zeichenfläche ziehen und die Fugen samt Stück-Namen zeichnen. Gerechnet wird weiter in seamSplit/splitJob
//! (Rust als WebAssembly); das Fenster selbst baut `openToolPanel`, den Inhalt `splitw.rs`. Hier wird nichts an die Maschine geschickt.
use js_sys::{Array, Function, Object, Reflect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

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
/// `a ?? b`
fn nn(a: JsValue, b: JsValue) -> JsValue {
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
/// Methode `name` von `o` mit `this = o` rufen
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
fn jround(x: f64) -> f64 {
    js_sys::Math::round(x)
}
fn jmax(a: f64, b: f64) -> f64 {
    js_sys::Math::max(a, b)
}
fn jmin(a: f64, b: f64) -> f64 {
    js_sys::Math::min(a, b)
}

/// Name eines Stücks: Spalte als Buchstabe (links A), Reihe als Zahl (oben 1) – wie `pieceName`
fn piece_name(col: f64, row: f64) -> String {
    let mut s = String::new();
    let mut c = col;
    loop {
        let ch = char::from_u32((65.0 + c % 26.0) as u32).unwrap_or('?');
        s.insert(0, ch);
        c = (c / 26.0).floor() - 1.0;
        if c < 0.0 {
            break;
        }
    }
    format!("{s}{}", jstr(&(row + 1.0).into()))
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
    fn log(&self, s: &str) {
        self.call("log", &[s.into()]);
    }
    fn redraw(&self) {
        self.call("redraw", &[]);
    }
    fn k(&self) -> f64 {
        num(&get(&self.0, "K"))
    }
    fn shapes(&self) -> JsValue {
        get(&self.call("app", &[]), "shapes")
    }
    fn kind(&self) -> String {
        jstr(&self.call("splitKind", &[]))
    }
    fn len_u(&self, v: f64, d: i32) -> JsValue {
        self.call("fmtLenU", &[v.into(), d.into()])
    }
    fn len_short(&self, v: f64, d: i32) -> JsValue {
        self.call("fmtLenShort", &[v.into(), d.into()])
    }
}

/// Element im Fenster
fn pq(p: &JsValue, q: &str) -> Option<HtmlElement> {
    get(p, "el")
        .dyn_into::<Element>()
        .ok()
        .and_then(|el| el.query_selector(q).ok().flatten())
        .map(|e| e.unchecked_into())
}
fn set_value(p: &JsValue, q: &str, v: &str) {
    if let Some(e) = pq(p, q) {
        set(&e, "value", &v.into());
    }
}

struct Split {
    h: Host,
    panel: RefCell<JsValue>,
    draft: RefCell<JsValue>,
    draft_bed: Cell<f64>,
    sel: Cell<f64>,
    res: RefCell<JsValue>,
    drag: Cell<f64>,
    /// erst wenn die Felder gefüllt sind, darf aus ihnen gelesen werden (das Fenster meldet schon beim Öffnen eine Änderung)
    ready: Cell<bool>,
    pending: Cell<bool>,
}

/// zuletzt benutzte Einstellungen – je Maschinen-Art
fn store_key(kind: &str) -> &'static str {
    match kind {
        "laser" => "cnc_craft_seam_laser",
        "plasma" => "cnc_craft_seam_plasma",
        _ => "cnc_craft_seam",
    }
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}

impl Split {
    fn draft(&self) -> JsValue {
        self.draft.borrow().clone()
    }
    fn res(&self) -> JsValue {
        self.res.borrow().clone()
    }
    fn panel(&self) -> JsValue {
        self.panel.borrow().clone()
    }
    fn seams(&self) -> Array {
        arr(get(&self.draft(), "seams"))
    }
    fn cur(&self) -> JsValue {
        get(&get(&self.draft(), "seams"), &jstr(&self.sel.get().into()))
    }

    /// Vorlage für neue Fugen: die zuletzt benutzten Einstellungen
    fn template(&self) -> JsValue {
        let h = &self.h;
        let kind = h.kind();
        let d = h.call("defaultSeam", &["x".into(), 0.into(), kind.as_str().into()]);
        let text = storage().and_then(|s| s.get_item(store_key(&kind)).ok().flatten());
        let text = text.filter(|t| !t.is_empty()).unwrap_or_else(|| "null".into());
        let raw = js_sys::JSON::parse(&text).unwrap_or(JsValue::NULL);
        let extra: JsValue = if raw.is_truthy() && raw.is_object() {
            raw
        } else {
            Object::new().into()
        };
        #[allow(deprecated)]
        let merged = Object::assign3(
            &Object::new(),
            d.unchecked_ref(),
            extra.unchecked_ref(),
            &obj(&[("axis", "x".into()), ("pos", 0.into())]).unchecked_into(),
        );
        nn(h.call("cleanSeam", &[merged.into()]), d)
    }
    fn remember(&self, s: &JsValue) {
        let keys = ["joint", "size", "depth", "count", "spacing", "clearance", "alternate"];
        let o = obj(&keys.map(|k| (k, get(s, k))));
        if let (Some(st), Ok(text)) = (storage(), js_sys::JSON::stringify(&o)) {
            let _ = st.set_item(store_key(&self.h.kind()), &String::from(text));
        }
    }

    /// Hinweis als Text – wie `issueText`
    fn issue_text(&self, i: &JsValue) -> String {
        issue_text_for(&self.h, i, &self.h.kind())
    }

    fn recompute(&self) {
        let d = self.draft();
        let r = if d.is_truthy() {
            self.h.call("computeSplit", &[self.h.shapes(), d])
        } else {
            JsValue::NULL
        };
        *self.res.borrow_mut() = r;
    }

    /// Rahmen der Zeichnung in mm (für neue Fugen und die Grenzen beim Ziehen)
    fn drawing_box(&self) -> JsValue {
        let b = get(&self.res(), "bounds");
        if b.is_truthy() {
            return b;
        }
        let g = self.h.call("groupBounds", &[self.h.shapes()]);
        if !g.is_truthy() {
            return JsValue::NULL;
        }
        let k = self.h.k();
        obj(&[
            ("minX", (num(&get(&g, "minX")) / k).into()),
            ("minY", (num(&get(&g, "minY")) / k).into()),
            ("maxX", (num(&get(&g, "maxX")) / k).into()),
            ("maxY", (num(&get(&g, "maxY")) / k).into()),
        ])
    }

    // ------------------------------------------------------------ Fenster

    fn open(self: &Rc<Self>) {
        let h = &self.h;
        let blocked = h.call("splitBlocked", &[]);
        if blocked.is_truthy() {
            h.log(&h.t(&jstr(&blocked)));
            return;
        }
        // auf einem Stück-Bett: zum Original wechseln, dort stehen die Fugen
        let piece = h.call("bedPiece", &[]);
        if piece.is_truthy() {
            let src = h.call("splitSource", &[get(&piece, "of")]);
            if num(&src) < 0.0 {
                h.log(&h.tv("seam.sourceGone", &[("name", get(&piece, "name"))]));
                return;
            }
            h.call("switchBed", &[src.clone()]);
            h.log(&h.tv("seam.toSource", &[("name", h.call("bedName", &[src]))]));
        }
        if h.call("twoSidedOn", &[]).is_truthy() {
            h.log(&h.t("seam.noTwoSided"));
            return;
        }
        if num(&get(&h.shapes(), "length")) == 0.0 {
            h.log(&h.t("seam.empty"));
            return;
        }
        let stored = h.call("bedSplit", &[]);
        let draft = if stored.is_truthy() {
            h.call("cloneSplit", &[stored.clone()])
        } else {
            obj(&[("id", h.call("newId", &[])), ("seams", Array::new().into())])
        };
        *self.draft.borrow_mut() = draft.clone();
        self.draft_bed.set(num(&h.call("activeBed", &[])));
        self.sel.set(0.0);
        self.ready.set(false);
        self.recompute();
        let res = self.res();
        if res.is_truthy() && !get(&res, "bounds").is_truthy() {
            let err = arr(get(&res, "issues")).iter().find(|i| jstr(&get(i, "level")) == "error");
            let err = err.unwrap_or_else(|| obj(&[("code", "noOutline".into()), ("level", "error".into())]));
            h.log(&self.issue_text(&err));
            *self.draft.borrow_mut() = JsValue::NULL;
            *self.res.borrow_mut() = JsValue::NULL;
            return;
        }
        // erstes Öffnen: gleich so teilen, dass jedes Stück passt
        if !stored.is_truthy() {
            let opts = h.call("splitOptions", &[h.shapes(), draft.clone()]);
            let g = h.call("fitGrid", &[h.shapes(), self.template(), opts]);
            if g.is_truthy() {
                set(&draft, "seams", &get(&g, "seams"));
            }
            self.recompute();
        }
        let bed = h.call("bedSizeMm", &[]);
        let b = self.drawing_box();
        let kind = h.kind();
        let hint = h.tv(
            "seam.hint",
            &[
                ("w", h.len_short(num(&get(&b, "maxX")) - num(&get(&b, "minX")), 1)),
                ("h", h.len_short(num(&get(&b, "maxY")) - num(&get(&b, "minY")), 1)),
                ("bw", h.len_short(num(&get(&bed, "w")), 1)),
                ("bh", h.len_short(num(&get(&bed, "h")), 1)),
                ("u", h.call("unitName", &[])),
            ],
        );
        let remake = stored.is_truthy() && num(&get(&h.call("pieceBeds", &[get(&stored, "id")]), "length")) > 0.0;
        let me = self.clone();
        let on_change = Closure::<dyn Fn(JsValue)>::new(move |p: JsValue| {
            if !me.ready.get() {
                return;
            }
            me.read_fields(&p);
            me.recompute();
            me.show(&p, false);
        })
        .into_js_value();
        let me = self.clone();
        let on_ok = Closure::<dyn Fn() -> JsValue>::new(move || me.create()).into_js_value();
        let me = self.clone();
        let on_close = Closure::<dyn Fn()>::new(move || {
            *me.panel.borrow_mut() = JsValue::NULL;
            *me.draft.borrow_mut() = JsValue::NULL;
            *me.res.borrow_mut() = JsValue::NULL;
            me.drag.set(-1.0);
            me.draft_bed.set(-1.0);
            me.ready.set(false);
        })
        .into_js_value();
        let me = self.clone();
        let redraw = Closure::<dyn Fn()>::new(move || me.h.redraw()).into_js_value();
        let data = obj(&[
            ("tx", h.call("tx", &[])),
            ("kind", kind.as_str().into()),
            ("stored", stored.is_truthy().into()),
            ("maxSeams", get(&h.0, "maxSeams")),
            ("hint", hint.as_str().into()),
            ("joints", h.call("joints", &[])),
        ]);
        let opts = obj(&[
            ("id", "seam-split-panel".into()),
            ("ico", "seamSplit".into()),
            ("title", h.t("seam.title").into()),
            ("ok", format!("✔ {}", h.t(if remake { "seam.remake" } else { "seam.make" })).into()),
            ("redraw", redraw),
            (
                "body",
                crate::splith::body_html(|k| h.t(k), &kind, stored.is_truthy(), &hint).into(),
            ),
            ("rust", obj(&[("body", "split".into()), ("data", data)])),
            ("onChange", on_change),
            ("onOk", on_ok),
            ("onClose", on_close),
        ]);
        let p = h.call("openToolPanel", &[opts]);
        *self.panel.borrow_mut() = p.clone();
        let res = self.res();
        set_value(&p, "#ss-cols", &jstr(&nn(get(&res, "cols"), 1.into())));
        set_value(&p, "#ss-rows", &jstr(&nn(get(&res, "rows"), 1.into())));
        if let Ok(el) = get(&p, "el").dyn_into::<Element>() {
            let (me, p2) = (self.clone(), p.clone());
            on(&el, "click", move |e: web_sys::MouseEvent| {
                let Some(t) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                    return;
                };
                let Some(el) = t.closest("[data-act],[data-seam]").ok().flatten() else {
                    return;
                };
                if !me.draft().is_truthy() {
                    return;
                }
                if let Some(s) = el.get_attribute("data-seam") {
                    me.sel.set(num(&s.into()));
                    me.show(&p2, true);
                    me.h.redraw();
                    return;
                }
                me.act(&p2, &el.get_attribute("data-act").unwrap_or_else(|| "undefined".into()));
            });
        }
        self.show(&p, true);
        self.ready.set(true);
        h.redraw();
    }

    fn act(&self, p: &JsValue, a: &str) {
        let h = &self.h;
        let draft = self.draft();
        if !draft.is_truthy() {
            return;
        }
        let bx = self.drawing_box();
        if !bx.is_truthy() {
            return;
        }
        let cur = self.cur();
        let like = if cur.is_truthy() {
            Object::assign(&Object::new(), cur.unchecked_ref()).into()
        } else {
            self.template()
        };
        let max = get(&h.0, "maxSeams");
        match a {
            "fit" => {
                let opts = h.call("splitOptions", &[h.shapes(), draft.clone()]);
                let g = h.call("fitGrid", &[h.shapes(), like, opts]);
                if !g.is_truthy() {
                    mcall(p, "info", &[h.t("seam.fitNone").into(), true.into()]);
                    return;
                }
                set(&draft, "seams", &get(&g, "seams"));
                self.sel.set(0.0);
                set_value(p, "#ss-cols", &jstr(&get(&g, "cols")));
                set_value(p, "#ss-rows", &jstr(&get(&g, "rows")));
            }
            "even" => {
                let cols = mcall(p, "num", &["#ss-cols".into(), 1.into()]);
                let rows = mcall(p, "num", &["#ss-rows".into(), 1.into()]);
                let seams = h.call("gridSeams", &[bx, cols, rows, like]);
                // ohne Antwort aus Rust bleiben die Fugen, wie sie sind
                if !Array::is_array(&seams) {
                    return;
                }
                set(&draft, "seams", &seams);
                self.sel.set(0.0);
            }
            "addx" | "addy" => {
                let axis = if a == "addx" { "x" } else { "y" };
                let seams = self.seams();
                let same: Vec<JsValue> = seams.iter().filter(|s| jstr(&get(s, "axis")) == axis).collect();
                if same.len() as f64 >= num(&max) {
                    mcall(p, "info", &[h.tv("seam.max", &[("n", max)]).into(), true.into()]);
                    return;
                }
                // in die Mitte der größten Lücke
                let (lo, hi) = if axis == "x" {
                    (num(&get(&bx, "minX")), num(&get(&bx, "maxX")))
                } else {
                    (num(&get(&bx, "minY")), num(&get(&bx, "maxY")))
                };
                let mut pos: Vec<f64> = same.iter().map(|s| num(&get(s, "pos"))).collect();
                pos.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
                let mut marks = vec![lo];
                marks.extend(pos);
                marks.push(hi);
                let (mut at, mut gap) = ((lo + hi) / 2.0, 0.0);
                for i in 1..marks.len() {
                    if marks[i] - marks[i - 1] > gap {
                        gap = marks[i] - marks[i - 1];
                        at = (marks[i] + marks[i - 1]) / 2.0;
                    }
                }
                let next = Object::assign(&Object::new(), like.unchecked_ref());
                set(&next, "axis", &axis.into());
                set(&next, "pos", &(jround(at * 10.0) / 10.0).into());
                seams.push(&next);
                self.sel.set(seams.length() as f64 - 1.0);
            }
            "del" => {
                if !cur.is_truthy() {
                    return;
                }
                let seams = get(&draft, "seams");
                mcall(&seams, "splice", &[self.sel.get().into(), 1.into()]);
                let n = num(&get(&seams, "length"));
                self.sel.set(jmax(0.0, jmin(self.sel.get(), n - 1.0)));
            }
            "all" => {
                if !cur.is_truthy() {
                    return;
                }
                let list: Array = self
                    .seams()
                    .iter()
                    .map(|s| {
                        let o = Object::assign(&Object::new(), cur.unchecked_ref());
                        set(&o, "axis", &get(&s, "axis"));
                        set(&o, "pos", &get(&s, "pos"));
                        JsValue::from(o)
                    })
                    .collect();
                set(&draft, "seams", &list);
            }
            "remove" => {
                let stored = h.call("bedSplit", &[]);
                if !stored.is_truthy() {
                    return;
                }
                let n = get(&h.call("pieceBeds", &[get(&stored, "id")]), "length");
                if num(&n) != 0.0 && !h.call("confirm", &[h.tv("seam.confirmRemove", &[("n", n)]).into()]).is_truthy() {
                    return;
                }
                h.call("setBedSplit", &[JsValue::NULL]);
                h.log(&h.t("seam.removed"));
                mcall(p, "close", &[]);
                return;
            }
            _ => {}
        }
        self.recompute();
        self.show(p, true);
        h.redraw();
    }

    /// Laser: angehakte Schneid-Ebenen übernehmen – nur, wenn wirklich umgehakt wurde (sonst bleibt „automatisch“)
    fn read_cut_layers(&self, p: &JsValue) {
        let draft = self.draft();
        if !draft.is_truthy() || self.h.kind() != "laser" {
            return;
        }
        let Ok(el) = get(p, "el").dyn_into::<Element>() else {
            return;
        };
        let list = el.query_selector_all("#ss-cut input[data-cut]").unwrap();
        let boxes: Vec<web_sys::HtmlInputElement> = (0..list.length()).map(|i| list.get(i).unwrap().unchecked_into()).collect();
        if boxes.is_empty() {
            return;
        }
        let now = arr(get(&self.h.call("laserCutLayers", &[self.h.shapes(), draft.clone()]), "list"));
        let same = boxes.iter().all(|b| {
            let id = b.get_attribute("data-cut");
            let found = now.iter().find(|c| get(c, "id").as_string() == id);
            let on = nn(found.map(|c| get(&c, "on")).unwrap_or(JsValue::UNDEFINED), false.into());
            on == JsValue::from_bool(b.checked())
        });
        if same {
            return;
        }
        let ids: Array = boxes
            .iter()
            .filter(|b| b.checked())
            .map(|b| JsValue::from(b.get_attribute("data-cut").unwrap_or_default()))
            .collect();
        if ids.length() > 0 {
            set(&draft, "cutLayers", &ids);
        } else {
            let _ = Reflect::delete_property(draft.unchecked_ref::<Object>(), &"cutLayers".into());
        }
    }

    /// Felder der gewählten Fuge lesen
    fn read_fields(&self, p: &JsValue) {
        self.read_cut_layers(p);
        let s = self.cur();
        if !s.is_truthy() {
            return;
        }
        let n = |q: &str, k: &str| mcall(p, "num", &[q.into(), get(&s, k)]);
        let joint = pq(p, "#ss-joint").map(|e| get(&e, "value")).unwrap_or(JsValue::UNDEFINED);
        let size_q = if jstr(&get(&s, "joint")) == "finger" {
            "#ss-fsize"
        } else {
            "#ss-size"
        };
        let raw = obj(&[
            ("axis", get(&s, "axis")),
            ("pos", n("#ss-pos", "pos")),
            ("joint", joint),
            ("size", n(size_q, "size")),
            ("depth", n("#ss-depth", "depth")),
            ("count", n("#ss-count", "count")),
            ("spacing", n("#ss-spacing", "spacing")),
            ("clearance", n("#ss-clear", "clearance")),
            ("alternate", mcall(p, "check", &["#ss-alt".into()])),
        ]);
        let next = self.h.call("cleanSeam", &[raw]);
        if !next.is_truthy() {
            return;
        }
        let joint_changed = get(&next, "joint") != get(&s, "joint");
        set(&get(&self.draft(), "seams"), &jstr(&self.sel.get().into()), &next);
        self.remember(&next);
        if joint_changed {
            self.rows(p, &next);
            let v = jstr(&get(&next, "size"));
            set_value(p, "#ss-fsize", &v);
            set_value(p, "#ss-size", &v);
        }
    }

    /// Welche Zeilen zur Verbindung gehören
    fn rows(&self, p: &JsValue, s: &JsValue) {
        let disp = |q: &str, v: &str| {
            if let Some(e) = pq(p, q) {
                let _ = e.style().set_property("display", v);
            }
        };
        let on = |q: &str, yes: bool| disp(q, if yes { "" } else { "none" });
        let j = if s.is_truthy() {
            jstr(&get(s, "joint"))
        } else {
            "undefined".into()
        };
        disp("#ss-fields", if s.is_truthy() { "flex" } else { "none" });
        on("#ss-size-row", j == "puzzle");
        on("#ss-fsize-row", j == "finger");
        on("#ss-depth-row", j == "finger");
        on("#ss-count-row", j != "butt");
        on("#ss-spacing-row", j == "puzzle");
        on("#ss-clear-row", j != "butt");
        on("#ss-alt-row", j == "puzzle");
    }

    /// Fenster füllen. fields = auch die Eingabefelder neu setzen (nicht, während darin getippt wird)
    fn show(&self, p: &JsValue, fields: bool) {
        let h = &self.h;
        let draft = self.draft();
        if !draft.is_truthy() {
            return;
        }
        let s = self.cur();
        let sel = self.sel.get();
        let seams: Vec<serde_json::Value> = self
            .seams()
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let label = h.tv(
                    if jstr(&get(&m, "axis")) == "x" { "seam.rowX" } else { "seam.rowY" },
                    &[
                        ("n", (i as f64 + 1.0).into()),
                        ("pos", h.len_u(num(&get(&m, "pos")), 1)),
                        ("joint", h.t(&format!("seam.joint.{}", jstr(&get(&m, "joint")))).into()),
                    ],
                );
                serde_json::json!({ "label": label, "sel": i as f64 == sel })
            })
            .collect();
        if let Some(el) = pq(p, "#ss-list") {
            let d = serde_json::json!({ "seams": seams, "none": h.t("seam.none") });
            let _ = crate::splitw::mount_seam_list(el, &d.to_string());
        }
        if fields {
            self.rows(p, &s);
            if s.is_truthy() {
                for (q, k) in [
                    ("#ss-pos", "pos"),
                    ("#ss-size", "size"),
                    ("#ss-fsize", "size"),
                    ("#ss-depth", "depth"),
                    ("#ss-count", "count"),
                    ("#ss-spacing", "spacing"),
                    ("#ss-clear", "clearance"),
                ] {
                    #[allow(deprecated)]
                    let fixed = js_sys::Number::new(&get(&s, k))
                        .to_fixed(3)
                        .map(JsValue::from)
                        .unwrap_or(JsValue::UNDEFINED);
                    set_value(p, q, &jstr(&num(&fixed).into()));
                }
                if let Some(e) = pq(p, "#ss-joint") {
                    set(&e, "value", &get(&s, "joint"));
                }
                if let Some(e) = pq(p, "#ss-alt") {
                    set(&e, "checked", &get(&s, "alternate"));
                }
            }
        }
        let r = self.res();
        let kind = h.kind();
        if kind == "laser" {
            // Schneid-Ebenen: Farbe + Name zum Anhaken (Namen sind fremder Text → nur als Text)
            let cut = h.call("laserCutLayers", &[h.shapes(), draft.clone()]);
            let list = arr(get(&cut, "list"));
            let items: Vec<serde_json::Value> = list
                .iter()
                .map(|c| {
                    serde_json::json!({ "id": jstr(&get(&c, "id")), "color": jstr(&get(&c, "color")),
                        "name": jstr(&get(&c, "name")), "on": get(&c, "on").is_truthy() })
                })
                .collect();
            if let Some(el) = pq(p, "#ss-cut") {
                let _ = crate::splitw::mount_cut_layers(el, &serde_json::Value::Array(items).to_string());
            }
            if let Some(el) = pq(p, "#ss-cut-auto") {
                let auto = get(&cut, "auto").is_truthy() && list.length() > 0;
                el.set_text_content(Some(&if auto { h.t("seam.cutAuto") } else { String::new() }));
            }
        }
        let joined = s.is_truthy() && jstr(&get(&s, "joint")) != "butt";
        let lay = arr(get(&r, "seams")).iter().find(|l| num(&get(l, "index")) == sel);
        let clear2 = 2.0 * num(&nn(get(&s, "clearance"), 0.into()));
        let tool_dia = num(&get(&r, "toolDia"));
        let gap = if !r.is_truthy() {
            String::new()
        } else if kind == "laser" {
            if tool_dia > 0.0 {
                h.tv(
                    if joined { "seam.gapLaser" } else { "seam.toolLaser" },
                    &[
                        ("g", h.len_u(clear2, 2)),
                        ("k", h.len_u(tool_dia, 2)),
                        ("h", h.len_u(num(&get(&r, "kerfShift")), 3)),
                    ],
                )
            } else {
                String::new()
            }
        } else if kind == "plasma" {
            let rho = num(&nn(get(&get(&lay.unwrap_or(JsValue::UNDEFINED), "profile"), "rho"), 0.into()));
            h.tv(
                if joined { "seam.gapPlasma" } else { "seam.toolPlasma" },
                &[("g", h.len_u(clear2, 2)), ("k", h.len_u(tool_dia, 2)), ("r", h.len_u(rho, 1))],
            )
        } else if joined {
            h.tv(
                "seam.gap",
                &[("g", h.len_u(2.0 * num(&get(&s, "clearance")), 2)), ("d", h.len_u(tool_dia, 2))],
            )
        } else {
            h.tv("seam.tool", &[("d", h.len_u(tool_dia, 2))])
        };
        if let Some(el) = pq(p, "#ss-gap") {
            el.set_text_content(Some(&gap));
        }
        let pieces = arr(get(&r, "pieces"));
        let items: Vec<serde_json::Value> = if r.is_truthy() {
            pieces
                .iter()
                .map(|pc| {
                    let ext = get(&pc, "extent");
                    let (w, hh) = if ext.is_truthy() {
                        (
                            num(&get(&ext, "maxX")) - num(&get(&ext, "minX")),
                            num(&get(&ext, "maxY")) - num(&get(&ext, "minY")),
                        )
                    } else {
                        (0.0, 0.0)
                    };
                    let fits = get(&pc, "fits").is_truthy();
                    let rest = format!(
                        " {} × {} {}",
                        jstr(&h.len_short(w, 1)),
                        jstr(&h.len_short(hh, 1)),
                        if fits { "✓" } else { "✗" }
                    );
                    serde_json::json!({ "name": jstr(&get(&pc, "name")), "rest": rest, "fits": fits,
                        "tip": h.t(if fits { "seam.fits" } else { "seam.noFits" }) })
                })
                .collect()
        } else {
            Vec::new()
        };
        if let Some(el) = pq(p, "#ss-pieces") {
            let _ = crate::splitw::mount_split_pieces(el, &serde_json::Value::Array(items).to_string());
        }
        let issues: Vec<serde_json::Value> = arr(get(&r, "issues"))
            .iter()
            .filter(|i| jstr(&get(i, "code")) != "noFit")
            .map(|i| serde_json::json!({ "error": jstr(&get(&i, "level")) == "error", "text": self.issue_text(&i) }))
            .collect();
        if let Some(el) = pq(p, "#ss-issues") {
            let _ = crate::splitw::mount_split_issues(el, &serde_json::Value::Array(issues).to_string());
        }
        let bad: Vec<String> = pieces
            .iter()
            .filter(|pc| !get(pc, "fits").is_truthy())
            .map(|pc| jstr(&get(&pc, "name")))
            .collect();
        let ok = get(&r, "ok").is_truthy();
        let text = if !r.is_truthy() {
            String::new()
        } else if !ok {
            h.t("seam.fixFirst")
        } else if !bad.is_empty() {
            h.tv("seam.someNoFit", &[("names", bad.join(", ").into())])
        } else {
            h.tv("seam.allFit", &[("n", pieces.length().into())])
        };
        mcall(p, "info", &[text.into(), (r.is_truthy() && (!ok || !bad.is_empty())).into()]);
    }

    /// OK: Stücke erzeugen (false = Fenster bleibt offen)
    fn create(self: &Rc<Self>) -> JsValue {
        let h = &self.h;
        let draft = self.draft();
        if !draft.is_truthy() || !self.res().is_truthy() {
            return false.into();
        }
        self.recompute();
        let r = self.res();
        let info = |key: &str| {
            mcall(&self.panel(), "info", &[h.t(key).into(), true.into()]);
        };
        if !r.is_truthy() || !get(&r, "ok").is_truthy() {
            info("seam.fixFirst");
            return false.into();
        }
        let pieces = arr(get(&r, "pieces"));
        if num(&get(&get(&draft, "seams"), "length")) == 0.0 || pieces.length() < 2 {
            info("seam.needSeam");
            return false.into();
        }
        let bad: Vec<String> = pieces
            .iter()
            .filter(|pc| !get(pc, "fits").is_truthy())
            .map(|pc| jstr(&get(&pc, "name")))
            .collect();
        if !bad.is_empty()
            && !h
                .call("confirm", &[h.tv("seam.confirmNoFit", &[("names", bad.join(", ").into())]).into()])
                .is_truthy()
        {
            return false.into();
        }
        let stored = h.call("bedSplit", &[]);
        let old = if stored.is_truthy() {
            get(&h.call("pieceBeds", &[get(&stored, "id")]), "length")
        } else {
            0.into()
        };
        if num(&old) != 0.0 && !h.call("confirm", &[h.tv("seam.confirmRemake", &[("n", old)]).into()]).is_truthy() {
            return false.into();
        }
        let names: Vec<String> = pieces.iter().map(|pc| jstr(&get(&pc, "name"))).collect();
        let promise = h.call("makePieces", &[draft, h.shapes(), r.clone()]);
        let me = self.clone();
        let done = Closure::<dyn FnMut(JsValue) -> JsValue>::new(move |n: JsValue| {
            let h = &me.h;
            h.log(&h.tv("seam.made", &[("n", n), ("names", names.join(", ").into())]));
            for i in arr(get(&r, "issues")).iter() {
                if jstr(&get(&i, "code")) != "noFit" {
                    h.log(&format!("{} {}", h.t("log.warning"), me.issue_text(&i)));
                }
            }
            true.into()
        })
        .into_js_value();
        mcall(&promise, "then", &[done])
    }

    // ------------------------------------------------------------ Zeichenfläche

    /// Wird nach dem normalen Zeichnen aufgerufen – ohne Fugen passiert nichts
    fn draw(&self, ctx: &JsValue) {
        let h = &self.h;
        let draft = self.draft();
        let live = self.panel().is_truthy() && draft.is_truthy() && self.draft_bed.get() == num(&h.call("activeBed", &[]));
        let setup = if live { draft } else { h.call("bedSplit", &[]) };
        if !setup.is_truthy() || num(&get(&get(&setup, "seams"), "length")) == 0.0 {
            return;
        }
        let st = h.call("app", &[]);
        let (scale, ox, oy) = (num(&get(&st, "scale")), num(&get(&st, "offsetX")), num(&get(&st, "offsetY")));
        let k = h.k();
        let bh = num(&get(&h.call("bedSizeMm", &[]), "h")) * k;
        let sx = |x: f64| x * k * scale + ox;
        let sy = |y: f64| (bh - y * k) * scale + oy;
        let c: web_sys::CanvasRenderingContext2d = ctx.clone().unchecked_into();
        c.save();
        set(ctx, "lineJoin", &"round".into());
        set(ctx, "textAlign", &"center".into());
        set(ctx, "textBaseline", &"middle".into());
        let dash = |list: &[f64]| {
            let a: Array = list.iter().map(|v| JsValue::from(*v)).collect();
            mcall(ctx, "setLineDash", &[a.into()]);
        };
        let res = self.res();
        if live && res.is_truthy() && get(&res, "bounds").is_truthy() {
            let pt = |q: &JsValue| (num(&get(q, "0")), num(&get(q, "1")));
            // Stücke einfärben: grün passt, rot passt nicht
            let pieces = arr(get(&res, "pieces"));
            for pc in pieces.iter() {
                c.begin_path();
                for poly in arr(get(&pc, "region")).iter() {
                    for ring in arr(poly).iter() {
                        for (i, q) in arr(ring).iter().enumerate() {
                            let (x, y) = pt(&q);
                            if i > 0 {
                                c.line_to(sx(x), sy(y));
                            } else {
                                c.move_to(sx(x), sy(y));
                            }
                        }
                        c.close_path();
                    }
                }
                let fits = get(&pc, "fits").is_truthy();
                set(
                    ctx,
                    "fillStyle",
                    &(if fits { "rgba(52,209,123,0.10)" } else { "rgba(255,90,90,0.20)" }).into(),
                );
                mcall(ctx, "fill", &["evenodd".into()]);
                set(
                    ctx,
                    "strokeStyle",
                    &(if fits { "rgba(52,209,123,0.9)" } else { "rgba(255,90,90,0.95)" }).into(),
                );
                set(ctx, "lineWidth", &1.3.into());
                c.stroke();
            }
            // Fugen (Trennlinie mit Verbindung), die gewählte dicker
            for l in arr(get(&res, "seams")).iter() {
                c.begin_path();
                for (i, q) in arr(get(&l, "line")).iter().enumerate() {
                    let (x, y) = pt(&q);
                    if i > 0 {
                        c.line_to(sx(x), sy(y));
                    } else {
                        c.move_to(sx(x), sy(y));
                    }
                }
                let chosen = num(&get(&l, "index")) == self.sel.get();
                set(ctx, "strokeStyle", &"#ffb454".into());
                set(ctx, "lineWidth", &(if chosen { 2.4 } else { 1.2 }).into());
                dash(if chosen { &[] } else { &[7.0, 4.0] });
                c.stroke();
            }
            dash(&[]);
            for pc in pieces.iter() {
                let region = arr(get(&pc, "region"));
                let at = if region.length() > 0 { Some(centre(&region)) } else { None };
                label(ctx, &jstr(&get(&pc, "name")), at, &sx, &sy, get(&pc, "fits").is_truthy());
            }
        } else {
            // gespeicherte Fugen: gerade gestrichelte Linien und die Namen der Zellen
            let g = h.call("groupBounds", &[get(&st, "shapes")]);
            if !g.is_truthy() {
                c.restore();
                return;
            }
            let (x0, y0, x1, y1) = (
                num(&get(&g, "minX")) / k,
                num(&get(&g, "minY")) / k,
                num(&get(&g, "maxX")) / k,
                num(&get(&g, "maxY")) / k,
            );
            set(ctx, "strokeStyle", &"rgba(255,180,84,0.85)".into());
            set(ctx, "lineWidth", &1.2.into());
            dash(&[7.0, 4.0]);
            c.begin_path();
            let seams = arr(get(&setup, "seams"));
            for m in seams.iter() {
                let pos = num(&get(&m, "pos"));
                if jstr(&get(&m, "axis")) == "x" {
                    c.move_to(sx(pos), sy(y0) + 10.0);
                    c.line_to(sx(pos), sy(y1) - 10.0);
                } else {
                    c.move_to(sx(x0) - 10.0, sy(pos));
                    c.line_to(sx(x1) + 10.0, sy(pos));
                }
            }
            c.stroke();
            dash(&[]);
            let cuts = |axis: &str, lo: f64, hi: f64| {
                let mut v: Vec<f64> = seams
                    .iter()
                    .filter(|m| jstr(&get(m, "axis")) == axis)
                    .map(|m| num(&get(&m, "pos")))
                    .filter(|p| *p > lo && *p < hi)
                    .collect();
                v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let mut out = vec![lo];
                out.extend(v);
                out.push(hi);
                out
            };
            let (xs, ys) = (cuts("x", x0, x1), cuts("y", y0, y1));
            for col in 0..xs.len() - 1 {
                for row in 0..ys.len() - 1 {
                    let name = piece_name(col as f64, (ys.len() - 2 - row) as f64);
                    let at = ((xs[col] + xs[col + 1]) / 2.0, (ys[row] + ys[row + 1]) / 2.0);
                    label(ctx, &name, Some(at), &sx, &sy, true);
                }
            }
        }
        c.restore();
    }

    // ------------------------------------------------------------ Fugen ziehen

    fn world(&self, canvas: &web_sys::HtmlCanvasElement, e: &web_sys::MouseEvent) -> (f64, f64) {
        let r = canvas.get_bounding_client_rect();
        let st = self.h.call("app", &[]);
        let k = self.h.k();
        let bh = num(&get(&self.h.call("bedSizeMm", &[]), "h")) * k;
        let px = (e.client_x() as f64 - r.left()) * (canvas.width() as f64 / r.width());
        let py = (e.client_y() as f64 - r.top()) * (canvas.height() as f64 / r.height());
        let (scale, ox, oy) = (num(&get(&st, "scale")), num(&get(&st, "offsetX")), num(&get(&st, "offsetY")));
        ((px - ox) / scale / k, (bh - (py - oy) / scale) / k)
    }
    fn hit(&self, canvas: &web_sys::HtmlCanvasElement, e: &web_sys::MouseEvent) -> f64 {
        if !self.panel().is_truthy() || !self.draft().is_truthy() || self.draft_bed.get() != num(&self.h.call("activeBed", &[])) {
            return -1.0;
        }
        let (x, y) = self.world(canvas, e);
        let tol = 6.0 / (num(&get(&self.h.call("app", &[]), "scale")) * self.h.k());
        let (mut best, mut bd) = (-1.0, tol);
        for (i, m) in self.seams().iter().enumerate() {
            let d = ((if jstr(&get(&m, "axis")) == "x" { x } else { y }) - num(&get(&m, "pos"))).abs();
            if d <= bd {
                bd = d;
                best = i as f64;
            }
        }
        best
    }
}

fn centre(m: &Array) -> (f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for poly in m.iter() {
        for q in arr(get(&poly, "0")).iter() {
            let (x, y) = (num(&get(&q, "0")), num(&get(&q, "1")));
            x0 = jmin(x0, x);
            x1 = jmax(x1, x);
            y0 = jmin(y0, y);
            y1 = jmax(y1, y);
        }
    }
    ((x0 + x1) / 2.0, (y0 + y1) / 2.0)
}

fn label(ctx: &JsValue, name: &str, at: Option<(f64, f64)>, sx: &dyn Fn(f64) -> f64, sy: &dyn Fn(f64) -> f64, ok: bool) {
    let Some((ax, ay)) = at else {
        return;
    };
    let c: &web_sys::CanvasRenderingContext2d = ctx.unchecked_ref();
    let (x, y) = (sx(ax), sy(ay));
    set(ctx, "font", &"700 18px system-ui, sans-serif".into());
    let w = num(&get(&mcall(ctx, "measureText", &[name.into()]), "width")) + 14.0;
    set(
        ctx,
        "fillStyle",
        &(if ok { "rgba(20,24,30,0.78)" } else { "rgba(120,20,20,0.85)" }).into(),
    );
    c.begin_path();
    mcall(
        ctx,
        "roundRect",
        &[(x - w / 2.0).into(), (y - 14.0).into(), w.into(), 28.into(), 7.into()],
    );
    mcall(ctx, "fill", &[]);
    set(ctx, "fillStyle", &"#ffcf8f".into());
    mcall(ctx, "fillText", &[name.into(), x.into(), (y + 1.0).into()]);
}

/// „Großes Teil teilen“ verdrahten; gibt { open(), draw(ctx) } zurück. host: siehe `initSplitPanel` in splitPanel.ts
#[wasm_bindgen]
pub fn split_panel_init(host: JsValue) -> JsValue {
    let me = Rc::new(Split {
        h: Host(host),
        panel: RefCell::new(JsValue::NULL),
        draft: RefCell::new(JsValue::NULL),
        draft_bed: Cell::new(-1.0),
        sel: Cell::new(0.0),
        res: RefCell::new(JsValue::NULL),
        drag: Cell::new(-1.0),
        ready: Cell::new(false),
        pending: Cell::new(false),
    });
    let m = me.clone();
    let open = Closure::<dyn Fn()>::new(move || m.open()).into_js_value();
    let m = me.clone();
    let draw = Closure::<dyn Fn(JsValue)>::new(move |ctx: JsValue| m.draw(&ctx)).into_js_value();
    let api = obj(&[("open", open), ("draw", draw)]);
    let doc = web_sys::window().unwrap().document().unwrap();
    let Some(canvas) = doc
        .get_element_by_id("cnc-canvas")
        .and_then(|c| c.dyn_into::<web_sys::HtmlCanvasElement>().ok())
    else {
        return api;
    };
    let w = web_sys::window().unwrap();
    // läuft vor dem normalen Klick (capture), damit dort keine Auswahl-Box startet
    let (m, cv) = (me.clone(), canvas.clone());
    let down = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |e: web_sys::MouseEvent| {
        if e.button() != 0 {
            return;
        }
        let i = m.hit(&cv, &e);
        if i < 0.0 {
            return;
        }
        e.stop_immediate_propagation();
        e.prevent_default();
        m.drag.set(i);
        m.sel.set(i);
        let p = m.panel();
        if p.is_truthy() {
            m.show(&p, true);
        }
        m.h.redraw();
    })
    .into_js_value();
    let _ = canvas.add_event_listener_with_callback_and_bool("mousedown", down.unchecked_ref(), true);
    let (m, cv) = (me.clone(), canvas.clone());
    on(&w, "mousemove", move |e: web_sys::MouseEvent| {
        let (panel, draft) = (m.panel(), m.draft());
        if m.drag.get() < 0.0 || !draft.is_truthy() || !panel.is_truthy() {
            if panel.is_truthy() && draft.is_truthy() {
                let i = m.hit(&cv, &e);
                let cur = if i < 0.0 {
                    ""
                } else if jstr(&get(&m.seams().get(i as u32), "axis")) == "x" {
                    "col-resize"
                } else {
                    "row-resize"
                };
                let _ = cv.style().set_property("cursor", cur);
            }
            return;
        }
        let seam = m.seams().get(m.drag.get() as u32);
        let bx = m.drawing_box();
        if !seam.is_truthy() || !bx.is_truthy() {
            return;
        }
        let (x, y) = m.world(&cv, &e);
        let xa = jstr(&get(&seam, "axis")) == "x";
        let lo = num(&get(&bx, if xa { "minX" } else { "minY" })) + 1.0;
        let hi = num(&get(&bx, if xa { "maxX" } else { "maxY" })) - 1.0;
        // auf halbe Millimeter, mit Umschalt frei
        let raw = if xa { x } else { y };
        let snapped = if e.shift_key() {
            jround(raw * 100.0) / 100.0
        } else {
            jround(raw * 2.0) / 2.0
        };
        set(&seam, "pos", &jmax(lo, jmin(hi, snapped)).into());
        if m.pending.get() {
            return;
        }
        m.pending.set(true);
        let m2 = m.clone();
        let f = Closure::once_into_js(move || {
            m2.pending.set(false);
            let p = m2.panel();
            if !p.is_truthy() || !m2.draft().is_truthy() {
                return;
            }
            m2.recompute();
            m2.show(&p, true);
            m2.h.redraw();
        });
        let _ = web_sys::window().unwrap().request_animation_frame(f.unchecked_ref());
    });
    let m = me.clone();
    on(&w, "mouseup", move |_: web_sys::MouseEvent| {
        if m.drag.get() < 0.0 {
            return;
        }
        m.drag.set(-1.0);
        let p = m.panel();
        if p.is_truthy() && m.draft().is_truthy() {
            m.recompute();
            m.show(&p, true);
            m.h.redraw();
        }
    });
    let m = me.clone();
    on(&w, "cnc-unit-changed", move |_: web_sys::Event| {
        let p = m.panel();
        if p.is_truthy() {
            m.show(&p, true);
        }
    });
    // andere Maschinen-Art = andere Regeln und Texte: Fenster zu
    let ev = get(&me.h.0, "ev");
    let m = me.clone();
    on(&w, &jstr(&get(&ev, "mode")), move |_: web_sys::Event| {
        let p = m.panel();
        if p.is_truthy() {
            mcall(&p, "close", &[]);
        }
    });
    // Ebene, Schnitt oder Schnittspalt geändert, während das Fenster offen ist: neu rechnen
    for k in ["layers", "plasma"] {
        let m = me.clone();
        on(&w, &jstr(&get(&ev, k)), move |_: web_sys::Event| {
            let p = m.panel();
            if p.is_truthy() && m.draft().is_truthy() {
                m.recompute();
                m.show(&p, false);
                m.h.redraw();
            }
        });
    }
    api
}

/// Hinweis als Text – wie `issueText(i, kind)` bisher (auch fürs Einrichteblatt)
fn issue_text_for(h: &Host, i: &JsValue, kind: &str) -> String {
    let opt = |k: &str, fmt: &str, d: i32| {
        let v = get(i, k);
        if v.is_undefined() {
            JsValue::from("")
        } else {
            h.call(fmt, &[v, d.into()])
        }
    };
    let p = [
        ("seam", JsValue::from(num(&nn(get(i, "seam"), 0.into())) + 1.0)),
        ("piece", nn(get(i, "piece"), "".into())),
        ("n", nn(get(i, "n"), 0.into())),
        ("v", opt("v", "fmtLenU", 2)),
        ("w", opt("w", "fmtLenShort", 1)),
        ("h", opt("h", "fmtLenShort", 1)),
        ("x", opt("x", "fmtLenShort", 1)),
        ("y", opt("y", "fmtLenShort", 1)),
        ("u", h.call("unitName", &[])),
    ];
    let code = jstr(&get(i, "code"));
    let beam = match code.as_str() {
        "knobSmall" => Some("knobSmallBeam"),
        "fingerSmall" => Some("fingerSmallBeam"),
        _ => None,
    };
    let key = match (kind != "mill", beam) {
        (true, Some(b)) => b.to_string(),
        _ => code,
    };
    h.tv(&format!("seam.i.{key}"), &p)
}

/// Hinweis als Text für src/ui/splitPanel.ts (`issueText`); host: t, fmtLenShort, fmtLenU, unitName
#[wasm_bindgen]
pub fn split_issue_text(host: JsValue, i: JsValue, kind: String) -> String {
    issue_text_for(&Host(host), &i, &kind)
}
