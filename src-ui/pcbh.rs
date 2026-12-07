//! PLATINEN-FENSTER (Fräse): ABLAUF IN RUST – vorher src/ui/pcbDialog.ts.
//!
//! Gerber- und Bohrdateien (einzeln oder als ZIP) → Isolationsbahnen, Löcher, Kontur als Formen. Rechnen in src/pcb/
//! bzw. Rust (pcb_isolate), Vorschau in den Canvas, Einfügen. Das Fenster fügt nur Formen ein; gestartet wird nichts.
//! Das Formular zeichnet pcb.rs.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Function, Map, Math, Object, Promise, Reflect, RegExp};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, spawn_local, JsFuture};

const KEY: &str = "cnc_craft_pcb";
const ZIP_MAX: f64 = 32.0 * 1024.0 * 1024.0;
const TEXT_MAX: f64 = 60.0 * 1024.0 * 1024.0;
const ROLES: [&str; 5] = ["top", "bottom", "outline", "drill", "ignore"];
const NUMS: [(&str, &str, f64, f64); 8] = [
    ("pcb-x", "x", -5000.0, 5000.0),
    ("pcb-y", "y", -5000.0, 5000.0),
    ("pcb-thick", "thick", 0.1, 20.0),
    ("pcb-iso-depth", "isoDepth", 0.01, 2.0),
    ("pcb-passes", "passes", 1.0, 40.0),
    ("pcb-overlap", "overlap", 0.0, 90.0),
    ("pcb-drill-more", "drillMore", 0.0, 5.0),
    ("pcb-out-more", "outMore", 0.0, 5.0),
];
const CHECKS: [(&str, &str); 4] = [
    ("pcb-iso-on", "isoOn"),
    ("pcb-drill-on", "drillOn"),
    ("pcb-out-on", "outOn"),
    ("pcb-tabs", "tabs"),
];

thread_local! {
    /// offenes Fenster: weitere Dateien kommen dazu
    static CURRENT: RefCell<Option<Rc<Pcb>>> = const { RefCell::new(None) };
    /// Prüfung der Antwort aus der App (pcb_isolate)
    static USABLE: JsValue = Closure::<dyn Fn(JsValue) -> bool>::new(|r: JsValue| {
        r.is_truthy()
            && Array::is_array(&get(&r, "lines"))
            && Array::is_array(&get(&r, "copper"))
            && Array::is_array(&get(&r, "bridges"))
            && get(&r, "nets").as_f64().is_some_and(f64::is_finite)
            && get(&r, "h").as_f64().is_some_and(f64::is_finite)
    })
    .into_js_value();
}

fn win() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn storage() -> Option<web_sys::Storage> {
    win().local_storage().ok().flatten()
}
fn parse_float(v: &JsValue) -> f64 {
    jnum(&crate::edcmd::global_fn("parseFloat").call1(&JsValue::NULL, v).unwrap_or(JsValue::UNDEFINED))
}
/// `Math.round` wie in JS
fn js_round(x: f64) -> f64 {
    Math::round(x)
}
fn fixed(v: f64, n: u32) -> R<JsValue> {
    mc(&v.into(), "toFixed", &[n.into()])
}
fn n(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}
/// `a ?? b`
fn nn(a: JsValue, b: JsValue) -> JsValue {
    if a.is_null() || a.is_undefined() {
        b
    } else {
        a
    }
}
/// Mausposition mit Nachkommastellen (web_sys liefert nur ganze Zahlen)
fn cxy(e: &JsValue) -> (f64, f64) {
    (jnum(&get(e, "clientX")), jnum(&get(e, "clientY")))
}
fn arr_len(v: &JsValue) -> f64 {
    jnum(&get(v, "length"))
}
fn tools_of(g: &G) -> R<Vec<JsValue>> {
    Ok(items(&g.c("getTools", &[])?)?.iter().collect())
}
fn vbits(g: &G) -> R<Vec<JsValue>> {
    Ok(tools_of(g)?
        .into_iter()
        .filter(|x| matches!(jstr(&get(x, "type")).as_str(), "vbit" | "chamfer" | "endmill"))
        .collect())
}
fn mills(g: &G) -> R<Vec<JsValue>> {
    Ok(tools_of(g)?
        .into_iter()
        .filter(|x| matches!(jstr(&get(x, "type")).as_str(), "endmill" | "bullnose"))
        .collect())
}
fn tool_opts(list: &[JsValue], sel: &JsValue) -> JsValue {
    list.iter()
        .map(|x| {
            obj(&[
                ("v", get(x, "id")),
                ("label", format!("{} · Ø{}", jstr(&get(x, "name")), jstr(&get(x, "diameter"))).into()),
                ("sel", (get(x, "id") == *sel).into()),
            ])
        })
        .collect::<Array>()
        .into()
}

/// Zeichenfläche: Methoden einmal holen, dann direkt rufen
pub(crate) struct Ctx {
    pub(crate) ctx: JsValue,
    fns: RefCell<HashMap<&'static str, Function>>,
}
impl Ctx {
    pub(crate) fn new(ctx: JsValue) -> Self {
        Ctx { ctx, fns: RefCell::new(HashMap::new()) }
    }
    pub(crate) fn c(&self, m: &'static str, a: &[JsValue]) -> R<()> {
        let f = {
            let mut fns = self.fns.borrow_mut();
            match fns.get(m) {
                Some(f) => f.clone(),
                None => {
                    let f: Function = pget(&self.ctx, m)?.dyn_into().map_err(|_| terr(m))?;
                    fns.insert(m, f.clone());
                    f
                }
            }
        };
        f.apply(&self.ctx, &a.iter().cloned().collect::<Array>())?;
        Ok(())
    }
    pub(crate) fn s(&self, k: &str, v: impl Into<JsValue>) {
        set(&self.ctx, k, v);
    }
}

#[derive(Clone, Copy)]
struct View {
    k: f64,
    x: f64,
    y: f64,
    set: bool,
}

struct Pcb {
    g: G,
    log: JsValue,
    redraw: JsValue,
    files: Array,
    o: JsValue,
    hole_tool: Map,
    board: RefCell<JsValue>,
    iso: RefCell<JsValue>,
    iso_err: RefCell<JsValue>,
    busy: Cell<bool>,
    run: Cell<f64>,
    timer: Cell<i32>,
    view: Cell<View>,
    cb: RefCell<JsValue>,
    open: Cell<bool>,
    me: RefCell<Weak<Pcb>>,
    draw_fn: RefCell<JsValue>,
    resize_fn: RefCell<JsValue>,
    drag: Cell<Option<(f64, f64)>>,
}
type P = Rc<Pcb>;

impl Pcb {
    fn say(&self, m: JsValue) -> R<()> {
        fcall(&self.log, &JsValue::NULL, &[m], "log").map(|_| ())
    }
    fn tell(&self, m: JsValue) -> R<()> {
        let cb = self.cb.borrow().clone();
        if cb.is_function() {
            fcall(&cb, &JsValue::NULL, &[stringify(&m)?.into()], "cb")?;
        }
        Ok(())
    }
    fn on(&self, k: &str) -> f64 {
        n(&self.o, k)
    }
    fn flag(&self, k: &str) -> bool {
        get(&self.o, k).is_truthy()
    }
    fn side(&self) -> String {
        jstr(&get(&self.o, "side"))
    }
    fn alive(&self) -> bool {
        self.open.get()
    }
    fn canvas(&self) -> JsValue {
        win()
            .document()
            .and_then(|d| d.query_selector("#pcb-overlay #pcb-cv").ok().flatten())
            .map(JsValue::from)
            .unwrap_or(JsValue::NULL)
    }
    fn tool(&self, id: &JsValue) -> R<JsValue> {
        Ok(tools_of(&self.g)?.into_iter().find(|x| get(x, "id") == *id).unwrap_or(JsValue::NULL))
    }
    /// Loch-Ø auf 2 Stellen
    fn key(d: f64) -> f64 {
        js_round(d * 100.0) / 100.0
    }
    fn copper_files(&self) -> Vec<JsValue> {
        let side = get(&self.o, "side");
        self.files.iter().filter(|f| get(f, "role") == side && get(f, "gerber").is_truthy()).collect()
    }
    fn copper_objs(&self) -> R<Array> {
        let out = Array::new();
        for f in self.copper_files() {
            let objs = pget(&pget(&f, "gerber")?, "objs")?;
            if Array::is_array(&objs) {
                for q in Array::from(&objs).iter() {
                    out.push(&q);
                }
            } else {
                out.push(&objs);
            }
        }
        Ok(out)
    }

    // ---- Listen ----
    fn draw_files(&self) -> R<()> {
        let re = RegExp::new(r"^.*[\\/]", "");
        let rows = Array::new();
        for (i, f) in self.files.iter().enumerate() {
            let name = get(&f, "name");
            let short = mc(&name, "replace", &[re.clone().into(), "".into()])?;
            let drill = get(&f, "drill").is_truthy();
            let opts: Array = ROLES
                .iter()
                .filter(|r| if drill { **r == "drill" || **r == "ignore" } else { **r != "drill" })
                .map(|r| -> R<JsValue> {
                    Ok(obj(&[
                        ("v", (*r).into()),
                        ("label", self.g.c("t", &[format!("pcb.role.{r}").into()])?),
                        ("sel", (get(&f, "role") == JsValue::from(*r)).into()),
                    ]))
                })
                .collect::<R<Vec<_>>>()?
                .into_iter()
                .collect();
            rows.push(&obj(&[("i", (i as f64).into()), ("name", name), ("short", short), ("opts", opts.into())]));
        }
        self.tell(obj(&[("files", rows.into())]))
    }
    fn sizes(&self) -> R<Map> {
        let m = Map::new();
        let board = self.board.borrow().clone();
        let list = Array::new();
        let holes = get(&board, "holes");
        if !holes.is_null() && !holes.is_undefined() {
            for h in items(&holes)?.iter() {
                list.push(&h);
            }
        }
        let slots = get(&board, "slots");
        if !slots.is_null() && !slots.is_undefined() {
            for s in items(&slots)?.iter() {
                list.push(&obj(&[("x", 0.into()), ("y", 0.into()), ("d", pget(&s, "d")?)]));
            }
        }
        for s in items(&self.g.c("bySize", &[list.into()])?)?.iter() {
            m.set(&pget(&s, "d")?, &len(&pget(&s, "holes")?)?.into());
        }
        Ok(m)
    }
    fn size_list(&self) -> R<Vec<(JsValue, f64)>> {
        let m = self.sizes()?;
        let mut out = vec![];
        m.for_each(&mut |v, k| out.push((k, jnum(&v))));
        Ok(out)
    }
    fn draw_holes(&self) -> R<()> {
        let g = &self.g;
        let tools = g.c("getTools", &[])?;
        let tl: Vec<JsValue> = items(&tools)?.iter().collect();
        let rows = Array::new();
        for (d, cnt) in self.size_list()? {
            if !self.hole_tool.has(&d) {
                let p = g.c("pickHoleTool", &[d.clone(), tools.clone()])?;
                let id = if p.is_null() || p.is_undefined() { JsValue::UNDEFINED } else { get(&p, "id") };
                let dv = jnum(&d);
                self.hole_tool.set(&d, &nn(id, if dv <= 3.2 { "new".into() } else { "".into() }));
            }
            let sel = self.hole_tool.get(&d);
            let opts = Array::new();
            for x in &tl {
                let mode = g.c("holeMode", &[d.clone(), x.clone()])?;
                if mode == JsValue::from("no") {
                    continue;
                }
                let mode2 = g.c("holeMode", &[d.clone(), x.clone()])?;
                let what = g.t(if mode2 == JsValue::from("drill") { "pcb.hole.drill" } else { "pcb.hole.mill" })?;
                opts.push(&obj(&[
                    ("v", get(x, "id")),
                    ("label", format!("{}: {}", jstr(&what), jstr(&get(x, "name"))).into()),
                    ("sel", (get(x, "id") == sel).into()),
                ]));
            }
            let df = jnum(&d);
            opts.push(&obj(&[
                ("v", "new".into()),
                ("label", g.tw("pcb.hole.new", &[("d", fixed(df, 2)?)])?),
                ("sel", (sel == JsValue::from("new")).into()),
            ]));
            opts.push(&obj(&[
                ("v", "".into()),
                ("label", g.t("pcb.hole.skip")?),
                ("sel", (sel == JsValue::from("")).into()),
            ]));
            rows.push(&obj(&[
                ("d", d.clone()),
                ("label", format!("{} × Ø {}", jstr(&cnt.into()), jstr(&fixed(df, 2)?)).into()),
                ("opts", opts.into()),
            ]));
        }
        self.tell(obj(&[("holes", rows.into())]))
    }

    // ---- Rechnen ----
    fn compute(&self) -> R<()> {
        let g = &self.g;
        *self.board.borrow_mut() = g.c("boardOf", &[self.files.clone().into()])?;
        self.draw_holes()?;
        *self.iso.borrow_mut() = JsValue::NULL;
        *self.iso_err.borrow_mut() = "".into();
        self.run.set(self.run.get() + 1.0);
        let my = self.run.get();
        let it = self.tool(&get(&self.o, "isoTool"))?;
        let objs = self.copper_objs()?;
        let w = if it.is_truthy() {
            jnum(&g.c("cutWidth", &[it.clone(), get(&self.o, "isoDepth")])?)
        } else {
            0.0
        };
        let wt = if it.is_truthy() {
            g.tw("pcb.width", &[("w", fixed(w, 3)?)])?
        } else {
            g.t("pcb.noIsoTool")?
        };
        self.tell(obj(&[("width", wt)]))?;
        let board = self.board.borrow().clone();
        if !self.flag("isoOn") || !it.is_truthy() || objs.length() == 0 || !board.is_truthy() || !(w > 0.01) {
            self.busy.set(false);
            return self.refresh();
        }
        // Kupfer kann über die Platine hinausragen – das Raster deckt beides ab
        let cb = g.c("gerberBox", &[objs.clone().into()])?;
        let b = pget(&board, "box")?;
        // ohne dunkles Kupfer (oder ohne Antwort von Rust) gibt es nichts zu isolieren
        if !cb.is_truthy() {
            self.busy.set(false);
            return self.refresh();
        }
        let bx = obj(&[
            ("x0", Math::min(n(&b, "x0"), n(&cb, "x0")).into()),
            ("y0", Math::min(n(&b, "y0"), n(&cb, "y0")).into()),
            ("x1", Math::max(n(&b, "x1"), n(&cb, "x1")).into()),
            ("y1", Math::max(n(&b, "y1"), n(&cb, "y1")).into()),
        ]);
        if (n(&bx, "x1") - n(&bx, "x0")) > 1200.0 || (n(&bx, "y1") - n(&bx, "y0")) > 1200.0 {
            *self.iso_err.borrow_mut() = g.t("pcb.tooBig")?;
            self.busy.set(false);
            return self.refresh();
        }
        let job = obj(&[
            ("objs", objs.into()),
            ("box", bx),
            ("width", w.into()),
            ("passes", get(&self.o, "passes")),
            ("overlap", (self.on("overlap") / 100.0).into()),
        ]);
        self.busy.set(true);
        self.refresh()?;
        let me = self.me.borrow().clone();
        if !g.c("importInApp", &[])?.is_truthy() {
            Self::in_window(&me, my, job);
            return Ok(());
        }
        // in der App rechnet Rust die Isolationsbahnen über die Brücke (pcbiso.rs, pcb_isolate); sonst als WebAssembly
        let fallback = Closure::<dyn Fn() -> JsValue>::new(|| JsValue::NULL).into_js_value();
        let opts = obj(&[("usable", USABLE.with(|u| u.clone()))]);
        let p = g.c("readInRust", &["pcb_isolate".into(), obj(&[("job", job.clone())]), fallback, opts])?;
        spawn_local(async move {
            let r = JsFuture::from(Promise::resolve(&p)).await;
            let Some(l) = me.upgrade() else {
                return;
            };
            match r {
                // über JSON wird „unendlich“ (keine enge Stelle) zu null – zurück auf Infinity wie im Fenster
                Ok(r) if r.is_truthy() => {
                    let fixed = spread_with(&r, &[("minGap", nn(get(&r, "minGap"), f64::INFINITY.into()))]);
                    let _ = l.done(my, fixed, "".into());
                }
                _ => Self::in_window(&me, my, job),
            }
        });
        Ok(())
    }
    /// dieselbe Rechnung sofort als WebAssembly (kurz warten, damit „rechnet …“ erst angezeigt wird)
    fn in_window(me: &Weak<Pcb>, my: f64, job: JsValue) {
        let Some(l) = me.upgrade() else {
            return;
        };
        if my != l.run.get() || !l.alive() {
            return;
        }
        let me2 = me.clone();
        let f = Closure::once_into_js(move || {
            let Some(l) = me2.upgrade() else {
                return;
            };
            match l.g.c("isolate", &[job]) {
                Ok(r) => {
                    let _ = l.done(my, r, "".into());
                }
                Err(e) => {
                    let _ = l.done(my, JsValue::NULL, jstr(&e).into());
                }
            }
        });
        let _ = win().set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 20);
    }
    fn done(&self, my: f64, r: JsValue, err: JsValue) -> R<()> {
        if my != self.run.get() || !self.alive() {
            return Ok(());
        }
        *self.iso.borrow_mut() = r;
        *self.iso_err.borrow_mut() = err;
        self.busy.set(false);
        self.refresh()
    }
    fn later(&self) -> R<()> {
        let w = win();
        w.clear_timeout_with_handle(self.timer.get());
        let me = self.me.borrow().clone();
        let f = Closure::once_into_js(move || {
            if let Some(l) = me.upgrade() {
                if l.alive() {
                    let _ = l.compute();
                }
            }
        });
        self.timer.set(w.set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 250)?);
        Ok(())
    }

    // ---- Anzeige ----
    fn fit(&self, cv: &JsValue) {
        let board = self.board.borrow().clone();
        let b = if board.is_truthy() { get(&board, "box") } else { JsValue::UNDEFINED };
        let cw = n(cv, "clientWidth");
        let ch = n(cv, "clientHeight");
        let w = if cw != 0.0 && !cw.is_nan() { cw } else { 600.0 };
        let h = if ch != 0.0 && !ch.is_nan() { ch } else { 400.0 };
        if !b.is_truthy() {
            return;
        }
        let (x0, y0, x1, y1) = (n(&b, "x0"), n(&b, "y0"), n(&b, "x1"), n(&b, "y1"));
        let k = Math::min((w - 30.0) / Math::max(1.0, x1 - x0), (h - 30.0) / Math::max(1.0, y1 - y0));
        self.view.set(View {
            k,
            x: w / 2.0 - (x0 + x1) / 2.0 * k,
            y: h / 2.0 + (y0 + y1) / 2.0 * k,
            set: true,
        });
    }
    fn draw(&self) -> R<()> {
        let cv = self.canvas();
        if !cv.is_truthy() {
            return Ok(());
        }
        let dpr0 = win().device_pixel_ratio();
        let dpr = Math::min(2.0, if dpr0 != 0.0 && !dpr0.is_nan() { dpr0 } else { 1.0 });
        let (w, h) = (n(&cv, "clientWidth"), n(&cv, "clientHeight"));
        if w == 0.0 || w.is_nan() || h == 0.0 || h.is_nan() {
            return Ok(());
        }
        if n(&cv, "width") != js_round(w * dpr) || n(&cv, "height") != js_round(h * dpr) {
            set(&cv, "width", js_round(w * dpr));
            set(&cv, "height", js_round(h * dpr));
        }
        // Schalter „Rust“: über die gemeinsame Rust-Fläche (rustSmallPaint.ts; Rust rechnet selbst mit dpr)
        let sm = self.g.c("smallStart", &[cv.clone(), dpr.into(), self.draw_fn.borrow().clone()])?;
        let c = Ctx {
            ctx: pget(&sm, "ctx")?,
            fns: RefCell::new(HashMap::new()),
        };
        if !get(&sm, "rust").is_truthy() {
            c.c("setTransform", &[dpr.into(), 0.into(), 0.into(), dpr.into(), 0.into(), 0.into()])?;
        }
        c.s("fillStyle", "#14171b");
        c.c("fillRect", &[0.into(), 0.into(), w.into(), h.into()])?;
        let board = self.board.borrow().clone();
        if !board.is_truthy() {
            mc(&sm, "end", &[])?;
            return Ok(());
        }
        if !self.view.get().set {
            self.fit(&cv);
        }
        let v = self.view.get();
        let b = pget(&board, "box")?;
        let (x0, y0, x1, y1) = (n(&b, "x0"), n(&b, "y0"), n(&b, "x1"), n(&b, "y1"));
        let mir = self.side() == "bottom";
        // Rückseite: so gezeigt, wie sie auf der Maschine liegt (gespiegelt)
        let xf = |x: f64| (if mir { x0 + x1 - x } else { x }) * v.k + v.x;
        let yf = |y: f64| v.y - y * v.k;
        let path = |pts: &JsValue, closed: bool, pair: bool| -> R<()> {
            for (i, p) in items(pts)?.iter().enumerate() {
                let (px, py) = if pair {
                    (jnum(&get(&p, "0")), jnum(&get(&p, "1")))
                } else {
                    (n(&p, "x"), n(&p, "y"))
                };
                c.c(if i > 0 { "lineTo" } else { "moveTo" }, &[xf(px).into(), yf(py).into()])?;
            }
            if closed {
                c.c("closePath", &[])?;
            }
            Ok(())
        };
        let loops = pget(&board, "loops")?;
        c.c("beginPath", &[])?;
        if arr_len(&loops) > 0.0 {
            for l in items(&loops)?.iter() {
                path(&l, true, false)?;
            }
        } else {
            c.c(
                "rect",
                &[
                    Math::min(xf(x0), xf(x1)).into(),
                    yf(y1).into(),
                    ((x1 - x0) * v.k).into(),
                    ((y1 - y0) * v.k).into(),
                ],
            )?;
        }
        c.s("fillStyle", "#1d4d33");
        c.c("fill", &["evenodd".into()])?;
        let iso = self.iso.borrow().clone();
        if iso.is_truthy() {
            c.c("beginPath", &[])?;
            for l in items(&pget(&iso, "copper")?)?.iter() {
                path(&l, true, false)?;
            }
            c.s("fillStyle", "#c98a4b");
            c.c("fill", &["evenodd".into()])?;
        } else {
            // noch nicht gerechnet: grob aus den Grundformen
            c.s("fillStyle", "#8a6238");
            c.s("strokeStyle", "#8a6238");
            c.s("lineCap", "round");
            for q in self.copper_objs()?.iter() {
                if !get(&q, "dark").is_truthy() {
                    continue;
                }
                let k = jstr(&get(&q, "k"));
                if k == "stroke" {
                    c.c("beginPath", &[])?;
                    c.s("lineWidth", Math::max(0.5, 2.0 * n(&q, "r") * v.k));
                    let (a, bb) = (get(&q, "a"), get(&q, "b"));
                    c.c("moveTo", &[xf(n(&a, "0")).into(), yf(n(&a, "1")).into()])?;
                    c.c("lineTo", &[xf(n(&bb, "0")).into(), yf(n(&bb, "1")).into()])?;
                    c.c("stroke", &[])?;
                } else if k == "poly" {
                    c.c("beginPath", &[])?;
                    path(&pget(&q, "p")?, true, true)?;
                    c.c("fill", &[])?;
                } else {
                    for p in items(&pget(&q, "parts")?)?.iter() {
                        if !get(&p, "on").is_truthy() {
                            continue;
                        }
                        c.c("beginPath", &[])?;
                        if p.is_object() && Reflect::has(p.unchecked_ref(), &"c".into())? {
                            let cc = get(&p, "c");
                            c.c(
                                "arc",
                                &[xf(n(&cc, "0")).into(), yf(n(&cc, "1")).into(), (n(&cc, "2") * v.k).into(), 0.into(), 7.into()],
                            )?;
                        } else {
                            path(&pget(&p, "p")?, true, true)?;
                        }
                        c.c("fill", &[])?;
                    }
                }
            }
        }
        if iso.is_truthy() && self.flag("isoOn") {
            let it = self.tool(&get(&self.o, "isoTool"))?;
            let wd = if it.is_truthy() {
                jnum(&self.g.c("cutWidth", &[it, get(&self.o, "isoDepth")])?)
            } else {
                0.1
            };
            c.s("lineJoin", "round");
            c.s("lineCap", "round");
            c.s("lineWidth", Math::max(0.7, wd * v.k));
            c.s("strokeStyle", "rgba(120,200,255,0.75)");
            c.c("beginPath", &[])?;
            for l in items(&pget(&iso, "lines")?)?.iter() {
                path(&pget(&l, "pts")?, get(&l, "closed").is_truthy(), false)?;
            }
            c.c("stroke", &[])?;
        }
        if self.flag("drillOn") {
            for hh in items(&pget(&board, "holes")?)?.iter() {
                let skip = !self.hole_tool.get(&Self::key(n(&hh, "d")).into()).is_truthy();
                c.c("beginPath", &[])?;
                c.c(
                    "arc",
                    &[
                        xf(n(&hh, "x")).into(),
                        yf(n(&hh, "y")).into(),
                        Math::max(1.0, n(&hh, "d") / 2.0 * v.k).into(),
                        0.into(),
                        7.into(),
                    ],
                )?;
                c.s("fillStyle", if skip { "rgba(255,90,90,0.85)" } else { "#0b0d10" });
                c.c("fill", &[])?;
                c.s("lineWidth", 1);
                c.s("strokeStyle", "rgba(255,255,255,0.5)");
                c.c("stroke", &[])?;
            }
            for s in items(&pget(&board, "slots")?)?.iter() {
                c.c("beginPath", &[])?;
                path(&pget(&s, "pts")?, false, true)?;
                c.s("lineCap", "round");
                c.s("lineWidth", Math::max(1.0, n(&s, "d") * v.k));
                c.s(
                    "strokeStyle",
                    if self.hole_tool.get(&Self::key(n(&s, "d")).into()).is_truthy() {
                        "#0b0d10"
                    } else {
                        "rgba(255,90,90,0.85)"
                    },
                );
                c.c("stroke", &[])?;
            }
        }
        if self.flag("outOn") {
            c.c("beginPath", &[])?;
            for l in items(&loops)?.iter() {
                path(&l, true, false)?;
            }
            c.s("lineWidth", 1.5);
            c.s("strokeStyle", "#ffe08a");
            c.c("stroke", &[])?;
        }
        if iso.is_truthy() {
            for q in items(&pget(&iso, "bridges")?)?.iter().take(400) {
                c.c("beginPath", &[])?;
                c.c("arc", &[xf(n(&q, "x")).into(), yf(n(&q, "y")).into(), 7.into(), 0.into(), 7.into()])?;
                c.s("lineWidth", 2);
                c.s("strokeStyle", "#ff4d4d");
                c.c("stroke", &[])?;
            }
        }
        mc(&sm, "end", &[])?;
        Ok(())
    }

    fn bridges_text(&self, iso: &JsValue) -> R<JsValue> {
        let (mg, h) = (n(iso, "minGap"), n(iso, "h"));
        let gtxt: JsValue = if mg < h { format!("< {}", jstr(&fixed(h, 2)?)).into() } else { fixed(mg, 2)? };
        self.g.tw("pcb.warnBridges", &[("n", len(&pget(iso, "bridges")?)?.into()), ("g", gtxt)])
    }
    fn refresh(&self) -> R<()> {
        let g = &self.g;
        let board = self.board.borrow().clone();
        let iso = self.iso.borrow().clone();
        let b = if board.is_truthy() { get(&board, "box") } else { JsValue::UNDEFINED };
        let mut warn: Vec<String> = vec![];
        let info: String = if !b.is_truthy() {
            jstr(&g.t("pcb.nothing")?)
        } else {
            let holes_n = len(&pget(&board, "holes")?)? + len(&pget(&board, "slots")?)?;
            let a = g.tw(
                "pcb.info",
                &[
                    ("w", fixed(n(&b, "x1") - n(&b, "x0"), 2)?),
                    ("h", fixed(n(&b, "y1") - n(&b, "y0"), 2)?),
                    ("n", holes_n.into()),
                ],
            )?;
            let tail = if self.busy.get() {
                g.t("pcb.busy")?
            } else if iso.is_truthy() {
                g.tw("pcb.infoIso", &[("n", len(&pget(&iso, "lines")?)?.into()), ("nets", pget(&iso, "nets")?)])?
            } else {
                "".into()
            };
            format!("{} {}", jstr(&a), jstr(&tail))
        };
        if b.is_truthy() {
            if self.flag("isoOn") && self.copper_files().is_empty() {
                let side = g.c("t", &[format!("pcb.side.{}", self.side()).into()])?;
                warn.push(jstr(&g.tw("pcb.warnNoCopper", &[("side", side)])?));
            }
            let ie = self.iso_err.borrow().clone();
            if ie.is_truthy() {
                warn.push(jstr(&ie));
            }
            let it = self.tool(&get(&self.o, "isoTool"))?;
            let iw = if it.is_truthy() {
                jnum(&g.c("cutWidth", &[it, get(&self.o, "isoDepth")])?)
            } else {
                0.0
            };
            if self.flag("isoOn") && iw > 0.6 {
                warn.push(jstr(&g.tw("pcb.warnWide", &[("w", fixed(iw, 2)?)])?));
            }
            if iso.is_truthy() && len(&pget(&iso, "bridges")?)? > 0.0 {
                warn.push(jstr(&self.bridges_text(&iso)?));
            }
            if iso.is_truthy() && n(&iso, "h") > 0.06 {
                warn.push(jstr(&g.tw("pcb.warnCoarse", &[("h", fixed(n(&iso, "h"), 2)?)])?));
            }
            let loops_n = len(&pget(&board, "loops")?)?;
            if self.flag("outOn") && loops_n == 0.0 {
                warn.push(jstr(&g.t("pcb.warnNoOutline")?));
            }
            let open = get(&board, "open");
            if self.flag("outOn") && open.is_truthy() {
                warn.push(jstr(&g.tw("pcb.warnOpen", &[("n", open)])?));
            }
            let off = g.c("holesOff", &[board.clone()])?;
            if off.is_truthy() {
                warn.push(jstr(&g.tw("pcb.warnHolesOff", &[("n", off)])?));
            }
            if self
                .files
                .iter()
                .any(|f| get(&f, "role") == JsValue::from("drill") && get(&get(&f, "drill"), "guessed").is_truthy())
            {
                warn.push(jstr(&g.t("pcb.warnFormat")?));
            }
            let mut skip = 0.0;
            for (d, c) in self.size_list()? {
                if !self.hole_tool.get(&d).is_truthy() {
                    skip += c;
                }
            }
            if self.flag("drillOn") && skip != 0.0 {
                warn.push(jstr(&g.tw("pcb.warnSkip", &[("n", skip.into())])?));
            }
            let bad = js_sys::Set::new(&JsValue::UNDEFINED);
            for f in self.files.iter() {
                if get(&f, "role") == JsValue::from("ignore") {
                    continue;
                }
                for src in ["gerber", "drill"] {
                    let w = get(&get(&f, src), "warnings");
                    if !w.is_null() && !w.is_undefined() {
                        for x in items(&w)?.iter() {
                            bad.add(&x);
                        }
                    }
                }
            }
            if bad.size() > 0 {
                let mut list = vec![];
                bad.for_each(&mut |x, _, _| list.push(x));
                let mut names = vec![];
                for x in list {
                    names.push(jstr(&g.c("t", &[format!("pcb.read.{}", jstr(&x)).into()])?));
                }
                warn.push(jstr(&g.tw("pcb.warnRead", &[("list", names.join(", ").into())])?));
            }
            let bed = g.c("bedSizeMm", &[])?;
            let (ox, oy) = (self.on("x"), self.on("y"));
            if ox < 0.0 || oy < 0.0 || ox + n(&b, "x1") - n(&b, "x0") > n(&bed, "w") || oy + n(&b, "y1") - n(&b, "y0") > n(&bed, "h") {
                warn.push(jstr(&g.tw("pcb.warnBed", &[("w", get(&bed, "w")), ("h", get(&bed, "h"))])?));
            }
        }
        let vals = Object::new();
        for (id, k, _, _) in NUMS {
            Reflect::set(&vals, &id.into(), &jstr(&get(&self.o, k)).into())?;
        }
        let checks = Object::new();
        for (id, k) in CHECKS {
            Reflect::set(&checks, &id.into(), &get(&self.o, k))?;
        }
        let ok_off = !board.is_truthy() || self.busy.get() || {
            let iso_ok = self.flag("isoOn") && iso.is_truthy() && len(&pget(&iso, "lines")?)? > 0.0;
            let drill_ok = self.flag("drillOn") && (len(&pget(&board, "holes")?)? > 0.0 || len(&pget(&board, "slots")?)? > 0.0);
            let out_ok = self.flag("outOn") && len(&pget(&board, "loops")?)? > 0.0;
            !(iso_ok || drill_ok || out_ok)
        };
        let warn_s: Vec<String> = warn.iter().map(|x| format!("⚠ {x}")).collect();
        self.tell(obj(&[(
            "status",
            obj(&[
                ("vals", vals.into()),
                ("checks", checks.into()),
                ("side", get(&self.o, "side")),
                ("info", info.into()),
                ("warn", warn_s.join("\n").into()),
                ("okOff", ok_off.into()),
            ]),
        )]))?;
        self.draw()
    }

    // ---- Bedienung ----
    fn close(&self) -> R<()> {
        self.run.set(self.run.get() + 1.0);
        win().clear_timeout_with_handle(self.timer.get());
        let rf = self.resize_fn.borrow().clone();
        if rf.is_function() {
            win().remove_event_listener_with_callback("resize", rf.unchecked_ref())?;
        }
        self.open.set(false);
        crate::pcb::close_pcb();
        CURRENT.with(|c| c.borrow_mut().take());
        Ok(())
    }
    fn ok(&self) -> R<()> {
        let g = &self.g;
        let board = self.board.borrow().clone();
        if !board.is_truthy() || self.busy.get() {
            return Ok(());
        }
        if let Some(s) = storage() {
            let _ = s.set_item(KEY, &stringify(&self.o)?);
        }
        // fehlende Bohrer anlegen (Schnittwerte vorsichtig: Platine, Hartmetall)
        let made = Map::new();
        let need: Vec<JsValue> = if self.flag("drillOn") {
            self.size_list()?.into_iter().map(|(d, _)| d).collect()
        } else {
            vec![]
        };
        for d in &need {
            if self.hole_tool.get(d) == JsValue::from("new") {
                let dv = jnum(d);
                let spec = obj(&[
                    ("name", g.tw("pcb.drillName", &[("d", fixed(dv, 2)?)])?),
                    ("type", "drill".into()),
                    ("diameter", d.clone()),
                    ("shankDia", 3.175.into()),
                    ("fluteLen", Math::max(8.0, dv * 8.0).into()),
                    ("length", 38.into()),
                    ("flutes", 2.into()),
                    ("angle", 130.into()),
                    ("stepZ", Math::max(0.2, Math::min(1.0, dv)).into()),
                    ("feedrate", 120.into()),
                    ("plungeFeed", 120.into()),
                    ("rpm", 20000.into()),
                ]);
                made.set(d, &g.c("addTool", &[spec])?);
            }
        }
        let hole_for = {
            let (g2, made, ht) = (G(g.0.clone()), made.clone(), self.hole_tool.clone());
            Closure::<dyn Fn(JsValue) -> Result<JsValue, JsValue>>::new(move |d: JsValue| {
                let k: JsValue = Self::key(jnum(&d)).into();
                let m = made.get(&k);
                if !m.is_null() && !m.is_undefined() {
                    return Ok(m);
                }
                let id = ht.get(&k);
                let id = if id.is_truthy() { id } else { "".into() };
                Ok(tools_of(&g2)?.into_iter().find(|x| get(x, "id") == id).unwrap_or(JsValue::NULL))
            })
        };
        let mirror = self.side() == "bottom";
        let it = self.tool(&get(&self.o, "isoTool"))?;
        let ot = self.tool(&get(&self.o, "outTool"))?;
        let iso = self.iso.borrow().clone();
        let iso_opt = if self.flag("isoOn") && iso.is_truthy() && it.is_truthy() {
            obj(&[
                ("lines", pget(&iso, "lines")?),
                ("toolId", pget(&it, "id")?),
                ("depth", get(&self.o, "isoDepth")),
            ])
        } else {
            JsValue::NULL
        };
        let thick = self.on("thick");
        let drill_opt = if self.flag("drillOn") {
            obj(&[("tool", hole_for.as_ref().clone()), ("depth", (thick + self.on("drillMore")).into())])
        } else {
            JsValue::NULL
        };
        let out_opt = if self.flag("outOn") && ot.is_truthy() {
            obj(&[
                ("tool", ot.clone()),
                ("depth", (thick + self.on("outMore")).into()),
                ("tabs", get(&self.o, "tabs")),
            ])
        } else {
            JsValue::NULL
        };
        let built = g.c(
            "buildDescs",
            &[
                board.clone(),
                obj(&[
                    ("at", obj(&[("x", get(&self.o, "x")), ("y", get(&self.o, "y"))])),
                    ("mirror", mirror.into()),
                    ("iso", iso_opt),
                    ("drill", drill_opt),
                    ("outline", out_opt),
                ]),
            ],
        )?;
        drop(hole_for);
        if !built.is_truthy() {
            return self.say(g.t("pcb.noRust")?);
        }
        let descs = pget(&built, "descs")?;
        let skipped = pget(&built, "skipped")?;
        let dl: Vec<JsValue> = items(&descs)?.iter().collect();
        if dl.is_empty() {
            return self.say(g.t("pcb.nothing")?);
        }
        let new_id = || -> R<String> { Ok(format!("pcb-{}", jstr(&g.c("newId", &[])?))) };
        let gi = new_id()?;
        let gh = new_id()?;
        let go = new_id()?;
        let group = |k: &str| -> String {
            match k {
                "iso" => gi.clone(),
                "hole" | "slot" => gh.clone(),
                "outline" => go.clone(),
                _ => String::new(),
            }
        };
        let mm = jnum(&g.v("MM_TO_PIXEL"));
        let shapes = Array::new();
        for d in &dl {
            let px: Array = items(&pget(d, "pts")?)?
                .iter()
                .map(|p| obj(&[("x", (n(&p, "x") * mm).into()), ("y", (n(&p, "y") * mm).into())]))
                .collect();
            let s = if get(d, "type") == JsValue::from("circle") {
                let p0 = px.get(0);
                g.c("createCircle", &[pget(&p0, "x")?, pget(&p0, "y")?, (n(d, "r") * mm).into(), get(d, "mode")])?
            } else {
                g.c("createPolyline", &[px.into(), get(d, "closed"), get(d, "mode")])?
            };
            set(&s, "millingDepth", jnum(&mc(&pget(d, "depth")?, "toFixed", &[3.into()])?));
            set(&s, "toolId", get(d, "toolId"));
            let kind = jstr(&get(d, "kind"));
            let grp = group(&kind);
            set(
                &s,
                "groupId",
                if matches!(kind.as_str(), "iso" | "hole" | "slot" | "outline") {
                    JsValue::from(grp)
                } else {
                    JsValue::UNDEFINED
                },
            );
            if get(d, "tabs").is_truthy() {
                set(&s, "tabN", 4);
                set(&s, "tabLen", 3);
                set(&s, "tabH", Math::min(0.8, thick / 2.0));
            }
            shapes.push(&s);
        }
        let state = g.v("state");
        set(&state, "shapes", pget(&state, "shapes")?.unchecked_ref::<Array>().concat(&shapes));
        set(&state, "selectedShapeIds", shapes.iter().map(|s| get(&s, "id")).collect::<Array>());
        g.c("updateDimensionInputs", &[JsValue::NULL])?;
        g.c("checkpoint", &[])?;
        fcall(&self.redraw, &JsValue::NULL, &[], "redraw")?;
        let cnt = |f: &dyn Fn(&str) -> bool| dl.iter().filter(|d| f(&jstr(&get(d, "kind")))).count() as f64;
        self.say(g.tw(
            "pcb.inserted",
            &[
                ("iso", cnt(&|k| k == "iso").into()),
                ("holes", cnt(&|k| k == "hole" || k == "slot").into()),
                ("out", cnt(&|k| k == "outline").into()),
            ],
        )?)?;
        if made.size() > 0 {
            self.say(g.tw("pcb.madeDrills", &[("n", made.size().into())])?)?;
        }
        if skipped.is_truthy() {
            self.say(g.tw("pcb.warnSkip", &[("n", skipped)])?)?;
        }
        if iso.is_truthy() && len(&pget(&iso, "bridges")?)? > 0.0 && self.flag("isoOn") {
            self.say(self.bridges_text(&iso)?)?;
        }
        self.say(g.t("pcb.hint")?)?;
        self.close()
    }
    fn num(&self, id: &JsValue, value: &JsValue) -> R<()> {
        let ids = jstr(id);
        let Some((_, k, lo, hi)) = NUMS.iter().find(|e| e.0 == ids) else {
            return Ok(());
        };
        let v = parse_float(value);
        if !v.is_finite() || v < *lo || v > *hi {
            return Ok(());
        }
        set(&self.o, k, if *k == "passes" { js_round(v) } else { v });
        if matches!(*k, "isoDepth" | "passes" | "overlap") {
            self.later()
        } else {
            self.refresh()
        }
    }
    fn check(&self, id: &JsValue, on: &JsValue) -> R<()> {
        let ids = jstr(id);
        let Some((_, k)) = CHECKS.iter().find(|e| e.0 == ids) else {
            return Ok(());
        };
        set(&self.o, k, on.clone());
        if *k == "isoOn" {
            self.compute()
        } else {
            self.refresh()
        }
    }
    fn auto_side(&self) {
        let has = |r: &str| self.files.iter().any(|f| get(&f, "role") == JsValue::from(r));
        if !has(&self.side()) {
            if has("top") {
                set(&self.o, "side", "top");
            } else if has("bottom") {
                set(&self.o, "side", "bottom");
            }
        }
    }
    fn more(&self, more: &Array) -> R<()> {
        let add: Vec<JsValue> = more.iter().filter(|m| !self.files.iter().any(|f| get(&f, "name") == get(m, "name"))).collect();
        for m in add {
            self.files.push(&m);
        }
        self.draw_files()?;
        let mut v = self.view.get();
        v.set = false;
        self.view.set(v);
        self.later()
    }
    fn unset_view(&self) {
        let mut v = self.view.get();
        v.set = false;
        self.view.set(v);
    }
    fn start(&self) -> R<()> {
        let cv = self.canvas();
        let me = self.me.borrow().clone();
        if cv.is_truthy() {
            let el: web_sys::HtmlElement = cv.clone().unchecked_into();
            let add = |ev: &str, f: JsValue| el.add_event_listener_with_callback(ev, f.unchecked_ref());
            {
                let (me, el2) = (me.clone(), el.clone());
                add(
                    "pointerdown",
                    Closure::<dyn Fn(web_sys::PointerEvent)>::new(move |e: web_sys::PointerEvent| {
                        if let Some(l) = me.upgrade() {
                            l.drag.set(Some((cxy(&e).0, cxy(&e).1)));
                            // wie vorher: klappt das Festhalten nicht, bleibt der Zeiger
                            if el2.set_pointer_capture(e.pointer_id()).is_ok() {
                                let _ = el2.style().set_property("cursor", "grabbing");
                            }
                        }
                    })
                    .into_js_value(),
                )?;
            }
            {
                let me = me.clone();
                add(
                    "pointermove",
                    Closure::<dyn Fn(web_sys::PointerEvent)>::new(move |e: web_sys::PointerEvent| {
                        let Some(l) = me.upgrade() else { return };
                        let Some((dx0, dy0)) = l.drag.get() else { return };
                        let (cx, cy) = (cxy(&e).0, cxy(&e).1);
                        let mut v = l.view.get();
                        v.x += cx - dx0;
                        v.y += cy - dy0;
                        l.view.set(v);
                        l.drag.set(Some((cx, cy)));
                        let _ = l.draw();
                    })
                    .into_js_value(),
                )?;
            }
            let drop_fn = {
                let (me, el2) = (me.clone(), el.clone());
                Closure::<dyn Fn()>::new(move || {
                    if let Some(l) = me.upgrade() {
                        l.drag.set(None);
                        let _ = el2.style().set_property("cursor", "grab");
                    }
                })
                .into_js_value()
            };
            add("pointerup", drop_fn.clone())?;
            add("pointercancel", drop_fn)?;
            {
                let (me, cv2) = (me.clone(), cv.clone());
                add(
                    "dblclick",
                    Closure::<dyn Fn()>::new(move || {
                        if let Some(l) = me.upgrade() {
                            l.fit(&cv2);
                            let _ = l.draw();
                        }
                    })
                    .into_js_value(),
                )?;
            }
            {
                let (me, el2) = (me.clone(), el.clone());
                let wheel = Closure::<dyn Fn(web_sys::WheelEvent)>::new(move |e: web_sys::WheelEvent| {
                    e.prevent_default();
                    let Some(l) = me.upgrade() else { return };
                    let r = el2.get_bounding_client_rect();
                    let (mx, my) = (cxy(&e).0 - r.left(), cxy(&e).1 - r.top());
                    let f = Math::exp(-e.delta_y() * 0.0015);
                    let mut v = l.view.get();
                    let k = Math::max(0.2, Math::min(2000.0, v.k * f));
                    v.x = mx - (mx - v.x) * k / v.k;
                    v.y = my - (my - v.y) * k / v.k;
                    v.k = k;
                    l.view.set(v);
                    let _ = l.draw();
                })
                .into_js_value();
                let opts = web_sys::AddEventListenerOptions::new();
                opts.set_passive(false);
                el.add_event_listener_with_callback_and_add_event_listener_options("wheel", wheel.unchecked_ref(), &opts)?;
            }
        }
        let rf = {
            let me = me.clone();
            Closure::<dyn Fn()>::new(move || {
                if let Some(l) = me.upgrade() {
                    let _ = l.draw();
                }
            })
            .into_js_value()
        };
        win().add_event_listener_with_callback("resize", rf.unchecked_ref())?;
        *self.resize_fn.borrow_mut() = rf;
        // nur eine Kupferlage da: diese Seite zeigen
        self.auto_side();
        self.draw_files()?;
        self.refresh()?;
        // etwas warten: beim Öffnen mehrerer Dateien kommen die nächsten gleich hinterher
        let f = Closure::once_into_js(move || {
            if let Some(l) = me.upgrade() {
                if l.alive() {
                    l.auto_side();
                    l.unset_view();
                    let _ = l.compute();
                }
            }
        });
        self.timer
            .set(win().set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 150)?);
        Ok(())
    }
}

fn window_host(l: &P) -> JsValue {
    let h = Object::new();
    let w = Rc::downgrade(l);
    let put = |name: &str, f: JsValue| {
        let _ = Reflect::set(&h, &name.into(), &f);
    };
    macro_rules! f0 {
        ($body:expr) => {{
            let w = w.clone();
            Closure::<dyn Fn() -> Result<(), JsValue>>::new(move || match w.upgrade() {
                Some(l) => $body(&l),
                None => Ok(()),
            })
            .into_js_value()
        }};
    }
    macro_rules! f1 {
        ($body:expr) => {{
            let w = w.clone();
            Closure::<dyn Fn(JsValue) -> Result<(), JsValue>>::new(move |a: JsValue| match w.upgrade() {
                Some(l) => $body(&l, &a),
                None => Ok(()),
            })
            .into_js_value()
        }};
    }
    macro_rules! f2 {
        ($body:expr) => {{
            let w = w.clone();
            Closure::<dyn Fn(JsValue, JsValue) -> Result<(), JsValue>>::new(move |a: JsValue, b: JsValue| match w.upgrade() {
                Some(l) => $body(&l, &a, &b),
                None => Ok(()),
            })
            .into_js_value()
        }};
    }
    let wb = w.clone();
    put(
        "bind",
        Closure::<dyn Fn(JsValue)>::new(move |f: JsValue| {
            if let Some(l) = wb.upgrade() {
                *l.cb.borrow_mut() = f;
            }
        })
        .into_js_value(),
    );
    put("start", f0!(|l: &P| l.start()));
    put("num", f2!(|l: &P, a: &JsValue, b: &JsValue| l.num(a, b)));
    put("changed", f0!(|l: &P| l.refresh()));
    put("check", f2!(|l: &P, a: &JsValue, b: &JsValue| l.check(a, b)));
    put(
        "side",
        f1!(|l: &P, v: &JsValue| {
            set(&l.o, "side", if *v == JsValue::from("bottom") { "bottom" } else { "top" });
            l.compute()
        }),
    );
    put(
        "isoTool",
        f1!(|l: &P, v: &JsValue| {
            set(&l.o, "isoTool", v.clone());
            l.compute()
        }),
    );
    put(
        "outTool",
        f1!(|l: &P, v: &JsValue| {
            set(&l.o, "outTool", v.clone());
            l.refresh()
        }),
    );
    put(
        "role",
        f2!(|l: &P, i: &JsValue, v: &JsValue| {
            let f = get(&l.files, &jstr(i));
            if !f.is_truthy() {
                return Ok(());
            }
            set(&f, "role", v.clone());
            l.unset_view();
            l.compute()
        }),
    );
    put(
        "hole",
        f2!(|l: &P, d: &JsValue, v: &JsValue| {
            l.hole_tool.set(d, v);
            l.refresh()
        }),
    );
    put("ok", f0!(|l: &P| l.ok()));
    put("close", f0!(|l: &P| l.close()));
    h.into()
}

/// Werte, Werkzeuge und Fenster
fn show(g: G, first: Vec<JsValue>, log: JsValue, redraw: JsValue) -> R<()> {
    if let Some(e) = win().document().and_then(|d| d.get_element_by_id("pcb-overlay")) {
        e.remove();
    }
    if let Some(old) = CURRENT.with(|c| c.borrow_mut().take()) {
        old.open.set(false);
        old.run.set(old.run.get() + 1.0);
        win().clear_timeout_with_handle(old.timer.get());
        let rf = old.resize_fn.borrow().clone();
        if rf.is_function() {
            let _ = win().remove_event_listener_with_callback("resize", rf.unchecked_ref());
        }
    }
    let o = obj(&[
        ("side", "top".into()),
        ("x", 10.into()),
        ("y", 10.into()),
        ("thick", 1.6.into()),
        ("isoOn", true.into()),
        ("isoTool", "".into()),
        ("isoDepth", 0.1.into()),
        ("passes", 2.into()),
        ("overlap", 40.into()),
        ("drillOn", true.into()),
        ("drillMore", 0.3.into()),
        ("outOn", true.into()),
        ("outTool", "".into()),
        ("outMore", 0.2.into()),
        ("tabs", true.into()),
    ]);
    let raw = storage()
        .and_then(|s| s.get_item(KEY).ok().flatten())
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "{}".into());
    if let Ok(s) = js_sys::JSON::parse(&raw) {
        if !s.is_null() && !s.is_undefined() {
            for k in Object::keys(o.unchecked_ref::<Object>()).iter() {
                let ks = jstr(&k);
                let v = get(&s, &ks);
                let same = v.js_typeof() == get(&o, &ks).js_typeof();
                if same && (v.js_typeof() != JsValue::from("number") || v.as_f64().is_some_and(f64::is_finite)) {
                    set(&o, &ks, v);
                }
            }
        }
    }
    if get(&o, "side") != JsValue::from("bottom") {
        set(&o, "side", "top");
    }
    // V-Stichel, sonst der kleinste Fräser
    let pick = |id: JsValue, list: &[JsValue], want: &dyn Fn(&JsValue) -> bool| -> JsValue {
        if list.iter().any(|x| get(x, "id") == id) {
            return id;
        }
        let f = list.iter().find(|x| want(x)).cloned().or_else(|| list.first().cloned());
        let v = f.map(|x| get(&x, "id")).unwrap_or(JsValue::UNDEFINED);
        if v.is_truthy() {
            v
        } else {
            "".into()
        }
    };
    let vb = vbits(&g)?;
    let mut finest = f64::INFINITY;
    for x in &vb {
        finest = Math::min(finest, jnum(&get(x, "diameter")));
    }
    let any_v = vb.iter().any(|x| get(x, "type") == JsValue::from("vbit"));
    let iso_tool = pick(get(&o, "isoTool"), &vb, &|x| {
        if any_v {
            get(x, "type") == JsValue::from("vbit")
        } else {
            get(x, "diameter") == JsValue::from(finest)
        }
    });
    set(&o, "isoTool", iso_tool);
    let ml = mills(&g)?;
    let out_tool = pick(get(&o, "outTool"), &ml, &|x| {
        let d = get(x, "diameter");
        // `x.diameter >= 1 && x.diameter <= 2.5` mit JS-Vergleich (Zahl aus Text)
        let dv = jnum(&d);
        dv >= 1.0 && dv <= 2.5
    });
    set(&o, "outTool", out_tool);
    let files = Array::new();
    for f in first {
        files.push(&f);
    }
    let l: P = Rc::new(Pcb {
        g: G(g.0.clone()),
        log,
        redraw,
        files,
        o,
        hole_tool: Map::new(),
        board: RefCell::new(JsValue::NULL),
        iso: RefCell::new(JsValue::NULL),
        iso_err: RefCell::new("".into()),
        busy: Cell::new(false),
        run: Cell::new(0.0),
        timer: Cell::new(0),
        view: Cell::new(View {
            k: 1.0,
            x: 0.0,
            y: 0.0,
            set: false,
        }),
        cb: RefCell::new(JsValue::NULL),
        open: Cell::new(true),
        me: RefCell::new(Weak::new()),
        draw_fn: RefCell::new(JsValue::UNDEFINED),
        resize_fn: RefCell::new(JsValue::UNDEFINED),
        drag: Cell::new(None),
    });
    *l.me.borrow_mut() = Rc::downgrade(&l);
    let wd = Rc::downgrade(&l);
    *l.draw_fn.borrow_mut() = Closure::<dyn Fn()>::new(move || {
        if let Some(l) = wd.upgrade() {
            let _ = l.draw();
        }
    })
    .into_js_value();
    let tx = Object::new();
    let mut keys: Vec<JsValue> = items(&g.c("keysWithPrefix", &["pcb.".into()])?)?.iter().collect();
    for k in ["c3d.posX", "c3d.posY", "dlg.cancel"] {
        keys.push(k.into());
    }
    for k in keys {
        Reflect::set(&tx, &k, &g.c("t", &[k.clone()])?)?;
    }
    let tools = obj(&[
        ("iso", tool_opts(&vbits(&g)?, &get(&l.o, "isoTool"))),
        ("out", tool_opts(&mills(&g)?, &get(&l.o, "outTool"))),
    ]);
    CURRENT.with(|c| *c.borrow_mut() = Some(l.clone()));
    crate::pcb::open_pcb(&stringify(&JsValue::from(tx))?, &stringify(&tools)?, window_host(&l))
}

/// Gerber/Bohrdateien aus einer Datei (auch ZIP)
async fn files_from(g: &G, name: &JsValue, bytes: &JsValue) -> R<Vec<JsValue>> {
    let b0 = jnum(&get(bytes, "0"));
    let b1 = jnum(&get(bytes, "1"));
    let mut out = vec![];
    if b0 == 80.0 && b1 == 75.0 {
        // entpackt in Rust (zipRead.ts → src-wasm/zipread.rs), mit Grenzen je Datei und zusammen
        let re = RegExp::new(r"__MACOSX|\.(pdf|png|jpe?g|csv|step|stp|wrl|gbrjob)$", "i");
        let want = Closure::<dyn Fn(JsValue) -> bool>::new(move |n: JsValue| !re.test(&jstr(&n)));
        let lim = obj(&[("maxFiles", 300.into()), ("maxFile", ZIP_MAX.into()), ("maxTotal", TEXT_MAX.into())]);
        let p = g.c("unzipFiles", &[bytes.clone(), want.as_ref().clone(), lim]);
        let got = match p {
            Ok(p) => JsFuture::from(Promise::resolve(&p)).await,
            Err(e) => Err(e),
        };
        drop(want);
        let got = match got {
            Ok(v) => v,
            Err(e) => {
                if jstr(&e).contains("zip-invalid") {
                    return Err(js_sys::Error::new(&jstr(&g.t("m3d.errZip")?)).into());
                }
                return Err(e);
            }
        };
        for e in items(&got)?.iter() {
            let text = g.c("decodeText", &[pget(&e, "data")?])?;
            let f = JsFuture::from(Promise::resolve(&g.c("readPcbFile", &[pget(&e, "name")?, text])?)).await?;
            if f.is_truthy() {
                out.push(f);
            }
        }
        return Ok(out);
    }
    if len(bytes)? > TEXT_MAX {
        return Err(js_sys::Error::new("too-big").into());
    }
    let text = g.c("decodeText", &[bytes.clone()])?;
    let f = JsFuture::from(Promise::resolve(&g.c("readPcbFile", &[name.clone(), text])?)).await?;
    if f.is_truthy() {
        out.push(f);
    }
    Ok(out)
}

/// Gerber/Bohrdatei öffnen: ins offene Fenster dazu oder neues Fenster. host: siehe src/ui/pcbDialog.ts
#[wasm_bindgen]
pub fn pcb_open(host: JsValue, name: JsValue, bytes: JsValue, log: JsValue, redraw: JsValue) -> Promise {
    future_to_promise(async move {
        let g = G(host);
        let files = files_from(&g, &name, &bytes).await?;
        if files.is_empty() {
            fcall(&log, &JsValue::NULL, &[g.tw("pcb.notPcb", &[("name", name)])?], "log")?;
            return Ok(JsValue::UNDEFINED);
        }
        let cur = CURRENT.with(|c| c.borrow().clone());
        let overlay = win().document().and_then(|d| d.get_element_by_id("pcb-overlay")).is_some();
        if let Some(l) = cur.filter(|_| overlay) {
            if l.alive() {
                l.more(&files.into_iter().collect())?;
                return Ok(JsValue::UNDEFINED);
            }
        }
        show(g, files, log, redraw)?;
        Ok(JsValue::UNDEFINED)
    })
}
