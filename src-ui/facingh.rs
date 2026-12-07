//! ASSISTENT „ROHTEIL BEIDSEITIG PLANEN“ / „OPFERPLATTE PLANEN“: ABLAUF IN RUST – vorher src/ui/facingDialog.ts.
//!
//! Fläche, Tiefe je Seite und Werkzeug wählen, „Als Auftrag laden“ – dann Seite 1 fräsen, Platte wenden, Z neu nullen,
//! denselben Auftrag noch einmal fräsen. Bahn und G-Code rechnet src-wasm/facing.rs (facing_path / facing_gcode), das
//! Fenster ist facew.rs. Geladen wird nur – gestartet wird an der Maschine wie jeder Auftrag mit eigenem Klick.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Function, Math, Object, Reflect, JSON};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const KEY: &str = "cnc_craft_facing";
/// wie cam.ts
const SAFE_Z: f64 = 5.0;
const FACE_TEXTS: [&str; 10] =
    ["face.gcHead", "gc.tool", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.spindleOn", "gc.spinUp", "gc.spindleOff", "gc.park", "gc.end"];
/// Feld im Fenster → Wert in o
const FIELDS: [(&str, &str); 7] =
    [("face-x0", "x0"), ("face-y0", "y0"), ("face-w", "w"), ("face-h", "h"), ("face-depth", "depth"), ("face-stepz", "stepZ"), ("face-over", "over")];

fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}

/// `a.filter(f).sort((a, b) => b.diameter - a.diameter)[0]` (Sortieren wie in JS)
fn biggest(list: &Array, f: impl Fn(&JsValue) -> bool) -> R<JsValue> {
    let l: Array = list.iter().filter(|x| f(x)).collect();
    let cmp = Closure::<dyn FnMut(JsValue, JsValue) -> f64>::new(|a: JsValue, b: JsValue| jnum(&get(&b, "diameter")) - jnum(&get(&a, "diameter")));
    mc(&l, "sort", &[cmp.as_ref().clone()])?;
    Ok(l.get(0))
}

/// Werkzeug-Vorschlag: Planfräser, sonst der größte Schaft-/Torusfräser
fn pick_tool(tools: &Array) -> R<JsValue> {
    let is = |x: &JsValue, t: &str| get(x, "type") == JsValue::from(t);
    let face = biggest(tools, |x| is(x, "facemill"))?;
    if face.is_truthy() {
        return Ok(face);
    }
    let e = biggest(tools, |x| is(x, "endmill") || is(x, "bullnose"))?;
    if e.is_truthy() {
        return Ok(e);
    }
    let t0 = tools.get(0);
    Ok(if t0.is_truthy() { t0 } else { JsValue::NULL })
}

/// `+(v).toFixed(n)`
fn fixed_num(v: &JsValue, n: u32) -> R<f64> {
    Ok(jnum(&mc(v, "toFixed", &[n.into()])?))
}

/// G-Code für eine Seite (für beide Seiten derselbe) – aus Rust (src-wasm/facing.rs); null = keine Bahn oder keine Antwort
fn facing_gcode(g: &G, p: &JsValue, tool: &JsValue, rpm: &JsValue) -> R<JsValue> {
    let fin = |v: &JsValue| v.as_f64().is_some_and(f64::is_finite);
    let ok = g.c("facingJsonOk", &[p.clone()])?.is_truthy();
    if !(ok && fin(&get(tool, "diameter")) && fin(rpm)) {
        return Ok(JsValue::NULL);
    }
    let r = (|| -> R<JsValue> {
        let texts = Object::new();
        for k in FACE_TEXTS {
            Reflect::set(&texts, &k.into(), &g.c("ascii", &[g.c("tMm", &[k.into()])?])?)?;
        }
        let name = g.c("ascii", &[jstr(&get(tool, "name")).into()])?;
        let args = obj(&[
            ("p", p.clone()),
            ("texts", texts.into()),
            ("name", name),
            ("d", get(tool, "diameter")),
            ("rpm", rpm.clone()),
            ("spindle", g.c("spindleCode", &["M3".into()])?),
        ]);
        let r = g.c("rustNow", &["facing_gcode".into(), args])?;
        if r.is_truthy() {
            let gc = get(&r, "g");
            if gc.is_null() || gc.is_string() {
                return Ok(gc);
            }
        }
        Ok(JsValue::NULL)
    })();
    Ok(r.unwrap_or(JsValue::NULL))
}

/// Was das Fenster anzeigen soll
struct Out {
    tell: Rc<dyn Fn(JsValue)>,
    remove: Rc<dyn Fn()>,
}

struct Face {
    g: G,
    o: JsValue,
    start: JsValue,
    tools: Array,
    spoil: bool,
    auto: Cell<bool>,
    log: JsValue,
    on_done: JsValue,
    out: Out,
}

impl Face {
    /// Opferplatte: eigene Texte (face.spoil.*), sonst wie „beidseitig planen“
    fn k(&self, key: &str) -> String {
        match (self.spoil, key.strip_prefix("face.")) {
            (true, Some(rest)) => format!("face.spoil.{rest}"),
            _ => key.to_string(),
        }
    }
    fn ov(&self, k: &str) -> JsValue {
        get(&self.o, k)
    }
    fn tool(&self) -> JsValue {
        let id = self.ov("toolId");
        self.tools.iter().find(|x| get(x, "id") == id).unwrap_or_else(|| self.tools.get(0))
    }
    /// `Math.min(o.depth, +(tool().stepZ || 1).toFixed(2))`
    fn step_from_tool(&self) -> R<f64> {
        let s = get(&self.tool(), "stepZ");
        let s = if s.is_truthy() { s } else { 1.into() };
        Ok(Math::min(jnum(&self.ov("depth")), fixed_num(&s, 2)?))
    }
    fn tell(&self, m: JsValue) {
        (self.out.tell)(m);
    }
    fn params(&self) -> R<JsValue> {
        let tl = self.tool();
        let sz = self.ov("stepZ");
        let feed = get(&tl, "feedrate");
        let plunge = get(&tl, "plungeFeed");
        let bed = get(&self.start, "bed");
        let bounds = if bed.is_truthy() {
            obj(&[("x0", 0.into()), ("y0", 0.into()), ("x1", pget(&bed, "w")?), ("y1", pget(&bed, "h")?)])
        } else {
            JsValue::UNDEFINED
        };
        Ok(obj(&[
            ("x0", self.ov("x0")),
            ("y0", self.ov("y0")),
            ("w", self.ov("w")),
            ("h", self.ov("h")),
            ("depth", self.ov("depth")),
            ("stepZ", if sz.is_truthy() { sz } else { self.ov("depth") }),
            ("toolD", self.g.c("cutDiameter", &[tl])?),
            ("stepOver", (jnum(&self.ov("over")) / 100.0).into()),
            ("feed", if feed.is_truthy() { feed } else { 800.into() }),
            ("plunge", if plunge.is_null() || plunge.is_undefined() { self.g.v("DEFAULT_PLUNGE") } else { plunge }),
            ("safeZ", SAFE_Z.into()),
            ("dir", self.ov("dir")),
            ("bounds", bounds),
        ]))
    }
    fn refresh(&self) -> R<()> {
        let g = &self.g;
        let p = self.params()?;
        let res = g.c("facingPath", &[p.clone()])?;
        let min = jnum(&pget(&res, "length")?) / Math::max(1.0, jnum(&get(&p, "feed")));
        let lines = len(&pget(&res, "lines")?)?;
        let (thick, depth, height) = (jnum(&self.ov("thick")), jnum(&self.ov("depth")), jnum(&self.ov("height")));
        let info: JsValue = if lines > 0.0 {
            let mut s = jstr(&g.tw(
                &self.k("face.info"),
                &[("n", pget(&res, "passes")?), ("r", pget(&res, "rows")?), ("m", Math::max(1.0, Math::round(min)).into())],
            )?);
            if thick > 0.0 {
                let a = fixed_num(&(thick - 2.0 * depth).into(), 2)?;
                s += &format!(" {}", jstr(&g.tw("face.after", &[("a", a.into()), ("b", self.ov("thick"))])?));
            }
            s.into()
        } else {
            g.t("face.invalid")?
        };
        self.tell(obj(&[("info", info)]));
        let warn = if thick > 0.0 && height > 0.0 && thick - 2.0 * depth < height - 1e-6 {
            g.tw("face.warnThin", &[("h", self.ov("height"))])?
        } else {
            "".into()
        };
        self.tell(obj(&[("warn", warn)]));
        self.tell(obj(&[("off", (lines == 0.0).into())]));
        Ok(())
    }
    /// Zustellung folgt dem Werkzeug und dem Abtrag, bis man sie selbst ändert
    fn auto_step(&self) -> R<()> {
        if self.auto.get() {
            let v = self.step_from_tool()?;
            set(&self.o, "stepZ", v);
            let arr: Array = ["face-stepz".into(), JsValue::from(jstr(&v.into()))].iter().collect();
            self.tell(obj(&[("val", arr.into())]));
        }
        Ok(())
    }
    fn input(&self, id: &str, raw: &str) -> R<()> {
        let Some(&(_, f)) = FIELDS.iter().find(|(i, _)| *i == id) else { return Ok(()) };
        let v = js_sys::parse_float(raw);
        if v.is_finite() && (v >= 0.0 || f == "x0" || f == "y0") {
            set(&self.o, f, v);
        }
        if f == "stepZ" {
            self.auto.set(false);
        }
        if f == "depth" {
            self.auto_step()?;
        }
        self.refresh()
    }
    fn load(&self) -> R<()> {
        let g = &self.g;
        let tl = self.tool();
        let rpm = get(&tl, "rpm");
        let rpm = if rpm.is_truthy() { rpm } else { 12000.into() };
        let gc = facing_gcode(g, &self.params()?, &tl, &rpm)?;
        if !gc.is_truthy() {
            return Ok(());
        }
        if let Some(ls) = storage() {
            let s = obj(&[("depth", self.ov("depth")), ("over", self.ov("over")), ("dir", self.ov("dir")), ("toolId", self.ov("toolId"))]);
            let _ = ls.set_item(KEY, &stringify(&s)?);
        }
        let d = self.ov("depth");
        let name = g.tw(&self.k("face.jobName"), &[("d", d.clone())])?;
        if g.c("loadGcodeFromText", &[gc, name, self.log.clone()])?.is_truthy() {
            fcall(&self.log, &JsValue::NULL, &[g.tw(&self.k("face.loaded"), &[("d", d.clone())])?], "log")?;
            if !self.on_done.is_null() && !self.on_done.is_undefined() {
                fcall(&self.on_done, &JsValue::NULL, &[d], "onDone")?;
            }
            (self.out.remove)();
        }
        Ok(())
    }
}

/// Alles bis auf das Öffnen des Fensters: gibt (Fenster-Beschreibung, Rechner) – None, wenn es nichts zu öffnen gibt
fn setup(g: G, start: JsValue, log: JsValue, on_done: JsValue, out: Out) -> R<Option<(String, Rc<Face>)>> {
    if g.c("isLathe", &[])?.is_truthy() {
        fcall(&log, &JsValue::NULL, &[g.t("deco.onlyMill")?], "log")?;
        return Ok(None);
    }
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("face-overlay")) {
        e.remove();
    }
    let tools = items(&g.c("getTools", &[])?)?;
    if tools.length() == 0 {
        fcall(&log, &JsValue::NULL, &[g.t("face.noTool")?], "log")?;
        return Ok(None);
    }
    let o: JsValue = obj(&[
        ("depth", 0.5.into()),
        ("toolId", pget(&pick_tool(&tools)?, "id")?),
        ("stepZ", 0.into()),
        ("over", 60.into()),
        ("dir", "x".into()),
    ]);
    Object::assign(o.unchecked_ref::<Object>(), start.unchecked_ref::<Object>());
    // gespeicherte Wahl (Fehler: Vorgaben bleiben)
    let _ = (|| -> R<()> {
        let raw = storage().and_then(|ls| ls.get_item(KEY).ok().flatten()).filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
        let s = JSON::parse(&raw)?;
        for k in ["depth", "over"] {
            let v = pget(&s, k)?;
            if jnum(&v) > 0.0 {
                set(&o, k, v);
            }
        }
        let d = pget(&s, "dir")?;
        if d == JsValue::from("x") || d == JsValue::from("y") {
            set(&o, "dir", d);
        }
        let tid = pget(&s, "toolId")?;
        if tools.iter().any(|x| get(&x, "id") == tid) {
            set(&o, "toolId", tid);
        }
        Ok(())
    })();
    let spoil = get(&start, "spoil").is_truthy();
    let face = Rc::new(Face { g: g.clone(), o, start, tools: tools.clone(), spoil, auto: Cell::new(true), log, on_done, out });
    set(&face.o, "stepZ", face.step_from_tool()?);

    let t = |k: &str| g.t(k);
    let row = |id: &str, label: &str, unit: &str, step: &str, tip: &str| -> R<JsValue> {
        Ok(obj(&[
            ("id", id.into()),
            ("label", t(label)?),
            ("unit", unit.into()),
            ("step", step.into()),
            ("tip", if tip.is_empty() { "".into() } else { t(tip)? }),
        ]))
    };
    let top: Array = [
        row("face-x0", "c3d.posX", "mm", "0.1", "")?,
        row("face-y0", "c3d.posY", "mm", "0.1", "")?,
        row("face-w", "c3d.sizeX", "mm", "0.1", "")?,
        row("face-h", "c3d.sizeY", "mm", "0.1", "")?,
        row("face-depth", "face.depth", "mm", "0.1", "face.depthTip")?,
    ]
    .iter()
    .collect();
    let mid: Array = [row("face-stepz", "c3d.stepDown", "mm", "0.1", "")?, row("face-over", "face.over", "%", "5", "")?].iter().collect();
    let tl_list = Array::new();
    for x in tools.iter() {
        let label = format!(
            "{} · Ø{} · {}",
            jstr(&pget(&x, "name")?),
            jstr(&pget(&x, "diameter")?),
            jstr(&t(&format!("tl.type.{}", jstr(&pget(&x, "type")?)))?)
        );
        tl_list.push(&[pget(&x, "id")?, label.into()].iter().collect::<Array>());
    }
    let dirs: Array = [[JsValue::from("x"), t("c3d.dirX")?], [JsValue::from("y"), t("c3d.dirY")?]]
        .iter()
        .map(|p| p.iter().collect::<Array>())
        .collect();
    let steps = Array::new();
    for i in 1..=(if spoil { 3 } else { 4 }) {
        steps.push(&t(&face.k(&format!("face.step{i}")))?);
    }
    let vals = Object::new();
    for (id, f) in FIELDS {
        let n = fixed_num(&jnum(&face.ov(f)).into(), 3)?;
        Reflect::set(&vals, &id.into(), &jstr(&n.into()).into())?;
    }
    let spec = obj(&[
        ("title", format!("🪵 {}", jstr(&t(&face.k("face.title"))?)).into()),
        ("intro", t(&face.k("face.intro"))?),
        ("top", top.into()),
        ("toolLabel", t("face.tool")?),
        ("tools", tl_list.into()),
        ("mid", mid.into()),
        ("dirLabel", t("c3d.dir")?),
        ("dirs", dirs.into()),
        ("steps", steps.into()),
        ("load", t("c3d.load")?),
        ("close", t("dlg.close")?),
        ("vals", vals.into()),
        ("tool", face.ov("toolId")),
        ("dir", face.ov("dir")),
    ]);
    Ok(Some((stringify(&spec)?, face)))
}

/// Eingaben aus dem Fenster: input(id, raw), tool(v), dir(v), load(), close()
fn ctl(face: &Rc<Face>) -> JsValue {
    let f = face.clone();
    let input = Closure::<dyn Fn(String, String) -> R<()>>::new(move |id: String, raw: String| f.input(&id, &raw)).into_js_value();
    let f = face.clone();
    let tool = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |v: JsValue| {
        set(&f.o, "toolId", v);
        f.auto_step()?;
        f.refresh()
    })
    .into_js_value();
    let f = face.clone();
    let dir = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |v: JsValue| {
        set(&f.o, "dir", v);
        f.refresh()
    })
    .into_js_value();
    let f = face.clone();
    let load = Closure::<dyn Fn() -> R<()>>::new(move || f.load()).into_js_value();
    let f = face.clone();
    let close = Closure::<dyn Fn()>::new(move || (f.out.remove)()).into_js_value();
    obj(&[("input", input), ("tool", tool), ("dir", dir), ("load", load), ("close", close)])
}

/// host: { isLathe, t, ascii, tMm, getTools, DEFAULT_PLUNGE, cutDiameter, spindleCode, loadGcodeFromText, facingPath, facingJsonOk, rustNow }
#[wasm_bindgen]
pub fn face_open(host: JsValue, start: JsValue, log: JsValue, on_done: JsValue) -> Result<(), JsValue> {
    let cb: Rc<RefCell<Option<Function>>> = Rc::new(RefCell::new(None));
    let c1 = cb.clone();
    let out = Out {
        tell: Rc::new(move |m: JsValue| {
            if let (Some(f), Ok(s)) = (c1.borrow().as_ref(), stringify(&m)) {
                let _ = f.call1(&JsValue::NULL, &s.into());
            }
        }),
        remove: Rc::new(crate::facew::close_facing),
    };
    let Some((spec, face)) = setup(G(host), start, log, on_done, out)? else { return Ok(()) };
    let h = ctl(&face);
    let c2 = cb.clone();
    let bind = Closure::<dyn Fn(JsValue)>::new(move |f: JsValue| {
        *c2.borrow_mut() = f.dyn_into::<Function>().ok();
    })
    .into_js_value();
    set(&h, "bind", bind);
    crate::facew::open_facing(&spec, h)?;
    face.refresh()
}

/// Ohne Fenster (für den Vergleich mit der alten Fassung): { spec, ctl } oder null; tell(json) und remove() vom Aufrufer
#[wasm_bindgen]
pub fn face_test(host: JsValue, start: JsValue, log: JsValue, on_done: JsValue, tell: Function, remove: Function) -> Result<JsValue, JsValue> {
    let out = Out {
        tell: Rc::new(move |m: JsValue| {
            if let Ok(s) = stringify(&m) {
                let _ = tell.call1(&JsValue::NULL, &s.into());
            }
        }),
        remove: Rc::new(move || {
            let _ = remove.call0(&JsValue::NULL);
        }),
    };
    let Some((spec, face)) = setup(G(host), start, log, on_done, out)? else { return Ok(JsValue::NULL) };
    face.refresh()?;
    Ok(obj(&[("spec", spec.into()), ("ctl", ctl(&face))]))
}
