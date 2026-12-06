//! FOTO MIT DEM V-STICHEL – ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/photoVcarveDialog.ts`:
//! Werte, Merken, Bild aufbereiten (Kontrast, Helligkeit), Vorschau mit den Nuten so breit, wie sie werden, Hinweise und
//! Warnungen. Die Bahnen rechnet Rust (photovcarve.rs, photo_check) über `dialogCalc`; den G-Code baut weiter das
//! TypeScript (`photoGcode`) und lädt ihn nur als Auftrag oder speichert ihn – gestartet wird nichts.
use js_sys::{Array, Function, Object, Reflect, Uint8Array};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::CanvasRenderingContext2d;

const KEY: &str = "cnc_craft_photo_vcarve";
const SAFE_Z: f64 = 5.0; // wie cam.ts
/// mehr Punkte als das werden nicht gerechnet (wie photoVcarve.ts)
const MAX_POINTS: f64 = 3_000_000.0;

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
fn mcall(o: &JsValue, name: &str, args: &[JsValue]) -> JsValue {
    mtry(o, name, args).unwrap_or(JsValue::UNDEFINED)
}
fn fixed(v: f64, d: u8) -> String {
    js_sys::Number::from(v).to_fixed(d).map(|s| String::from(s)).unwrap_or_default()
}
/// `+(v).toFixed(2)`
fn fix2(v: f64) -> f64 {
    js_sys::parse_float(&fixed(v, 2))
}
fn jround(v: f64) -> f64 {
    js_sys::Math::round(v)
}
fn jmax(a: f64, b: f64) -> f64 {
    js_sys::Math::max(a, b)
}
fn jmin(a: f64, b: f64) -> f64 {
    js_sys::Math::min(a, b)
}
/// `v || alt`
fn or_num(v: JsValue, alt: f64) -> JsValue {
    if v.is_truthy() {
        v
    } else {
        alt.into()
    }
}
/// `v ?? alt`
fn nullish(v: JsValue, alt: JsValue) -> JsValue {
    if v.is_null() || v.is_undefined() {
        alt
    } else {
        v
    }
}
fn stringify(v: &JsValue) -> String {
    js_sys::JSON::stringify(v).ok().and_then(|s| s.as_string()).unwrap_or_default()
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
}

/// Punkt einer Bahn {x, y, d} – ohne Lesen über Namen
#[wasm_bindgen]
extern "C" {
    type Pt;
    #[wasm_bindgen(method, getter)]
    fn x(this: &Pt) -> f64;
    #[wasm_bindgen(method, getter)]
    fn y(this: &Pt) -> f64;
    #[wasm_bindgen(method, getter)]
    fn d(this: &Pt) -> f64;
}

#[derive(Clone, Copy, PartialEq)]
enum K {
    W,
    H,
    X0,
    Y0,
    Spacing,
    MaxDepth,
    StepDown,
    Contrast,
    Gamma,
}
const FIELDS: [(&str, K, f64, f64); 9] = [
    ("pvc-w", K::W, 1.0, 5000.0),
    ("pvc-h", K::H, 1.0, 5000.0),
    ("pvc-x0", K::X0, -5000.0, 5000.0),
    ("pvc-y0", K::Y0, -5000.0, 5000.0),
    ("pvc-spacing", K::Spacing, 0.1, 10.0),
    ("pvc-depth", K::MaxDepth, 0.05, 20.0),
    ("pvc-step", K::StepDown, 0.05, 20.0),
    ("pvc-contrast", K::Contrast, 0.2, 5.0),
    ("pvc-gamma", K::Gamma, 0.2, 5.0),
];

struct O {
    tool_id: JsValue,
    x0: f64,
    y0: f64,
    w: f64,
    h: f64,
    spacing: f64,
    max_depth: f64,
    step_down: f64,
    lines: f64,
    contrast: f64,
    gamma: f64,
    invert: bool,
}
impl O {
    fn val(&self, k: K) -> f64 {
        match k {
            K::W => self.w,
            K::H => self.h,
            K::X0 => self.x0,
            K::Y0 => self.y0,
            K::Spacing => self.spacing,
            K::MaxDepth => self.max_depth,
            K::StepDown => self.step_down,
            K::Contrast => self.contrast,
            K::Gamma => self.gamma,
        }
    }
    fn put(&mut self, k: K, v: f64) {
        match k {
            K::W => self.w = v,
            K::H => self.h = v,
            K::X0 => self.x0 = v,
            K::Y0 => self.y0 = v,
            K::Spacing => self.spacing = v,
            K::MaxDepth => self.max_depth = v,
            K::StepDown => self.step_down = v,
            K::Contrast => self.contrast = v,
            K::Gamma => self.gamma = v,
        }
    }
}

/// das aufbereitete Bild zur neuesten Anfrage
struct Cur {
    g: Vec<f32>,
    nx: u32,
    ny: u32,
    look: String,
}

struct St {
    h: Host,
    log: Function,
    name: String,
    tools: Vec<JsValue>,
    first: JsValue,
    gray: JsValue,
    gw: f64,
    gh: f64,
    bed: JsValue,
    o: O,
    fr: JsValue,
    calc: JsValue,
    plan: JsValue,
    cur: Option<Cur>,
    timer: Option<i32>,
    /// zuletzt gezeigte Vorschau (für das Nachmalen, wenn die Rust-Fläche scheitert)
    shown: Option<(JsValue, JsValue)>,
    redraw: JsValue,
}
type S = Rc<RefCell<St>>;

fn tool_of(st: &St) -> JsValue {
    st.tools
        .iter()
        .find(|x| get(x, "id") == st.o.tool_id)
        .cloned()
        .unwrap_or_else(|| st.first.clone())
}
fn step_of(tool: &JsValue) -> f64 {
    jmax(0.05, fix2(num(&or_num(get(tool, "stepZ"), 1.0))))
}
fn alive(fr: &JsValue) -> bool {
    fr.is_truthy() && mcall(fr, "alive", &[]).is_truthy()
}
fn fill(s: &S) {
    let (fr, vals, sels, checks) = {
        let st = s.borrow();
        let vals = Object::new();
        for (id, k, _, _) in FIELDS {
            set(&vals, id, &jstr(&st.o.val(k).into()).into());
        }
        let sels = obj(&[("pvc-tool", st.o.tool_id.clone()), ("pvc-lines", jstr(&st.o.lines.into()).into())]);
        let checks = obj(&[("pvc-invert", st.o.invert.into())]);
        (st.fr.clone(), vals, sels, checks)
    };
    if fr.is_truthy() {
        mcall(&fr, "fill", &[vals.into(), sels, checks]);
    }
}

/// Einstellungen für photo_check (Reihenfolge wie im TypeScript – sie ist der Vergleichs-Schlüssel der Anfrage)
fn opts(st: &St) -> JsValue {
    let tl = tool_of(st);
    let o = &st.o;
    obj(&[
        ("x0", o.x0.into()),
        ("y0", o.y0.into()),
        ("w", o.w.into()),
        ("h", o.h.into()),
        ("spacing", o.spacing.into()),
        ("angle", get(&tl, "angle")),
        ("tipDia", get(&tl, "tipDia")),
        ("toolDia", get(&tl, "diameter")),
        ("maxDepth", o.max_depth.into()),
        ("stepDown", o.step_down.into()),
        ("lines", o.lines.into()),
    ])
}

fn sample_step(spacing: f64) -> f64 {
    jmax(0.05, jmin(0.3, spacing / 3.0))
}
fn too_much(p: &JsValue) -> bool {
    let (w, h, sp) = (num(&get(p, "w")), num(&get(p, "h")), num(&get(p, "spacing")));
    !(sp > 0.0) || w * h / (sp * sample_step(sp)) > MAX_POINTS
}
fn half(angle: f64) -> f64 {
    jmax(10.0, jmin(170.0, angle)) / 2.0 * std::f64::consts::PI / 180.0
}
fn cone_depth(p: &JsValue) -> f64 {
    let (tool_dia, tip, angle) = (num(&get(p, "toolDia")), num(&get(p, "tipDia")), num(&get(p, "angle")));
    jmax(0.0, (tool_dia - tip) / 2.0 / js_sys::Math::tan(half(angle)))
}

fn enable(s: &S) {
    // !plan?.segs.length
    let (fr, empty) = {
        let st = s.borrow();
        (st.fr.clone(), !get(&get(&st.plan, "segs"), "length").is_truthy())
    };
    if fr.is_truthy() {
        for id in ["pvc-load", "pvc-save"] {
            mcall(&fr, "off", &[id.into(), empty.into()]);
        }
    }
}

fn compute(s: &S) {
    let (p, fr, calc) = {
        let st = s.borrow();
        (opts(&st), st.fr.clone(), st.calc.clone())
    };
    if too_much(&p) {
        let msg = {
            let mut st = s.borrow_mut();
            st.plan = JsValue::NULL;
            st.h.t("pvc.tooMuch")
        };
        mcall(&calc, "drop", &[]);
        if fr.is_truthy() {
            mcall(&fr, "text", &["pvc-warn".into(), msg.into()]);
            mcall(&fr, "text", &["pvc-info".into(), "".into()]);
        }
        enable(s);
        return;
    }
    // Bild auf das Raster der Linien bringen (feiner sieht man nicht), dann Kontrast und Helligkeit
    let req = {
        let mut st = s.borrow_mut();
        let o = &st.o;
        let cell = jmax(0.1, o.spacing / 2.0);
        let nx = jmax(2.0, jmin(1500.0, jround(o.w / cell)));
        let ny = jmax(2.0, jmin(1500.0, jround(o.h / cell)));
        let look = stringify(
            &Array::of5(&nx.into(), &ny.into(), &o.invert.into(), &o.contrast.into(), &o.gamma.into())
                .concat(&Array::of2(&o.w.into(), &o.h.into())),
        );
        if st.cur.as_ref().map(|c| c.look != look).unwrap_or(true) {
            let g =
                st.h.call("resampleGray", &[st.gray.clone(), st.gw.into(), st.gh.into(), nx.into(), ny.into()]);
            let mut g: Vec<f32> = g.dyn_into::<js_sys::Float32Array>().map(|a| a.to_vec()).unwrap_or_default();
            let (invert, contrast, gamma) = (st.o.invert, st.o.contrast, st.o.gamma);
            for x in g.iter_mut() {
                let mut v = 1.0 - (*x as f64) / 255.0;
                if invert {
                    v = 1.0 - v;
                }
                // Math.max(0, Math.min(1, …)) – NaN bleibt NaN
                let c = (v - 0.5) * contrast + 0.5;
                v = if c.is_nan() { c } else { c.clamp(0.0, 1.0) };
                *x = if gamma == 1.0 {
                    v as f32
                } else {
                    js_sys::Math::pow(v, gamma) as f32
                };
            }
            st.cur = Some(Cur {
                g,
                nx: nx as u32,
                ny: ny as u32,
                look: look.clone(),
            });
        }
        let tl = tool_of(&st);
        let feed = or_num(get(&tl, "feedrate"), 800.0);
        let plunge = nullish(get(&tl, "plungeFeed"), get(&st.h.0, "DEFAULT_PLUNGE"));
        obj(&[("p", p), ("feed", feed), ("plunge", plunge), ("look", look.as_str().into())])
    };
    mcall(&calc, "request", &[req]);
}

/// Auftrag für photo_check: Länge des Kopfs, Kopf (JSON), Raster als f32
fn body(s: &S, x: &JsValue) -> JsValue {
    let st = s.borrow();
    let Some(c) = st.cur.as_ref() else {
        return JsValue::UNDEFINED;
    };
    let head = stringify(&obj(&[
        ("opts", get(x, "p")),
        ("nx", c.nx.into()),
        ("ny", c.ny.into()),
        ("feed", get(x, "feed")),
        ("plunge", get(x, "plunge")),
        ("safeZ", SAFE_Z.into()),
    ]));
    let mut b = Vec::with_capacity(4 + head.len() + c.g.len() * 4);
    b.extend_from_slice(&(head.len() as u32).to_le_bytes());
    b.extend_from_slice(head.as_bytes());
    for v in &c.g {
        b.extend_from_slice(&v.to_le_bytes());
    }
    Uint8Array::from(&b[..]).into()
}

/// gleich wie das TypeScript (photoRun), falls Rust nicht antwortet
fn fallback(s: &S, x: &JsValue) -> JsValue {
    let (h, g, nx, ny) = {
        let st = s.borrow();
        let Some(c) = st.cur.as_ref() else {
            return JsValue::UNDEFINED;
        };
        (Host(st.h.0.clone()), js_sys::Float32Array::from(&c.g[..]), c.nx, c.ny)
    };
    h.call(
        "photoRun",
        &[
            g.into(),
            nx.into(),
            ny.into(),
            get(x, "p"),
            get(x, "feed"),
            get(x, "plunge"),
            SAFE_Z.into(),
        ],
    )
}

fn usable(r: &JsValue) -> bool {
    let plan = get(r, "plan");
    let fin = |v: JsValue| v.as_f64().map(|n| n.is_finite()).unwrap_or(false);
    plan.is_truthy()
        && Array::is_array(&get(&plan, "segs"))
        && Array::is_array(&get(r, "lines"))
        && fin(get(r, "cut"))
        && fin(get(r, "air"))
        && fin(get(r, "width"))
        && fin(get(&plan, "deepest"))
        && fin(get(&plan, "clipped"))
}

/// grob: Schneiden im Vorschub, Wege oben mit 3000 mm/min, je Stück ein Eintauchen
fn minutes(st: &St, r: &JsValue, tool: &JsValue) -> f64 {
    let feed = num(&or_num(get(tool, "feedrate"), 800.0));
    let plunge = num(&nullish(get(tool, "plungeFeed"), get(&st.h.0, "DEFAULT_PLUNGE")));
    let segs = num(&get(&get(&get(r, "plan"), "segs"), "length"));
    num(&get(r, "cut")) / feed + num(&get(r, "air")) / 3000.0 + segs * 2.0 / plunge
}

fn shown(s: &S, r: &JsValue, x: &JsValue) {
    let fr = s.borrow().fr.clone();
    if !alive(&fr) {
        return;
    }
    let p = get(x, "p");
    let plan = get(r, "plan");
    s.borrow_mut().plan = plan.clone();
    draw(s, &p, &plan);
    let (info, warn) = {
        let st = s.borrow();
        let tl = tool_of(&st);
        let info = if get(&get(&plan, "segs"), "length").is_truthy() {
            st.h.tv(
                "pvc.info",
                &[
                    ("n", get(&plan, "lines")),
                    ("d", fixed(num(&get(&plan, "deepest")), 2).into()),
                    ("b", fixed(num(&get(r, "width")), 2).into()),
                    ("m", jmax(1.0, jround(minutes(&st, r, &tl))).into()),
                ],
            )
        } else {
            st.h.t("pvc.empty")
        };
        let mut warn: Vec<String> = vec![];
        let clipped = num(&get(&plan, "clipped"));
        if clipped > 0.02 {
            let d = jmin(num(&get(&p, "maxDepth")), cone_depth(&p));
            warn.push(st.h.tv("pvc.warnClip", &[("p", jround(clipped * 100.0).into()), ("d", fixed(d, 2).into())]));
        }
        if num(&get(&tl, "tipDia")) > num(&get(&p, "spacing")) / 2.0 {
            warn.push(st.h.tv("pvc.warnTip", &[("d", get(&tl, "tipDia"))]));
        }
        let (x0, y0, w, h) = (num(&get(&p, "x0")), num(&get(&p, "y0")), num(&get(&p, "w")), num(&get(&p, "h")));
        let (bw, bh) = (num(&get(&st.bed, "w")), num(&get(&st.bed, "h")));
        if x0 < -1e-6 || y0 < -1e-6 || x0 + w > bw + 1e-6 || y0 + h > bh + 1e-6 {
            warn.push(st.h.tv("pvc.warnBed", &[("w", get(&st.bed, "w")), ("h", get(&st.bed, "h"))]));
        }
        (info, warn.join(" "))
    };
    mcall(&fr, "text", &["pvc-info".into(), info.into()]);
    mcall(&fr, "text", &["pvc-warn".into(), warn.into()]);
    enable(s);
}

/// Vorschau: so breit, wie die Nuten werden
fn draw(s: &S, p: &JsValue, pl: &JsValue) {
    let (fr, h, invert, redraw) = {
        let mut st = s.borrow_mut();
        st.shown = Some((p.clone(), pl.clone()));
        (st.fr.clone(), Host(st.h.0.clone()), st.o.invert, st.redraw.clone())
    };
    let cv = mcall(&fr, "canvas", &[]);
    let (pw, ph, x0, y0) = (num(&get(p, "w")), num(&get(p, "h")), num(&get(p, "x0")), num(&get(p, "y0")));
    let k = jmin(900.0 / pw, 900.0 / ph);
    let cw = jmax(1.0, jround(pw * k));
    let ch = jmax(1.0, jround(ph * k));
    set(&cv, "width", &cw.into());
    set(&cv, "height", &ch.into());
    // Schalter „Rust“: über die gemeinsame Rust-Fläche (rustSmallPaint.ts), sonst wie bisher
    let sm = h.call("smallStart", &[cv.clone(), 1.0.into(), redraw]);
    let ctx: CanvasRenderingContext2d = get(&sm, "ctx").unchecked_into();
    let (board, groove) = if invert { ("#2c2a28", "#e6d2b0") } else { ("#e6d2b0", "#3a2a1c") };
    // Maße nach dem Setzen (wie cv.width / cv.height im TypeScript)
    let (cw, ch) = (num(&get(&cv, "width")), num(&get(&cv, "height")));
    ctx.set_fill_style_str(board);
    ctx.fill_rect(0.0, 0.0, cw, ch);
    ctx.set_fill_style_str(groove);
    let tip = num(&get(p, "tipDia"));
    let tip = if tip.is_nan() { tip } else { tip.max(0.0) };
    let tan = js_sys::Math::tan(half(num(&get(p, "angle"))));
    let width = |d: f64| if d > 0.0 { tip + 2.0 * d * tan } else { 0.0 };
    let xs = |x: f64| (x - x0) * k;
    let ys = |y: f64| ch - (y - y0) * k;
    for seg in arr(get(pl, "segs")).iter() {
        let seg = arr(seg);
        let n = seg.length();
        if n == 0 {
            continue;
        }
        let pts: Vec<(f64, f64, f64)> = (0..n)
            .map(|i| {
                let q: Pt = seg.get(i).unchecked_into();
                (q.x(), q.y(), q.d())
            })
            .collect();
        // Band mit der Breite der Nut: eine Seite hin, die andere zurück
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = js_sys::Math::hypot(dx, dy);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        let (nx, ny) = (-dy / l, dx / l);
        ctx.begin_path();
        let side = |q: &(f64, f64, f64), sg: f64| {
            let r = width(q.2) / 2.0 * sg;
            ctx.line_to(xs(q.0 + nx * r), ys(q.1 + ny * r));
        };
        for q in &pts {
            side(q, 1.0);
        }
        for q in pts.iter().rev() {
            side(q, -1.0);
        }
        ctx.fill();
    }
    mcall(&sm, "end", &[]);
}

fn later(s: &S) {
    let Some(win) = web_sys::window() else {
        return;
    };
    if let Some(t) = s.borrow_mut().timer.take() {
        win.clear_timeout_with_handle(t);
    }
    let s2 = s.clone();
    let cb = Closure::once_into_js(move || {
        s2.borrow_mut().timer = None;
        let fr = s2.borrow().fr.clone();
        if alive(&fr) {
            compute(&s2);
        }
    });
    let id = win
        .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 120)
        .unwrap_or(0);
    s.borrow_mut().timer = Some(id);
}

fn keep(st: &St) {
    let o = &st.o;
    let v = obj(&[
        ("toolId", o.tool_id.clone()),
        ("w", o.w.into()),
        ("spacing", o.spacing.into()),
        ("maxDepth", o.max_depth.into()),
        ("lines", o.lines.into()),
        ("contrast", o.contrast.into()),
        ("gamma", o.gamma.into()),
        ("invert", o.invert.into()),
    ]);
    if let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = ls.set_item(KEY, &stringify(&v));
    }
}

fn close(s: &S) {
    let (fr, calc) = {
        let mut st = s.borrow_mut();
        if let (Some(t), Some(w)) = (st.timer.take(), web_sys::window()) {
            w.clear_timeout_with_handle(t);
        }
        (st.fr.clone(), st.calc.clone())
    };
    mcall(&calc, "close", &[]);
    if fr.is_truthy() {
        mcall(&fr, "remove", &[]);
    }
    // großes Bild und Bahnen freigeben
    let mut st = s.borrow_mut();
    st.cur = None;
    st.shown = None;
}

/// Ergebnis zu den aktuellen Einstellungen (None: nichts zu fräsen)
async fn ready(s: &S) -> Option<JsValue> {
    compute(s);
    let calc = s.borrow().calc.clone();
    let got = JsFuture::from(js_sys::Promise::resolve(&mcall(&calc, "settle", &[]))).await.ok()?;
    let fr = s.borrow().fr.clone();
    if alive(&fr) && got.is_truthy() && get(&get(&get(&get(&got, "r"), "plan"), "segs"), "length").is_truthy() {
        Some(got)
    } else {
        None
    }
}

async fn load(s: S) {
    let Some(got) = ready(&s).await else {
        return;
    };
    let (h, gc, job, log) = {
        let st = s.borrow();
        keep(&st);
        let gc = st.h.call("photoGcode", &[get(&got, "r"), get(&get(&got, "o"), "p"), tool_of(&st)]);
        (
            Host(st.h.0.clone()),
            gc,
            st.h.tv("pvc.jobName", &[("name", st.name.as_str().into())]),
            st.log.clone(),
        )
    };
    if h.call("loadGcodeFromText", &[gc, job.into(), log.clone().into()]).is_truthy() {
        let _ = log.call1(&JsValue::NULL, &h.t("pvc.loaded").into());
        close(&s);
    }
}

async fn save_it(s: S) {
    let Some(got) = ready(&s).await else {
        return;
    };
    let (h, text, name, log) = {
        let st = s.borrow();
        keep(&st);
        let text = st.h.call(
            "gcodeText",
            &[get(&got, "r"), get(&get(&got, "o"), "p"), tool_of(&st), st.log.clone().into()],
        );
        (Host(st.h.0.clone()), text, st.name.clone(), st.log.clone())
    };
    let text = JsFuture::from(js_sys::Promise::resolve(&text)).await.unwrap_or(JsValue::NULL);
    if text.is_null() {
        return;
    }
    let say = |m: String| {
        let _ = log.call1(&JsValue::NULL, &m.into());
    };
    // name.replace(/\.[^.]+$/, "")
    let base = match name.rfind('.') {
        Some(i) if i + 1 < name.len() => &name[..i],
        _ => name.as_str(),
    };
    let res: Result<(), JsValue> = async {
        let filters = Array::of1(&obj(&[
            ("name", h.t("stream.dlgFilter").into()),
            ("extensions", h.call("postExtensions", &[])),
        ]));
        let opts = obj(&[
            ("title", h.t("rp.saveGcode").into()),
            ("defaultPath", h.call("postFileName", &[format!("{base}-v.gcode").into()])),
            ("filters", filters.into()),
        ]);
        let p = JsFuture::from(js_sys::Promise::resolve(&mtry(&h.0, "save", &[opts])?)).await?;
        if p.is_truthy() {
            JsFuture::from(js_sys::Promise::resolve(&mtry(&h.0, "writeText", &[p.clone(), text.clone()])?)).await?;
            say(h.tv("gcw.saved", &[("p", p)]));
        }
        Ok(())
    }
    .await;
    if let Err(e) = res {
        say(h.tv("gcw.saveError", &[("e", jstr(&e).into())]));
    }
}

fn on_input(s: &S, id: &str, value: &str) {
    let Some(&(_, k, lo, hi)) = FIELDS.iter().find(|f| f.0 == id) else {
        return;
    };
    let v = js_sys::parse_float(value);
    if !v.is_finite() || v < lo || v > hi {
        return;
    }
    {
        let mut st = s.borrow_mut();
        st.o.put(k, v);
        // Seitenverhältnis des Fotos bleibt
        let (gw, gh) = (st.gw, st.gh);
        if k == K::W {
            st.o.h = fix2(v * gh / gw);
        }
        if k == K::H {
            st.o.w = fix2(v * gw / gh);
        }
    }
    fill(s);
    later(s);
}

fn on_select(s: &S, id: &str, v: JsValue) {
    if id == "pvc-tool" {
        {
            let mut st = s.borrow_mut();
            st.o.tool_id = v.clone();
            let tl = tool_of(&st);
            st.o.step_down = step_of(&tl);
        }
        fill(s);
        later(s);
    }
    if id == "pvc-lines" {
        s.borrow_mut().o.lines = num(&v);
        later(s);
    }
}

fn events(s: &S) -> JsValue {
    let (a, b, c, d, e, f) = (s.clone(), s.clone(), s.clone(), s.clone(), s.clone(), s.clone());
    let input = Closure::<dyn Fn(JsValue, JsValue)>::new(move |id: JsValue, v: JsValue| on_input(&a, &jstr(&id), &jstr(&v)));
    let change = Closure::<dyn Fn(JsValue)>::new(move |_id: JsValue| fill(&b));
    let select = Closure::<dyn Fn(JsValue, JsValue)>::new(move |id: JsValue, v: JsValue| on_select(&c, &jstr(&id), v));
    let check = Closure::<dyn Fn(JsValue, JsValue)>::new(move |id: JsValue, on: JsValue| {
        if jstr(&id) == "pvc-invert" {
            d.borrow_mut().o.invert = on.is_truthy();
            later(&d);
        }
    });
    let click = Closure::<dyn Fn(JsValue)>::new(move |id: JsValue| match jstr(&id).as_str() {
        "pvc-load" => spawn_local(load(e.clone())),
        "pvc-save" => spawn_local(save_it(e.clone())),
        _ => {}
    });
    let cl = Closure::<dyn Fn()>::new(move || close(&f));
    obj(&[
        ("input", input.into_js_value()),
        ("change", change.into_js_value()),
        ("select", select.into_js_value()),
        ("check", check.into_js_value()),
        ("click", click.into_js_value()),
        ("close", cl.into_js_value()),
    ])
}

async fn open(h: Host, name: String, bytes: JsValue, log: Function) -> Result<(), JsValue> {
    let say = |s: String| {
        let _ = log.call1(&JsValue::NULL, &s.into());
    };
    if h.call("isLathe", &[]).is_truthy() {
        say(h.t("deco.onlyMill"));
        return Ok(());
    }
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("pvc-overlay"))
    {
        el.remove();
    }
    let tools: Vec<JsValue> = arr(h.call("getTools", &[]))
        .iter()
        .filter(|x| {
            let ty = jstr(&get(x, "type"));
            (ty == "vbit" || ty == "chamfer") && num(&get(x, "angle")) > 0.0
        })
        .collect();
    if tools.is_empty() {
        say(h.t("pvc.noTool"));
        return Ok(());
    }
    let img = JsFuture::from(js_sys::Promise::resolve(&mtry(&h.0, "loadImage", &[name.as_str().into(), bytes])?)).await?;
    let g = mtry(&h.0, "toGray", &[img])?;
    let (gray, gw, gh) = (get(&g, "gray"), num(&get(&g, "W")), num(&get(&g, "H")));
    let bed = h.call("bedSizeMm", &[]);

    let first = tools.iter().find(|x| jstr(&get(x, "type")) == "vbit").unwrap_or(&tools[0]).clone();
    let mut o = O {
        tool_id: get(&first, "id"),
        x0: 10.0,
        y0: 10.0,
        w: jmin(150.0, jmax(20.0, num(&get(&bed, "w")) - 20.0)),
        h: 0.0,
        spacing: 0.8,
        max_depth: 1.0,
        step_down: 0.0,
        lines: 45.0,
        contrast: 1.0,
        gamma: 1.0,
        invert: false,
    };
    // gemerkte Werte (nur passende Arten, keine unendlichen Zahlen)
    let stored = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|ls| ls.get_item(KEY).ok().flatten())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "{}".into());
    if let Ok(sv) = js_sys::JSON::parse(&stored) {
        let n = |k: &str| get(&sv, k).as_f64().filter(|v| v.is_finite());
        if let Some(v) = n("w") {
            o.w = v;
        }
        if let Some(v) = n("spacing") {
            o.spacing = v;
        }
        if let Some(v) = n("maxDepth") {
            o.max_depth = v;
        }
        if let Some(v) = n("lines") {
            o.lines = v;
        }
        if let Some(v) = n("contrast") {
            o.contrast = v;
        }
        if let Some(v) = n("gamma") {
            o.gamma = v;
        }
        if let Some(v) = get(&sv, "invert").as_bool() {
            o.invert = v;
        }
        let tid = get(&sv, "toolId");
        if tools.iter().any(|x| get(x, "id") == tid) {
            o.tool_id = tid;
        }
    }
    let s: S = Rc::new(RefCell::new(St {
        h,
        log: log.clone(),
        name: name.clone(),
        tools: tools.clone(),
        first,
        gray,
        gw,
        gh,
        bed,
        o,
        fr: JsValue::NULL,
        calc: JsValue::NULL,
        plan: JsValue::NULL,
        cur: None,
        timer: None,
        shown: None,
        redraw: JsValue::UNDEFINED,
    }));
    {
        let mut st = s.borrow_mut();
        st.o.h = fix2(st.o.w * gh / gw);
        let tl = tool_of(&st);
        st.o.step_down = step_of(&tl);
    }
    // Nachmalen, wenn die Rust-Fläche scheitert: die zuletzt gezeigte Vorschau
    let sr = s.clone();
    let redraw = Closure::<dyn Fn()>::new(move || {
        let last = sr.borrow().shown.clone();
        if let Some((p, pl)) = last {
            draw(&sr, &p, &pl);
        }
    });
    s.borrow_mut().redraw = redraw.into_js_value();

    // nur Rust (photovcarve.rs): in der App über die Brücke, sonst sofort als WebAssembly (photoRun)
    let (s1, s2, s3) = (s.clone(), s.clone(), s.clone());
    let args = Closure::<dyn Fn(JsValue) -> JsValue>::new(move |x: JsValue| body(&s1, &x));
    let ts = Closure::<dyn Fn(JsValue) -> JsValue>::new(move |x: JsValue| fallback(&s2, &x));
    let show = Closure::<dyn Fn(JsValue, JsValue)>::new(move |r: JsValue, x: JsValue| shown(&s3, &r, &x));
    let use_it = Closure::<dyn Fn(JsValue) -> bool>::new(move |r: JsValue| usable(&r));
    let h2 = Host(s.borrow().h.0.clone());
    let calc = h2.call(
        "dialogCalc",
        &[
            "photo_check".into(),
            args.into_js_value(),
            ts.into_js_value(),
            show.into_js_value(),
            obj(&[("usable", use_it.into_js_value())]),
        ],
    );
    s.borrow_mut().calc = calc;

    let num_f = |id: &str, label: &str, unit: &str, step: &str, tip: &str| {
        h2.call("fNum", &[id.into(), label.into(), unit.into(), step.into(), tip.into()])
    };
    let tool_opts: Array = tools
        .iter()
        .map(|x| -> JsValue {
            Array::of2(
                &get(x, "id"),
                &format!("{} · {}°", jstr(&get(x, "name")), jstr(&get(x, "angle"))).into(),
            )
            .into()
        })
        .collect();
    let line_opts: Array = [0, 45, 90, 135]
        .iter()
        .map(|a| -> JsValue { Array::of2(&a.to_string().into(), &format!("{a}°").into()).into() })
        .collect();
    let form = Array::new();
    for f in [
        h2.call("fSel", &["pvc-tool".into(), "pvc.tool".into(), tool_opts.into()]),
        num_f("pvc-w", "c3d.sizeX", "mm", "0.1", ""),
        num_f("pvc-h", "c3d.sizeY", "mm", "0.1", ""),
        num_f("pvc-x0", "c3d.posX", "mm", "0.1", ""),
        num_f("pvc-y0", "c3d.posY", "mm", "0.1", ""),
        num_f("pvc-spacing", "pvc.spacing", "mm", "0.05", "pvc.spacingTip"),
        num_f("pvc-depth", "pvc.maxDepth", "mm", "0.1", "pvc.maxDepthTip"),
        num_f("pvc-step", "c3d.stepDown", "mm", "0.1", ""),
        h2.call(
            "fSel",
            &["pvc-lines".into(), "pvc.lines".into(), line_opts.into(), "width:auto;".into()],
        ),
        num_f("pvc-contrast", "rlf.contrast", "", "0.1", ""),
        num_f("pvc-gamma", "rlf.gamma", "", "0.1", "pvc.gammaTip"),
        h2.call(
            "fCheck",
            &["pvc-invert".into(), "pvc.invert".into(), "".into(), "pvc.invertTip".into()],
        ),
    ] {
        form.push(&f);
    }
    let buttons = Array::of2(
        &h2.call("fBtn", &["pvc-load".into(), "btn-primary".into(), h2.t("c3d.load").into()]),
        &h2.call(
            "fBtn",
            &["pvc-save".into(), "btn-secondary".into(), format!("💾 {}", h2.t("c3d.save")).into()],
        ),
    );
    let spec = obj(&[
        ("ov", "pvc-overlay".into()),
        ("width", "min(980px, calc(100vw - 32px))".into()),
        ("head", format!("🖼️ {} ", h2.t("pvc.title")).into()),
        ("sub", name.as_str().into()),
        ("intro", h2.t("pvc.intro").into()),
        ("form", form.into()),
        ("info", obj(&[("id", "pvc-info".into()), ("style", "".into())])),
        (
            "warn",
            obj(&[("id", "pvc-warn".into()), ("style", "color:var(--lt-amber, #ffb454);".into())]),
        ),
        (
            "canvas",
            obj(&[
                ("id", "pvc-cv".into()),
                ("style", "width:100%;border-radius:6px;display:block;".into()),
            ]),
        ),
        ("buttons", buttons.into()),
        ("close", obj(&[("id", "pvc-close".into()), ("text", h2.t("dlg.close").into())])),
    ]);
    let fr = JsFuture::from(js_sys::Promise::resolve(&mtry(&h2.0, "openFrame", &[spec, events(&s)])?)).await?;
    s.borrow_mut().fr = fr;
    fill(&s);
    compute(&s);
    Ok(())
}

/// Fenster „Foto mit dem V-Stichel“ öffnen (wie openPhotoVcarve); gibt ein Promise zurück
#[wasm_bindgen]
pub fn photo_vcarve_open(host: JsValue, name: String, bytes: JsValue, log: JsValue) -> js_sys::Promise {
    let log: Function = log.unchecked_into();
    wasm_bindgen_futures::future_to_promise(async move {
        open(Host(host), name, bytes, log).await?;
        Ok(JsValue::UNDEFINED)
    })
}
