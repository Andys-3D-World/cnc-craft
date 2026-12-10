//! LANGE PLATTE (Fräse): ABLAUF IN RUST – vorher src/ui/longBoardDialog.ts.
//!
//! Das Programm der Zeichnung in Abschnitte teilen, mit Passstiften zum Weiterschieben. Geteilt wird in Rust
//! (src-tauri longboard.rs über dialogCalc, sonst longBoard.ts); hier: Vorschlag für Stifte und Verschub, Prüfungen,
//! Teilprogramme mit Kopf, Stiftlöchern und Ende, Bild, Laden und Speichern. Das Fenster ist long.rs.
//! Jeder Abschnitt wird einzeln als Auftrag geladen oder gespeichert; gestartet wird nichts.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Function, Math, Object, Promise, Reflect, RegExp, JSON};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

const KEY: &str = "cnc_craft_longboard";
const SAFE_Z: f64 = 5.0;
const COL: [&str; 6] = ["#36b3ff", "#34d17b", "#ffd23c", "#c03ce0", "#ff9a3c", "#7ff3ff"];
/// Länge eines JS-Textes (UTF-16, wie .length in JS)
fn tp_len(v: &JsValue) -> JsValue {
    JsValue::from(v.unchecked_ref::<js_sys::JsString>().length())
}

/// Feld im Fenster, Wert in o, kleinster und größter gültiger Wert
const FIELDS: [(&str, &str, f64, f64); 9] = [
    ("lb-shift", "shift", 1.0, 10000.0),
    ("lb-start", "start", 0.0, 2000.0),
    ("lb-overlap", "overlap", 0.5, 50.0),
    ("lb-pind", "pinD", 1.0, 30.0),
    ("lb-pa", "pa", 0.0, 10000.0),
    ("lb-p1", "p1", -1000.0, 10000.0),
    ("lb-p2", "p2", -1000.0, 10000.0),
    ("lb-thick", "thick", 0.5, 200.0),
    ("lb-spoil", "spoil", 1.0, 60.0),
];

fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}
fn js(v: f64) -> String {
    jstr(&v.into())
}
/// `v.toFixed(n)`
fn fx(v: f64, n: u8) -> String {
    js_sys::Number::from(v).to_fixed(n).map(String::from).unwrap_or_default()
}
/// `+v.toFixed(n)`
fn fxn(v: f64, n: u8) -> f64 {
    jnum(&fx(v, n).into())
}
fn re(src: &str) -> RegExp {
    RegExp::new(src, "")
}
fn len(v: &JsValue) -> u32 {
    jnum(&get(v, "length")) as u32
}
fn arr(v: &JsValue) -> Array {
    if Array::is_array(v) {
        Array::from(v)
    } else {
        Array::new()
    }
}

/// Eine Zeile der Liste: Name, wie das Programm entsteht, Dateiname
enum Make {
    Spoil,
    Sec(u32),
}
struct Row {
    label: JsValue,
    make: Make,
    file: String,
}

struct Lb {
    g: G,
    log: JsValue,
    o: JsValue,
    bounds: JsValue,
    bed: JsValue,
    tools: Array,
    max_r: f64,
    full: JsValue,
    lines: JsValue,
    warnings: Array,
    had_zones: bool,
    tool_prefix: JsValue,
    secs: RefCell<Array>,
    parts: RefCell<Array>,
    ok_all: Cell<bool>,
    rows: RefCell<Vec<Row>>,
    timer: Cell<i32>,
    calc: RefCell<JsValue>,
    cb: RefCell<JsValue>,
    open: Cell<bool>,
}

type L = Rc<Lb>;

impl Lb {
    fn n(&self, k: &str) -> f64 {
        jnum(&get(&self.o, k))
    }
    fn setn(&self, k: &str, v: impl Into<JsValue>) {
        let _ = Reflect::set(&self.o, &k.into(), &v.into());
    }
    fn x_axis(&self) -> bool {
        get(&self.o, "axis") == JsValue::from("x")
    }
    fn b(&self, k: &str) -> f64 {
        jnum(&get(&self.bounds, k))
    }
    fn bed_len(&self) -> f64 {
        jnum(&get(&self.bed, if self.x_axis() { "w" } else { "h" }))
    }
    fn bed_wide(&self) -> f64 {
        jnum(&get(&self.bed, if self.x_axis() { "h" } else { "w" }))
    }
    fn log(&self, s: &JsValue) {
        if let Some(f) = self.log.dyn_ref::<Function>() {
            let _ = f.call1(&JsValue::NULL, s);
        }
    }
    fn auto_pos(&self) {
        let x = self.x_axis();
        let c0 = self.b(if x { "y0" } else { "x0" });
        let c1 = self.b(if x { "y1" } else { "x1" });
        let off = self.n("pinD") / 2.0 + self.max_r + 4.0;
        self.setn("shift", Math::max(20.0, Math::floor((self.bed_len() - self.n("start") - self.n("overlap") - 12.0) / 5.0) * 5.0));
        self.setn("pa", 10);
        self.setn("p1", fxn(Math::max(self.n("pinD"), c0 - off), 1));
        self.setn("p2", fxn(Math::min(self.bed_wide() - self.n("pinD"), c1 + off), 1));
    }
    fn fits(&self, x: &JsValue) -> bool {
        let d = jnum(&get(x, "diameter"));
        if get(x, "type") == JsValue::from("drill") {
            Math::abs(d - self.n("pinD")) <= 0.05
        } else {
            d <= self.n("pinD") + 0.01
        }
    }
    fn pin_tool(&self) -> JsValue {
        let id = get(&self.o, "tool");
        self.tools.iter().find(|x| get(x, "id") == id).unwrap_or_else(|| self.tools.get(0))
    }
    fn long(&self) -> JsValue {
        let x = self.x_axis();
        let pins: Array = ["p1", "p2"]
            .iter()
            .map(|k| {
                let c = get(&self.o, k);
                if x {
                    obj(&[("x", get(&self.o, "pa")), ("y", c)])
                } else {
                    obj(&[("x", c), ("y", get(&self.o, "pa"))])
                }
            })
            .collect();
        obj(&[
            ("axis", get(&self.o, "axis")),
            ("bed", self.bed_len().into()),
            ("start", get(&self.o, "start")),
            ("shift", get(&self.o, "shift")),
            ("overlap", get(&self.o, "overlap")),
            ("pinD", get(&self.o, "pinD")),
            ("pins", pins.into()),
        ])
    }
    /// `(${ascii(tMm(k, v))})`
    fn c(&self, k: &str, v: Option<JsValue>) -> R<String> {
        let args: Vec<JsValue> = match v {
            Some(v) => vec![k.into(), v],
            None => vec![k.into()],
        };
        Ok(format!("({})", jstr(&self.g.c("ascii", &[self.g.c("tMm", &args)?])?)))
    }
    fn post(&self, k: &str) -> JsValue {
        get(&self.g.v("postCtx"), k)
    }
    fn load_lines(&self, x: &JsValue) -> R<Vec<String>> {
        if !self.post("toolTable").is_truthy() {
            return Ok(vec![]);
        }
        let num = self.g.c("toolNumber", &[x.clone()])?;
        let c = self.c("gc.toolLoad", Some(obj(&[("i", 1.into()), ("name", get(x, "name")), ("d", fx(jnum(&get(x, "diameter")), 1).into())])))?;
        Ok(vec![jstr(&self.g.c("toolChangeGcode", &[num, c.into()])?)])
    }
    fn start_tool(&self, x: &JsValue) -> R<Vec<String>> {
        let mut v = self.load_lines(x)?;
        v.push(self.c("gc.tool", Some(obj(&[("name", get(x, "name")), ("d", fx(jnum(&get(x, "diameter")), 1).into())])))?);
        let rpm = get(x, "rpm");
        let rpm = Math::round(jnum(&(if rpm.is_truthy() { rpm } else { 12000.into() })));
        v.push(format!(
            "{} S{} {}",
            jstr(&self.g.c("spindleCode", &["M3".into()])?),
            js(rpm),
            self.c("gc.spindleOn", Some(obj(&[("rpm", rpm.into())])))?
        ));
        v.push(format!("G4 P3 {}", self.c("gc.spinUp", None)?));
        Ok(v)
    }
    fn head(&self, title: &JsValue) -> R<Vec<String>> {
        Ok(vec![
            format!("({})", jstr(&self.g.c("ascii", &[title.clone()])?)),
            format!("G21 {}", self.c("gc.unitMm", None)?),
            format!("G90 {}", self.c("gc.absolute", None)?),
            "G17".into(),
            format!("G0 Z{} {}", fx(SAFE_Z, 3), self.c("gc.safeZ", None)?),
        ])
    }
    fn foot(&self) -> R<Vec<String>> {
        Ok(vec![
            format!("M5 {}", self.c("gc.spindleOff", None)?),
            format!("G0 X0 Y0 {}", self.c("gc.park", None)?),
            format!("M30 {}", self.c("gc.end", None)?),
        ])
    }
    fn holes(&self, shift: &JsValue) -> Array {
        let x = self.x_axis();
        let sh = jnum(shift);
        arr(&get(&self.long(), "pins"))
            .iter()
            .map(|p| {
                if x {
                    obj(&[("x", (jnum(&get(&p, "x")) + sh).into()), ("y", get(&p, "y"))])
                } else {
                    obj(&[("x", get(&p, "x")), ("y", (jnum(&get(&p, "y")) + sh).into())])
                }
            })
            .collect()
    }
    fn hole_tool(&self) -> JsValue {
        let x = self.pin_tool();
        let or = |k: &str, d: JsValue| {
            let v = get(&x, k);
            if v.is_truthy() {
                v
            } else {
                d
            }
        };
        let pl = get(&x, "plungeFeed");
        obj(&[
            ("drill", (get(&x, "type") == JsValue::from("drill")).into()),
            ("diameter", get(&x, "diameter")),
            ("feed", or("feedrate", 800.into())),
            ("plunge", if pl.is_null() || pl.is_undefined() { self.g.v("DEFAULT_PLUNGE") } else { pl }),
            ("stepZ", or("stepZ", 1.into())),
        ])
    }
    fn drill_pins(&self, at: &JsValue, depth: f64) -> R<Vec<String>> {
        let r = self.g.c("holeLines", &[at.clone(), get(&self.o, "pinD"), depth.into(), self.hole_tool(), SAFE_Z.into()])?;
        Ok(arr(&r).iter().map(|s| jstr(&s)).collect())
    }
    fn spoil_program(&self) -> R<String> {
        let mut v = self.head(&self.g.c("tMm", &["long.gcSpoil".into()])?)?;
        v.extend(self.start_tool(&self.pin_tool())?);
        v.extend(self.drill_pins(&get(&self.long(), "pins"), self.n("spoil"))?);
        v.extend(self.foot()?);
        Ok(v.join("\n") + "\n")
    }
    /// ganzes Programm ohne Warten (cam.ts allein): beim Speichern für eine andere Steuerung, mitten in withPost()
    fn whole_now(&self) -> R<JsValue> {
        let ps = self.g.v("probeSettings");
        let dr = get(&ps, "drOn");
        Reflect::set(&ps, &"drOn".into(), &0.into())?;
        let r = self.g.c("generateGcode", &[shapes_no_zones(&self.g)?.into()]);
        Reflect::set(&ps, &"drOn".into(), &dr)?;
        r
    }
    /// Teilprogramm; beim Speichern für eine andere Steuerung neu gerechnet (dort schreibt cam.ts z. B. Werkzeugnummern)
    fn part(&self, k: u32) -> R<JsValue> {
        if self.post("foreign").is_truthy() {
            let w = self.whole_now()?;
            let w = if w.is_truthy() { w } else { "".into() };
            let lines = mc(&w, "split", &["\n".into()])?;
            self.g.c(
                "splitProgram",
                &[lines, get(&self.o, "axis"), self.secs.borrow().get(k), SAFE_Z.into(), self.tool_prefix.clone(), self.post("toolTable")],
            )
        } else {
            Ok(self.parts.borrow().get(k))
        }
    }
    fn program(&self, k: u32) -> R<String> {
        let p = self.part(k)?;
        let n = self.secs.borrow().length();
        let last = k + 1 == n;
        let mut out = self.head(&self.g.c("tMm", &["long.gcHead".into(), obj(&[("k", (k + 1).into()), ("n", n.into()), ("s", get(&self.o, "shift"))])])?)?;
        if !last {
            out.push(self.c("long.gcHoles", None)?);
            out.extend(self.start_tool(&self.pin_tool())?);
            out.extend(self.drill_pins(&self.holes(&get(&self.o, "shift")).into(), self.n("thick") + 0.5)?);
            let pt = self.pin_tool();
            let mark = self.g.c(
                "ascii",
                &[self.g.c("tMm", &["gc.tool".into(), obj(&[("name", get(&pt, "name")), ("d", fx(jnum(&get(&pt, "diameter")), 1).into())])])?],
            )?;
            let ft = get(&p, "firstTool");
            if get(&p, "cuts").is_truthy() && !mc(&ft, "startsWith", &[mark])?.is_truthy() {
                out.push(format!("M5 {}", self.c("gc.spindleOff", None)?));
                if !self.post("toolTable").is_truthy() {
                    let next = mc(&mc(&ft, "slice", &[tp_len(&self.tool_prefix)])?, "trim", &[])?;
                    let cut = jnum(&mc(&next, "lastIndexOf", &[", ".into()])?);
                    let name = if cut > 0.0 { mc(&next, "slice", &[0.into(), cut.into()])? } else { next.clone() };
                    let tail = jstr(&mc(&next, "slice", &[cut.into()])?);
                    let d = re(r"[\d.]+").exec(&tail).map(|m| m.get(0)).filter(|v| !v.is_null() && !v.is_undefined()).unwrap_or_else(|| "".into());
                    let nt = items(&self.g.c("getTools", &[])?)?
                        .iter()
                        .find(|x| self.g.c("ascii", &[get(x, "name")]).and_then(|a| mc(&a, "trim", &[])).map(|a| a == name).unwrap_or(false));
                    let num = match nt {
                        Some(nt) => self.g.c("toolNumber", &[nt])?,
                        None => 0.into(),
                    };
                    let c = self.c("gc.toolChange", Some(obj(&[("i", 2.into()), ("name", name), ("d", d.into())])))?;
                    out.push(jstr(&self.g.c("toolChangeGcode", &[num, c.into()])?));
                }
            }
        }
        // nach dem ersten Einschalten immer warten, bis die Spindel läuft
        let mut body: Vec<String> = arr(&get(&p, "lines")).iter().map(|l| jstr(&l)).collect();
        let trim = |s: &str| -> String { mc(&JsValue::from(s), "trim", &[]).map(|v| jstr(&v)).unwrap_or_default() };
        let on_re = re(r"^M0?[34]\b");
        if let Some(on) = body.iter().position(|l| on_re.test(&trim(l))) {
            let next = body.get(on + 1).cloned().unwrap_or_default();
            if !re(r"^G0?4\b").test(&trim(&next)) {
                body.insert(on + 1, format!("G4 P3 {}", self.c("gc.spinUp", None)?));
            }
        }
        out.extend(body);
        out.extend(self.foot()?);
        Ok(out.join("\n") + "\n")
    }
    fn make(&self, m: &Make) -> R<String> {
        match m {
            Make::Spoil => self.spoil_program(),
            Make::Sec(k) => self.program(*k),
        }
    }
    fn alive(&self) -> bool {
        self.open.get() && web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("long-overlay")).is_some()
    }
    fn tell(&self, m: JsValue) {
        let cb = self.cb.borrow().clone();
        if let (Some(f), Ok(s)) = (cb.dyn_ref::<Function>(), stringify(&m)) {
            let _ = f.call1(&JsValue::NULL, &s.into());
        }
    }
    fn keep_vals(&self) {
        let v = obj(&[
            ("overlap", get(&self.o, "overlap")),
            ("pinD", get(&self.o, "pinD")),
            ("thick", get(&self.o, "thick")),
            ("spoil", get(&self.o, "spoil")),
            ("tool", get(&self.o, "tool")),
        ]);
        if let (Some(s), Ok(j)) = (storage(), stringify(&v)) {
            let _ = s.set_item(KEY, &j);
        }
    }
}

fn shapes_no_zones(g: &G) -> R<Array> {
    Ok(items(&get(&g.v("state"), "shapes"))?.iter().filter(|s| !get(s, "keepOut").is_truthy()).collect())
}

fn refresh(l: &L) -> R<()> {
    let vals = Object::new();
    for (id, k, _, _) in FIELDS {
        Reflect::set(&vals, &id.into(), &jstr(&get(&l.o, k)).into())?;
    }
    let tid = get(&l.o, "tool");
    let tl: Array = l
        .tools
        .iter()
        .map(|x| {
            obj(&[
                ("id", get(&x, "id")),
                ("label", format!("{} · Ø{}", jstr(&get(&x, "name")), jstr(&get(&x, "diameter"))).into()),
                ("sel", (get(&x, "id") == tid).into()),
                ("off", (!l.fits(&x)).into()),
            ])
        })
        .collect();
    l.tell(obj(&[("fill", obj(&[("vals", vals.into()), ("axis", get(&l.o, "axis")), ("tools", tl.into())]))]));
    let x = l.x_axis();
    let (min, max) = (l.b(if x { "x0" } else { "y0" }), l.b(if x { "x1" } else { "y1" }));
    let depth = l.n("thick") + 0.5;
    l.ok_all.set(false);
    let req = obj(&[
        ("L", l.long()),
        ("min", min.into()),
        ("max", max.into()),
        ("keep", (l.n("pinD") / 2.0 + l.max_r + 1.0).into()),
        ("hl", l.holes(&get(&l.o, "shift")).into()),
        ("depth", depth.into()),
        ("holeTool", l.hole_tool()),
    ]);
    let calc = l.calc.borrow().clone();
    mc(&calc, "request", &[req])?;
    Ok(())
}

/// Ergebnis der Teilung zeigen: Hinweise, Liste, Bild
fn shown(l: &L, r: &JsValue, x: &JsValue) -> R<()> {
    if !l.alive() {
        return Ok(());
    }
    let g = &l.g;
    let lo = get(x, "L");
    let max = jnum(&get(x, "max"));
    let errs = arr(&get(r, "errs"));
    let mut warn: Vec<String> = Vec::new();
    *l.secs.borrow_mut() = arr(&get(r, "secs"));
    *l.parts.borrow_mut() = arr(&get(r, "parts"));
    let xa = l.x_axis();
    let cross = (l.b(if xa { "y0" } else { "x0" }), l.b(if xa { "y1" } else { "x1" }));
    let bw = l.bed_wide();
    let wide = cross.0 < -1e-6 || cross.1 > bw + 1e-6;
    let pd = l.n("pinD");
    let pin_wide = [l.n("p1"), l.n("p2")].iter().any(|v| v - pd / 2.0 < 0.0 || v + pd / 2.0 > bw);
    if wide {
        warn.push(jstr(&g.tw("long.warnWide", &[("w", bw.into())])?));
    }
    if pin_wide {
        warn.push(jstr(&g.tw("long.err.pinOut", &[("b", bw.into())])?));
    }
    for e in errs.iter() {
        warn.push(jstr(&g.tw(&format!("long.err.{}", jstr(&e)), &[("b", l.bed_len().into())])?));
    }
    let tool_ok = l.fits(&l.pin_tool());
    if !tool_ok {
        warn.push(jstr(&g.t("long.err.tool")?));
    }
    let mut hard = errs.length() > 0 || wide || pin_wide || !tool_ok;
    let parts = l.parts.borrow().clone();
    let secs = l.secs.borrow().clone();
    for (k, h) in arr(&get(r, "hits")).iter().enumerate() {
        if k > 0 && len(&get(&h, "pins")) > 0 {
            hard = true;
            warn.push(jstr(&g.tw("long.hitPin", &[("k", (k + 1).into())])?));
        }
        if (k as f64) < parts.length() as f64 - 1.0 && len(&get(&h, "holes")) > 0 {
            hard = true;
            warn.push(jstr(&g.tw("long.hitHole", &[("k", (k + 1).into())])?));
        }
    }
    if secs.length() == 1 && errs.length() == 0 {
        warn.push(jstr(&g.t("long.fitsAnyway")?));
    }
    if l.had_zones {
        warn.push(jstr(&g.t("long.zones")?));
    }
    for w in l.warnings.slice(0, 4).iter() {
        warn.push(jstr(&w));
    }
    l.ok_all.set(!hard);
    let ok_all = !hard;
    l.tell(obj(&[("warn", warn.iter().map(|w| format!("⚠ {w}")).collect::<Vec<_>>().join("\n").into())]));
    // Liste
    let mut defs: Vec<Row> = Vec::new();
    let rows = Array::new();
    let mut row = |label: JsValue, info: JsValue, make: Make, file: String, ok: bool| {
        rows.push(&obj(&[("label", label.clone()), ("info", info), ("ok", ok.into())]));
        defs.push(Row { label, make, file });
    };
    if secs.length() > 1 {
        row(g.t("long.rowSpoil")?, g.t("long.rowSpoilInfo")?, Make::Spoil, "spoilboard-pins.gcode".into(), ok_all);
    }
    let ns = secs.length();
    for (k, s) in secs.iter().enumerate() {
        let k = k as u32;
        let p = parts.get(k);
        let not_last = k + 1 < ns;
        let tool1 = if not_last {
            get(&l.pin_tool(), "name")
        } else {
            let rest = mc(&get(&p, "firstTool"), "slice", &[tp_len(&l.tool_prefix)])?;
            mc(&rest, "replace", &[RegExp::new(",.*$", "").into(), "".into()])?
        };
        let cuts = get(&p, "cuts");
        let info = if cuts.is_truthy() || not_last { g.tw("long.rowInfo", &[("tool", tool1), ("e", get(&p, "entries"))])? } else { g.t("long.rowEmpty")? };
        let label = g.tw("long.row", &[("k", get(&s, "n")), ("n", ns.into())])?;
        row(label, info, Make::Sec(k), format!("section-{}.gcode", jstr(&get(&s, "n"))), ok_all && (jnum(&cuts) > 0.0 || not_last));
    }
    *l.rows.borrow_mut() = defs;
    l.tell(obj(&[("rows", rows.into())]));
    draw(l, &lo, max)
}

fn draw(l: &L, lo: &JsValue, max: f64) -> R<()> {
    let Some(cv) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("lb-cv")) else { return Ok(()) };
    let cv: JsValue = cv.into();
    let (l1, lo1) = (l.clone(), lo.clone());
    let redraw = Closure::<dyn Fn()>::new(move || {
        let _ = draw(&l1, &lo1, max);
    })
    .into_js_value();
    let sm = l.g.c("smallStart", &[cv.clone(), 1.into(), redraw])?;
    let ctx = get(&sm, "ctx");
    let call = |m: &str, a: &[JsValue]| mc(&ctx, m, a);
    let put = |k: &str, v: JsValue| Reflect::set(&ctx, &k.into(), &v);
    let xa = l.x_axis();
    let (bl, bw) = (l.bed_len(), l.bed_wide());
    let len = Math::max(max, bl) + 10.0;
    let wide = Math::max(bw, l.b(if xa { "y1" } else { "x1" })) + 10.0;
    let (cw, ch) = (jnum(&get(&cv, "width")), jnum(&get(&cv, "height")));
    // die lange Achse immer waagerecht zeichnen
    let k = Math::min((cw - 30.0) / len, (ch - 30.0) / wide);
    let u = |a: f64| 15.0 + a * k;
    let v = |b: f64| ch - 15.0 - b * k;
    let n = |x: f64| JsValue::from(x);
    call("clearRect", &[n(0.0), n(0.0), n(cw), n(ch)])?;
    put("fillStyle", "rgba(200,160,100,0.18)".into())?;
    call("fillRect", &[n(u(0.0)), n(v(wide - 10.0)), n((len - 10.0) * k), n((wide - 10.0) * k)])?;
    let secs = l.secs.borrow().clone();
    for (i, s) in secs.iter().enumerate() {
        let lo = Math::max(0.0, jnum(&get(&s, "lo")));
        let hi = Math::min(len - 10.0, jnum(&get(&s, "hi")));
        put("fillStyle", format!("{}22", COL[i % COL.len()]).into())?;
        call("fillRect", &[n(u(lo)), n(v(wide - 10.0)), n((hi - lo) * k), n((wide - 10.0) * k)])?;
    }
    let parts = l.parts.borrow().clone();
    for (i, p) in parts.iter().enumerate() {
        put("strokeStyle", COL[i % COL.len()].into())?;
        put("lineWidth", 1.2.into())?;
        call("beginPath", &[])?;
        let tr = arr(&get(&p, "trace"));
        let sh = jnum(&get(&secs.get(i as u32), "shift"));
        let aa = |m: &JsValue| jnum(&get(m, if xa { "x" } else { "y" })) + sh;
        let bb = |m: &JsValue| jnum(&get(m, if xa { "y" } else { "x" }));
        let mut q = 1;
        while q < tr.length() {
            let (a, b) = (tr.get(q - 1), tr.get(q));
            q += 2;
            if Math::min(jnum(&get(&a, "z")), jnum(&get(&b, "z"))) >= 0.0 {
                continue;
            }
            call("moveTo", &[n(u(aa(&a))), n(v(bb(&a)))])?;
            call("lineTo", &[n(u(aa(&b))), n(v(bb(&b)))])?;
        }
        call("stroke", &[])?;
    }
    // Stifte (gefüllt) und die Löcher, die zu den nächsten Abschnitten gehören (Ringe)
    let shift = l.n("shift");
    for p in arr(&get(lo, "pins")).iter() {
        let cnt = Math::max(1.0, secs.length() as f64) as u32;
        for i in 0..cnt {
            let a = jnum(&get(&p, if xa { "x" } else { "y" })) + i as f64 * shift;
            let b = jnum(&get(&p, if xa { "y" } else { "x" }));
            call("beginPath", &[])?;
            call("arc", &[n(u(a)), n(v(b)), n(Math::max(3.0, l.n("pinD") / 2.0 * k)), n(0.0), n(7.0)])?;
            if i == 0 {
                put("fillStyle", "#ff5a5a".into())?;
                call("fill", &[])?;
            } else {
                put("strokeStyle", "#ff5a5a".into())?;
                put("lineWidth", 2.into())?;
                call("stroke", &[])?;
            }
        }
    }
    put("strokeStyle", "rgba(255,77,77,0.6)".into())?;
    call("setLineDash", &[[n(5.0), n(4.0)].iter().collect::<Array>().into()])?;
    call("strokeRect", &[n(u(0.0)), n(v(bw)), n(bl * k), n(bw * k)])?;
    call("setLineDash", &[Array::new().into()])?;
    mc(&sm, "end", &[])?;
    Ok(())
}

fn later(l: &L) {
    l.keep_vals();
    if let Some(w) = web_sys::window() {
        w.clear_timeout_with_handle(l.timer.get());
        let l1 = l.clone();
        let f = Closure::once_into_js(move || {
            if l1.alive() {
                let _ = refresh(&l1);
            }
        });
        l.timer.set(w.set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 200).unwrap_or(0));
    }
}

fn save_row(l: &L, i: u32) {
    let l = l.clone();
    spawn_local(async move {
        let r: R<()> = async {
            let rows = l.rows.borrow();
            let Some(d) = rows.get(i as usize) else { return Ok(()) };
            if !l.ok_all.get() {
                return Ok(());
            }
            let (label, file) = (d.label.clone(), d.file.clone());
            let which = match d.make {
                Make::Spoil => None,
                Make::Sec(k) => Some(k),
            };
            drop(rows);
            let l1 = l.clone();
            let make = Closure::<dyn Fn() -> R<String>>::new(move || match which {
                None => l1.spoil_program(),
                Some(k) => l1.program(k),
            })
            .into_js_value();
            let _ = label;
            let wp = l.g.c("withPost", &[make])?;
            let text = JsFuture::from(Promise::resolve(&l.g.c("postedText", &[wp, l.log.clone()])?)).await?;
            if text.is_null() {
                return Ok(());
            }
            let res: R<()> = async {
                let opts = obj(&[
                    ("title", l.g.t("rp.saveGcode")?),
                    ("defaultPath", l.g.c("postFileName", &[file.into()])?),
                    ("filters", [obj(&[("name", l.g.t("stream.dlgFilter")?), ("extensions", l.g.c("postExtensions", &[])?)])].iter().collect::<Array>().into()),
                ]);
                let p = JsFuture::from(Promise::resolve(&l.g.c("save", &[opts])?)).await?;
                if p.is_truthy() {
                    let bytes = js_sys::Uint8Array::from(jstr(&text).as_bytes());
                    JsFuture::from(Promise::resolve(&l.g.c("writeFile", &[p.clone(), bytes.into()])?)).await?;
                    l.log(&l.g.tw("gcw.saved", &[("p", p)])?);
                }
                Ok(())
            }
            .await;
            if let Err(e) = res {
                l.log(&l.g.tw("gcw.saveError", &[("e", jstr(&e).into())])?);
            }
            Ok(())
        }
        .await;
        let _ = r;
    });
}

fn window_host(l: &L) -> JsValue {
    let h: JsValue = Object::new().into();
    let l1 = l.clone();
    set(&h, "bind", Closure::<dyn Fn(JsValue)>::new(move |f: JsValue| *l1.cb.borrow_mut() = f).into_js_value());
    let l1 = l.clone();
    set(
        &h,
        "input",
        Closure::<dyn Fn(String, String)>::new(move |id: String, value: String| {
            let Some((_, k, lo, hi)) = FIELDS.iter().find(|f| f.0 == id) else { return };
            let v = js_sys::Number::parse_float(&value);
            if !v.is_finite() || v < *lo || v > *hi {
                return;
            }
            l1.setn(k, v);
            l1.ok_all.set(false);
            later(&l1);
        })
        .into_js_value(),
    );
    let l1 = l.clone();
    set(&h, "change", Closure::<dyn Fn() -> R<()>>::new(move || refresh(&l1)).into_js_value());
    let l1 = l.clone();
    set(
        &h,
        "axis",
        Closure::<dyn Fn(JsValue) -> R<()>>::new(move |v: JsValue| {
            l1.setn("axis", v);
            l1.auto_pos();
            refresh(&l1)
        })
        .into_js_value(),
    );
    let l1 = l.clone();
    set(
        &h,
        "tool",
        Closure::<dyn Fn(JsValue) -> R<()>>::new(move |v: JsValue| {
            l1.setn("tool", v);
            l1.keep_vals();
            refresh(&l1)
        })
        .into_js_value(),
    );
    let l1 = l.clone();
    set(
        &h,
        "load",
        Closure::<dyn Fn(u32) -> R<()>>::new(move |i: u32| {
            let rows = l1.rows.borrow();
            let Some(d) = rows.get(i as usize) else { return Ok(()) };
            if !l1.ok_all.get() {
                return Ok(());
            }
            let text = l1.make(&d.make)?;
            let label = d.label.clone();
            drop(rows);
            if l1.g.c("loadGcodeFromText", &[text.into(), label.clone(), l1.log.clone()])?.is_truthy() {
                l1.log(&l1.g.tw("long.loaded", &[("name", label)])?);
            }
            Ok(())
        })
        .into_js_value(),
    );
    let l1 = l.clone();
    set(&h, "save", Closure::<dyn Fn(u32)>::new(move |i: u32| save_row(&l1, i)).into_js_value());
    let l1 = l.clone();
    set(
        &h,
        "close",
        Closure::<dyn Fn() -> R<()>>::new(move || {
            if let Some(w) = web_sys::window() {
                w.clear_timeout_with_handle(l1.timer.get());
            }
            let calc = l1.calc.borrow().clone();
            mc(&calc, "close", &[])?;
            l1.open.set(false);
            crate::long::close_long_board();
            Ok(())
        })
        .into_js_value(),
    );
    h
}

async fn open(g: G, log: JsValue) -> R<()> {
    let say = |s: JsValue| {
        if let Some(f) = log.dyn_ref::<Function>() {
            let _ = f.call1(&JsValue::NULL, &s);
        }
    };
    if !g.c("isMill", &[])?.is_truthy() {
        say(g.t("deco.onlyMill")?);
        return Ok(());
    }
    if get(&g.v("rotary"), "on").is_truthy() || g.c("twoSidedOn", &[])?.is_truthy() {
        say(g.t("long.notHere")?);
        return Ok(());
    }
    // ganzes Programm der Zeichnung, ohne Nachmess-Punkte und Sperrzonen (die gehören zum Bett, nicht zur Platte);
    // die Einstellung gilt, solange der G-Code entsteht – das geschieht sofort (vor dem ersten Warten)
    let ps = g.v("probeSettings");
    let dr = get(&ps, "drOn");
    Reflect::set(&ps, &"drOn".into(), &0.into())?;
    let pr = g.c("generateGcodeFull", &[shapes_no_zones(&g)?.into(), obj(&[("preview", true.into())])]);
    Reflect::set(&ps, &"drOn".into(), &dr)?;
    let whole = JsFuture::from(Promise::resolve(&pr?)).await?;
    let full = get(&whole, "gcode");
    let warnings = arr(&get(&whole, "warnings"));
    if !full.is_truthy() {
        let w0 = warnings.get(0);
        say(if w0.is_truthy() { w0 } else { g.t("gcw.noObjects")? });
        return Ok(());
    }
    let lines = mc(&full, "split", &["\n".into()])?;
    let bad = g.c("unsupported", &[lines.clone()])?;
    let bounds = g.c("cutBounds", &[lines.clone()])?;
    if bad.is_truthy() || !bounds.is_truthy() {
        say(g.tw("long.unsupported", &[("g", if bad.is_truthy() { bad } else { "?".into() })])?);
        return Ok(());
    }
    let warnings = warnings.slice(0, warnings.length());
    let had_zones = items(&get(&g.v("state"), "shapes"))?.iter().any(|s| get(&s, "keepOut").is_truthy());
    let bed = g.c("bedSizeMm", &[])?;
    let tools: Array = items(&g.c("getTools", &[])?)?
        .iter()
        .filter(|x| ["drill", "endmill", "bullnose"].iter().any(|t| get(x, "type") == JsValue::from(*t)))
        .collect();
    if tools.length() == 0 {
        say(g.t("face.noTool")?);
        return Ok(());
    }
    let mut max_r = f64::NEG_INFINITY;
    let mut each = vec![];
    for s in items(&get(&g.v("state"), "shapes"))?.iter() {
        // die Form selbst und ihre weiteren Bearbeitungen (jede mit eigenem Werkzeug)
        each.extend(items(&g.c("extraOps", &[s.clone()])?)?.iter());
        each.push(s);
    }
    for s in each {
        let x = g.c("toolForShape", &[s])?;
        let r = if x.is_truthy() { jnum(&g.c("cutDiameter", &[x])?) / 2.0 } else { 1.5 };
        max_r = Math::max(max_r, r);
    }
    let bw = jnum(&get(&bounds, "x1")) - jnum(&get(&bounds, "x0"));
    let bh = jnum(&get(&bounds, "y1")) - jnum(&get(&bounds, "y0"));
    let axis = if bw / jnum(&get(&bed, "w")) > bh / jnum(&get(&bed, "h")) { "x" } else { "y" };
    let o = obj(&[
        ("axis", axis.into()),
        ("start", 20.into()),
        ("shift", 0.into()),
        ("overlap", 5.into()),
        ("pinD", 6.into()),
        ("p1", 0.into()),
        ("p2", 0.into()),
        ("pa", 10.into()),
        ("thick", 18.into()),
        ("spoil", 10.into()),
        ("tool", "".into()),
    ]);
    let tool_prefix = {
        let a = jstr(&g.c("ascii", &[g.c("tMm", &["gc.tool".into(), obj(&[("name", "@".into()), ("d", "0".into())])])?])?);
        JsValue::from(a.split('@').next().unwrap_or("").to_string())
    };
    let calc_slot = RefCell::new(JsValue::UNDEFINED);
    let l: L = Rc::new(Lb {
        g: g.clone(),
        log: log.clone(),
        o,
        bounds,
        bed,
        tools,
        max_r,
        full,
        lines,
        warnings,
        had_zones,
        tool_prefix,
        secs: RefCell::new(Array::new()),
        parts: RefCell::new(Array::new()),
        ok_all: Cell::new(false),
        rows: RefCell::new(Vec::new()),
        timer: Cell::new(0),
        calc: calc_slot,
        cb: RefCell::new(JsValue::UNDEFINED),
        open: Cell::new(true),
    });
    l.auto_pos();
    let _ = (|| -> R<()> {
        let raw = storage().and_then(|s| s.get_item(KEY).ok().flatten()).filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
        let s = JSON::parse(&raw)?;
        if s.is_null() || s.is_undefined() {
            return Err("null".into());
        }
        for k in ["overlap", "pinD", "thick", "spoil"] {
            let v = get(&s, k);
            if v.as_f64().is_some_and(|x| x.is_finite() && x > 0.0) {
                l.setn(k, v);
            }
        }
        let st = get(&s, "tool");
        if l.tools.iter().any(|x| get(&x, "id") == st) {
            l.setn("tool", st);
        }
        Ok(())
    })();
    l.auto_pos();
    let tid = get(&l.o, "tool");
    if !l.tools.iter().any(|x| get(&x, "id") == tid && l.fits(&x)) {
        let drill = l.tools.iter().find(|x| get(x, "type") == JsValue::from("drill") && l.fits(x));
        let pick = match drill {
            Some(d) => d,
            None => {
                let fit: Array = l.tools.iter().filter(|x| l.fits(x)).collect();
                let cmp = Closure::<dyn FnMut(JsValue, JsValue) -> f64>::new(|a: JsValue, b: JsValue| jnum(&get(&b, "diameter")) - jnum(&get(&a, "diameter")));
                mc(&fit, "sort", &[cmp.as_ref().clone()])?;
                let f0 = fit.get(0);
                if f0.is_truthy() {
                    f0
                } else {
                    l.tools.get(0)
                }
            }
        };
        l.setn("tool", get(&pick, "id"));
    }
    // in der App teilt Rust das Programm (longboard.rs, long_board), sonst das Fenster (longBoard.ts)
    let l1 = l.clone();
    let args = Closure::<dyn Fn(JsValue) -> JsValue>::new(move |x: JsValue| {
        obj(&[(
            "job",
            obj(&[
                ("text", l1.full.clone()),
                ("opts", get(&x, "L")),
                ("min", get(&x, "min")),
                ("max", get(&x, "max")),
                ("safeZ", SAFE_Z.into()),
                ("toolPrefix", l1.tool_prefix.clone()),
                ("keepM6", false.into()),
                ("keep", get(&x, "keep")),
                ("holes", get(&x, "hl")),
                ("holeTool", get(&x, "holeTool")),
                ("holeDepth", get(&x, "depth")),
            ]),
        )])
    })
    .into_js_value();
    let l1 = l.clone();
    let ts = Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |x: JsValue| {
        let g = &l1.g;
        let lo = get(&x, "L");
        let errs = g.c("checkLong", &[lo.clone(), get(&x, "min"), get(&x, "max")])?;
        let has_shift = arr(&errs).iter().any(|e| e == JsValue::from("shift"));
        let sc = if has_shift { Array::new() } else { arr(&g.c("sections", &[lo.clone(), get(&x, "max")])?) };
        let mut ps = Vec::new();
        for sec in sc.iter() {
            ps.push(g.c("splitProgram", &[l1.lines.clone(), get(&lo, "axis"), sec, SAFE_Z.into(), l1.tool_prefix.clone()])?);
        }
        let hits = Array::new();
        for p in &ps {
            hits.push(&obj(&[
                ("pins", g.c("pinHits", &[get(p, "trace"), get(&lo, "pins"), get(&x, "keep")])?),
                ("holes", g.c("pinHits", &[get(p, "trace"), get(&x, "hl"), get(&x, "keep")])?),
            ]));
        }
        Ok(obj(&[("errs", errs), ("secs", sc.into()), ("parts", ps.iter().collect::<Array>().into()), ("hits", hits.into())]))
    })
    .into_js_value();
    let l1 = l.clone();
    let show = Closure::<dyn Fn(JsValue, JsValue) -> R<()>>::new(move |r: JsValue, x: JsValue| shown(&l1, &r, &x)).into_js_value();
    let usable = Closure::<dyn Fn(JsValue) -> bool>::new(|r: JsValue| {
        let a = |k: &str| Array::is_array(&get(&r, k));
        a("errs") && a("secs") && a("parts") && len(&get(&r, "parts")) == len(&get(&r, "secs")) && a("hits") && len(&get(&r, "hits")) == len(&get(&r, "parts"))
    })
    .into_js_value();
    *l.calc.borrow_mut() = g.c("dialogCalc", &["long_board".into(), args, ts, show, obj(&[("usable", usable)])])?;
    // Fenster (long.rs)
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("long-overlay")) {
        e.remove();
    }
    let texts = Object::new();
    let keys = items(&g.c("keysWithPrefix", &["long.".into()])?)?;
    for k in ["dlg.close", "c3d.load", "c3d.save"] {
        keys.push(&k.into());
    }
    for k in keys.iter() {
        Reflect::set(&texts, &k, &g.c("t", &[k.clone()])?)?;
    }
    crate::long::open_long_board(&stringify(&texts.into())?, window_host(&l))?;
    refresh(&l)
}

/// host: { t, ascii, tMm, keysWithPrefix, state, isMill, rotary, twoSidedOn, bedSizeMm, getTools, DEFAULT_PLUNGE, toolForShape,
/// cutDiameter, toolNumber, probeSettings, extraOps, generateGcode, generateGcodeFull, spindleCode, toolChangeGcode, postCtx,
/// loadGcodeFromText, withPost, postedText, postFileName, postExtensions, unsupported, cutBounds, holeLines, pinHits, sections,
/// splitProgram, checkLong, dialogCalc, smallStart, save, writeFile }
#[wasm_bindgen]
pub fn long_board_open(host: JsValue, log: JsValue) -> Promise {
    wasm_bindgen_futures::future_to_promise(async move {
        open(G(host), log).await?;
        Ok(JsValue::UNDEFINED)
    })
}
