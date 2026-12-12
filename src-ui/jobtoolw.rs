//! AUFTRAG-WERKZEUGE – ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/jobTools.ts`:
//! - ▢ Rahmen abfahren: Bereich des Auftrags (job_bounds) mit ausgeschaltetem Laser einmal umfahren
//! - ⌖ Auftrag hier starten: Bezugspunkt wählen, dann wird nur der Nullpunkt gesetzt (G10 L20)
//! - 💾 .rd speichern, 📋 Einrichteblatt
//! Was sendet oder fährt (`sendAndWait`), der G-Code des Auftrags, Dateidialog und .rd-Export bleiben im TypeScript
//! und werden über `host` gerufen. Rust entscheidet, ob und was gesendet wird – mit denselben Prüfungen wie vorher
//! (verbunden, nichts läuft, noch einmal nach dem Warten auf den G-Code).
use js_sys::{Array, Function, Object, Promise, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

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
/// String(v) wie im TypeScript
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
async fn wait(p: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(Promise::resolve(&p)).await
}
/// (Math.round(v * 100) / 100).toFixed(2)
fn r2(v: f64) -> String {
    let x = js_sys::Math::round(v * 100.0) / 100.0;
    js_sys::Number::from(x).to_fixed(2).map(|s| String::from(s)).unwrap_or_default()
}
fn local_get(key: &str) -> Option<String> {
    let ls = Reflect::get(&js_sys::global(), &"localStorage".into()).ok()?;
    mtry(&ls, "getItem", &[key.into()]).ok()?.as_string()
}
fn local_set(key: &str, v: &str) {
    if let Ok(ls) = Reflect::get(&js_sys::global(), &"localStorage".into()) {
        let _ = mtry(&ls, "setItem", &[key.into(), v.into()]);
    }
}

const JOB_ANCHOR_KEY: &str = "cnc_craft_job_anchor";
const ANCHORS: [&str; 9] = ["tl", "tc", "tr", "ml", "mc", "mr", "bl", "bc", "br"];

// ---------------------------------------------------------------------------------------------------------------------
// Bereich, in dem wirklich gearbeitet wird

#[derive(Clone, Copy)]
struct Bounds {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

/// Wörter einer Zeile wie /([A-Z])\s*([-+]?\d*\.?\d+)/g
fn words(line: &str) -> Vec<(char, f64)> {
    let c: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_uppercase() {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < c.len() && is_js_space(c[j]) {
            j += 1;
        }
        let start = j;
        if j < c.len() && (c[j] == '-' || c[j] == '+') {
            j += 1;
        }
        let int0 = j;
        while j < c.len() && c[j].is_ascii_digit() {
            j += 1;
        }
        let int_end = j;
        let mut end = None;
        if j < c.len() && c[j] == '.' && j + 1 < c.len() && c[j + 1].is_ascii_digit() {
            let mut k = j + 1;
            while k < c.len() && c[k].is_ascii_digit() {
                k += 1;
            }
            end = Some(k);
        } else if int_end > int0 {
            end = Some(int_end);
        }
        match end {
            Some(e) => {
                let s: String = c[start..e].iter().collect();
                out.push((c[i], js_sys::Number::parse_float(&s)));
                i = e;
            }
            None => i += 1,
        }
    }
    out
}
fn is_js_space(ch: char) -> bool {
    (ch.is_whitespace() && ch != '\u{85}') || ch == '\u{feff}'
}
/// .replace(/\([^)]*\)/g, "").replace(/;.*$/, "")
fn strip_comments(raw: &str) -> String {
    let mut s = String::new();
    let mut rest = raw;
    while let Some(p) = rest.find('(') {
        match rest[p..].find(')') {
            Some(q) => {
                s.push_str(&rest[..p]);
                rest = &rest[p + q + 1..];
            }
            None => break,
        }
    }
    s.push_str(rest);
    // ";.*$" ohne m-Schalter: „.“ endet an Zeilenumbrüchen, $ nur am Ende → nur ein ; in der letzten Zeile zählt
    if let Some(p) = s.find(';') {
        let tail = &s[p..];
        if !tail.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
            s.truncate(p);
        } else if let Some(last) = s.rfind(['\n', '\r', '\u{2028}', '\u{2029}']) {
            if let Some(q) = s[last..].find(';') {
                s.truncate(last + q);
            }
        }
    }
    s
}

fn bounds_of(lines: &[String], laser: bool) -> Option<Bounds> {
    let (mut x, mut y, mut abs, mut k, mut motion, mut on, mut s) = (0.0f64, 0.0f64, true, 1.0f64, 0.0f64, false, 0.0f64);
    let mut b: Option<Bounds> = None;
    let add = |b: &mut Option<Bounds>, px: f64, py: f64| match b {
        None => {
            *b = Some(Bounds {
                x0: px,
                y0: py,
                x1: px,
                y1: py,
            })
        }
        Some(v) => {
            v.x0 = js_sys::Math::min(v.x0, px);
            v.y0 = js_sys::Math::min(v.y0, py);
            v.x1 = js_sys::Math::max(v.x1, px);
            v.y1 = js_sys::Math::max(v.y1, py);
        }
    };
    for raw in lines {
        let line = strip_comments(raw).to_uppercase();
        let tr = line.trim_matches(is_js_space);
        if tr.is_empty() || tr.starts_with('$') {
            continue;
        }
        let mut w: std::collections::HashMap<char, f64> = std::collections::HashMap::new();
        let mut gs: Vec<f64> = Vec::new();
        for (l, v) in words(&line) {
            if l == 'G' {
                gs.push(v);
            } else {
                w.insert(l, v);
            }
        }
        for &g in &gs {
            if g == 0.0 || g == 1.0 || g == 2.0 || g == 3.0 {
                motion = g;
            } else if g == 90.0 {
                abs = true;
            } else if g == 91.0 {
                abs = false;
            } else if g == 20.0 {
                k = 25.4;
            } else if g == 21.0 {
                k = 1.0;
            }
        }
        if let Some(&m) = w.get(&'M') {
            if m == 3.0 || m == 4.0 {
                on = true;
            } else if m == 5.0 {
                on = false;
            }
        }
        if let Some(&v) = w.get(&'S') {
            s = v;
        }
        if gs.iter().any(|&g| g == 4.0 || g == 10.0 || g == 92.0 || g == 28.0 || g == 53.0) {
            continue;
        }
        if !w.contains_key(&'X') && !w.contains_key(&'Y') {
            continue;
        }
        let tx = match w.get(&'X') {
            Some(&v) => {
                if abs {
                    v * k
                } else {
                    x + v * k
                }
            }
            None => x,
        };
        let ty = match w.get(&'Y') {
            Some(&v) => {
                if abs {
                    v * k
                } else {
                    y + v * k
                }
            }
            None => y,
        };
        let working = motion != 0.0 && (!laser || (on && s > 0.0));
        if working {
            add(&mut b, x, y);
            add(&mut b, tx, ty);
            if (motion == 2.0 || motion == 3.0) && (w.contains_key(&'I') || w.contains_key(&'J')) {
                // (w.I || 0): NaN und 0 zählen als 0
                let iv = w.get(&'I').copied().filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(0.0);
                let jv = w.get(&'J').copied().filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(0.0);
                let cx = x + iv * k;
                let cy = y + jv * k;
                let r = js_sys::Math::hypot(x - cx, y - cy);
                add(&mut b, cx - r, cy - r);
                add(&mut b, cx + r, cy + r);
            }
        }
        x = tx;
        y = ty;
    }
    b
}

fn lines_of(v: &JsValue) -> Vec<String> {
    Array::from(v).iter().map(|x| jstr(&x)).collect()
}
fn bounds_js(b: &Bounds) -> JsValue {
    obj(&[("x0", b.x0.into()), ("y0", b.y0.into()), ("x1", b.x1.into()), ("y1", b.y1.into())])
}

/// Wie `jobBounds(lines, laser)` im TypeScript: { x0, y0, x1, y1 } oder null
#[wasm_bindgen]
pub fn job_bounds(lines: &JsValue, laser: bool) -> JsValue {
    bounds_of(&lines_of(lines), laser).map(|b| bounds_js(&b)).unwrap_or(JsValue::NULL)
}

// ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone)]
struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
        mtry(&self.0, name, args)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]).unwrap_or(JsValue::UNDEFINED))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), obj(v)]).unwrap_or(JsValue::UNDEFINED))
    }
    fn log(&self, s: &JsValue) {
        let _ = self.call("log", &[s.clone()]);
    }
    fn logs(&self, s: &str) {
        self.log(&s.into());
    }
    fn m(&self) -> JsValue {
        get(&self.0, "machine")
    }
    fn yes(&self, name: &str) -> bool {
        self.call(name, &[]).map(|v| v.is_truthy()).unwrap_or(false)
    }
    fn connected(&self) -> bool {
        get(&self.m(), "connected").is_truthy()
    }
    fn job_active(&self) -> bool {
        get(&get(&self.m(), "job"), "active").is_truthy()
    }
    fn protocol(&self) -> JsValue {
        get(&self.m(), "protocol")
    }
    async fn send(&self, cmd: &str, ms: f64) -> Result<bool, JsValue> {
        let p = self.call("sendAndWait", &[cmd.into(), ms.into(), true.into()])?;
        Ok(get(&wait(p).await?, "ok").is_truthy())
    }
    /// { lines, label, made, none } – der geladene Job, sonst der G-Code der Zeichnung
    async fn current(&self) -> Result<JsValue, JsValue> {
        let p = self.call("currentLines", &[])?;
        wait(p).await
    }
}

async fn frame(h: Host) -> Result<JsValue, JsValue> {
    if h.yes("isLathe") {
        h.logs(&h.t("lathe.noMove"));
        return Ok(JsValue::UNDEFINED);
    }
    if !h.connected() {
        h.logs(&h.t("conn.connectFirst"));
        return Ok(JsValue::UNDEFINED);
    }
    if !h.yes("canCommand") {
        h.logs(&h.t("m.why.job running"));
        return Ok(JsValue::UNDEFINED);
    }
    let job = h.current().await?;
    let none = get(&job, "none");
    if none.is_truthy() {
        h.log(&none);
        return Ok(JsValue::UNDEFINED);
    }
    // während des Wartens auf den G-Code kann sich die Lage geändert haben: noch einmal fragen, bevor sich etwas bewegt
    if !h.connected() {
        h.logs(&h.t("conn.connectFirst"));
        return Ok(JsValue::UNDEFINED);
    }
    if !h.yes("canCommand") {
        h.logs(&h.t("m.why.job running"));
        return Ok(JsValue::UNDEFINED);
    }
    let Some(b) = bounds_of(&lines_of(&get(&job, "lines")), true) else {
        h.logs(&h.t("frame.empty"));
        return Ok(JsValue::UNDEFINED);
    };
    h.logs(&h.tv(
        "frame.start",
        &[
            ("w", r2(b.x1 - b.x0).into()),
            ("h", r2(b.y1 - b.y0).into()),
            ("label", get(&job, "label")),
        ],
    ));
    let proto = h.protocol();
    if proto == JsValue::from_str("grbl") {
        // Umrichter am Kühlmittel-Ausgang (Fräse, spindlestart.rs): auch M9, sonst läuft die Spindel weiter
        if crate::spindlew::is_mill() && crate::spindlew::mill_spin().m8 {
            h.send("M9", 4000.0).await?;
        }
        h.send("M5", 4000.0).await?;
    }
    // Drehachse an eigener A-Achse: die Querachse gehört nicht zum Teil → nur entlang der Drehachse fahren
    let rot = get(&h.0, "rotary");
    let a_axis = get(&rot, "on").is_truthy() && get(&rot, "axis") == JsValue::from_str("a") && !h.yes("isPlasma") && !h.yes("isLathe");
    let along_y = get(&rot, "along") == JsValue::from_str("y");
    let pts: Vec<(f64, f64)> = if !a_axis {
        vec![(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1), (b.x0, b.y0)]
    } else if along_y {
        vec![(0.0, b.y0), (0.0, b.y1), (0.0, b.y0)]
    } else {
        vec![(b.x0, 0.0), (b.x1, 0.0), (b.x0, 0.0)]
    };
    let slow = proto == JsValue::from_str("ruida") || proto == JsValue::from_str("k40");
    for (px, py) in pts {
        // G21: Rahmen ist in mm gerechnet – ein Zoll-Job (G20) davor lässt die Maschine sonst in Zoll
        let cmd = if !a_axis {
            format!("G21 G90 G0 X{} Y{}", r2(px), r2(py))
        } else if along_y {
            format!("G21 G90 G0 Y{}", r2(py))
        } else {
            format!("G21 G90 G0 X{}", r2(px))
        };
        if !h.send(&cmd, if slow { 40000.0 } else { 8000.0 }).await? {
            h.logs(&h.t("frame.failed"));
            return Ok(JsValue::UNDEFINED);
        }
    }
    h.logs(&h.t("frame.done"));
    Ok(JsValue::UNDEFINED)
}

/// Bezugspunkt auf dem Rahmen (wie anchorPoint in jobOrigin.ts)
fn anchor_point(b: &Bounds, a: &str) -> (f64, f64) {
    let c: Vec<char> = a.chars().collect();
    let x = if c[1] == 'l' {
        b.x0
    } else if c[1] == 'r' {
        b.x1
    } else {
        (b.x0 + b.x1) / 2.0
    };
    let y = if c[0] == 'b' {
        b.y0
    } else if c[0] == 't' {
        b.y1
    } else {
        (b.y0 + b.y1) / 2.0
    };
    (x, y)
}
fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

async fn here(h: Host) -> Result<JsValue, JsValue> {
    let done = Ok(JsValue::UNDEFINED);
    if h.yes("isLathe") {
        h.logs(&h.t("lathe.noMove"));
        return done;
    }
    if !h.connected() {
        h.logs(&h.t("conn.connectFirst"));
        return done;
    }
    if h.protocol() != JsValue::from_str("grbl") {
        h.logs(&h.t("jobhere.grblOnly"));
        return done;
    }
    if get(&get(&h.0, "rotary"), "on").is_truthy() {
        h.logs(&h.t("jobhere.noRotary"));
        return done;
    }
    if !h.yes("canCommand") || h.job_active() {
        h.logs(&h.t("m.why.job running"));
        return done;
    }
    // Zweiseitig, Rückseite: X/Y-Null bleibt von der Vorderseite – ein neuer Nullpunkt würde die Seiten gegeneinander verschieben
    if h.yes("backSide") {
        h.logs(&h.t("two.jobHereBack"));
        return done;
    }
    let job = h.current().await?;
    let none = get(&job, "none");
    if none.is_truthy() {
        h.log(&none);
        return done;
    }
    if !h.connected() {
        h.logs(&h.t("conn.connectFirst"));
        return done;
    }
    if !h.yes("canCommand") || h.job_active() {
        h.logs(&h.t("m.why.job running"));
        return done;
    }
    let laser = h.yes("isLaser");
    let Some(b) = bounds_of(&lines_of(&get(&job, "lines")), laser) else {
        h.logs(&h.t("frame.empty"));
        return done;
    };
    let anchor = Rc::new(RefCell::new(
        local_get(JOB_ANCHOR_KEY)
            .filter(|v| ANCHORS.contains(&v.as_str()))
            .unwrap_or_else(|| "bl".to_string()),
    ));
    let label = get(&job, "label");
    let (w, hh) = (r2(b.x1 - b.x0), r2(b.y1 - b.y0));
    let note = h.t(if laser { "jobhere.note" } else { "jobhere.noteOther" });
    let anchor_t = h.t("jobhere.anchor");
    let picks: String = ANCHORS
        .iter()
        .map(|a| {
            format!(
                "<button type=\"button\" class=\"jh-pick\" data-a=\"{a}\" aria-label=\"{a}\" style=\"width:28px;height:28px;padding:0;border-radius:5px;cursor:pointer;font-size:0.6rem;\">●</button>"
            )
        })
        .collect();
    let body = format!(
        "\n      <div style=\"font-size:0.8rem;color:var(--text-muted);\">{}</div>\n      <div style=\"{}\">{}\n        <div style=\"display:grid;grid-template-columns:repeat(3,28px);gap:4px;padding:5px;border:1px dashed var(--border-color);border-radius:6px;\">\n          {}\n        </div></div>\n      <div style=\"font-size:0.78rem;color:var(--text-muted);\">{}</div>",
        h.tv("jobhere.hint", &[("w", w.clone().into()), ("h", hh.clone().into()), ("label", esc_html(&jstr(&label)).into())]),
        jstr(&get(&h.0, "rowCss")),
        anchor_t,
        picks,
        note
    );
    let anchors_js: Array = ANCHORS.iter().map(|a| JsValue::from_str(a)).collect();
    let rust = obj(&[
        ("body", "jobHere".into()),
        (
            "data",
            obj(&[
                (
                    "hint",
                    h.tv("jobhere.hint", &[("w", w.into()), ("h", hh.into()), ("label", label.clone())])
                        .into(),
                ),
                ("anchor", anchor_t.clone().into()),
                ("note", note.clone().into()),
                ("anchors", anchors_js.into()),
            ]),
        ),
    ]);

    // Auswahl zeigen und Ausdehnung ab dem Kopf melden
    let on_change = {
        let (h, anchor) = (h.clone(), anchor.clone());
        Closure::<dyn FnMut(JsValue)>::new(move |p: JsValue| {
            let a = anchor.borrow().clone();
            let el = get(&p, "el");
            if let Ok(list) = mtry(&el, "querySelectorAll", &[".jh-pick".into()]) {
                for x in Array::from(&list).iter() {
                    let on = jstr(&get(&get(&x, "dataset"), "a")) == a;
                    let st = get(&x, "style");
                    set(
                        &st,
                        "border",
                        &format!("1px solid {}", if on { "var(--accent-color)" } else { "var(--border-color)" }).into(),
                    );
                    set(&st, "background", &(if on { "var(--accent-color)" } else { "transparent" }).into());
                    set(&st, "color", &(if on { "#fff" } else { "var(--text-muted)" }).into());
                }
            }
            let (px, py) = anchor_point(&b, &a);
            let text = h.tv(
                "jobhere.info",
                &[
                    ("l", r2(px - b.x0).into()),
                    ("r", r2(b.x1 - px).into()),
                    ("d", r2(py - b.y0).into()),
                    ("u", r2(b.y1 - py).into()),
                ],
            );
            let _ = mtry(&p, "info", &[text.into()]);
        })
        .into_js_value()
    };
    // OK: noch einmal prüfen, dann nur den Nullpunkt setzen (G10 L20 – keine Bewegung)
    let on_ok = {
        let (h, anchor) = (h.clone(), anchor.clone());
        Closure::<dyn FnMut(JsValue) -> Promise>::new(move |p: JsValue| {
            let (h, a) = (h.clone(), anchor.borrow().clone());
            future_to_promise(async move {
                let st = get(&get(&h.m(), "status"), "state");
                if !h.yes("canCommand") || h.job_active() || (st.is_truthy() && st != JsValue::from_str("Idle")) {
                    let s = if st.is_truthy() { jstr(&st) } else { String::new() };
                    let text = h.tv("m.jogNotIdle", &[("s", jstr(&h.call("esc", &[s.into()])?).into())]);
                    mtry(&p, "info", &[text.into(), true.into()])?;
                    return Ok(false.into());
                }
                local_set(JOB_ANCHOR_KEY, &a);
                let cmd = jstr(&h.call("hereCmd", &[bounds_js(&b), a.into()])?);
                if !h.send(&cmd, 4000.0).await? {
                    mtry(&p, "info", &[h.t("jobhere.failed").into(), true.into()])?;
                    return Ok(false.into());
                }
                h.logs(&h.t(if laser { "jobhere.done" } else { "jobhere.doneOther" }));
                Ok(JsValue::UNDEFINED)
            })
        })
        .into_js_value()
    };
    let opts = obj(&[
        ("id", "job-here-panel".into()),
        ("ico", "jobHere".into()),
        ("title", h.t("jobhere.title").into()),
        ("ok", format!("✔ {}", h.t("jobhere.run")).into()),
        ("redraw", get(&h.0, "redraw")),
        ("body", body.into()),
        ("rust", rust),
        ("onChange", on_change),
        ("onOk", on_ok),
    ]);
    let panel = h.call("openToolPanel", &[opts])?;
    let el = get(&panel, "el");
    let list = mtry(&el, "querySelectorAll", &[".jh-pick".into()])?;
    for x in Array::from(&list).iter() {
        let (anchor, el, x2) = (anchor.clone(), el.clone(), x.clone());
        let f = Closure::<dyn FnMut()>::new(move || {
            *anchor.borrow_mut() = jstr(&get(&get(&x2, "dataset"), "a"));
            if let Ok(ev) = Reflect::construct(&global_fn("Event"), &Array::of1(&"change".into())) {
                let _ = mtry(&el, "dispatchEvent", &[ev]);
            }
        });
        mtry(&x, "addEventListener", &["click".into(), f.as_ref().clone()])?;
        f.forget();
    }
    done
}

async fn save_rd(h: Host) -> Result<JsValue, JsValue> {
    let job = h.current().await?;
    let none = get(&job, "none");
    if none.is_truthy() {
        h.log(&none);
        return Ok(JsValue::UNDEFINED);
    }
    let made = get(&job, "made");
    if made.is_truthy() {
        let warn = h.t("log.warning");
        for w in Array::from(&get(&made, "warnings")).iter() {
            h.logs(&format!("{} {}", warn, jstr(&w)));
        }
        for n in Array::from(&get(&made, "notes")).iter() {
            h.log(&n);
        }
    }
    let r: Result<(), JsValue> = async {
        let filters = Array::of1(&obj(&[
            ("name", "Ruida (.rd)".into()),
            ("extensions", Array::of1(&"rd".into()).into()),
        ]));
        let p = h.call(
            "save",
            &[obj(&[
                ("title", h.t("rd.save").into()),
                ("defaultPath", "cnc-craft.rd".into()),
                ("filters", filters.into()),
            ])],
        )?;
        let path = wait(p).await?;
        if !path.is_truthy() {
            return Ok(());
        }
        let info = wait(h.call("exportRd", &[get(&job, "lines"), path.clone()])?).await?;
        h.logs(&h.tv(
            "rd.saved",
            &[
                ("p", path),
                ("parts", get(&info, "parts")),
                ("w", r2(num(&get(&info, "w"))).into()),
                ("h", r2(num(&get(&info, "h"))).into()),
            ],
        ));
        Ok(())
    }
    .await;
    if let Err(e) = r {
        let es = jstr(&e);
        let k = format!("m.why.{es}");
        let tk = h.t(&k);
        h.logs(&h.tv("rd.failed", &[("e", (if tk != k { tk } else { es }).into())]));
    }
    Ok(JsValue::UNDEFINED)
}

#[wasm_bindgen]
pub fn job_frame(host: JsValue) -> Promise {
    future_to_promise(frame(Host(host)))
}
#[wasm_bindgen]
pub fn job_here(host: JsValue) -> Promise {
    future_to_promise(here(Host(host)))
}
#[wasm_bindgen]
pub fn job_save_rd(host: JsValue) -> Promise {
    future_to_promise(save_rd(Host(host)))
}

/// Knöpfe im Reiter „Maschine“/„Laser“ verbinden (wie initJobTools)
#[wasm_bindgen]
pub fn job_tools_init(host: JsValue) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let bind = |id: &str, f: Box<dyn Fn(JsValue)>| {
        if let Some(el) = doc.get_element_by_id(id) {
            let h = host.clone();
            let c = Closure::<dyn FnMut()>::new(move || f(h.clone()));
            let _ = el.add_event_listener_with_callback("click", c.as_ref().unchecked_ref());
            c.forget();
        }
    };
    bind("btn-job-frame", Box::new(|h| drop(job_frame(h))));
    bind("btn-job-here", Box::new(|h| drop(job_here(h))));
    bind("btn-save-rd", Box::new(|h| drop(job_save_rd(h))));
    bind(
        "btn-setup-sheet",
        Box::new(|h| {
            let _ = mtry(&h, "openSetupSheet", &[]);
        }),
    );
}
