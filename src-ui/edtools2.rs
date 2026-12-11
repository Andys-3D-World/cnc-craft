//! WERKZEUG-FENSTER IN RUST, TEIL 2 – vorher src/editor/stencilTool.ts (Schablonen-Stege).
//! Gleiche Felder, gleiche Vorschau, gleiche Meldungen, gleiche gemerkte Werte. Gerechnet wird wie bisher in Rust
//! (stencil_check / stencil_islands über das Fenster); hier: wann gerechnet wird, die Vorschau und die Übernahme.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Object, Promise, Set, JSON};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

/// Feld des Werkzeug-Fensters (ToolPanel aus toolPanel.ts)
fn p_num(p: &JsValue, q: &str, fb: f64) -> R<f64> {
    Ok(jnum(&mc(p, "num", &[q.into(), fb.into()])?))
}
fn p_check(p: &JsValue, q: &str) -> R<bool> {
    Ok(mc(p, "check", &[q.into()])?.is_truthy())
}
fn p_el(p: &JsValue, q: &str) -> R<JsValue> {
    mc(p, "$", &[q.into()])
}
fn item(kv: &[(&str, JsValue)]) -> JsValue {
    obj(kv)
}
/// `String(Number(v) || fb)`
fn num_text(v: &JsValue, fb: f64) -> String {
    let n = jnum(v);
    let n = if n == 0.0 || n.is_nan() { fb } else { n };
    jstr(&n.into())
}
/// Einstellungen der Form, die die neuen Konturen behalten
const STB_KEEP: [&str; 6] = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source", "laserOverride"];
const STB_KEY: &str = "cnc_craft_stencil";

struct Stb {
    g: G,
    log: JsValue,
    redraw: JsValue,
    src: Vec<JsValue>,
    loops: JsValue,
    panel: RefCell<JsValue>,
    closed: Cell<bool>,
    applying: Cell<bool>,
}
impl Stb {
    fn px(&self, r: &JsValue) -> R<JsValue> {
        let k = self.g.mm();
        map_pts(r, |x, y| (x * k, y * k))
    }
    fn islands(&self, outer_is_part: &JsValue) -> R<JsValue> {
        let info = self.g.c("islandsInfo", &[self.loops.clone(), outer_is_part.clone()])?;
        Ok(if info.is_null() || info.is_undefined() { Array::new().into() } else { pget(&info, "islands")? })
    }
    fn read(&self, p: &JsValue) -> R<JsValue> {
        let width = Math::max(0.1, p_num(p, "#stb-width", 2.0)?);
        let count = Math::max(1.0, Math::min(4.0, Math::round(p_num(p, "#stb-count", 1.0)?)));
        let auto = p_check(p, "#stb-auto")?;
        let angle = p_num(p, "#stb-angle", 90.0)?;
        let outer = jstr(&pget(&p_el(p, "#stb-outer")?, "value")?) == "part";
        Ok(obj(&[("width", width.into()), ("count", count.into()), ("auto", auto.into()), ("angle", angle.into()), ("outerIsPart", outer.into())]))
    }
    fn bo_of(v: &JsValue) -> R<JsValue> {
        let angle = if pget(v, "auto")?.is_truthy() { JsValue::NULL } else { pget(v, "angle")? };
        Ok(obj(&[("width", pget(v, "width")?), ("count", pget(v, "count")?), ("angle", angle), ("outerIsPart", pget(v, "outerIsPart")?)]))
    }
    fn show(&self, res: &JsValue, bo: &JsValue) -> R<()> {
        let p = self.panel.borrow().clone();
        if !p.is_truthy() || self.closed.get() {
            return Ok(());
        }
        let islands = items(&self.islands(&pget(bo, "outerIsPart")?)?)?;
        let lp = self.g.v("livePreview");
        let paths = Array::new();
        for c in items(&pget(res, "cutouts")?)?.iter() {
            for r in items(&pget(&c, "rings")?)?.iter() {
                paths.push(&obj(&[("pts", self.px(&r)?), ("closed", true.into())]));
            }
        }
        set(&lp, "paths", paths);
        let ghost = Array::new();
        for b in items(&pget(res, "bridges")?)?.iter() {
            ghost.push(&obj(&[("pts", self.px(&b)?), ("closed", true.into())]));
        }
        set(&lp, "ghost", ghost);
        // Punkt auf jedem Mittelstück, das herausfallen würde
        let k = self.g.mm();
        let dots = Array::new();
        for i in islands.iter() {
            let l = js_sys::Reflect::get(&self.loops, &pget(&i, "loop")?)?;
            let pts = items(&l)?;
            let (mut sx, mut sy) = (0.0, 0.0);
            for q in pts.iter() {
                let (x, y) = pxy(&q)?;
                sx += x;
                sy += y;
            }
            let n = pts.length() as f64;
            dots.push(&pt(sx / n * k, sy / n * k));
        }
        set(&lp, "dots", dots);
        let n: JsValue = (islands.length() as f64).into();
        let loose = pget(res, "loose")?;
        if islands.length() == 0 {
            mc(&p, "info", &[self.g.t("stb.none")?])?;
        } else if loose.is_truthy() {
            mc(&p, "info", &[self.g.tw("stb.infoLoose", &[("n", n), ("loose", loose)])?, true.into()])?;
        } else {
            mc(&p, "info", &[self.g.tw("stb.info", &[("n", n), ("b", len(&pget(res, "bridges")?)?.into())])?])?;
        }
        fcall(&self.redraw, &JsValue::NULL, &[], "redraw")?;
        Ok(())
    }
    /// Übernehmen: Ausschnitt + Mittelstücke durch die neuen Konturen ersetzen
    fn apply(&self, v: &JsValue, res: &JsValue, commit: &JsValue) -> R<()> {
        let saved = obj(&[("width", pget(v, "width")?), ("count", pget(v, "count")?), ("auto", pget(v, "auto")?), ("angle", pget(v, "angle")?)]);
        let _ = local_set(STB_KEY, &stringify(&saved)?);
        let gone = Set::new(&JsValue::UNDEFINED);
        let made = Array::new();
        for c in items(&pget(res, "cutouts")?)?.iter() {
            let like = self.src.get(jnum(&pget(&c, "hole")?) as usize).cloned().unwrap_or(JsValue::UNDEFINED);
            let ex: JsValue = Object::new().into();
            for k in STB_KEEP {
                let x = pget(&like, k)?;
                if !x.is_undefined() {
                    set(&ex, k, x);
                }
            }
            let gid = pget(&like, "groupId")?;
            if gid.is_truthy() {
                set(&ex, "groupId", gid);
            }
            gone.add(&pget(&like, "id")?);
            for i in items(&pget(&c, "islands")?)?.iter() {
                let s = self.src.get(jnum(&i) as usize).cloned().unwrap_or(JsValue::UNDEFINED);
                gone.add(&pget(&s, "id")?);
            }
            // der Ausschnitt behält seine Schnittseite; war der Ausschnitt die äußerste Kontur ("outside" gezeichnet), bleibt auch das
            let mode = pget(&like, "millingMode")?;
            let mode = if mode.is_truthy() { jstr(&mode) } else { "inside".to_string() };
            for r in items(&pget(&c, "rings")?)?.iter() {
                made.push(&self.g.poly(self.px(&r)?, true.into(), &mode, &ex)?);
            }
        }
        let st = self.g.c("app", &[])?;
        let keep: Array = items(&pget(&st, "shapes")?)?.iter().filter(|s| !gone.has(&get(s, "id"))).collect();
        for s in made.iter() {
            keep.push(&s);
        }
        set(&st, "shapes", keep);
        set(&st, "selectedShapeIds", made.iter().map(|s| get(&s, "id")).collect::<Array>());
        log(&self.log, self.g.tw("stb.done", &[("n", pget(res, "bridged")?), ("b", len(&pget(res, "bridges")?)?.into())])?)?;
        fcall(commit, &JsValue::NULL, &[], "commit")?;
        Ok(())
    }
}

/// Schablonen-Stege: lose Mittelstücke (das Innere von O, A, B …) mit schmalen Stegen am Blech halten
#[wasm_bindgen]
pub fn stencil_open(host: JsValue, lg: JsValue, redraw: JsValue, commit: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let st = g.c("app", &[])?;
    let sel = items(&g.c("selectedShapes", &[])?)?;
    let from = if sel.length() > 0 { sel } else { items(&pget(&st, "shapes")?)? };
    // nur einfache geschlossene Konturen (eine Form = eine Kontur); Bilder und offene Linien bleiben, wie sie sind
    let mut src = vec![];
    for s in from.iter() {
        if get(&s, "type") == JsValue::from("image") || get(&s, "foldLine").is_truthy() {
            continue;
        }
        let p = items(&g.c("shapeToPaths", &[s.clone()])?)?;
        if p.length() == 1 && pget(&p.get(0), "closed")?.is_truthy() && len(&pget(&p.get(0), "pts")?)? >= 3.0 {
            src.push(s);
        }
    }
    if src.len() < 2 {
        return log(&lg, g.t("stb.needTwo")?);
    }
    let k = g.mm();
    let loops = Array::new();
    for s in &src {
        let p0 = at(&g.c("shapeToPaths", &[s.clone()])?, 0)?;
        let l = Array::new();
        for q in items(&pget(&p0, "pts")?)?.iter() {
            l.push(&Array::of2(&(jnum(&pget(&q, "x")?) / k).into(), &(jnum(&pget(&q, "y")?) / k).into()));
        }
        loops.push(&l);
    }
    let o = obj(&[("width", 2.into()), ("count", 1.into()), ("auto", true.into()), ("angle", 90.into())]);
    let o = (|| -> R<JsValue> {
        let raw = local_get(STB_KEY)?;
        let s = if raw.is_truthy() { jstr(&raw) } else { "{}".into() };
        let parsed = JSON::parse(&s)?;
        let out = spread_with(&o, &[]);
        Object::assign(out.unchecked_ref::<Object>(), parsed.unchecked_ref::<Object>());
        Ok(out)
    })()
    .unwrap_or(o);
    let loops: JsValue = loops.into();
    // ohne Antwort steht „äußerste Kontur = Teil“ vorgewählt
    let info = g.c("islandsInfo", &[loops.clone(), true.into()])?;
    let outer = if info.is_null() || info.is_undefined() { true } else {
        let v = pget(&info, "outerIsPart")?;
        if v.is_null() || v.is_undefined() { true } else { v.is_truthy() }
    };
    let me = Rc::new(Stb { g: g.clone(), log: lg, redraw: redraw.clone(), src, loops: loops.clone(), panel: RefCell::new(JsValue::NULL), closed: Cell::new(false), applying: Cell::new(false) });
    let m2 = me.clone();
    let show = Closure::<dyn Fn(JsValue, JsValue)>::new(move |res: JsValue, bo: JsValue| {
        let _ = m2.show(&res, &bo);
    })
    .into_js_value();
    let lp = loops.clone();
    let args = Closure::<dyn Fn(JsValue) -> JsValue>::new(move |bo: JsValue| obj(&[("job", obj(&[("loops", lp.clone()), ("o", bo)]))])).into_js_value();
    let ts = g.c("rustOnly", &["stencil_check".into()])?;
    let calc = g.c("dialogCalc", &["stencil_check".into(), args, ts, show])?;
    let opt = |v: &str, label: String, on: bool| -> JsValue { Array::of3(&v.into(), &label.into(), &on.into()).into() };
    let tx = |k: &str| -> R<JsValue> { g.t(k) };
    let items_list = Array::new();
    items_list.push(&item(&[("k", "hint".into()), ("text", tx("stb.hint")?)]));
    items_list.push(&item(&[
        ("k", "select".into()),
        ("label", tx("stb.outer")?),
        ("id", "stb-outer".into()),
        ("cls", "prop-input".into()),
        ("w", "150px".into()),
        ("opts", Array::of2(&opt("part", jstr(&tx("stb.outer.part")?), outer), &opt("cutout", jstr(&tx("stb.outer.cutout")?), !outer)).into()),
    ]));
    let num = |label: &str, id: &str, value: String, extra: &[(&str, &str)]| -> R<JsValue> {
        let it = item(&[("k", "num".into()), ("label", g.t(label)?), ("id", id.into()), ("value", value.into())]);
        for (k, v) in extra {
            set(&it, k, *v);
        }
        Ok(it)
    };
    items_list.push(&num("stb.width", "stb-width", num_text(&pget(&o, "width")?, 2.0), &[("min", "0.1"), ("step", "0.5")])?);
    items_list.push(&num("stb.count", "stb-count", num_text(&pget(&o, "count")?, 1.0), &[("min", "1"), ("max", "4"), ("step", "1")])?);
    items_list.push(&item(&[("k", "check".into()), ("label", tx("stb.auto")?), ("id", "stb-auto".into()), ("on", pget(&o, "auto")?.is_truthy().into())]));
    items_list.push(&num("stb.angle", "stb-angle", num_text(&pget(&o, "angle")?, 0.0), &[("step", "15")])?);
    let (m3, c3) = (me.clone(), calc.clone());
    let on_change = Closure::<dyn Fn(JsValue)>::new(move |p: JsValue| {
        *m3.panel.borrow_mut() = p.clone();
        let _ = (|| -> R<()> {
            set(&p_el(&p, "#stb-angle")?, "disabled", p_check(&p, "#stb-auto")?);
            mc(&c3, "request", &[Stb::bo_of(&m3.read(&p)?)?])?;
            Ok(())
        })();
    })
    .into_js_value();
    let (m4, c4) = (me.clone(), calc.clone());
    let on_close = Closure::<dyn Fn()>::new(move || {
        m4.closed.set(true);
        let _ = mc(&c4, "close", &[]);
    })
    .into_js_value();
    let (m5, c5) = (me.clone(), calc.clone());
    let on_ok = Closure::<dyn Fn(JsValue) -> Promise>::new(move |p: JsValue| {
        let (m, calc, commit) = (m5.clone(), c5.clone(), commit.clone());
        future_to_promise(async move {
            if m.applying.get() {
                return Ok(false.into());
            }
            let v = m.read(&p)?;
            mc(&calc, "request", &[Stb::bo_of(&v)?])?;
            m.applying.set(true);
            let got = JsFuture::from(Promise::resolve(&mc(&calc, "settle", &[])?)).await;
            m.applying.set(false);
            let got = got?;
            // inzwischen abgebrochen: nichts ändern
            if m.closed.get() {
                return Ok(JsValue::UNDEFINED);
            }
            if !got.is_truthy() {
                return Ok(false.into());
            }
            let res = pget(&got, "r")?;
            if len(&pget(&res, "cutouts")?)? == 0.0 {
                return Ok(false.into());
            }
            m.apply(&v, &res, &commit)?;
            Ok(JsValue::UNDEFINED)
        })
    })
    .into_js_value();
    let opts = obj(&[
        ("id", "stencil-panel".into()),
        ("ico", "stencilBridge".into()),
        ("title", g.t("stb.title")?),
        ("ok", format!("✔ {}", jstr(&g.t("stb.run")?)).into()),
        ("redraw", redraw),
        ("items", items_list.into()),
        ("onChange", on_change),
        ("onClose", on_close),
        ("onOk", on_ok),
    ]);
    g.c("openToolPanel", &[opts])?;
    Ok(())
}

// ===================================================================== Text auf Pfad (vorher textOnPathTool.ts)

/// Was am ersten Teil des Textes bleibt, wenn er zu einem Text auf Pfad wird
const TP_KEEP: [&str; 5] = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source"];

struct Tp {
    g: G,
    log: JsValue,
    redraw: JsValue,
    initial: JsValue,
    pts: JsValue,
    closed_path: JsValue,
    old: Array,
    curve: JsValue,
    traced: RefCell<JsValue>,
    traced_key: RefCell<String>,
    run: Cell<u32>,
    timer: Cell<i32>,
    picker: RefCell<JsValue>,
    tp: RefCell<JsValue>,
    closed: Cell<bool>,
    calc: RefCell<JsValue>,
}
fn win() -> web_sys::Window {
    web_sys::window().expect("window")
}
impl Tp {
    fn k(&self) -> f64 {
        self.g.mm()
    }
    fn fallback_font(&self) -> JsValue {
        self.g.v("FALLBACK_FONT")
    }
    /// `{...initial, text, font, heightMm, bold, italic, letterSpacing: 0}`
    fn read(&self, p: &JsValue) -> R<JsValue> {
        let text = pget(&p_el(p, "#tp-text")?, "value")?;
        let pk = self.picker.borrow().clone();
        let from_picker = if pk.is_truthy() { mc(&pk, "get", &[])? } else { JsValue::UNDEFINED };
        let init_font = pget(&self.initial, "font")?;
        let font = if from_picker.is_truthy() { from_picker } else if init_font.is_truthy() { init_font } else { self.fallback_font() };
        let h = Math::max(0.5, jnum(&mc(p, "num", &["#tp-height".into(), pget(&self.initial, "heightMm")?])?));
        Ok(spread_with(
            &self.initial,
            &[
                ("text", text),
                ("font", font),
                ("heightMm", h.into()),
                ("bold", p_check(p, "#tp-bold")?.into()),
                ("italic", p_check(p, "#tp-italic")?.into()),
                ("letterSpacing", 0.into()),
            ],
        ))
    }
    fn read_data(&self, p: &JsValue) -> R<JsValue> {
        let n = |q: &str| -> R<JsValue> { mc(p, "num", &[q.into()]) };
        Ok(obj(&[
            ("pts", self.pts.clone()),
            ("closed", self.closed_path.clone()),
            ("offsetMm", n("#tp-offset")?),
            ("spacingMm", n("#tp-spacing")?),
            ("distanceMm", n("#tp-distance")?),
            ("side", pget(&p_el(p, "#tp-side")?, "value")?),
            ("anchor", pget(&p_el(p, "#tp-anchor")?, "value")?),
            ("flip", p_check(p, "#tp-flip")?.into()),
        ]))
    }
    fn options_of(&self, p: &JsValue, tr: &JsValue) -> R<JsValue> {
        let (d, text, k) = (self.read_data(p)?, self.read(p)?, self.k());
        let m = |key: &str| -> R<JsValue> { Ok((jnum(&pget(&d, key)?) * k).into()) };
        Ok(obj(&[
            ("offset", m("offsetMm")?),
            ("spacing", m("spacingMm")?),
            ("distance", m("distanceMm")?),
            ("side", pget(&d, "side")?),
            ("anchor", pget(&d, "anchor")?),
            ("capHeight", (jnum(&pget(&text, "heightMm")?) * k).into()),
            ("baseline", pget(tr, "baseline")?),
        ]))
    }
    fn lay_in(&self, p: &JsValue, tr: &JsValue) -> R<JsValue> {
        Ok(obj(&[("key", self.traced_key.borrow().as_str().into()), ("d", self.read_data(p)?), ("o", self.options_of(p, tr)?)]))
    }
    fn show(&self, p: &JsValue) -> R<()> {
        *self.tp.borrow_mut() = p.clone();
        let tr = self.traced.borrow().clone();
        if !tr.is_truthy() {
            return Ok(());
        }
        let calc = self.calc.borrow().clone();
        mc(&calc, "request", &[self.lay_in(p, &tr)?])?;
        Ok(())
    }
    fn show_laid(&self, r: &JsValue) -> R<()> {
        let p = self.tp.borrow().clone();
        let tr = self.traced.borrow().clone();
        if !p.is_truthy() || self.closed.get() || !tr.is_truthy() {
            return Ok(());
        }
        set(&self.g.v("livePreview"), "paths", pget(r, "loops")?);
        let k = self.k();
        let mm = |key: &str| -> R<JsValue> { mc(&(jnum(&pget(r, key)?) / k).into(), "toFixed", &[1.into()]) };
        if pget(&tr, "missing")?.is_truthy() {
            let f = pget(&self.read(&p)?, "font")?;
            mc(&p, "info", &[self.g.tw("text.fontMissing", &[("font", f), ("fallback", self.fallback_font())])?, true.into()])?;
        } else if pget(r, "overflow")?.is_truthy() {
            mc(&p, "info", &[self.g.tw("topath.overflow", &[("text", mm("textLength")?), ("path", mm("pathLength")?)])?, true.into()])?;
        } else {
            mc(&p, "info", &[self.g.tw("topath.info", &[("text", mm("textLength")?), ("path", mm("pathLength")?)])?])?;
        }
        fcall(&self.redraw, &JsValue::NULL, &[], "redraw")?;
        Ok(())
    }
}
/// Text → Buchstaben in Welt-Pixeln, einzeln, mit ihrem Abstand wie im geraden Schriftzug: `{glyphs, baseline, missing}`
async fn trace_for_path(g: &G, p: &JsValue) -> R<JsValue> {
    let rf = JsFuture::from(Promise::resolve(&g.c("resolveFont", &[pget(p, "font")?, pget(p, "bold")?, pget(p, "italic")?])?)).await?;
    let re = js_sys::RegExp::new("\\s*\\n\\s*", "g");
    let flat = spread_with(p, &[("text", mc(&pget(p, "text")?, "replace", &[re.into(), " ".into()])?), ("letterSpacing", 0.into()), ("widthMm", 0.into())]); // auf dem Pfad ist es immer eine Zeile
    let k = g.mm();
    let scale = |l: &JsValue| -> R<JsValue> {
        let out = Array::new();
        for q in items(l)?.iter() {
            out.push(&pt(jnum(&pget(&q, "x")?) * k, jnum(&pget(&q, "y")?) * k));
        }
        Ok(out.into())
    };
    if pget(&rf, "singleLine")?.is_truthy() {
        let tr = JsFuture::from(Promise::resolve(&g.c("traceSingleLine", &[flat])?)).await?;
        let by = js_sys::Map::new();
        let (glyph_of, closed) = (pget(&tr, "glyphOf")?, pget(&tr, "closed")?);
        for (i, l) in items(&pget(&tr, "loops")?)?.iter().enumerate() {
            let gk = if glyph_of.is_null() || glyph_of.is_undefined() { JsValue::UNDEFINED } else { at(&glyph_of, i as u32)? };
            let gk = if gk.is_null() || gk.is_undefined() { (i as f64).into() } else { gk };
            if !by.has(&gk) {
                by.set(&gk, &obj(&[("loops", Array::new().into()), ("closed", Array::new().into())]));
            }
            let gl = by.get(&gk);
            mc(&get(&gl, "loops"), "push", &[scale(&l)?])?;
            let c = if closed.is_null() || closed.is_undefined() { JsValue::UNDEFINED } else { at(&closed, i as u32)? };
            mc(&get(&gl, "closed"), "push", &[if c.is_null() || c.is_undefined() { false.into() } else { c }])?;
        }
        let bl = pget(&tr, "baseline")?;
        let bl = if bl.is_null() || bl.is_undefined() { 0.0 } else { jnum(&bl) };
        let glyphs: Array = by.values().into_iter().map(|v| v.unwrap_or(JsValue::UNDEFINED)).collect();
        return Ok(obj(&[("glyphs", glyphs.into()), ("baseline", (bl * k).into()), ("missing", false.into())]));
    }
    let list = JsFuture::from(Promise::resolve(&g.c("traceGlyphsWithFont", &[flat])?)).await?;
    let list = if list.is_null() || list.is_undefined() { Array::new() } else { items(&list)? };
    let glyphs = Array::new();
    let mut base = JsValue::UNDEFINED;
    for gl in list.iter() {
        let loops = Array::new();
        for l in items(&pget(&gl, "loops")?)?.iter() {
            loops.push(&scale(&l)?);
        }
        glyphs.push(&obj(&[("loops", loops.into())]));
    }
    if let Some(gl) = list.iter().find(|gl| !get(gl, "baseline").is_undefined()) {
        base = get(&gl, "baseline");
    }
    let bl = if base.is_null() || base.is_undefined() { 0.0 } else { jnum(&base) };
    Ok(obj(&[("glyphs", glyphs.into()), ("baseline", (bl * k).into()), ("missing", pget(&rf, "missing")?)]))
}
/// Nachzeichnen kostet Zeit und ist nur bei geänderter Schrift oder Text nötig; alles andere rechnet sofort
async fn tp_ensure(me: Rc<Tp>, p: JsValue) -> R<()> {
    let text = me.read(&p)?;
    let key = stringify(&Array::of5(&pget(&text, "text")?, &pget(&text, "font")?, &pget(&text, "heightMm")?, &pget(&text, "bold")?, &pget(&text, "italic")?).into())?;
    if me.traced.borrow().is_truthy() && key == *me.traced_key.borrow() {
        return Ok(());
    }
    let my = me.run.get() + 1;
    me.run.set(my);
    let res = match trace_for_path(&me.g, &text).await {
        Ok(r) => r,
        Err(_) => obj(&[("glyphs", Array::new().into()), ("baseline", 0.into()), ("missing", false.into())]), // Schrift nicht lesbar -> leere Vorschau
    };
    if my != me.run.get() {
        return Ok(());
    }
    *me.traced.borrow_mut() = res.clone();
    *me.traced_key.borrow_mut() = key;
    let pk = me.picker.borrow().clone();
    if pk.is_truthy() {
        mc(&pk, "setMissing", &[pget(&res, "missing")?])?;
    }
    me.show(&p)
}
async fn tp_ok(me: Rc<Tp>, p: JsValue) -> R<JsValue> {
    win().clear_timeout_with_handle(me.timer.get());
    tp_ensure(me.clone(), p.clone()).await?;
    let tr = me.traced.borrow().clone();
    if !tr.is_truthy() {
        return Ok(false.into());
    }
    let calc = me.calc.borrow().clone();
    mc(&calc, "request", &[me.lay_in(&p, &tr)?])?;
    let got = JsFuture::from(Promise::resolve(&mc(&calc, "settle", &[])?)).await?;
    if me.closed.get() {
        return Ok(JsValue::UNDEFINED);
    }
    if !got.is_truthy() {
        return Ok(false.into());
    }
    let r = pget(&got, "r")?;
    let loops = items(&pget(&r, "loops")?)?;
    let g = &me.g;
    if loops.length() == 0 {
        mc(&p, "info", &[g.t("topath.empty")?, true.into()])?;
        return Ok(false.into());
    }
    let (text, d) = (me.read(&p)?, me.read_data(&p)?);
    let first = me.old.get(0);
    let like = if first.is_null() || first.is_undefined() { me.curve.clone() } else { first.clone() };
    let ex: JsValue = Object::new().into();
    for k in TP_KEEP {
        let v = if like.is_null() || like.is_undefined() { JsValue::UNDEFINED } else { get(&like, k) };
        if !v.is_undefined() {
            set(&ex, k, v);
        }
    }
    let gid: JsValue = format!("text-{}", g.new_id()?).into();
    let mode = if first.is_null() || first.is_undefined() { JsValue::UNDEFINED } else { get(&first, "millingMode") };
    let mode = if mode.is_truthy() { jstr(&mode) } else { "on-line".to_string() };
    let shapes = Array::new();
    for l in loops.iter() {
        let e = spread_with(&ex, &[("groupId", gid.clone()), ("textData", spread_with(&text, &[]))]);
        shapes.push(&g.poly(pget(&l, "pts")?, pget(&l, "closed")?, &mode, &e)?);
    }
    set(&shapes.get(0), "textPath", d);
    let gone = Set::new(&JsValue::UNDEFINED);
    for m in me.old.iter() {
        gone.add(&m);
    }
    if me.curve.is_truthy() && p_check(&p, "#tp-del")? {
        gone.add(&me.curve);
    }
    let st = g.c("app", &[])?;
    let keep: Array = items(&pget(&st, "shapes")?)?.iter().filter(|s| !gone.has(s)).collect();
    for s in shapes.iter() {
        keep.push(&s);
    }
    set(&st, "shapes", keep);
    set(&st, "selectedShapeIds", shapes.iter().map(|s| get(&s, "id")).collect::<Array>());
    log(&me.log, g.t("topath.done")?)?;
    g.c("updateDimensionInputs", &[JsValue::NULL])?;
    fcall(&me.redraw, &JsValue::NULL, &[], "redraw")?;
    g.c("checkpoint", &[])?;
    Ok(JsValue::UNDEFINED)
}
fn tp_panel(g: G, lg: JsValue, redraw: JsValue, initial: JsValue, data: JsValue, old: Array, curve: JsValue) -> R<()> {
    let anchor = pget(&data, "anchor")?;
    let anchor = if anchor.is_null() || anchor.is_undefined() {
        JsValue::from(if pget(&data, "closed")?.is_truthy() { "center" } else { "start" })
    } else {
        anchor
    };
    let tx = |k: &str| -> R<JsValue> { g.t(k) };
    let num_row = |label: &str, id: &str, val: &JsValue, step: &str| -> R<JsValue> {
        Ok(item(&[("k", "num".into()), ("label", g.t(label)?), ("id", id.into()), ("value", jstr(val).into()), ("step", step.into())]))
    };
    let opt2 = |a: &str, b: JsValue| -> JsValue { Array::of2(&a.into(), &b).into() };
    let list = Array::new();
    list.push(&item(&[
        ("k", "textarea".into()),
        ("id", "tp-text".into()),
        ("rows", "2".into()),
        ("style", "width:100%;box-sizing:border-box;background:var(--bg-input);color:var(--text-main);border:1px solid var(--border-color);border-radius:6px;padding:6px;".into()),
        ("ph", tx("text.placeholder")?),
        ("value", pget(&initial, "text")?),
    ]));
    list.push(&item(&[("k", "font".into()), ("label", tx("text.font")?), ("id", "tp-font".into())]));
    list.push(&num_row("text.height", "tp-height", &pget(&initial, "heightMm")?, "0.5")?);
    list.push(&item(&[
        ("k", "group".into()),
        ("style", "display:flex;gap:14px;".into()),
        (
            "items",
            Array::of2(
                &item(&[("k", "check".into()), ("label", tx("text.bold")?), ("id", "tp-bold".into()), ("on", pget(&initial, "bold")?.is_truthy().into()), ("wrap", "b".into())]),
                &item(&[("k", "check".into()), ("label", tx("text.italic")?), ("id", "tp-italic".into()), ("on", pget(&initial, "italic")?.is_truthy().into()), ("wrap", "i".into())]),
            )
            .into(),
        ),
    ]));
    list.push(&num_row("topath.offset", "tp-offset", &pget(&data, "offsetMm")?, "1")?);
    list.push(&num_row("topath.spacing", "tp-spacing", &pget(&data, "spacingMm")?, "0.1")?);
    list.push(&num_row("topath.distance", "tp-distance", &pget(&data, "distanceMm")?, "0.5")?);
    list.push(&item(&[
        ("k", "select".into()),
        ("label", tx("topath.anchor")?),
        ("id", "tp-anchor".into()),
        ("w", "150px".into()),
        ("opts", Array::of3(&opt2("start", tx("topath.anchor.start")?), &opt2("center", tx("topath.anchor.center")?), &opt2("end", tx("topath.anchor.end")?)).into()),
    ]));
    list.push(&item(&[
        ("k", "select".into()),
        ("label", tx("topath.side")?),
        ("id", "tp-side".into()),
        ("w", "150px".into()),
        ("opts", Array::of2(&opt2("above", tx("topath.side.above")?), &opt2("below", tx("topath.side.below")?)).into()),
    ]));
    list.push(&item(&[("k", "check".into()), ("label", tx("topath.flip")?), ("id", "tp-flip".into()), ("on", pget(&data, "flip")?.is_truthy().into())]));
    list.push(&if curve.is_truthy() {
        item(&[("k", "check".into()), ("label", tx("topath.deleteCurve")?), ("id", "tp-del".into()), ("on", false.into())])
    } else {
        item(&[("k", "hint".into()), ("text", tx("topath.editHint")?), ("size", "0.78rem".into())])
    });
    let me = Rc::new(Tp {
        g: g.clone(),
        log: lg,
        redraw: redraw.clone(),
        initial: initial.clone(),
        pts: pget(&data, "pts")?,
        closed_path: pget(&data, "closed")?,
        old,
        curve,
        traced: RefCell::new(JsValue::NULL),
        traced_key: RefCell::new(String::new()),
        run: Cell::new(0),
        timer: Cell::new(0),
        picker: RefCell::new(JsValue::NULL),
        tp: RefCell::new(JsValue::NULL),
        closed: Cell::new(false),
        calc: RefCell::new(JsValue::NULL),
    });
    // in der App setzt Rust die Buchstaben auf den Pfad (layoutops.rs, op "textOnPath"), sonst textOnPath.ts
    let (ma, mt, ms) = (me.clone(), me.clone(), me.clone());
    let args = Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |x: JsValue| {
        let tr = ma.traced.borrow().clone();
        let d = pget(&x, "d")?;
        let path = map_xy(&pget(&d, "pts")?)?;
        let job = obj(&[
            ("op", "textOnPath".into()),
            ("glyphs", ma.g.c("glyphsForRust", &[pget(&tr, "glyphs")?])?),
            ("path", path),
            ("closed", pget(&d, "closed")?),
            ("flip", pget(&d, "flip")?),
            ("o", pget(&x, "o")?),
        ]);
        Ok(obj(&[("job", job)]))
    })
    .into_js_value();
    let ts = Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |x: JsValue| {
        let tr = mt.traced.borrow().clone();
        let d = pget(&x, "d")?;
        let path = mt.g.c("orientPath", &[pget(&d, "pts")?, pget(&d, "closed")?, pget(&d, "flip")?])?;
        let laid = mt.g.c("layoutOnPath", &[pget(&tr, "glyphs")?, path, pget(&d, "closed")?, pget(&x, "o")?])?;
        mt.g.c("onPathSummary", &[laid])
    })
    .into_js_value();
    let show = Closure::<dyn Fn(JsValue)>::new(move |r: JsValue| {
        let _ = ms.show_laid(&r);
    })
    .into_js_value();
    *me.calc.borrow_mut() = g.c("dialogCalc", &["layout_check".into(), args, ts, show])?;
    let mc_ = me.clone();
    let on_change = Closure::<dyn Fn(JsValue)>::new(move |p: JsValue| {
        let _ = mc_.show(&p);
        win().clear_timeout_with_handle(mc_.timer.get());
        let (m, p2) = (mc_.clone(), p.clone());
        let cb = Closure::once_into_js(move || {
            wasm_bindgen_futures::spawn_local(async move {
                let _ = tp_ensure(m, p2).await;
            });
        });
        let id = win().set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 120).unwrap_or(0);
        mc_.timer.set(id);
    })
    .into_js_value();
    let mo = me.clone();
    let on_ok = Closure::<dyn Fn(JsValue) -> Promise>::new(move |p: JsValue| {
        let m = mo.clone();
        future_to_promise(async move { tp_ok(m, p).await })
    })
    .into_js_value();
    let mcl = me.clone();
    let on_close = Closure::<dyn Fn()>::new(move || {
        win().clear_timeout_with_handle(mcl.timer.get());
        mcl.run.set(mcl.run.get() + 1);
        mcl.closed.set(true);
        let _ = mc(&mcl.calc.borrow(), "close", &[]);
    })
    .into_js_value();
    let opts = obj(&[
        ("id", "text-on-path-panel".into()),
        ("ico", "textOnPath".into()),
        ("title", tx("topath.title")?),
        ("items", list.into()),
        ("ok", format!("✔ {}", jstr(&tx("topath.run")?)).into()),
        ("redraw", redraw),
        ("onChange", on_change),
        ("onOk", on_ok),
        ("onClose", on_close),
    ]);
    let panel = g.c("openToolPanel", &[opts])?;
    set(&mc(&panel, "$", &["#tp-anchor".into()])?, "value", anchor);
    set(&mc(&panel, "$", &["#tp-side".into()])?, "value", pget(&data, "side")?);
    let el = pget(&panel, "el")?;
    let el2 = el.clone();
    let on_font = Closure::<dyn Fn(JsValue)>::new(move |_f: JsValue| {
        if let Ok(ev) = web_sys::Event::new("change") {
            let _ = mc(&el2, "dispatchEvent", &[ev.into()]);
        }
    })
    .into_js_value();
    let picker = g.c("createFontPicker", &[mc(&panel, "$", &["#tp-font".into()])?, pget(&initial, "font")?, on_font])?;
    *me.picker.borrow_mut() = picker;
    mc(&el, "dispatchEvent", &[web_sys::Event::new("change")?.into()])?;
    let p3 = panel.clone();
    let focus = Closure::once_into_js(move || {
        if let Ok(a) = mc(&p3, "$", &["#tp-text".into()]) {
            let _ = mc(&a, "focus", &[]);
            let _ = mc(&a, "select", &[]);
        }
    });
    let _ = win().set_timeout_with_callback_and_timeout_and_arguments_0(focus.unchecked_ref(), 0);
    Ok(())
}
/// Punkte nur mit x, y
fn map_xy(pts: &JsValue) -> R<JsValue> {
    let out = Array::new();
    for q in items(pts)?.iter() {
        out.push(&obj(&[("x", pget(&q, "x")?), ("y", pget(&q, "y")?)]));
    }
    Ok(out.into())
}
/// gemerkte Einstellungen (oder die Vorgaben) eines Textes auf Pfad
fn tp_settings(d: &JsValue) -> R<Vec<(&'static str, JsValue)>> {
    let has = !(d.is_null() || d.is_undefined());
    let f = |k: &str, def: JsValue| -> R<JsValue> {
        let v = if has { pget(d, k)? } else { JsValue::UNDEFINED };
        Ok(if v.is_null() || v.is_undefined() { def } else { v })
    };
    Ok(vec![
        ("offsetMm", f("offsetMm", 0.into())?),
        ("side", f("side", "above".into())?),
        ("flip", f("flip", false.into())?),
        ("anchor", if has { pget(d, "anchor")? } else { JsValue::UNDEFINED }),
        ("spacingMm", f("spacingMm", 0.into())?),
        ("distanceMm", f("distanceMm", 0.into())?),
    ])
}
/// Text auf Pfad: `members` = null → aus der Auswahl (ein Text und eine Kurve), sonst diesen Text auf Pfad wieder bearbeiten
#[wasm_bindgen]
pub fn text_on_path_open(host: JsValue, lg: JsValue, redraw: JsValue, members: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let defaults = g.v("TEXT_DEFAULTS");
    if !(members.is_null() || members.is_undefined()) {
        let list = items(&members)?;
        let carrier = list.iter().find(|m| get(m, "textPath").is_truthy()).unwrap_or(JsValue::UNDEFINED);
        let initial = spread_with(&defaults, &[]);
        Object::assign(initial.unchecked_ref::<Object>(), pget(&carrier, "textData")?.unchecked_ref::<Object>());
        let data = spread_with(&pget(&carrier, "textPath")?, &[]);
        return tp_panel(g, lg, redraw, initial, data, list, JsValue::NULL);
    }
    let sel = items(&g.c("selectedShapes", &[])?)?;
    let texts: Array = sel.iter().filter(|s| get(s, "textData").is_truthy()).collect();
    let others: Array = sel.iter().filter(|s| !get(s, "textData").is_truthy()).collect();
    let mut curves = vec![];
    for s in others.iter() {
        if items(&g.c("shapeToPaths", &[s.clone()])?)?.iter().any(|q| len(&get(&q, "pts")).unwrap_or(0.0) >= 2.0) {
            curves.push(s);
        }
    }
    if curves.len() != 1 || others.length() != 1 {
        return log(&lg, g.t("topath.select")?);
    }
    let path = at(&g.c("shapeToPaths", &[curves[0].clone()])?, 0)?;
    let carrier = texts.iter().find(|s| get(s, "textPath").is_truthy()).unwrap_or(JsValue::UNDEFINED);
    let initial = spread_with(&defaults, &[]);
    let t0 = texts.get(0);
    let td = if t0.is_null() || t0.is_undefined() { JsValue::UNDEFINED } else { get(&t0, "textData") };
    if !(td.is_null() || td.is_undefined()) {
        Object::assign(initial.unchecked_ref::<Object>(), td.unchecked_ref::<Object>());
    }
    let cp = if carrier.is_undefined() { JsValue::UNDEFINED } else { get(&carrier, "textPath") };
    let mut kv: Vec<(&str, JsValue)> = vec![("pts", map_xy(&pget(&path, "pts")?)?), ("closed", pget(&path, "closed")?)];
    kv.extend(tp_settings(&cp)?);
    tp_panel(g, lg, redraw, initial, obj(&kv), texts, curves[0].clone())
}
