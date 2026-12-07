//! DREHEN: ABLAUF DES FENSTERS IN RUST – vorher src/ui/latheDialog.ts.
//!
//! Rohteil, Spindel, Bearbeitungen und Werkzeuge einstellen, mit Schnitt-Vorschau (2D hier, 3D über LatheView) und
//! Materialabtrag (lathe.rs material_state über rustNow). Das Fenster selbst zeichnet lathew.rs. „Als Auftrag laden“
//! lädt nur – gestartet wird nie von selbst.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Float64Array, Math, Object, Promise};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, spawn_local, JsFuture};

thread_local! {
    static CURRENT: RefCell<Option<Rc<Lt>>> = const { RefCell::new(None) };
}
const KEY3D: &str = "cnc_craft_lathe_3d";
const FIELDS: [&str; 13] = [
    "stockD",
    "stickOut",
    "faceAllow",
    "margin",
    "tailD",
    "tailZ",
    "vc",
    "maxRpm",
    "safeX",
    "safeZ",
    "clear",
    "allowX",
    "allowZ",
];
fn lim(k: &str) -> Option<(f64, f64)> {
    Some(match k {
        "stockD" => (1.0, 1000.0),
        "stickOut" => (1.0, 3000.0),
        "faceAllow" => (0.0, 20.0),
        "margin" => (0.5, 50.0),
        "tailD" => (0.0, 500.0),
        "tailZ" => (-3000.0, 200.0),
        "vc" => (1.0, 1000.0),
        "maxRpm" => (10.0, 10000.0),
        "safeX" => (1.0, 100.0),
        "safeZ" => (1.0, 200.0),
        "clear" => (0.1, 5.0),
        "allowX" => (0.0, 3.0),
        "allowZ" => (0.0, 3.0),
        _ => return None,
    })
}
fn want(kind: &str) -> JsValue {
    match kind {
        "face" | "rough" | "finish" => "turn".into(),
        "drill" => "drill".into(),
        "groove" | "part" => "groove".into(),
        _ => JsValue::UNDEFINED,
    }
}
fn n(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}
fn parse_float(v: &JsValue) -> f64 {
    jnum(&crate::edcmd::global_fn("parseFloat").call1(&JsValue::NULL, v).unwrap_or(JsValue::UNDEFINED))
}
/// `a ?? b`
fn nn(a: JsValue, b: JsValue) -> JsValue {
    if a.is_null() || a.is_undefined() {
        b
    } else {
        a
    }
}
fn nums(v: &JsValue) -> Vec<f64> {
    if v.is_null() || v.is_undefined() {
        return vec![];
    }
    Float64Array::new(v).to_vec()
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}
/// Index aus dem Fenster (Zahl), wie `arr[i]`
fn idx(i: &JsValue) -> Option<usize> {
    let v = jnum(i);
    (v >= 0.0 && v.fract() == 0.0).then_some(v as usize)
}

/// Zahlenfeld in einer Zeile: was es zeigt und was eine gültige Eingabe ändert
#[derive(Clone)]
struct Cel {
    label: JsValue,
    val: JsValue,
    step: &'static str,
    w: f64,
    lo: f64,
    hi: f64,
    set: Rc<dyn Fn(&Lt, f64) -> R<()>>,
}
fn cell(label: JsValue, val: JsValue, set: Rc<dyn Fn(&Lt, f64) -> R<()>>, lo: f64, hi: f64, step: &'static str, w: f64) -> Cel {
    Cel {
        label,
        val,
        step,
        w,
        lo,
        hi,
        set,
    }
}
/// `o.k = v`
fn put(o: &JsValue, k: &'static str) -> Rc<dyn Fn(&Lt, f64) -> R<()>> {
    let o = o.clone();
    Rc::new(move |_l: &Lt, v: f64| {
        set(&o, k, v);
        Ok(())
    })
}
/// `x.k = v; keep()` (Werkzeug)
fn put_keep(x: &JsValue, list: &JsValue, k: &'static str, round: bool) -> Rc<dyn Fn(&Lt, f64) -> R<()>> {
    let (x, list) = (x.clone(), list.clone());
    Rc::new(move |l: &Lt, v: f64| {
        set(&x, k, if round { Math::round(v) } else { v });
        l.keep(&list)
    })
}
fn cel_js(c: &Cel, full: bool) -> JsValue {
    let o = obj(&[
        ("label", c.label.clone()),
        ("val", jstr(&c.val).into()),
        ("step", c.step.into()),
        ("w", c.w.into()),
    ]);
    if full {
        set(&o, "lo", c.lo);
        set(&o, "hi", c.hi);
    }
    o
}

struct Cache {
    n: f64,
    s: Vec<f64>,
    drill: JsValue,
    tip: Option<(f64, f64, JsValue)>,
    op: f64,
}

struct Lt {
    g: G,
    log: JsValue,
    on_close: JsValue,
    s: JsValue,
    j: JsValue,
    plan: RefCell<JsValue>,
    fresh: Cell<bool>,
    pos: Cell<f64>,
    playing: Cell<i32>,
    cache: RefCell<Option<Cache>>,
    v3: RefCell<JsValue>,
    on3d: Cell<bool>,
    scene: RefCell<JsValue>,
    timer: Cell<i32>,
    cb: RefCell<JsValue>,
    open: Cell<bool>,
    op_cells: RefCell<Vec<Vec<Cel>>>,
    tool_cells: RefCell<Vec<Vec<Cel>>>,
    tool_sets: RefCell<(JsValue, Vec<JsValue>)>,
    me: RefCell<Weak<Lt>>,
    draw_fn: RefCell<JsValue>,
}

type L = Rc<Lt>;

impl Lt {
    fn say(&self, m: JsValue) -> R<()> {
        fcall(&self.log, &JsValue::NULL, &[m], "log").map(|_| ())
    }
    fn tools(&self) -> JsValue {
        self.g.v("latheTools")
    }
    fn tell(&self, m: JsValue) -> R<()> {
        let cb = self.cb.borrow().clone();
        if cb.is_function() {
            fcall(&cb, &JsValue::NULL, &[stringify(&m)?.into()], "cb")?;
        }
        Ok(())
    }
    fn alive(&self) -> bool {
        self.open.get()
            && web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id("lathe-overlay"))
                .is_some()
    }
    fn el(id: &str) -> JsValue {
        web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id(id))
            .map(JsValue::from)
            .unwrap_or(JsValue::NULL)
    }
    fn total(&self) -> R<f64> {
        let mut t = 0.0;
        for r in items(&pget(&self.plan.borrow().clone(), "runs")?)?.iter() {
            t += len(&pget(&r, "moves")?)?;
        }
        Ok(t)
    }

    // ---------------- Material nach den ersten n Fahrten ----------------
    // den Abtrag rechnet nur Rust (lathe.rs material_state, als WebAssembly) – vom letzten Stand aus weiter
    fn state_at(&self, nn_: f64) -> R<()> {
        let plan = self.plan.borrow().clone();
        let reset = self.cache.borrow().as_ref().is_none_or(|c| c.n > nn_);
        if reset {
            let s = nums(&mc(&pget(&plan, "stock")?, "slice", &[])?);
            *self.cache.borrow_mut() = Some(Cache {
                n: 0.0,
                s,
                drill: obj(&[("d", 0.into()), ("z", 0.into())]),
                tip: None,
                op: -1.0,
            });
        }
        let (cn, sv, drill) = {
            let c = self.cache.borrow();
            let c = c.as_ref().unwrap();
            (c.n, c.s.clone(), c.drill.clone())
        };
        if nn_ <= cn {
            return Ok(());
        }
        let j = &self.j;
        let grid = pget(&plan, "grid")?;
        let s_arr: Array = sv.iter().map(|&v| if v.is_finite() { JsValue::from(v) } else { JsValue::NULL }).collect();
        let runs = Array::new();
        for r in items(&pget(&plan, "runs")?)?.iter() {
            let moves = Array::new();
            for m in items(&pget(&r, "moves")?)?.iter() {
                moves.push(&obj(&[("rapid", pget(&m, "rapid")?), ("z", pget(&m, "z")?), ("r", pget(&m, "r")?)]));
            }
            runs.push(&obj(&[("tool", self.g.c("latheToolForRust", &[pget(&r, "tool")?])?), ("moves", moves.into())]));
        }
        let job = obj(&[
            ("z0", pget(&grid, "z0")?),
            ("h", pget(&grid, "h")?),
            ("n", pget(&grid, "n")?),
            ("s", s_arr.into()),
            ("drill", Array::of2(&pget(&drill, "d")?, &pget(&drill, "z")?).into()),
            ("from", cn.into()),
            ("to", nn_.into()),
            ("startZ", (n(j, "faceAllow") + n(j, "safeZ")).into()),
            ("startR", (n(j, "stockD") / 2.0 + n(j, "safeX")).into()),
            ("runs", runs.into()),
        ]);
        let r = self.g.c("rustNow", &["lathe_state".into(), obj(&[("job", job)])])?;
        let rs = get(&r, "s");
        if !r.is_truthy() || !Array::is_array(&rs) || len(&rs)? != sv.len() as f64 {
            web_sys::console::warn_1(&"lathe preview: no answer from Rust (WebAssembly)".into());
            return Ok(());
        }
        let new_s: Vec<f64> = Array::from(&rs).iter().map(|v| if v.is_null() { f64::NAN } else { jnum(&v) }).collect();
        let tip = pget(&r, "tip")?;
        let mut c = self.cache.borrow_mut();
        let c = c.as_mut().unwrap();
        c.s = new_s;
        c.drill = pget(&r, "drill")?;
        if tip.is_truthy() {
            let run = get(&pget(&plan, "runs")?, &jstr(&pget(&tip, "run")?));
            c.tip = Some((n(&tip, "z"), n(&tip, "r"), pget(&run, "tool")?));
            c.op = jnum(&mc(&pget(j, "ops")?, "indexOf", &[pget(&run, "op")?])?);
        }
        c.n = jnum(&pget(&r, "n")?);
        Ok(())
    }

    // ---------------- 3D ----------------
    fn show3d(&self) -> R<()> {
        self.tell(obj(&[("view", self.on3d.get().into())]))?;
        if self.on3d.get() && !self.v3.borrow().is_truthy() {
            let v = self.g.c("newView", &[Self::el("lt-gl")])?;
            *self.v3.borrow_mut() = v.clone();
            if !pget(&v, "ok")?.is_truthy() {
                self.on3d.set(false);
                self.say(self.g.t("sim.noGlMaterial")?)?;
                self.show3d()?;
            }
        }
        Ok(())
    }
    fn draw3d(&self) -> R<()> {
        let v3 = self.v3.borrow().clone();
        if !v3.is_truthy() {
            return Ok(());
        }
        let plan = self.plan.borrow().clone();
        let scene = self.scene.borrow().clone();
        if scene != plan {
            let keep = !scene.is_null();
            *self.scene.borrow_mut() = plan.clone();
            let sc = self
                .g
                .c("latheScene", &[self.s.clone(), self.g.c("planMoves", &[plan.clone(), self.s.clone()])?])?;
            mc(&v3, "setScene", &[sc, keep.into()])?;
        }
        let (pos, total) = (self.pos.get(), self.total()?);
        let a = if pos >= total { -1.0 } else { Math::max(0.0, pos - 1.0) };
        let b = if pos >= total {
            0.0
        } else if pos != 0.0 && !pos.is_nan() {
            1.0
        } else {
            0.0
        };
        mc(&v3, "setProgress", &[a.into(), b.into()])?;
        Ok(())
    }
    fn draw(&self) -> R<()> {
        if self.on3d.get() {
            self.draw3d()?;
        }
        let (g, j) = (&self.g, &self.j);
        let cv = Self::el("lt-cv");
        let sm = g.c("smallStart", &[cv.clone(), 1.into(), self.draw_fn.borrow().clone()])?;
        let ctx = pget(&sm, "ctx")?;
        let c = |m: &str, a: &[JsValue]| mc(&ctx, m, a);
        let fill = |v: &str| set(&ctx, "fillStyle", v);
        let r_ = n(j, "stockD") / 2.0;
        let stick = n(j, "stickOut");
        let z_l = -stick - 14.0;
        let z_r = n(j, "faceAllow") + n(j, "safeZ") + 4.0;
        let (cw, chh) = (n(&cv, "width"), n(&cv, "height"));
        c("clearRect", &[0.into(), 0.into(), cw.into(), chh.into()])?;
        let safe_x = n(j, "safeX");
        let k = Math::min((cw - 30.0) / (z_r - z_l), (chh - 20.0) / (2.0 * (r_ + safe_x + 4.0)));
        let x = |z: f64| 15.0 + (z - z_l) * k + Math::max(0.0, cw - 30.0 - (z_r - z_l) * k) / 2.0;
        let y = |r: f64| chh / 2.0 - r * k;
        // Futter
        fill("#4a4a55");
        c(
            "fillRect",
            &[x(z_l).into(), y(r_ + 8.0).into(), (x(-stick) - x(z_l)).into(), ((2.0 * r_ + 16.0) * k).into()],
        )?;
        fill("rgba(255,80,80,0.12)");
        c(
            "fillRect",
            &[
                x(-stick).into(),
                y(r_ + safe_x).into(),
                (n(j, "margin") * k).into(),
                (2.0 * (r_ + safe_x) * k).into(),
            ],
        )?;
        self.state_at(self.pos.get())?;
        let plan = self.plan.borrow().clone();
        let grid = pget(&plan, "grid")?;
        let (gz0, gh, gn) = (n(&grid, "z0"), n(&grid, "h"), n(&grid, "n"));
        let (sv, drill, tip, op) = {
            let cc = self.cache.borrow();
            let cc = cc.as_ref().unwrap();
            (cc.s.clone(), cc.drill.clone(), cc.tip.clone(), cc.op)
        };
        let at = |a: &Vec<f64>, i: f64| a.get(i as usize).copied().unwrap_or(f64::NAN);
        // Rohteil-Fläche
        {
            fill("#8f9bb0");
            c("beginPath", &[])?;
            let mut on = false;
            let step = Math::max(1.0, (0.4 / k / gh).floor());
            let mut seg: Vec<(f64, f64)> = vec![];
            let flush = |seg: &mut Vec<(f64, f64)>| -> R<()> {
                if seg.len() > 1 {
                    c("moveTo", &[x(seg[0].0).into(), y(0.0).into()])?;
                    for &(z, r) in seg.iter() {
                        c("lineTo", &[x(z).into(), y(r).into()])?;
                    }
                    c("lineTo", &[x(seg[seg.len() - 1].0).into(), y(0.0).into()])?;
                    for q in (0..seg.len()).rev() {
                        c("lineTo", &[x(seg[q].0).into(), y(-seg[q].1).into()])?;
                    }
                    c("closePath", &[])?;
                }
                seg.clear();
                Ok(())
            };
            let mut i = 0.0;
            while i < gn {
                let mut m = -1.0;
                let mut q = i;
                while q < Math::min(gn, i + step) {
                    let v = at(&sv, q);
                    if v > m {
                        m = v;
                    }
                    q += 1.0;
                }
                if m > 0.005 {
                    on = true;
                    seg.push((gz0 + i * gh, m));
                } else if on {
                    flush(&mut seg)?;
                    on = false;
                }
                i += step;
            }
            flush(&mut seg)?;
            c("fill", &[])?;
        }
        // Kontur und was noch darüber steht
        set(&ctx, "strokeStyle", "#34d17b");
        set(&ctx, "lineWidth", 2);
        c("beginPath", &[])?;
        let profile = nums(&pget(&plan, "profile")?);
        let part_len = n(&plan, "partLen");
        for sg in [1.0, -1.0] {
            let mut on = false;
            let mut i = 0.0;
            while i < gn {
                let z = gz0 + i * gh;
                let p = at(&profile, i);
                if z < -part_len - 1e-6 || p < 0.0 {
                    on = false;
                    i += 1.0;
                    continue;
                }
                c(if on { "lineTo" } else { "moveTo" }, &[x(z).into(), y(sg * p).into()])?;
                on = true;
                i += 1.0;
            }
        }
        c("stroke", &[])?;
        let dd = n(&drill, "d");
        if dd != 0.0 && !dd.is_nan() {
            fill("#16161c");
            let dz = n(&drill, "z");
            c(
                "fillRect",
                &[x(dz).into(), y(dd / 2.0).into(), (x(n(j, "faceAllow")) - x(dz)).into(), (dd * k).into()],
            )?;
        }
        // Bahnen
        let pos = self.pos.get();
        let mut cnt = 0.0;
        for run in items(&pget(&plan, "runs")?)?.iter() {
            let (mut az, mut ar) = (n(j, "faceAllow") + n(j, "safeZ"), r_ + safe_x);
            for m in items(&pget(&run, "moves")?)?.iter() {
                let was = cnt;
                cnt += 1.0;
                if was >= pos && pos > 0.0 {
                    break;
                }
                set(
                    &ctx,
                    "strokeStyle",
                    if get(&m, "rapid").is_truthy() {
                        "rgba(255,170,60,0.35)"
                    } else {
                        "rgba(54,179,255,0.75)"
                    },
                );
                set(&ctx, "lineWidth", 1);
                c("beginPath", &[])?;
                c("moveTo", &[x(az).into(), y(ar).into()])?;
                let (mz, mr) = (n(&m, "z"), n(&m, "r"));
                c("lineTo", &[x(mz).into(), y(mr).into()])?;
                c("stroke", &[])?;
                az = mz;
                ar = mr;
            }
        }
        set(&ctx, "strokeStyle", "rgba(255,255,255,0.4)");
        c("setLineDash", &[[12, 5, 3, 5].iter().map(|&v| JsValue::from(v)).collect::<Array>().into()])?;
        c("beginPath", &[])?;
        c("moveTo", &[x(z_l).into(), y(0.0).into()])?;
        c("lineTo", &[x(z_r).into(), y(0.0).into()])?;
        c("stroke", &[])?;
        c("setLineDash", &[Array::new().into()])?;
        if get(j, "tailOn").is_truthy() {
            fill("rgba(255,80,80,0.5)");
            let (tz, td) = (n(j, "tailZ"), n(j, "tailD"));
            c(
                "fillRect",
                &[x(tz).into(), y(td / 2.0).into(), Math::max(8.0, x(z_r) - x(tz)).into(), (td * k).into()],
            )?;
        }
        let total = self.total()?;
        if let Some((tz, tr, tl)) = tip.as_ref().filter(|_| pos < total) {
            fill("#ffd23c");
            c("beginPath", &[])?;
            let ty = get(tl, "type");
            let w = if ty == JsValue::from("groove") {
                n(tl, "width")
            } else if ty == JsValue::from("drill") {
                n(tl, "dia")
            } else {
                Math::max(1.5, n(tl, "nose") * 2.0)
            };
            let (tz, tr) = (*tz, *tr);
            if ty == JsValue::from("drill") {
                c("rect", &[x(tz).into(), y(w / 2.0).into(), (14.0 * k).into(), (w * k).into()])?;
            } else if ty == JsValue::from("groove") {
                c("rect", &[x(tz).into(), (y(tr) - 12.0 * k).into(), (w * k).into(), (12.0 * k).into()])?;
            } else {
                let d = if get(tl, "hand") == JsValue::from("L") { -1.0 } else { 1.0 };
                c("moveTo", &[x(tz).into(), y(tr).into()])?;
                c("lineTo", &[x(tz).into(), (y(tr) - 8.0 * k).into()])?;
                c("lineTo", &[x(tz + d * 7.0).into(), (y(tr) - 8.0 * k).into()])?;
                c("lineTo", &[x(tz + d * w).into(), y(tr).into()])?;
            }
            c("fill", &[])?;
        }
        mc(&sm, "end", &[])?;
        let text = if op >= 0.0 && pos < total {
            let o = get(&pget(j, "ops")?, &js(op));
            g.c("t", &[format!("lathe.op.{}", jstr(&pget(&o, "kind")?)).into()])?
        } else {
            g.tw("lathe.time", &[("m", Math::max(1.0, Math::round(n(&plan, "seconds") / 60.0)).into())])?
        };
        self.tell(obj(&[("state", text)]))
    }

    fn refresh(&self) -> R<()> {
        let g = &self.g;
        *self.plan.borrow_mut() = g.c("planFromDesign", &[pget(&g.v("state"), "shapes")?])?;
        *self.cache.borrow_mut() = None;
        self.fresh.set(true);
        let plan = self.plan.borrow().clone();
        let m = g.c("issueTexts", &[plan.clone()])?;
        let total = self.total()?;
        let tools = self.tools();
        let s = &self.s;
        let j = &self.j;
        let mut ops = vec![];
        for o in items(&pget(j, "ops")?)?.iter() {
            if get(&o, "on").is_truthy() && get(&o, "kind") == JsValue::from("rough") {
                let id = get(&o, "tool");
                if let Some(x) = items(&tools)?.iter().find(|x| get(x, "id") == id) {
                    if x.is_truthy() {
                        ops.push(x);
                    }
                }
            }
        }
        let mat = pget(s, "material")?;
        let found = items(&g.v("LATHE_MATERIALS"))?.iter().find(|x| get(x, "id") == mat);
        let kc = match found {
            Some(f) => nn(get(&f, "kc"), 2000.into()),
            None => 2000.into(),
        };
        let soft = pget(&m, "soft")?;
        let watt = n(s, "watt");
        for x in &ops {
            let p = jnum(&g.c(
                "powerW",
                &[(n(j, "vc") * n(x, "vcPct") / 100.0).into(), get(x, "ap"), get(x, "feed"), kc.clone()],
            )?);
            if p > watt * 0.6 {
                mc(&soft, "push", &[g.tw("lathe.power", &[("p", Math::round(p).into()), ("w", pget(s, "watt")?)])?])?;
            }
        }
        let hard = items(&pget(&m, "hard")?)?;
        let lines: Array = hard
            .iter()
            .map(|x| JsValue::from(format!("⛔ {}", jstr(&x))))
            .chain(items(&soft)?.iter().map(|x| JsValue::from(format!("⚠ {}", jstr(&x)))))
            .collect();
        let color = if hard.length() > 0 {
            "var(--lt-red, #ff6b6b)"
        } else {
            "var(--lt-amber, #ffb454)"
        };
        self.tell(obj(&[("msg", Array::of2(&lines.join("\n"), &color.into()).into())]))?;
        let ok = hard.length() == 0 && len(&pget(&plan, "runs")?)? > 0.0;
        self.tell(obj(&[("btns", ok.into())]))?;
        self.pos.set(total);
        self.tell_pos(Some(Math::max(1.0, total)), total)?;
        self.tell(obj(&[("tail", pget(j, "tailOn")?)]))?;
        self.draw()
    }
    fn tell_pos(&self, max: Option<f64>, value: f64) -> R<()> {
        let a = match max {
            Some(m) => JsValue::from(js(m)),
            None => JsValue::NULL,
        };
        self.tell(obj(&[("pos", Array::of2(&a, &js(value).into()).into())]))
    }
    fn later(&self) -> R<()> {
        self.fresh.set(false);
        self.tell(obj(&[("btns", false.into())]))?;
        self.g.c("saveLathe", &[])?;
        let w = web_sys::window().unwrap();
        w.clear_timeout_with_handle(self.timer.get());
        let me = self.me.borrow().clone();
        let f = Closure::once_into_js(move || {
            if let Some(l) = me.upgrade() {
                if l.alive() {
                    let _ = l.refresh();
                }
            }
        });
        self.timer.set(w.set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 200)?);
        Ok(())
    }
    fn cell_in(&self, c: Option<Cel>, raw: &JsValue) -> R<()> {
        let Some(c) = c else {
            return Ok(());
        };
        let v = parse_float(raw);
        if v.is_finite() && v >= c.lo && v <= c.hi {
            (c.set)(self, v)?;
            self.later()?;
        }
        Ok(())
    }

    // ---------------- Bearbeitungen ----------------
    fn draw_ops(&self) -> R<()> {
        let (g, j) = (&self.g, &self.j);
        let tools_all = self.tools();
        let ops = items(&pget(j, "ops")?)?;
        let mut all_cells = vec![];
        let rows = Array::new();
        for o in ops.iter() {
            let kind = jstr(&get(&o, "kind"));
            let w = want(&kind);
            let tools: Vec<JsValue> = items(&tools_all)?.iter().filter(|x| get(x, "type") == w).collect();
            if !tools.iter().any(|x| get(x, "id") == get(&o, "tool")) && !tools.is_empty() {
                set(&o, "tool", get(&tools[0], "id"));
            }
            let mut cells = vec![];
            let tid = get(&o, "tool");
            let x = items(&tools_all)?.iter().find(|q| get(q, "id") == tid);
            match kind.as_str() {
                "drill" => cells.push(cell(
                    g.t("lathe.depth")?,
                    nn(get(&o, "depth"), 10.into()),
                    put(&o, "depth"),
                    0.1,
                    1000.0,
                    "0.1",
                    62.0,
                )),
                "groove" => {
                    cells.push(cell("Z".into(), nn(get(&o, "z"), (-10).into()), put(&o, "z"), -3000.0, 0.0, "0.1", 62.0));
                    cells.push(cell(
                        g.t("lathe.width")?,
                        nn(get(&o, "width"), 2.into()),
                        put(&o, "width"),
                        0.1,
                        500.0,
                        "0.1",
                        62.0,
                    ));
                    cells.push(cell("Ø".into(), nn(get(&o, "d"), 10.into()), put(&o, "d"), 0.0, 1000.0, "0.1", 62.0));
                }
                "part" => cells.push(cell(g.t("lathe.partD")?, nn(get(&o, "d"), 0.into()), put(&o, "d"), 0.0, 1000.0, "0.1", 62.0)),
                _ => {}
            }
            let tl = Array::new();
            for q in &tools {
                tl.push(&obj(&[
                    ("id", get(q, "id")),
                    ("label", format!("T{} {}", jstr(&get(q, "num")), jstr(&get(q, "name"))).into()),
                    ("sel", (get(q, "id") == get(&o, "tool")).into()),
                ]));
            }
            let info = match &x {
                Some(x) => {
                    let d = if kind == "drill" { get(x, "dia") } else { get(j, "stockD") };
                    let rpm = g.c("rpmFor", &[(n(j, "vc") * n(x, "vcPct") / 100.0).into(), d, get(j, "maxRpm")])?;
                    g.tw("lathe.opInfo", &[("n", rpm), ("f", get(x, "feed")), ("a", get(x, "ap"))])?
                }
                None => "".into(),
            };
            let grooves = ops.iter().filter(|q| get(q, "kind") == JsValue::from("groove")).count();
            let cj: Array = cells.iter().map(|c| cel_js(c, false)).collect();
            rows.push(&obj(&[
                ("on", get(&o, "on")),
                ("label", g.c("t", &[format!("lathe.op.{kind}").into()])?),
                ("tools", tl.into()),
                ("cells", cj.into()),
                ("info", info),
                ("del", (kind == "groove" && grooves > 1).into()),
            ]));
            all_cells.push(cells);
        }
        *self.op_cells.borrow_mut() = all_cells;
        self.tell(obj(&[("ops", rows.into())]))
    }
    // ---------------- Werkzeuge ----------------
    fn keep(&self, list: &JsValue) -> R<()> {
        self.g.c("setLatheTools", &[list.clone()])?;
        self.later()
    }
    fn draw_tools(&self) -> R<()> {
        let g = &self.g;
        let list = self.tools();
        let xs: Vec<JsValue> = items(&list)?.iter().collect();
        *self.tool_sets.borrow_mut() = (list.clone(), xs.clone());
        let mut all = vec![];
        let rows = Array::new();
        for x in &xs {
            let num = cell("T".into(), get(x, "num"), put_keep(x, &list, "num", true), 0.0, 999.0, "1", 44.0);
            let mut more = vec![];
            let ty = jstr(&get(x, "type"));
            if ty == "turn" {
                more.push(cell("R".into(), get(x, "nose"), put_keep(x, &list, "nose", false), 0.0, 10.0, "0.1", 48.0));
                more.push(cell(
                    g.t("lathe.kappa")?,
                    get(x, "kappa"),
                    put_keep(x, &list, "kappa", false),
                    30.0,
                    117.0,
                    "1",
                    52.0,
                ));
                more.push(cell(g.t("lathe.eps")?, get(x, "eps"), put_keep(x, &list, "eps", false), 10.0, 120.0, "1", 52.0));
            }
            if ty == "groove" {
                more.push(cell(
                    g.t("lathe.width")?,
                    get(x, "width"),
                    put_keep(x, &list, "width", false),
                    0.3,
                    20.0,
                    "0.1",
                    62.0,
                ));
            }
            if ty == "drill" {
                more.push(cell("Ø".into(), get(x, "dia"), put_keep(x, &list, "dia", false), 0.3, 100.0, "0.1", 62.0));
            }
            more.push(cell("ap".into(), get(x, "ap"), put_keep(x, &list, "ap", false), 0.01, 20.0, "0.05", 54.0));
            more.push(cell(
                g.t("lathe.feedRev")?,
                get(x, "feed"),
                put_keep(x, &list, "feed", false),
                0.001,
                2.0,
                "0.01",
                58.0,
            ));
            more.push(cell("vc %".into(), get(x, "vcPct"), put_keep(x, &list, "vcPct", false), 1.0, 500.0, "5", 54.0));
            let cj: Array = more.iter().map(|c| cel_js(c, false)).collect();
            rows.push(&obj(&[
                ("num", cel_js(&num, true)),
                ("name", get(x, "name")),
                ("type", g.c("t", &[format!("lathe.type.{ty}").into()])?),
                ("hand", if ty == "turn" { get(x, "hand") } else { JsValue::NULL }),
                ("cells", cj.into()),
                ("del", (xs.len() > 1).into()),
            ]));
            let mut c = vec![num];
            c.extend(more);
            all.push(c);
        }
        *self.tool_cells.borrow_mut() = all;
        self.tell(obj(&[("tools", rows.into())]))
    }

    fn stop(&self) -> R<()> {
        web_sys::window().unwrap().clear_interval_with_handle(self.playing.get());
        self.playing.set(0);
        self.tell(obj(&[("play", "▶".into())]))
    }
    /// das Programm selbst rechnet Rust (lathe.rs); kann Rust nicht, steht der Grund im Protokoll
    fn rust_gcode(&self) -> R<JsValue> {
        let r = self.g.c("latheGcodeFromDesign", &[pget(&self.g.v("state"), "shapes")?])?;
        let gc = pget(&r, "gcode")?;
        if !gc.is_truthy() {
            let w0 = get(&pget(&r, "warnings")?, "0");
            self.say(nn(w0, self.g.t("lathe.nothing")?))?;
        }
        Ok(gc)
    }
    fn blocked(&self) -> R<bool> {
        if !self.fresh.get() {
            return Ok(true);
        }
        Ok(items(&pget(&self.plan.borrow().clone(), "issues")?)?
            .iter()
            .any(|i| get(&i, "hard").is_truthy()))
    }
    fn close(&self) -> R<()> {
        self.stop()?;
        web_sys::window().unwrap().clear_timeout_with_handle(self.timer.get());
        let v3 = self.v3.borrow().clone();
        if !v3.is_null() && !v3.is_undefined() {
            mc(&v3, "destroy", &[])?;
        }
        self.g.c("setLatheSettings", &[self.g.v("latheSettings")])?;
        self.open.set(false);
        crate::lathew::close_lathe();
        // erst nach diesem Aufruf frei (der Aufrufer hält noch eine starke Referenz)
        CURRENT.with(|c| c.borrow_mut().take());
        let ev = web_sys::Event::new("cnc-lathe-changed")?;
        web_sys::window().unwrap().dispatch_event(&ev)?;
        if !self.on_close.is_null() && !self.on_close.is_undefined() {
            fcall(&self.on_close, &JsValue::NULL, &[], "onClose")?;
        }
        Ok(())
    }

    // ---------------- Eingaben aus dem Fenster ----------------
    fn field(&self, k: &JsValue, raw: &JsValue) -> R<()> {
        let ks = jstr(k);
        let Some((lo, hi)) = lim(&ks) else {
            return Ok(());
        };
        let v = parse_float(raw);
        let ok = v >= lo && v <= hi;
        self.tell(obj(&[("invalid", Array::of2(k, &(!ok).into()).into())]))?;
        if ok {
            set(&self.j, &ks, v);
            self.later()?;
        }
        Ok(())
    }
    fn field_done(&self, k: &JsValue) -> R<()> {
        let ks = jstr(k);
        if lim(&ks).is_none() {
            return Ok(());
        }
        self.tell(obj(&[("val", Array::of2(k, &jstr(&get(&self.j, &ks)).into()).into())]))?;
        self.tell(obj(&[("invalid", Array::of2(k, &false.into()).into())]))?;
        self.draw_ops()
    }
    fn watt(&self, raw: &JsValue) -> R<()> {
        let v = parse_float(raw);
        if (10.0..=50000.0).contains(&v) {
            set(&self.s, "watt", v);
            self.later()?;
        }
        Ok(())
    }
    fn pick(&self, id: &JsValue, v: &JsValue) -> R<()> {
        let (s, j) = (&self.s, &self.j);
        let out = pget(s, "out")?;
        match jstr(id).as_str() {
            "axis" => set(s, "axis", v.clone()),
            "spindle" => set(&out, "spindle", v.clone()),
            "dir" => set(&out, "dir", v.clone()),
            "xMode" => set(&out, "xMode", v.clone()),
            "xSign" => set(&out, "xSign", if *v == JsValue::from("-1") { -1 } else { 1 }),
            "material" => {
                set(s, "material", v.clone());
                let m = items(&self.g.v("LATHE_MATERIALS"))?
                    .iter()
                    .find(|x| get(x, "id") == *v)
                    .unwrap_or(JsValue::UNDEFINED);
                set(j, "vc", pget(&m, "vc")?);
                self.tell(obj(&[("val", Array::of2(&"vc".into(), &jstr(&get(j, "vc")).into()).into())]))?;
                self.draw_ops()?;
            }
            "post" => set(s, "post", if *v == JsValue::from("rear") { "rear" } else { "front" }),
            _ => return Ok(()),
        }
        self.later()
    }
    fn set_pos(&self, raw: &JsValue) -> R<()> {
        self.stop()?;
        let p = jnum(&crate::edcmd::global_fn("parseInt").call1(&JsValue::NULL, raw).unwrap_or(JsValue::UNDEFINED));
        self.pos.set(if p != 0.0 && !p.is_nan() { p } else { 0.0 });
        self.draw()
    }
    fn play(&self) -> R<()> {
        if self.playing.get() != 0 {
            return self.stop();
        }
        if self.pos.get() >= self.total()? {
            self.pos.set(0.0);
        }
        self.tell(obj(&[("play", "⏸".into())]))?;
        let step = Math::max(1.0, Math::round(self.total()? / 250.0));
        let me = self.me.borrow().clone();
        let f = Closure::<dyn Fn()>::new(move || {
            let Some(l) = me.upgrade() else {
                return;
            };
            if !l.alive() {
                web_sys::window().unwrap().clear_interval_with_handle(l.playing.get());
                return;
            }
            let _ = (|| -> R<()> {
                let t = l.total()?;
                l.pos.set(Math::min(t, l.pos.get() + step));
                l.tell_pos(None, l.pos.get())?;
                l.draw()?;
                if l.pos.get() >= l.total()? {
                    l.stop()?;
                }
                Ok(())
            })();
        })
        .into_js_value();
        self.playing.set(
            web_sys::window()
                .unwrap()
                .set_interval_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 60)?,
        );
        Ok(())
    }
    fn load(&self) -> R<()> {
        if self.blocked()? {
            return Ok(());
        }
        let text = self.rust_gcode()?;
        if text.is_truthy() && self.g.c("loadGcodeFromText", &[text, self.g.t("lathe.title")?, self.log.clone()])?.is_truthy() {
            self.say(self.g.t("lathe.loaded")?)?;
        }
        Ok(())
    }
    async fn save(self: Rc<Self>) -> R<()> {
        if self.blocked()? {
            return Ok(());
        }
        let text = self.rust_gcode()?;
        if !text.is_truthy() {
            return Ok(());
        }
        let g = &self.g;
        let r: R<()> = async {
            let exts: Array = ["gcode", "nc", "ngc", "tap"].iter().map(|&e| JsValue::from(e)).collect();
            let opts = obj(&[
                ("title", g.t("rp.saveGcode")?),
                ("defaultPath", "turning.gcode".into()),
                (
                    "filters",
                    Array::of1(&obj(&[("name", g.t("stream.dlgFilter")?), ("extensions", exts.into())])).into(),
                ),
            ]);
            let p = JsFuture::from(Promise::resolve(&g.c("save", &[opts])?)).await?;
            if p.is_truthy() {
                let bytes = js_sys::Uint8Array::from(jstr(&text).as_bytes());
                JsFuture::from(Promise::resolve(&g.c("writeFile", &[p.clone(), bytes.into()])?)).await?;
                self.say(g.tw("gcw.saved", &[("p", p)])?)?;
            }
            Ok(())
        }
        .await;
        if let Err(e) = r {
            self.say(g.tw("gcw.saveError", &[("e", jstr(&e).into())])?)?;
        }
        Ok(())
    }
    fn view(&self, on: &JsValue) -> R<()> {
        let on = on.is_truthy();
        self.on3d.set(on);
        if let Some(s) = storage() {
            let _ = s.set_item(KEY3D, if on { "1" } else { "0" });
        }
        self.show3d()?;
        self.draw()
    }
    fn cut(&self, on: &JsValue) -> R<()> {
        let v3 = self.v3.borrow().clone();
        if v3.is_truthy() {
            set(&v3, "cut", on.clone());
            mc(&v3, "update", &[true.into()])?;
        }
        Ok(())
    }
    fn add_tool(&self, k: &JsValue) -> R<()> {
        let g = &self.g;
        let tools = self.tools();
        let list = items(&tools)?;
        let base = list.iter().find(|x| get(x, "type") == *k);
        let mut i = 1;
        while list.iter().any(|x| get(&x, "id") == JsValue::from(format!("l{i}"))) {
            i += 1;
        }
        let mut num = 0.0;
        for x in list.iter() {
            num = Math::max(num, n(&x, "num"));
        }
        num += 1.0;
        let src = base.unwrap_or_else(|| {
            obj(&[
                ("hand", "R".into()),
                ("nose", 0.4.into()),
                ("kappa", 95.into()),
                ("eps", 80.into()),
                ("width", 2.into()),
                ("dia", 5.into()),
                ("ap", 0.5.into()),
                ("feed", 0.05.into()),
                ("vcPct", 50.into()),
            ])
        });
        let t = spread_with(
            &src,
            &[
                ("id", format!("l{i}").into()),
                ("num", num.into()),
                ("type", k.clone()),
                ("name", g.c("t", &[format!("lathe.type.{}", jstr(k)).into()])?),
            ],
        );
        let next = list.concat(&Array::of1(&t));
        g.c("setLatheTools", &[next.into()])?;
        self.draw_tools()?;
        self.draw_ops()?;
        self.later()
    }
    fn add_groove(&self) -> R<()> {
        let ops = pget(&self.j, "ops")?;
        let list = items(&ops)?;
        let i = list
            .iter()
            .position(|o| get(&o, "kind") == JsValue::from("part"))
            .map(|i| i as f64)
            .unwrap_or(-1.0);
        let gr = list.iter().find(|o| get(o, "kind") == JsValue::from("groove")).unwrap_or(JsValue::UNDEFINED);
        let copy = if gr.is_undefined() {
            obj(&[("on", true.into())])
        } else {
            spread_with(&gr, &[("on", true.into())])
        };
        mc(&ops, "splice", &[i.into(), 0.into(), copy])?;
        self.draw_ops()?;
        self.later()
    }
    fn op_at(&self, i: &JsValue) -> R<JsValue> {
        Ok(get(&pget(&self.j, "ops")?, &jstr(i)))
    }
    fn op_on(&self, i: &JsValue, on: &JsValue) -> R<()> {
        let o = self.op_at(i)?;
        if o.is_truthy() {
            set(&o, "on", on.clone());
            self.later()?;
        }
        Ok(())
    }
    fn op_tool(&self, i: &JsValue, v: &JsValue) -> R<()> {
        let o = self.op_at(i)?;
        if o.is_truthy() {
            set(&o, "tool", v.clone());
            self.draw_ops()?;
            self.later()?;
        }
        Ok(())
    }
    fn op_del(&self, i: &JsValue) -> R<()> {
        mc(&pget(&self.j, "ops")?, "splice", &[i.clone(), 1.into()])?;
        self.draw_ops()?;
        self.later()
    }
    fn tool_set(&self, i: &JsValue) -> Option<(JsValue, JsValue, usize)> {
        let (list, xs) = self.tool_sets.borrow().clone();
        let k = idx(i)?;
        xs.get(k).map(|x| (list, x.clone(), k))
    }
    fn tool_name(&self, i: &JsValue, v: &JsValue, key: &str) -> R<()> {
        if let Some((list, x, _)) = self.tool_set(i) {
            set(&x, key, v.clone());
            self.keep(&list)?;
        }
        Ok(())
    }
    fn tool_del(&self, i: &JsValue) -> R<()> {
        if let Some((list, _, k)) = self.tool_set(i) {
            let rest: Array = items(&list)?.iter().enumerate().filter(|(q, _)| *q != k).map(|(_, x)| x).collect();
            self.g.c("setLatheTools", &[rest.into()])?;
            self.draw_tools()?;
            self.draw_ops()?;
            self.later()?;
        }
        Ok(())
    }
}

fn js(v: f64) -> String {
    jstr(&v.into())
}

/// Rückrufe für lathew.rs (open_lathe)
fn window_host(l: &L) -> JsValue {
    let h = Object::new();
    let w = Rc::downgrade(l);
    let put = |name: &str, f: JsValue| {
        let _ = js_sys::Reflect::set(&h, &name.into(), &f);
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
    put("field", f2!(|l: &L, a: &JsValue, b: &JsValue| l.field(a, b)));
    put("fieldDone", f1!(|l: &L, a: &JsValue| l.field_done(a)));
    put("watt", f1!(|l: &L, a: &JsValue| l.watt(a)));
    put(
        "tailOn",
        f1!(|l: &L, a: &JsValue| {
            set(&l.j, "tailOn", a.clone());
            l.later()
        }),
    );
    put("pick", f2!(|l: &L, a: &JsValue, b: &JsValue| l.pick(a, b)));
    put("pos", f1!(|l: &L, a: &JsValue| l.set_pos(a)));
    put("play", f0!(|l: &L| l.play()));
    put("load", f0!(|l: &L| l.load()));
    put(
        "save",
        f0!(|l: &L| {
            let l = l.clone();
            spawn_local(async move {
                let _ = l.save().await;
            });
            Ok(())
        }),
    );
    put("close", f0!(|l: &L| l.close()));
    put("view", f1!(|l: &L, a: &JsValue| l.view(a)));
    put("cut", f1!(|l: &L, a: &JsValue| l.cut(a)));
    put("addTool", f1!(|l: &L, a: &JsValue| l.add_tool(a)));
    put("addGroove", f0!(|l: &L| l.add_groove()));
    put("opOn", f2!(|l: &L, a: &JsValue, b: &JsValue| l.op_on(a, b)));
    put("opTool", f2!(|l: &L, a: &JsValue, b: &JsValue| l.op_tool(a, b)));
    let wc = w.clone();
    put(
        "opCell",
        Closure::<dyn Fn(JsValue, JsValue, JsValue) -> Result<(), JsValue>>::new(move |i: JsValue, c: JsValue, raw: JsValue| {
            let Some(l) = wc.upgrade() else { return Ok(()) };
            let cel = idx(&i).and_then(|i| l.op_cells.borrow().get(i).and_then(|r| idx(&c).and_then(|c| r.get(c).cloned())));
            l.cell_in(cel, &raw)
        })
        .into_js_value(),
    );
    put("opDel", f1!(|l: &L, a: &JsValue| l.op_del(a)));
    let wt = w.clone();
    put(
        "toolCell",
        Closure::<dyn Fn(JsValue, JsValue, JsValue) -> Result<(), JsValue>>::new(move |i: JsValue, c: JsValue, raw: JsValue| {
            let Some(l) = wt.upgrade() else { return Ok(()) };
            let cel = idx(&i).and_then(|i| l.tool_cells.borrow().get(i).and_then(|r| idx(&c).and_then(|c| r.get(c).cloned())));
            l.cell_in(cel, &raw)
        })
        .into_js_value(),
    );
    put("toolName", f2!(|l: &L, a: &JsValue, b: &JsValue| l.tool_name(a, b, "name")));
    put("toolHand", f2!(|l: &L, a: &JsValue, b: &JsValue| l.tool_name(a, b, "hand")));
    put("toolDel", f1!(|l: &L, a: &JsValue| l.tool_del(a)));
    h.into()
}

/// Rücksprung für die Rust-Fläche (smallStart): später noch einmal zeichnen
fn draw_fn(l: &L) -> JsValue {
    let w = Rc::downgrade(l);
    Closure::<dyn Fn()>::new(move || {
        if let Some(l) = w.upgrade() {
            let _ = l.draw();
        }
    })
    .into_js_value()
}

fn open(g: G, log: JsValue, on_close: JsValue) -> R<()> {
    if !g.c("isLathe", &[])?.is_truthy() {
        fcall(&log, &JsValue::NULL, &[g.t("lathe.onlyLathe")?], "log")?;
        return Ok(());
    }
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("lathe-overlay")) {
        e.remove();
    }
    if let Some(old) = CURRENT.with(|c| c.borrow_mut().take()) {
        old.open.set(false);
        let w = web_sys::window().unwrap();
        w.clear_timeout_with_handle(old.timer.get());
        w.clear_interval_with_handle(old.playing.get());
    }
    let s = g.v("latheSettings");
    let j = pget(&s, "job")?;
    let plan = g.c("planFromDesign", &[pget(&g.v("state"), "shapes")?])?;
    let on3d = storage().and_then(|s| s.get_item(KEY3D).ok().flatten()).as_deref() == Some("1");
    let l: L = Rc::new(Lt {
        g: G(g.0.clone()),
        log,
        on_close,
        s: s.clone(),
        j: j.clone(),
        plan: RefCell::new(plan),
        fresh: Cell::new(true),
        pos: Cell::new(0.0),
        playing: Cell::new(0),
        cache: RefCell::new(None),
        v3: RefCell::new(JsValue::NULL),
        on3d: Cell::new(on3d),
        scene: RefCell::new(JsValue::NULL),
        timer: Cell::new(0),
        cb: RefCell::new(JsValue::NULL),
        open: Cell::new(true),
        op_cells: RefCell::new(vec![]),
        tool_cells: RefCell::new(vec![]),
        tool_sets: RefCell::new((JsValue::UNDEFINED, vec![])),
        me: RefCell::new(Weak::new()),
        draw_fn: RefCell::new(JsValue::UNDEFINED),
    });
    *l.me.borrow_mut() = Rc::downgrade(&l);
    *l.draw_fn.borrow_mut() = draw_fn(&l);
    // Rust zeichnet Formular und Listen (lathew.rs)
    let tx = Object::new();
    let mut keys: Vec<JsValue> = items(&g.c("keysWithPrefix", &["lathe.".into()])?)?.iter().collect();
    for k in ["sim.latheCut", "dlg.close", "c3d.save", "c3d.load"] {
        keys.push(k.into());
    }
    for k in keys {
        let _ = js_sys::Reflect::set(&tx, &k, &g.c("t", &[k.clone()])?);
    }
    let vals = Object::new();
    for k in FIELDS {
        let _ = js_sys::Reflect::set(&vals, &k.into(), &jstr(&get(&j, k)).into());
    }
    let _ = js_sys::Reflect::set(&vals, &"watt".into(), &jstr(&get(&s, "watt")).into());
    let out = pget(&s, "out")?;
    let sels = obj(&[
        ("axis", get(&s, "axis")),
        ("material", get(&s, "material")),
        ("spindle", get(&out, "spindle")),
        ("dir", get(&out, "dir")),
        ("xMode", get(&out, "xMode")),
        ("post", get(&s, "post")),
        ("xSign", jstr(&get(&out, "xSign")).into()),
    ]);
    let mats: Array = items(&g.v("LATHE_MATERIALS"))?.iter().map(|m| get(&m, "id")).collect();
    let init = obj(&[("vals", vals.into()), ("sels", sels), ("tailOn", get(&j, "tailOn")), ("materials", mats.into())]);
    crate::lathew::open_lathe(&stringify(&tx.into())?, &stringify(&init)?, window_host(&l))?;
    l.show3d()?;
    l.draw_ops()?;
    l.draw_tools()?;
    l.refresh()?;
    // das Fenster hält l über seine Rückrufe nur schwach – hier fest, bis es zu ist
    CURRENT.with(|c| *c.borrow_mut() = Some(l));
    Ok(())
}

/// Dreh-Fenster öffnen. host: siehe src/ui/latheDialog.ts; onClose: nach dem Schließen (darf fehlen)
#[wasm_bindgen]
pub fn lathe_dialog_open(host: JsValue, log: JsValue, on_close: JsValue) -> Promise {
    future_to_promise(async move {
        open(G(host), log, on_close)?;
        Ok(JsValue::UNDEFINED)
    })
}
