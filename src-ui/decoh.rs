//! ZIER-FRÄSEN: ABLAUF IN RUST – vorher src/ui/decoDialogs.ts.
//!
//! Flächenmuster, erhabene Schrift mit Grat, Profilleiste entlang einer Bahn. Gerechnet wird in Rust (deco.rs: texture_check,
//! ridge_check, mould_check, deco_preview). Muster und Grat fügen normale Formen ein bzw. stellen sie ein; die Profilleiste
//! baut einen Auftrag (laden oder speichern). Gestartet wird nichts. Den Rahmen zeichnet formwin.rs (über openFrame).
use crate::edcmd::{global_fn, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::pcbh::Ctx;
use js_sys::{Array, Math, Object, Promise, Reflect};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, spawn_local, JsFuture};

const SAFE_Z: f64 = 5.0;

thread_local! {
    /// offenes Fenster (Kennung, Zustand) – hält die Rückrufe am Leben
    static KEEP: RefCell<Option<(u32, Rc<dyn Any>)>> = const { RefCell::new(None) };
    static GEN: Cell<u32> = const { Cell::new(0) };
}

fn win() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn n(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}
fn fixed(v: f64, d: u32) -> R<JsValue> {
    mc(&v.into(), "toFixed", &[d.into()])
}
/// `+v.toFixed(d)`
fn fixn(v: f64, d: u32) -> R<f64> {
    Ok(jnum(&fixed(v, d)?))
}
fn min(a: f64, b: f64) -> f64 {
    Math::min(a, b)
}
fn max(a: f64, b: f64) -> f64 {
    Math::max(a, b)
}
fn log(f: &JsValue, m: JsValue) -> R<()> {
    fcall(f, &JsValue::NULL, &[m], "log").map(|_| ())
}
fn clone_deep(v: &JsValue) -> R<JsValue> {
    global_fn("structuredClone").call1(&JsValue::NULL, v)
}
fn tools(g: &G) -> R<Vec<JsValue>> {
    Ok(items(&g.c("getTools", &[])?)?.iter().collect())
}
fn of_types(g: &G, types: &[&str]) -> R<Vec<JsValue>> {
    Ok(tools(g)?.into_iter().filter(|x| types.contains(&jstr(&get(x, "type")).as_str())).collect())
}
fn tool_opts(l: &[JsValue]) -> JsValue {
    l.iter()
        .map(|x| -> JsValue { Array::of2(&get(x, "id"), &format!("{} · Ø{}", jstr(&get(x, "name")), jstr(&get(x, "diameter"))).into()).into() })
        .collect::<Array>()
        .into()
}
fn pairs(l: &[(JsValue, JsValue)]) -> JsValue {
    l.iter().map(|(a, b)| -> JsValue { Array::of2(a, b).into() }).collect::<Array>().into()
}

/// Ausgewählte Formen als Linien in mm: (Form, Punkte, geschlossen)
fn selection(g: &G) -> R<Vec<(JsValue, JsValue, JsValue)>> {
    let state = g.v("state");
    let ids = js_sys::Set::new(&pget(&state, "selectedShapeIds")?);
    let mm = jnum(&g.v("MM_TO_PIXEL"));
    let mut out = vec![];
    for s in items(&pget(&state, "shapes")?)?.iter() {
        if !ids.has(&pget(&s, "id")?) || get(&s, "type") == JsValue::from("image") || get(&s, "keepOut").is_truthy() {
            continue;
        }
        for p in items(&g.c("shapeToPaths", &[s.clone()])?)?.iter() {
            let pts = pget(&p, "pts")?;
            if !(len(&pts)? > 1.0) {
                continue;
            }
            let mm_pts: Array = items(&pts)?
                .iter()
                .map(|q| obj(&[("x", (n(&q, "x") / mm).into()), ("y", (n(&q, "y") / mm).into())]))
                .collect();
            let pc = get(&p, "closed");
            let closed = if pc.is_truthy() { g.c("isClosedShape", &[s.clone()])? } else { pc };
            out.push((s.clone(), mm_pts.into(), closed));
        }
    }
    Ok(out)
}

/// Umrechnung mm → Canvas (Zeichnung einpassen)
struct Fit {
    k: f64,
    cx: f64,
    cy: f64,
    mx: f64,
    my: f64,
}
impl Fit {
    fn new(w: f64, h: f64, pts: &[JsValue]) -> Fit {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in pts {
            let (px, py) = (n(p, "x"), n(p, "y"));
            x0 = min(x0, px);
            y0 = min(y0, py);
            x1 = max(x1, px);
            y1 = max(y1, py);
        }
        let k = min((w - 40.0) / max(1e-6, x1 - x0), (h - 40.0) / max(1e-6, y1 - y0));
        Fit {
            k,
            cx: w / 2.0,
            cy: h / 2.0,
            mx: (x0 + x1) / 2.0,
            my: (y0 + y1) / 2.0,
        }
    }
    fn x(&self, x: f64) -> f64 {
        self.cx + (x - self.mx) * self.k
    }
    fn y(&self, y: f64) -> f64 {
        self.cy - (y - self.my) * self.k
    }
    fn path(&self, c: &Ctx, pts: &JsValue, closed: bool) -> R<()> {
        for (i, p) in items(pts)?.iter().enumerate() {
            c.c(if i > 0 { "lineTo" } else { "moveTo" }, &[self.x(n(&p, "x")).into(), self.y(n(&p, "y")).into()])?;
        }
        if closed {
            c.c("closePath", &[])?;
        }
        Ok(())
    }
}
fn flat(loops: &JsValue) -> R<Vec<JsValue>> {
    let mut out = vec![];
    for l in items(loops)?.iter() {
        for p in items(&l)?.iter() {
            out.push(p);
        }
    }
    Ok(out)
}

fn insert(g: &G, shapes: &Array, redraw: &JsValue) -> R<()> {
    let state = g.v("state");
    set(&state, "shapes", pget(&state, "shapes")?.unchecked_ref::<Array>().concat(shapes));
    set(&state, "selectedShapeIds", shapes.iter().map(|s| get(&s, "id")).collect::<Array>());
    g.c("updateDimensionInputs", &[JsValue::NULL])?;
    g.c("checkpoint", &[])?;
    fcall(redraw, &JsValue::NULL, &[], "redraw")?;
    Ok(())
}

// =====================================================================
// RAHMEN: Felder links, Zeichnung rechts; Werte werden je Dialog gemerkt
// =====================================================================
type Num = (&'static str, &'static str, f64, f64);
type Pick = (&'static str, &'static str);
type Act = Rc<dyn Fn()>;

struct Dlg {
    gen: u32,
    key: &'static str,
    o: JsValue,
    fields: Vec<Num>,
    selects: Vec<Pick>,
    checks: Vec<Pick>,
    fr: RefCell<JsValue>,
    clicks: RefCell<HashMap<String, Act>>,
    extra: RefCell<HashMap<String, Act>>,
    timer: Cell<i32>,
    changed: RefCell<Option<Act>>,
}
impl Dlg {
    fn fr(&self) -> JsValue {
        self.fr.borrow().clone()
    }
    fn fill(&self) -> R<()> {
        let fr = self.fr();
        if fr.is_null() || fr.is_undefined() {
            return Ok(());
        }
        let (vals, sels, checks) = (Object::new(), Object::new(), Object::new());
        for (id, k, _, _) in &self.fields {
            Reflect::set(&vals, &(*id).into(), &jstr(&get(&self.o, k)).into())?;
        }
        for (id, k) in &self.selects {
            Reflect::set(&sels, &(*id).into(), &jstr(&get(&self.o, k)).into())?;
        }
        for (id, k) in &self.checks {
            Reflect::set(&checks, &(*id).into(), &get(&self.o, k).is_truthy().into())?;
        }
        mc(&fr, "fill", &[vals.into(), sels.into(), checks.into()]).map(|_| ())
    }
    fn keep(&self) {
        if let (Ok(Some(s)), Ok(txt)) = (win().local_storage(), stringify(&self.o)) {
            let _ = s.set_item(self.key, &txt);
        }
    }
    fn later(self: &Rc<Self>) {
        self.keep();
        let w = win();
        w.clear_timeout_with_handle(self.timer.get());
        let me = Rc::downgrade(self);
        let f = Closure::once_into_js(move || {
            let Some(d) = me.upgrade() else { return };
            let fr = d.fr();
            let alive = !(fr.is_null() || fr.is_undefined()) && mc(&fr, "alive", &[]).map(|v| v.is_truthy()).unwrap_or(false);
            if alive {
                let ch = d.changed.borrow().clone();
                if let Some(ch) = ch {
                    ch();
                }
            }
        });
        if let Ok(id) = w.set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 120) {
            self.timer.set(id);
        }
    }
    fn close(&self) -> R<()> {
        win().clear_timeout_with_handle(self.timer.get());
        let fr = self.fr();
        if !(fr.is_null() || fr.is_undefined()) {
            mc(&fr, "remove", &[])?;
        }
        let gen = self.gen;
        KEEP.with(|k| {
            let mut k = k.borrow_mut();
            if k.as_ref().is_some_and(|(g, _)| *g == gen) {
                *k = None;
            }
        });
        Ok(())
    }
    fn alive(&self) -> R<bool> {
        Ok(mc(&self.fr(), "alive", &[])?.is_truthy())
    }
    fn canvas(&self) -> R<JsValue> {
        mc(&self.fr(), "canvas", &[])
    }
    fn text(&self, id: &str, s: JsValue) -> R<()> {
        mc(&self.fr(), "text", &[id.into(), s]).map(|_| ())
    }
    fn off(&self, id: &str, b: bool) -> R<()> {
        mc(&self.fr(), "off", &[id.into(), b.into()]).map(|_| ())
    }
    fn show(&self, id: &str, b: bool) -> R<()> {
        mc(&self.fr(), "show", &[id.into(), b.into()]).map(|_| ())
    }
    fn on_click(&self, id: &str, f: Act) {
        self.clicks.borrow_mut().insert(id.into(), f);
    }
    fn on_change(&self, id: &str, f: Act) {
        self.extra.borrow_mut().insert(id.into(), f);
    }
    fn events(self: &Rc<Self>) -> JsValue {
        let w = Rc::downgrade(self);
        let h = Object::new();
        let put = |k: &str, f: JsValue| {
            let _ = Reflect::set(&h, &k.into(), &f);
        };
        {
            let w = w.clone();
            put(
                "input",
                Closure::<dyn Fn(JsValue, JsValue)>::new(move |id: JsValue, value: JsValue| {
                    let Some(d) = w.upgrade() else { return };
                    let ids = jstr(&id);
                    let Some((_, k, lo, hi)) = d.fields.iter().find(|f| f.0 == ids).copied() else {
                        return;
                    };
                    let v = js_sys::parse_float(&jstr(&value));
                    if !v.is_finite() || v < lo || v > hi {
                        return;
                    }
                    set(&d.o, k, v);
                    d.later();
                })
                .into_js_value(),
            );
        }
        {
            let w = w.clone();
            put(
                "change",
                Closure::<dyn Fn() -> Result<(), JsValue>>::new(move || match w.upgrade() {
                    Some(d) => d.fill(),
                    None => Ok(()),
                })
                .into_js_value(),
            );
        }
        {
            let w = w.clone();
            put(
                "select",
                Closure::<dyn Fn(JsValue, JsValue)>::new(move |id: JsValue, v: JsValue| {
                    let Some(d) = w.upgrade() else { return };
                    let ids = jstr(&id);
                    if let Some((_, k)) = d.selects.iter().find(|f| f.0 == ids).copied() {
                        set(&d.o, k, v);
                        d.later();
                    }
                    let f = d.extra.borrow().get(&ids).cloned();
                    if let Some(f) = f {
                        f();
                    }
                })
                .into_js_value(),
            );
        }
        {
            let w = w.clone();
            put(
                "check",
                Closure::<dyn Fn(JsValue, JsValue)>::new(move |id: JsValue, on: JsValue| {
                    let Some(d) = w.upgrade() else { return };
                    let ids = jstr(&id);
                    if let Some((_, k)) = d.checks.iter().find(|f| f.0 == ids).copied() {
                        set(&d.o, k, on);
                        d.later();
                    }
                })
                .into_js_value(),
            );
        }
        {
            let w = w.clone();
            put(
                "click",
                Closure::<dyn Fn(JsValue)>::new(move |id: JsValue| {
                    let Some(d) = w.upgrade() else { return };
                    let f = d.clicks.borrow().get(&jstr(&id)).cloned();
                    if let Some(f) = f {
                        f();
                    }
                })
                .into_js_value(),
            );
        }
        put(
            "close",
            Closure::<dyn Fn() -> Result<(), JsValue>>::new(move || match w.upgrade() {
                Some(d) => d.close(),
                None => Ok(()),
            })
            .into_js_value(),
        );
        h.into()
    }
}

/// Fenster öffnen: Werte laden, Rahmen über openFrame (Rust zeichnet ihn)
#[allow(clippy::too_many_arguments)]
async fn dialog(
    g: &G,
    key: &'static str,
    title: &str,
    icon: &str,
    form: Array,
    buttons: Array,
    o: JsValue,
    fields: Vec<Num>,
    selects: Vec<Pick>,
    checks: Vec<Pick>,
) -> R<Rc<Dlg>> {
    let raw = win()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(key).ok().flatten())
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "{}".into());
    if let Ok(s) = js_sys::JSON::parse(&raw) {
        // wie `s[k]` in JS: bei null bricht das Übernehmen ab, bei einfachen Werten gibt es nichts zu übernehmen
        if !(s.is_null() || s.is_undefined()) {
            for k in Object::keys(o.unchecked_ref::<Object>()).iter() {
                let ks = jstr(&k);
                let v = pget(&s, &ks)?;
                let ov = get(&o, &ks);
                if v.js_typeof() == ov.js_typeof() && (v.js_typeof() != JsValue::from("number") || v.as_f64().is_some_and(f64::is_finite)) {
                    set(&o, &ks, v);
                }
            }
        }
    }
    let gen = GEN.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    let d = Rc::new(Dlg {
        gen,
        key,
        o,
        fields,
        selects,
        checks,
        fr: RefCell::new(JsValue::NULL),
        clicks: RefCell::new(HashMap::new()),
        extra: RefCell::new(HashMap::new()),
        timer: Cell::new(0),
        changed: RefCell::new(None),
    });
    let spec = obj(&[
        ("ov", "deco-overlay".into()),
        ("width", "min(940px, calc(100vw - 32px))".into()),
        ("head", format!("{icon} {}", jstr(&g.t(title)?)).into()),
        ("form", form.into()),
        ("info", obj(&[("id", "deco-info".into()), ("style", "".into())])),
        (
            "warn",
            obj(&[
                ("id", "deco-warn".into()),
                ("style", "color:var(--lt-amber, #ffb454);white-space:pre-line;".into()),
            ]),
        ),
        (
            "canvas",
            obj(&[
                ("id", "deco-cv".into()),
                ("w", 900.into()),
                ("h", 640.into()),
                ("style", "width:100%;border-radius:6px;display:block;background:#16161c;".into()),
            ]),
        ),
        ("buttons", buttons.into()),
        ("close", obj(&[("id", "deco-close".into()), ("text", g.t("dlg.cancel")?)])),
    ]);
    let ev = d.events();
    // Rückrufe am Leben halten, schon während das Fenster aufgeht
    KEEP.with(|k| *k.borrow_mut() = Some((gen, d.clone() as Rc<dyn Any>)));
    let fr = JsFuture::from(Promise::resolve(&g.c("openFrame", &[spec, ev])?)).await?;
    *d.fr.borrow_mut() = fr;
    Ok(d)
}

/// Felder wie bisher: jede Zeile hat die Kennung „<feld>-row“, Auswahlen 170 px breit
struct F<'a>(&'a G);
impl F<'_> {
    fn num(&self, id: &str, label: &str, unit: &str, step: &str, tip: &str) -> R<JsValue> {
        self.0.c(
            "fNum",
            &[id.into(), label.into(), unit.into(), step.into(), tip.into(), format!("{id}-row").into()],
        )
    }
    fn num0(&self, id: &str, label: &str) -> R<JsValue> {
        self.num(id, label, "mm", "0.1", "")
    }
    fn sel(&self, id: &str, label: &str, opts: JsValue) -> R<JsValue> {
        self.0
            .c("fSel", &[id.into(), label.into(), opts, "width:170px;".into(), format!("{id}-row").into()])
    }
    fn check(&self, id: &str, label: &str, row: &str, tip: &str) -> R<JsValue> {
        self.0.c("fCheck", &[id.into(), label.into(), row.into(), tip.into()])
    }
    fn check0(&self, id: &str, label: &str) -> R<JsValue> {
        self.0.c("fCheck", &[id.into(), label.into()])
    }
    fn hint(&self, key: &str) -> R<JsValue> {
        self.0.c("fHint", &[key.into()])
    }
    fn btn(&self, id: &str, cls: &str, text: JsValue) -> R<JsValue> {
        self.0.c("fBtn", &[id.into(), cls.into(), text])
    }
}
fn keep_state<T: 'static>(d: &Dlg, s: &Rc<T>) {
    let gen = d.gen;
    KEEP.with(|k| *k.borrow_mut() = Some((gen, s.clone() as Rc<dyn Any>)));
}
/// Ein Rust-Rückruf als JS-Funktion
fn js_fn0<F: Fn() + 'static>(f: F) -> JsValue {
    Closure::<dyn Fn()>::new(f).into_js_value()
}

// =====================================================================
// FLÄCHENMUSTER
// =====================================================================
struct Tex {
    g: G,
    d: Rc<Dlg>,
    log: JsValue,
    redraw: JsValue,
    loops: JsValue,
    mill: bool,
    tex: RefCell<JsValue>,
    calc: RefCell<JsValue>,
    me: Weak<Tex>,
    draw_fn: RefCell<JsValue>,
}
impl Tex {
    fn o(&self, k: &str) -> JsValue {
        get(&self.d.o, k)
    }
    fn on(&self, k: &str) -> f64 {
        jnum(&self.o(k))
    }
    fn is_dots(&self) -> bool {
        let k = self.o("kind");
        k == JsValue::from("dots") || k == JsValue::from("hammer")
    }
    fn tool(&self) -> R<JsValue> {
        self.g.c("getTool", &[self.o("tool")])
    }
    fn width(&self) -> R<f64> {
        let x = self.tool()?;
        if !(self.mill && x.is_truthy()) {
            return Ok(0.3);
        }
        let ty = jstr(&get(&x, "type"));
        let depth = self.on("depth");
        Ok(if ty == "ball" {
            let dia = n(&x, "diameter");
            2.0 * max(0.0, depth * (dia - min(depth, dia / 2.0))).sqrt()
        } else if ty == "taper" {
            max(0.1, n(&x, "tipDia"))
        } else {
            jnum(&self.g.c("cutWidth", &[x, self.o("depth")])?)
        })
    }
    fn tex_in(&self) -> JsValue {
        obj(&[
            ("kind", self.o("kind")),
            ("spacing", self.o("spacing")),
            ("angle", self.o("angle")),
            ("inset", self.o("inset")),
            ("seed", self.o("seed")),
        ])
    }
    fn refresh(&self) -> R<()> {
        self.d.show("tx-seed", self.o("kind") == JsValue::from("hammer"))?;
        if self.mill {
            let k = self.o("kind");
            self.d.show("tx-soft-row", !(self.is_dots() || k == JsValue::from("rings")))?;
        }
        let calc = self.calc.borrow().clone();
        mc(&calc, "request", &[self.tex_in()])?;
        self.draw()
    }
    fn draw(&self) -> R<()> {
        if !self.d.alive()? {
            return Ok(());
        }
        let g = &self.g;
        let cv = self.d.canvas()?;
        let sm = g.c("smallStart", &[cv.clone(), 1.into(), self.draw_fn.borrow().clone()])?;
        let c = Ctx::new(pget(&sm, "ctx")?);
        let (cw, ch) = (n(&cv, "width"), n(&cv, "height"));
        let f = Fit::new(cw, ch, &flat(&self.loops)?);
        let w = self.width()?;
        c.c("clearRect", &[0.into(), 0.into(), cw.into(), ch.into()])?;
        c.c("beginPath", &[])?;
        for l in items(&self.loops)?.iter() {
            f.path(&c, &l, true)?;
        }
        c.s("fillStyle", "#e6d2b0");
        c.c("fill", &["evenodd".into()])?;
        c.s("lineJoin", "round");
        c.s("lineCap", "round");
        c.s("fillStyle", "#4a3320");
        c.s("strokeStyle", "#4a3320");
        c.s("lineWidth", max(1.0, w * f.k));
        let tex = self.tex.borrow().clone();
        let lines = pget(&tex, "lines")?;
        let dots = pget(&tex, "dots")?;
        c.c("beginPath", &[])?;
        for l in items(&lines)?.iter() {
            f.path(&c, &pget(&l, "pts")?, get(&l, "closed").is_truthy())?;
        }
        c.c("stroke", &[])?;
        for p in items(&dots)?.iter() {
            c.c("beginPath", &[])?;
            c.c(
                "arc",
                &[
                    f.x(n(&p, "x")).into(),
                    f.y(n(&p, "y")).into(),
                    max(1.5, w / 2.0 * f.k).into(),
                    0.into(),
                    7.into(),
                ],
            )?;
            c.c("fill", &[])?;
        }
        mc(&sm, "end", &[])?;
        let mut warn: Vec<String> = vec![];
        let too_many = get(&tex, "tooMany").is_truthy();
        if too_many {
            warn.push(jstr(&g.t("deco.tooMany")?));
        }
        if self.mill && self.on("inset") < w / 2.0 - 1e-6 {
            warn.push(jstr(&g.tw("deco.warnInset", &[("w", fixed(w / 2.0, 2)?)])?));
        }
        if self.mill && w > self.on("spacing") * 0.95 {
            warn.push(jstr(&g.tw("deco.warnOverlap", &[("w", fixed(w, 2)?)])?));
        }
        let cnt = len(&lines)? + len(&dots)?;
        self.d.text("deco-info", g.tw("deco.txInfo", &[("n", cnt.into())])?)?;
        self.d
            .text("deco-warn", warn.iter().map(|x| format!("⚠ {x}")).collect::<Vec<_>>().join("\n").into())?;
        self.d.off("tx-ok", cnt == 0.0 || cnt.is_nan() || too_many)
    }
    async fn ok(self: Rc<Self>) -> R<()> {
        let g = &self.g;
        self.refresh()?;
        let calc = self.calc.borrow().clone();
        let got = JsFuture::from(Promise::resolve(&mc(&calc, "settle", &[])?)).await?;
        if !self.d.alive()? || !got.is_truthy() {
            return Ok(());
        }
        *self.tex.borrow_mut() = pget(&got, "r")?;
        let tex = self.tex.borrow().clone();
        let lines = pget(&tex, "lines")?;
        let dots = pget(&tex, "dots")?;
        let cnt = len(&lines)? + len(&dots)?;
        if get(&tex, "tooMany").is_truthy() || cnt == 0.0 || cnt.is_nan() {
            return Ok(());
        }
        let group = format!("tex-{}", jstr(&g.c("newId", &[])?));
        let tl = self.tool()?;
        let mm = jnum(&g.v("MM_TO_PIXEL"));
        let px = |p: &JsValue| obj(&[("x", (n(p, "x") * mm).into()), ("y", (n(p, "y") * mm).into())]);
        let shapes = Array::new();
        for l in items(&lines)?.iter() {
            let pts: Array = items(&pget(&l, "pts")?)?.iter().map(|p| px(&p)).collect();
            shapes.push(&g.c("createPolyline", &[pts.into(), get(&l, "closed"), "on-line".into()])?);
        }
        let mill = self.mill;
        for p in items(&dots)?.iter() {
            let q = px(&p);
            let r = if mill && tl.is_truthy() {
                n(&tl, "diameter") / 2.0
            } else {
                self.on("spacing") * 0.15
            };
            shapes.push(&g.c(
                "createCircle",
                &[get(&q, "x"), get(&q, "y"), (r * mm).into(), (if mill { "drill" } else { "on-line" }).into()],
            )?);
        }
        for s in shapes.iter() {
            set(&s, "groupId", group.as_str());
            if !mill {
                continue;
            }
            set(&s, "millingDepth", -self.on("depth"));
            if tl.is_truthy() {
                set(&s, "toolId", get(&tl, "id"));
            }
            if self.o("soft").is_truthy() && get(&s, "type") == JsValue::from("polyline") && !get(&s, "closed").is_truthy() {
                let mut l = 0.0;
                let p: Vec<JsValue> = items(&pget(&s, "points")?)?.iter().collect();
                for i in 1..p.len() {
                    l += Math::hypot(n(&p[i], "x") - n(&p[i - 1], "x"), n(&p[i], "y") - n(&p[i - 1], "y"));
                }
                l /= mm;
                set(&s, "flute", true);
                let v = fixn(min(l / 2.0, self.on("spacing") * 2.0), 2)?;
                set(&s, "fluteOut", v);
                set(&s, "fluteIn", v);
                set(&s, "fluteEnd", 0);
                set(&s, "fluteStart", 0);
            }
        }
        insert(g, &shapes, &self.redraw)?;
        log(&self.log, g.tw("deco.txDone", &[("n", shapes.length().into())])?)?;
        mc(&calc, "close", &[])?;
        self.d.close()
    }
}

async fn open_texture(g: G, lg: JsValue, redraw: JsValue) -> R<()> {
    let loops: Array = selection(&g)?.into_iter().filter(|s| s.2.is_truthy()).map(|s| s.1).collect();
    if loops.length() == 0 {
        return log(&lg, g.t("deco.needClosed")?);
    }
    let mill = g.c("isMill", &[])?.is_truthy();
    if g.c("isPlasma", &[])?.is_truthy() {
        return log(&lg, g.t("deco.notPlasma")?);
    }
    let tl = of_types(&g, &["vbit", "ball", "endmill", "bullnose", "taper", "chamfer"])?;
    if mill && tl.is_empty() {
        return log(&lg, g.t("face.noTool")?);
    }
    let first = tl
        .iter()
        .find(|x| get(x, "type") == JsValue::from("vbit"))
        .or(tl.first())
        .map(|x| get(x, "id"))
        .unwrap_or(JsValue::UNDEFINED);
    let first = if first.is_null() || first.is_undefined() { JsValue::from("") } else { first };
    let o = obj(&[
        ("kind", "lines".into()),
        ("spacing", 4.into()),
        ("angle", 45.into()),
        ("inset", 2.into()),
        ("depth", 1.into()),
        ("tool", first),
        ("soft", false.into()),
        ("seed", 1.into()),
    ]);
    let f = F(&g);
    let kinds: Vec<JsValue> = items(&g.v("TEXTURE_KINDS"))?.iter().collect();
    let kind_opts: Vec<(JsValue, JsValue)> = kinds
        .iter()
        .map(|k| Ok((k.clone(), g.c("t", &[format!("deco.tx.{}", jstr(k)).into()])?)))
        .collect::<R<_>>()?;
    let form = Array::new();
    form.push(&f.sel("tx-kind", "deco.pattern", pairs(&kind_opts))?);
    form.push(&f.num0("tx-spacing", "deco.spacing")?);
    form.push(&f.num("tx-angle", "deco.angle", "°", "5", "")?);
    form.push(&f.num("tx-inset", "deco.inset", "mm", "0.5", "deco.insetTip")?);
    if mill {
        form.push(&f.sel("tx-tool", "pcb.tool", tool_opts(&tl))?);
        form.push(&f.num0("tx-depth", "deco.depth")?);
        form.push(&f.check("tx-soft", "deco.soft", "tx-soft-row", "deco.softTip")?);
    }
    form.push(&f.btn("tx-seed", "btn-secondary btn-compact", format!("🎲 {}", jstr(&g.t("deco.seed")?)).into())?);
    let buttons = Array::of1(&f.btn("tx-ok", "btn-primary", g.t("deco.insert")?)?);
    let mut fields: Vec<Num> = vec![
        ("tx-spacing", "spacing", 0.2, 200.0),
        ("tx-angle", "angle", -360.0, 360.0),
        ("tx-inset", "inset", 0.0, 100.0),
    ];
    let mut selects: Vec<Pick> = vec![("tx-kind", "kind")];
    let mut checks: Vec<Pick> = vec![];
    if mill {
        fields.push(("tx-depth", "depth", 0.02, 30.0));
        selects.push(("tx-tool", "tool"));
        checks.push(("tx-soft", "soft"));
    }
    let d = dialog(&g, "cnc_craft_texture", "deco.texture", "🪵", form, buttons, o, fields, selects, checks).await?;
    let o = d.o.clone();
    let kind = get(&o, "kind");
    if !kinds.iter().any(|k| crate::fixw::same_value_zero(k, &kind)) {
        set(&o, "kind", "lines");
    }
    if mill && !tl.iter().any(|x| get(x, "id") == get(&o, "tool")) {
        set(&o, "tool", pget(&tl[0], "id")?);
    }
    let s = Rc::new_cyclic(|me: &Weak<Tex>| Tex {
        g: g.clone(),
        d: d.clone(),
        log: lg,
        redraw,
        loops: loops.into(),
        mill,
        tex: RefCell::new(obj(&[("lines", Array::new().into()), ("dots", Array::new().into()), ("tooMany", false.into())])),
        calc: RefCell::new(JsValue::NULL),
        me: me.clone(),
        draw_fn: RefCell::new(JsValue::UNDEFINED),
    });
    keep_state(&d, &s);
    {
        let w = s.me.clone();
        *s.draw_fn.borrow_mut() = js_fn0(move || {
            if let Some(s) = w.upgrade() {
                let _ = s.draw();
            }
        });
        let w = s.me.clone();
        *d.changed.borrow_mut() = Some(Rc::new(move || {
            if let Some(s) = w.upgrade() {
                let _ = s.refresh();
            }
        }));
    }
    // die Fläche füllt nur noch Rust (deco.rs, texture_check – in der App und als WebAssembly)
    let (lp, w2) = (s.loops.clone(), s.me.clone());
    let args = Closure::<dyn Fn(JsValue) -> Result<JsValue, JsValue>>::new(move |x: JsValue| Ok(obj(&[("loops", clone_deep(&lp)?), ("o", x)]))).into_js_value();
    let show = Closure::<dyn Fn(JsValue)>::new(move |r: JsValue| {
        if let Some(s) = w2.upgrade() {
            *s.tex.borrow_mut() = r;
            let _ = s.draw();
        }
    })
    .into_js_value();
    let ts = g.c("rustOnly", &["texture_check".into()])?;
    *s.calc.borrow_mut() = g.c("dialogCalc", &["texture_check".into(), args, ts, show])?;
    {
        let w = s.me.clone();
        d.on_click(
            "tx-seed",
            Rc::new(move || {
                if let Some(s) = w.upgrade() {
                    set(&s.d.o, "seed", 1.0 + Math::floor(Math::random() * 1e6));
                    let _ = s.refresh();
                }
            }),
        );
        let w = s.me.clone();
        d.on_click(
            "tx-ok",
            Rc::new(move || {
                if let Some(s) = w.upgrade() {
                    spawn_local(async move {
                        let _ = s.ok().await;
                    });
                }
            }),
        );
    }
    d.fill()?;
    s.refresh()
}

// =====================================================================
// ERHABENE SCHRIFT MIT GRAT
// =====================================================================
struct Ridge {
    g: G,
    d: Rc<Dlg>,
    log: JsValue,
    redraw: JsValue,
    items: Vec<(JsValue, JsValue, JsValue)>,
    loops: JsValue,
    inr: JsValue,
    me: Weak<Ridge>,
    draw_fn: RefCell<JsValue>,
}
/// Verschachtelung, größter Innenabstand und Tiefenplan: nur Rust (deco.rs, als WebAssembly)
fn ridge_now(g: &G, loops: &JsValue, v: &JsValue, mx: JsValue) -> R<JsValue> {
    let nl = len(loops)?;
    let pick = Closure::<dyn Fn(JsValue) -> JsValue>::new(|r: JsValue| r).into_js_value();
    let ok = Closure::<dyn Fn(JsValue) -> bool>::new(move |r: JsValue| {
        r.is_truthy()
            && Array::is_array(&get(&r, "nest"))
            && jnum(&get(&get(&r, "nest"), "length")) == nl
            && get(&get(&r, "plan"), "depth").as_f64().is_some_and(f64::is_finite)
    })
    .into_js_value();
    let args = obj(&[
        ("loops", clone_deep(loops)?),
        (
            "o",
            obj(&[
                ("angle", pget(v, "angle")?),
                ("tipDia", pget(v, "tipDia")?),
                ("toolDia", pget(v, "diameter")?),
                ("maxDepth", mx),
            ]),
        ),
    ]);
    g.c("rustNowOnly", &["ridge_check".into(), args, "ridgePlan".into(), pick, ok])
}
impl Ridge {
    fn o(&self, k: &str) -> JsValue {
        get(&self.d.o, k)
    }
    fn plan(&self) -> R<JsValue> {
        let v = self.g.c("getTool", &[self.o("v")])?;
        pget(&ridge_now(&self.g, &self.loops, &v, self.o("max"))?, "plan")
    }
    fn refresh(&self) -> R<()> {
        let g = &self.g;
        let v = g.c("getTool", &[self.o("v")])?;
        let e = g.c("getTool", &[self.o("e")])?;
        let p = self.plan()?;
        let ground = self.o("ground").is_truthy();
        for id in ["rg-e", "rg-margin", "rg-radius"] {
            self.d.show(&format!("{id}-row"), ground)?;
        }
        let cv = self.d.canvas()?;
        let sm = g.c("smallStart", &[cv.clone(), 1.into(), self.draw_fn.borrow().clone()])?;
        let c = Ctx::new(pget(&sm, "ctx")?);
        let (cw, ch) = (n(&cv, "width"), n(&cv, "height"));
        c.c("clearRect", &[0.into(), 0.into(), cw.into(), ch.into()])?;
        // oben: Umrisse; unten: Schnitt durch die dickste Stelle
        let f = Fit::new(cw, ch * 0.6, &flat(&self.loops)?);
        c.c("beginPath", &[])?;
        for l in items(&self.loops)?.iter() {
            f.path(&c, &l, true)?;
        }
        c.s("fillStyle", "#c9a36a");
        c.c("fill", &["evenodd".into()])?;
        c.s("lineWidth", 2);
        c.s("strokeStyle", "#ffd23c");
        c.c("stroke", &[])?;
        let inr = jnum(&self.inr);
        let depth = n(&p, "depth");
        let span = inr + max(2.0, inr * 0.6);
        let k = min((cw - 80.0) / (2.0 * span), ch * 0.3 / max(1.0, depth * 1.3));
        let (x0, ytop) = (cw / 2.0, ch * 0.68);
        let z = |z: f64| ytop - z * k;
        c.c("beginPath", &[])?;
        c.c("moveTo", &[(x0 - span * k).into(), z(-depth).into()])?;
        // die Höhen rechnet nur Rust (deco.rs, ridge_curve); ohne Antwort bleibt der Schnitt flach auf der Tiefe
        let zs = g.c(
            "rustNow",
            &[
                "deco_preview".into(),
                obj(&[
                    ("kind", "ridge".into()),
                    ("inr", self.inr.clone()),
                    ("span", span.into()),
                    ("depth", get(&p, "depth")),
                    ("angle", get(&v, "angle")),
                    ("tipDia", get(&v, "tipDia")),
                    ("n", 200.into()),
                ]),
            ],
        )?;
        for i in 0..=200 {
            let x = -span + 2.0 * span * i as f64 / 200.0;
            let zi = if zs.is_null() || zs.is_undefined() {
                JsValue::UNDEFINED
            } else {
                get(&zs, &i.to_string())
            };
            let zv = zi.as_f64().filter(|v| v.is_finite()).unwrap_or(-depth);
            c.c("lineTo", &[(x0 + x * k).into(), z(zv).into()])?;
        }
        c.c("lineTo", &[(x0 + span * k).into(), (ch - 10.0).into()])?;
        c.c("lineTo", &[(x0 - span * k).into(), (ch - 10.0).into()])?;
        c.c("closePath", &[])?;
        c.s("fillStyle", "#8a6238");
        c.c("fill", &[])?;
        mc(&sm, "end", &[])?;
        let mut warn: Vec<String> = vec![];
        if n(&p, "flat") > 0.05 {
            let key = if get(&p, "coneLimit").is_truthy() { "deco.warnCone" } else { "deco.warnFlat" };
            warn.push(jstr(&g.tw(key, &[("f", fixed(n(&p, "flat"), 2)?), ("d", fixed(n(&p, "full"), 2)?)])?));
        }
        if !ground {
            warn.push(jstr(&g.t("deco.warnNoGround")?));
        } else if jnum(&self.o("margin")) < n(&e, "diameter") {
            warn.push(jstr(&g.tw("deco.warnMargin", &[("d", pget(&e, "diameter")?)])?));
        }
        self.d
            .text("deco-info", g.tw("deco.ridgeInfo", &[("d", fixed(depth, 2)?), ("w", fixed(2.0 * inr, 2)?)])?)?;
        self.d
            .text("deco-warn", warn.iter().map(|x| format!("⚠ {x}")).collect::<Vec<_>>().join("\n").into())?;
        self.d.off("rg-ok", !(depth > 0.05))
    }
    fn ok(&self) -> R<()> {
        let g = &self.g;
        // Verschachtelung, Innenabstand und Tiefe: nur Rust (deco.rs, ridge_check)
        let v = g.c("getTool", &[self.o("v")])?;
        let got = ridge_now(g, &self.loops, &v, self.o("max"))?;
        if !self.d.alive()? {
            return Ok(());
        }
        let p = pget(&got, "plan")?;
        let depth = n(&p, "depth");
        let z = -fixn(depth, 3)?;
        if !(depth > 0.05) {
            return Ok(());
        }
        let nest = pget(&got, "nest")?;
        let ground = self.o("ground").is_truthy();
        for (i, (s, _, _)) in self.items.iter().enumerate() {
            set(s, "millingMode", "on-line");
            set(s, "millingDepth", z);
            set(s, "toolId", self.o("v"));
            let so: &Object = s.unchecked_ref();
            Reflect::delete_property(so, &"flute".into())?;
            Reflect::delete_property(so, &"tro".into())?;
            // Loch im Buchstaben (o, e, a …): auch dort muss der Grund geräumt werden
            let ops = get(s, "ops");
            let rest = Array::new();
            if Array::is_array(&ops) {
                for x in Array::from(&ops).iter() {
                    let r = if x.is_null() || x.is_undefined() {
                        JsValue::UNDEFINED
                    } else {
                        get(&x, "ridge")
                    };
                    if r != JsValue::TRUE {
                        rest.push(&x);
                    }
                }
            }
            if ground && jnum(&get(&nest, &i.to_string())) % 2.0 == 1.0 {
                rest.push(&obj(&[
                    ("kind", "pocket".into()),
                    ("toolId", self.o("e")),
                    ("depth", z.into()),
                    ("ridge", true.into()),
                ]));
                set(s, "ops", rest);
            } else if rest.length() > 0 {
                set(s, "ops", rest);
            } else {
                Reflect::delete_property(so, &"ops".into())?;
            }
        }
        let added = Array::new();
        if ground {
            let all = flat(&self.loops)?;
            let mg = jnum(&self.o("margin"));
            let fold = |k: &str, lo: bool| {
                all.iter().fold(if lo { f64::INFINITY } else { f64::NEG_INFINITY }, |a, q| {
                    if lo {
                        min(a, n(q, k))
                    } else {
                        max(a, n(q, k))
                    }
                })
            };
            let (x0, y0, x1, y1) = (fold("x", true) - mg, fold("y", true) - mg, fold("x", false) + mg, fold("y", false) + mg);
            let mm = jnum(&g.v("MM_TO_PIXEL"));
            let r = min(min(jnum(&self.o("radius")), (x1 - x0) / 2.0), (y1 - y0) / 2.0) * mm;
            let rect = g.c(
                "makeRectPoints",
                &[(x0 * mm).into(), (y0 * mm).into(), (x1 * mm).into(), (y1 * mm).into(), r.into()],
            )?;
            let bg = g.c("createPolyline", &[rect, true.into(), "pocket".into()])?;
            set(&bg, "millingDepth", z);
            set(&bg, "toolId", self.o("e"));
            added.push(&bg);
        }
        let state = g.v("state");
        set(&state, "shapes", added.concat(&pget(&state, "shapes")?.unchecked_ref::<Array>()));
        let ids: Array = added.iter().map(|s| get(&s, "id")).collect();
        let seen = js_sys::Set::new(&JsValue::UNDEFINED);
        for (s, _, _) in &self.items {
            let id = get(s, "id");
            if !seen.has(&id) {
                seen.add(&id);
                ids.push(&id);
            }
        }
        set(&state, "selectedShapeIds", ids);
        g.c("updateDimensionInputs", &[JsValue::NULL])?;
        g.c("checkpoint", &[])?;
        fcall(&self.redraw, &JsValue::NULL, &[], "redraw")?;
        log(&self.log, g.tw("deco.ridgeDone", &[("d", fixed(depth, 2)?)])?)?;
        self.d.close()
    }
}

async fn open_ridge(g: G, lg: JsValue, redraw: JsValue) -> R<()> {
    if !g.c("isMill", &[])?.is_truthy() {
        return log(&lg, g.t("deco.onlyMill")?);
    }
    let its: Vec<_> = selection(&g)?.into_iter().filter(|s| s.2.is_truthy()).collect();
    if its.is_empty() {
        return log(&lg, g.t("deco.needClosed")?);
    }
    let all = tools(&g)?;
    let vs: Vec<JsValue> = all
        .iter()
        .filter(|x| get(x, "type") == JsValue::from("vbit") && n(x, "angle") > 0.0)
        .cloned()
        .collect();
    let es: Vec<JsValue> = all
        .iter()
        .filter(|x| matches!(jstr(&get(x, "type")).as_str(), "endmill" | "bullnose"))
        .cloned()
        .collect();
    if vs.is_empty() || es.is_empty() {
        return log(&lg, g.t("deco.ridgeTools")?);
    }
    let loops: JsValue = its.iter().map(|s| s.1.clone()).collect::<Array>().into();
    let inr = pget(&ridge_now(&g, &loops, &vs[0], 8.into())?, "inr")?;
    let o = obj(&[
        ("v", pget(&vs[0], "id")?),
        ("e", pget(&es[0], "id")?),
        ("max", 8.into()),
        ("ground", true.into()),
        ("margin", 8.into()),
        ("radius", 5.into()),
    ]);
    let f = F(&g);
    let form = Array::new();
    for x in [
        f.hint("deco.ridgeHint")?,
        f.sel("rg-v", "deco.vbit", tool_opts(&vs))?,
        f.num0("rg-max", "deco.maxDepth")?,
        f.check0("rg-ground", "deco.ground")?,
        f.sel("rg-e", "deco.groundTool", tool_opts(&es))?,
        f.num("rg-margin", "deco.margin", "mm", "1", "")?,
        f.num("rg-radius", "deco.corner", "mm", "1", "")?,
    ] {
        form.push(&x);
    }
    let buttons = Array::of1(&f.btn("rg-ok", "btn-primary", g.t("deco.apply")?)?);
    let d = dialog(
        &g,
        "cnc_craft_ridge",
        "deco.ridge",
        "🏔",
        form,
        buttons,
        o,
        vec![
            ("rg-max", "max", 0.2, 60.0),
            ("rg-margin", "margin", 0.0, 200.0),
            ("rg-radius", "radius", 0.0, 100.0),
        ],
        vec![("rg-v", "v"), ("rg-e", "e")],
        vec![("rg-ground", "ground")],
    )
    .await?;
    let o = d.o.clone();
    if !vs.iter().any(|x| get(x, "id") == get(&o, "v")) {
        set(&o, "v", pget(&vs[0], "id")?);
    }
    if !es.iter().any(|x| get(x, "id") == get(&o, "e")) {
        set(&o, "e", pget(&es[0], "id")?);
    }
    let s = Rc::new_cyclic(|me: &Weak<Ridge>| Ridge {
        g: g.clone(),
        d: d.clone(),
        log: lg,
        redraw,
        items: its,
        loops,
        inr,
        me: me.clone(),
        draw_fn: RefCell::new(JsValue::UNDEFINED),
    });
    keep_state(&d, &s);
    {
        let w = s.me.clone();
        *s.draw_fn.borrow_mut() = js_fn0(move || {
            if let Some(s) = w.upgrade() {
                let _ = s.refresh();
            }
        });
        let w = s.me.clone();
        *d.changed.borrow_mut() = Some(Rc::new(move || {
            if let Some(s) = w.upgrade() {
                let _ = s.refresh();
            }
        }));
        let w = s.me.clone();
        d.on_click(
            "rg-ok",
            Rc::new(move || {
                if let Some(s) = w.upgrade() {
                    let _ = s.ok();
                }
            }),
        );
    }
    d.fill()?;
    s.refresh()
}

// =====================================================================
// PROFILLEISTE
// =====================================================================
struct Mould {
    g: G,
    d: Rc<Dlg>,
    log: JsValue,
    paths: JsValue,
    calc: RefCell<JsValue>,
    cuts: Cell<f64>,
    me: Weak<Mould>,
    draw_fn: RefCell<JsValue>,
}
fn tool_spec(x: &JsValue) -> JsValue {
    obj(&[
        ("type", get(x, "type")),
        ("diameter", get(x, "diameter")),
        ("angle", get(x, "angle")),
        ("tipDia", get(x, "tipDia")),
        ("cornerR", get(x, "cornerR")),
    ])
}
impl Mould {
    fn o(&self, k: &str) -> JsValue {
        get(&self.d.o, k)
    }
    fn tool(&self) -> R<JsValue> {
        self.g.c("getTool", &[self.o("tool")])
    }
    fn defaults(&self) -> R<()> {
        let g = &self.g;
        let x = self.tool()?;
        let sd = jnum(&g.c("stepDia", &[x.clone()])?);
        let ball = g.c("isBallTip", &[x.clone()])?.is_truthy();
        let o = &self.d.o;
        set(o, "over", fixn(sd * if ball { 0.1 } else { 0.3 }, 2)?);
        set(o, "rough", fixn(sd * 0.4, 2)?);
        let sz = get(&x, "stepZ");
        set(o, "down", fixn(if sz.is_truthy() { jnum(&sz) } else { 1.0 }, 2)?);
        Ok(())
    }
    /// `opts()` ohne die Fräserform (die nur das Fenster brauchte)
    fn plain(&self) -> R<JsValue> {
        let g = &self.g;
        let x = self.tool()?;
        let r = jnum(&g.c("cutDiameter", &[x.clone()])?) / 2.0;
        g.c("profile", &[x])?;
        Ok(obj(&[
            ("kind", self.o("kind")),
            ("width", self.o("width")),
            ("height", self.o("height")),
            ("R", r.into()),
            ("roughOver", self.o("rough")),
            ("finishOver", self.o("over")),
            ("stepDown", self.o("down")),
            ("allowance", self.o("allow")),
        ]))
    }
    fn mould_in(&self) -> R<JsValue> {
        let g = &self.g;
        let x = self.tool()?;
        let fr = get(&x, "feedrate");
        let feed: JsValue = if fr.is_truthy() { fr } else { 800.into() };
        let pl = get(&x, "plungeFeed");
        let plunge = if pl.is_null() || pl.is_undefined() { g.v("DEFAULT_PLUNGE") } else { pl };
        let side = if self.o("side") == JsValue::from("-1") { -1 } else { 1 };
        // für Rust: dieselbe Aufgabe ohne die Fräserform-Funktion, dafür der Fräser selbst
        let plain = self.plain()?;
        Ok(obj(&[
            ("toolId", pget(&x, "id")?),
            (
                "job",
                obj(&[
                    ("paths", self.paths.clone()),
                    ("side", side.into()),
                    ("opts", plain),
                    ("tool", tool_spec(&x)),
                    ("feed", feed),
                    ("plunge", plunge),
                    ("safeZ", SAFE_Z.into()),
                ]),
            ),
        ]))
    }
    /// G-Code-Text aus den Bahnen – der Rahmen um die Bahnen kommt aus Rust (gc_wrap)
    fn gcode_of(g: &G, r: &JsValue, m: &JsValue) -> R<JsValue> {
        let x = g.c("getTool", &[pget(m, "toolId")?])?;
        let j = pget(m, "job")?;
        let jo = pget(&j, "opts")?;
        let head = obj(&[
            ("key", "deco.gcMould".into()),
            (
                "vals",
                Array::of2(&Array::of2(&"w".into(), &pget(&jo, "width")?), &Array::of2(&"h".into(), &pget(&jo, "height")?)).into(),
            ),
        ]);
        let texts = Object::new();
        let mut keys = vec![JsValue::from("deco.gcMould")];
        keys.extend(items(&g.v("WRAP_TEXTS"))?.iter());
        for k in keys {
            let v = g.c("ascii", &[g.c("tMm", &[k.clone()])?])?;
            Reflect::set(&texts, &k, &v)?;
        }
        let rpm = get(&x, "rpm");
        let rpm = Math::round(if rpm.is_truthy() { jnum(&rpm) } else { 12000.0 });
        g.c(
            "wrapProgram",
            &[obj(&[
                ("texts", texts.into()),
                ("head", head),
                ("name", g.c("ascii", &[jstr(&pget(&x, "name")?).into()])?),
                ("d", pget(&x, "diameter")?),
                ("rpm", rpm.into()),
                ("spindle", g.c("spindleCode", &["M3".into()])?),
                ("lines", pget(r, "lines")?),
            ])],
        )
    }
    fn show_mould(&self, r: &JsValue, m: &JsValue) -> R<()> {
        if !self.d.alive()? {
            return Ok(());
        }
        let g = &self.g;
        let x = g.c("getTool", &[pget(m, "toolId")?])?;
        let job = pget(m, "job")?;
        let feed = n(&job, "feed");
        let mut warn: Vec<String> = vec![];
        let lines_n = len(&pget(r, "lines")?)?;
        self.cuts.set(lines_n);
        let fl = n(&x, "fluteLen");
        if fl > 0.0 && n(&pget(&job, "opts")?, "height") > fl {
            warn.push(jstr(&g.tw("deco.warnFlute", &[("l", get(&x, "fluteLen"))])?));
        }
        let lost = get(r, "lost");
        if lost.is_truthy() {
            warn.push(jstr(&g.tw("deco.warnLost", &[("n", lost)])?));
        }
        if lines_n > 500_000.0 {
            warn.push(jstr(&g.t("deco.tooMany")?));
        }
        let (cut, air) = (n(r, "cut"), n(r, "air"));
        let info = if cut > 0.0 {
            g.tw(
                "deco.mouldInfo",
                &[("l", fixed(cut / 1000.0, 1)?), ("m", max(1.0, Math::round(cut / feed + air / 3000.0)).into())],
            )?
        } else {
            g.t("deco.empty")?
        };
        self.d.text("deco-info", info)?;
        self.d
            .text("deco-warn", warn.iter().map(|w| format!("⚠ {w}")).collect::<Vec<_>>().join("\n").into())?;
        for id in ["md-load", "md-save"] {
            self.d.off(id, !(cut > 0.0) || lines_n > 500_000.0)?;
        }
        Ok(())
    }
    fn refresh(&self) -> R<()> {
        let g = &self.g;
        let plain = self.plain()?;
        let cv = self.d.canvas()?;
        let sm = g.c("smallStart", &[cv.clone(), 1.into(), self.draw_fn.borrow().clone()])?;
        let c = Ctx::new(pget(&sm, "ctx")?);
        let (cw, ch) = (n(&cv, "width"), n(&cv, "height"));
        c.c("clearRect", &[0.into(), 0.into(), cw.into(), ch.into()])?;
        let rr = n(&plain, "R");
        let height = jnum(&self.o("height"));
        let u0 = -rr - 4.0;
        let u1 = jnum(&self.o("width")) + rr + 6.0;
        let k = min((cw - 60.0) / (u1 - u0), (ch - 120.0) / (height + 6.0));
        let xf = |u: f64| 30.0 + (u - u0) * k;
        let zf = |z: f64| 60.0 - z * k;
        // die Kurven rechnet nur Rust (deco.rs, mould_preview: Oberfläche nach dem Schlichten und das Profil, soweit der Fräser hinkommt)
        let x = self.tool()?;
        let pv = g.c(
            "rustNow",
            &[
                "deco_preview".into(),
                obj(&[
                    ("kind", "mould".into()),
                    ("look", obj(&[("opts", plain.clone()), ("tool", tool_spec(&x))])),
                    ("u0", u0.into()),
                    ("u1", u1.into()),
                    ("n", 500.into()),
                ]),
            ],
        )?;
        let area = |zs: JsValue, color: &str| -> R<()> {
            if !zs.is_truthy() || jnum(&get(&zs, "length")) != 501.0 {
                return Ok(());
            }
            let zv = |i: u32| jnum(&get(&zs, &i.to_string()));
            c.c("beginPath", &[])?;
            c.c("moveTo", &[xf(u0).into(), zf(zv(0)).into()])?;
            for i in 0..=500u32 {
                c.c("lineTo", &[xf(u0 + (u1 - u0) * i as f64 / 500.0).into(), zf(zv(i)).into()])?;
            }
            c.c("lineTo", &[xf(u1).into(), zf(-height - 5.0).into()])?;
            c.c("lineTo", &[xf(u0).into(), zf(-height - 5.0).into()])?;
            c.c("closePath", &[])?;
            c.s("fillStyle", color);
            c.c("fill", &[])
        };
        let pvs = |k: &str| if pv.is_null() || pv.is_undefined() { JsValue::UNDEFINED } else { get(&pv, k) };
        area(pvs("left"), "#d0643c")?; // bleibt stehen (der Fräser kommt nicht hin)
        area(pvs("want"), "#c9a36a")?; // gewünschtes Profil
        c.c("setLineDash", &[Array::of2(&6.into(), &5.into()).into()])?;
        c.s("strokeStyle", "#ffd23c");
        c.c("beginPath", &[])?;
        c.c("moveTo", &[xf(0.0).into(), zf(3.0).into()])?;
        c.c("lineTo", &[xf(0.0).into(), zf(-height - 5.0).into()])?;
        c.c("stroke", &[])?;
        c.c("setLineDash", &[Array::new().into()])?;
        mc(&sm, "end", &[])?;
        let calc = self.calc.borrow().clone();
        mc(&calc, "request", &[self.mould_in()?]).map(|_| ())
    }
    /// die Bahnen zu den aktuellen Einstellungen (None: keine oder zu viele)
    async fn ready(&self) -> R<Option<JsValue>> {
        let calc = self.calc.borrow().clone();
        mc(&calc, "request", &[self.mould_in()?])?;
        let got = JsFuture::from(Promise::resolve(&mc(&calc, "settle", &[])?)).await?;
        if !self.d.alive()? || !got.is_truthy() {
            return Ok(None);
        }
        let r = pget(&got, "r")?;
        if !(n(&r, "cut") > 0.0) || len(&pget(&r, "lines")?)? > 500_000.0 {
            return Ok(None);
        }
        Ok(Some(got))
    }
    async fn load(self: Rc<Self>) -> R<()> {
        if self.cuts.get() == 0.0 || self.cuts.get().is_nan() {
            return Ok(());
        }
        let Some(got) = self.ready().await? else { return Ok(()) };
        let g = &self.g;
        let text = Self::gcode_of(g, &pget(&got, "r")?, &pget(&got, "o")?)?;
        if g.c("loadGcodeFromText", &[text, g.t("deco.moulding")?, self.log.clone()])?.is_truthy() {
            log(&self.log, g.t("deco.mouldLoaded")?)?;
            mc(&self.calc.borrow().clone(), "close", &[])?;
            self.d.close()?;
        }
        Ok(())
    }
    async fn save(self: Rc<Self>) -> R<()> {
        let Some(got) = self.ready().await? else { return Ok(()) };
        let g = self.g.clone();
        let (r, m) = (pget(&got, "r")?, pget(&got, "o")?);
        let g2 = g.clone();
        let make = Closure::<dyn Fn() -> Result<JsValue, JsValue>>::new(move || Self::gcode_of(&g2, &r, &m)).into_js_value();
        let posted = g.c("postedText", &[g.c("withPost", &[make])?, self.log.clone()])?;
        let text = JsFuture::from(Promise::resolve(&posted)).await?;
        if text.is_null() {
            return Ok(());
        }
        let res: R<()> = async {
            let filt = obj(&[("name", g.t("stream.dlgFilter")?), ("extensions", g.c("postExtensions", &[])?)]);
            let spec = obj(&[
                ("title", g.t("rp.saveGcode")?),
                ("defaultPath", g.c("postFileName", &["moulding.gcode".into()])?),
                ("filters", Array::of1(&filt).into()),
            ]);
            let p = JsFuture::from(Promise::resolve(&g.c("save", &[spec])?)).await?;
            if p.is_truthy() {
                JsFuture::from(Promise::resolve(&g.c("writeText", &[p.clone(), text])?)).await?;
                log(&self.log, g.tw("gcw.saved", &[("p", p)])?)?;
            }
            Ok(())
        }
        .await;
        if let Err(e) = res {
            log(&self.log, g.tw("gcw.saveError", &[("e", jstr(&e).into())])?)?;
        }
        Ok(())
    }
}

async fn open_moulding(g: G, lg: JsValue) -> R<()> {
    if !g.c("isMill", &[])?.is_truthy() {
        return log(&lg, g.t("deco.onlyMill")?);
    }
    let sel = selection(&g)?;
    let paths: Array = sel.iter().map(|s| obj(&[("pts", s.1.clone()), ("closed", s.2.clone())])).collect();
    if paths.length() == 0 {
        return log(&lg, g.t("deco.needLine")?);
    }
    let tl = of_types(&g, &["ball", "taper", "endmill", "bullnose"])?;
    if tl.is_empty() {
        return log(&lg, g.t("face.noTool")?);
    }
    let any_open = sel.iter().any(|s| !s.2.is_truthy());
    let first = tl.iter().find(|x| get(x, "type") == JsValue::from("ball")).unwrap_or(&tl[0]);
    let o = obj(&[
        ("kind", "ogee".into()),
        ("side", "1".into()),
        ("width", 15.into()),
        ("height", 8.into()),
        ("tool", pget(first, "id")?),
        ("over", 0.into()),
        ("rough", 0.into()),
        ("down", 0.into()),
        ("allow", 0.3.into()),
    ]);
    let f = F(&g);
    let kinds: Vec<JsValue> = items(&g.v("MOULD_KINDS"))?.iter().collect();
    let kind_opts: Vec<(JsValue, JsValue)> = kinds
        .iter()
        .map(|k| Ok((k.clone(), g.c("t", &[format!("deco.md.{}", jstr(k)).into()])?)))
        .collect::<R<_>>()?;
    let side_opts = if any_open {
        vec![("1".into(), g.t("deco.left")?), ("-1".into(), g.t("deco.right")?)]
    } else {
        vec![("1".into(), g.t("deco.outside")?), ("-1".into(), g.t("deco.inside")?)]
    };
    let form = Array::new();
    for x in [
        f.sel("md-kind", "deco.section", pairs(&kind_opts))?,
        f.sel("md-side", "deco.side", pairs(&side_opts))?,
        f.num0("md-width", "deco.width")?,
        f.num0("md-height", "deco.depth")?,
        f.sel("md-tool", "pcb.tool", tool_opts(&tl))?,
        f.num0("md-down", "c3d.stepDown")?,
        f.num("md-rough", "deco.roughOver", "mm", "0.1", "")?,
        f.num("md-over", "deco.finishOver", "mm", "0.05", "deco.finishOverTip")?,
        f.num("md-allow", "deco.allow", "mm", "0.1", "")?,
        f.hint("deco.mouldHint")?,
    ] {
        form.push(&x);
    }
    let buttons = Array::of2(
        &f.btn("md-load", "btn-primary", g.t("c3d.load")?)?,
        &f.btn("md-save", "btn-secondary", format!("💾 {}", jstr(&g.t("c3d.save")?)).into())?,
    );
    let d = dialog(
        &g,
        "cnc_craft_moulding",
        "deco.moulding",
        "〰",
        form,
        buttons,
        o,
        vec![
            ("md-width", "width", 0.5, 200.0),
            ("md-height", "height", 0.2, 100.0),
            ("md-over", "over", 0.02, 20.0),
            ("md-rough", "rough", 0.05, 50.0),
            ("md-down", "down", 0.05, 50.0),
            ("md-allow", "allow", 0.0, 5.0),
        ],
        vec![("md-kind", "kind"), ("md-side", "side"), ("md-tool", "tool")],
        vec![],
    )
    .await?;
    let o = d.o.clone();
    let kind = get(&o, "kind");
    if !kinds.iter().any(|k| crate::fixw::same_value_zero(k, &kind)) {
        set(&o, "kind", "ogee");
    }
    if get(&o, "side") != JsValue::from("-1") {
        set(&o, "side", "1");
    }
    if !tl.iter().any(|x| get(x, "id") == get(&o, "tool")) {
        set(&o, "tool", pget(&tl[0], "id")?);
    }
    let s = Rc::new_cyclic(|me: &Weak<Mould>| Mould {
        g: g.clone(),
        d: d.clone(),
        log: lg,
        paths: paths.into(),
        calc: RefCell::new(JsValue::NULL),
        cuts: Cell::new(0.0),
        me: me.clone(),
        draw_fn: RefCell::new(JsValue::UNDEFINED),
    });
    keep_state(&d, &s);
    let pos = |k: &str| jnum(&get(&o, k)) > 0.0;
    if !pos("over") || !pos("rough") || !pos("down") {
        s.defaults()?;
    }
    {
        let w = s.me.clone();
        d.on_change(
            "md-tool",
            Rc::new(move || {
                if let Some(s) = w.upgrade() {
                    if s.defaults().is_ok() {
                        let _ = s.d.fill();
                    }
                }
            }),
        );
        let w = s.me.clone();
        *s.draw_fn.borrow_mut() = js_fn0(move || {
            if let Some(s) = w.upgrade() {
                let _ = s.refresh();
            }
        });
        let w = s.me.clone();
        *d.changed.borrow_mut() = Some(Rc::new(move || {
            if let Some(s) = w.upgrade() {
                let _ = s.refresh();
            }
        }));
    }
    // die Bahnen rechnet nur Rust (deco.rs, mould_check – als WebAssembly, sonst in der App); gezeigt, geladen und gespeichert wird dieses Ergebnis
    let w = s.me.clone();
    let args = Closure::<dyn Fn(JsValue) -> Result<JsValue, JsValue>>::new(|m: JsValue| Ok(obj(&[("job", pget(&m, "job")?)]))).into_js_value();
    let show = Closure::<dyn Fn(JsValue, JsValue)>::new(move |r: JsValue, m: JsValue| {
        if let Some(s) = w.upgrade() {
            let _ = s.show_mould(&r, &m);
        }
    })
    .into_js_value();
    let usable = Closure::<dyn Fn(JsValue) -> bool>::new(|r: JsValue| {
        Array::is_array(&get(&r, "lines")) && ["cut", "air", "lost"].iter().all(|k| get(&r, k).as_f64().is_some_and(f64::is_finite))
    })
    .into_js_value();
    let ts = g.c("rustOnly", &["mould_check".into()])?;
    *s.calc.borrow_mut() = g.c("dialogCalc", &["mould_check".into(), args, ts, show, obj(&[("usable", usable)])])?;
    {
        let w = s.me.clone();
        d.on_click(
            "md-load",
            Rc::new(move || {
                if let Some(s) = w.upgrade() {
                    spawn_local(async move {
                        let _ = s.load().await;
                    });
                }
            }),
        );
        let w = s.me.clone();
        d.on_click(
            "md-save",
            Rc::new(move || {
                if let Some(s) = w.upgrade() {
                    spawn_local(async move {
                        let _ = s.save().await;
                    });
                }
            }),
        );
    }
    d.fill()?;
    s.refresh()
}

/// Flächenmuster. host: siehe src/ui/decoDialogs.ts
#[wasm_bindgen]
pub fn deco_texture(host: JsValue, log: JsValue, redraw: JsValue) -> Promise {
    future_to_promise(async move { open_texture(G(host), log, redraw).await.map(|_| JsValue::UNDEFINED) })
}
/// Erhabene Schrift mit Grat
#[wasm_bindgen]
pub fn deco_ridge(host: JsValue, log: JsValue, redraw: JsValue) -> Promise {
    future_to_promise(async move { open_ridge(G(host), log, redraw).await.map(|_| JsValue::UNDEFINED) })
}
/// Profilleiste
#[wasm_bindgen]
pub fn deco_moulding(host: JsValue, log: JsValue) -> Promise {
    future_to_promise(async move { open_moulding(G(host), log).await.map(|_| JsValue::UNDEFINED) })
}
