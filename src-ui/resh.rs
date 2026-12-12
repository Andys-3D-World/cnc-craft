//! „JOB FORTSETZEN“: ABLAUF DES FENSTERS IN RUST – vorher src/ui/resumeDialog.ts.
//!
//! Startzeile wählen (Zahl, Form/Ebene aus der Liste oder „kurz vor dem Abbruch“), Vorspann ansehen, starten.
//! Die Simulation springt beim Ändern an die Stelle (Ereignis "cnc-sim-seek-line").
//! „Kurz vor dem Abbruch“: GRBL bestätigt Zeilen schon, wenn sie im Puffer liegen (bis ~15 Bewegungen) – die bestätigte
//! Zeile liegt also hinter der echten Stelle. Deshalb ein paar Zeilen früher anfangen.
//! Gestartet wird NUR über „Fortsetzen“ und die Rückfrage danach; den Start selbst macht weiter `startStreaming` (host).
//! Den Vorspann baut jobresume.rs (host `resumeInRust`). Das Fenster zeichnet resw.rs (Namen nur als Text).
//! host: t, streamState, isLathe, getMachineMode, machine, resumeInRust, startStreaming, confirm.
use crate::edcmd::{aw, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Object, Promise};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// so viele Zeilen vor der zuletzt bestätigten Zeile beginnen
const BACK: f64 = 20.0;

fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}
fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}
fn js_round(x: f64) -> f64 {
    let r = x.ceil();
    if r - 0.5 > x {
        r - 1.0
    } else {
        r
    }
}
fn gfn(name: &str, v: &JsValue) -> f64 {
    jnum(&crate::edcmd::global_fn(name).call1(&JsValue::NULL, v).unwrap_or(JsValue::UNDEFINED))
}
/// `String(n)` einer Zahl wie in JS
fn s(n: f64) -> JsValue {
    JsValue::from_str(&jstr(&n.into()))
}

struct Res {
    g: G,
    log: JsValue,
    st: JsValue,
    near: f64,
    line: Cell<f64>,
    run: Cell<u32>,
    open: Cell<bool>,
    tell: RefCell<JsValue>,
}
impl Res {
    fn show(&self, kv: &[(&str, JsValue)]) -> R<()> {
        let cb = self.tell.borrow().clone();
        let json = stringify(&obj(kv))?;
        if cb.is_function() {
            fcall(&cb, &JsValue::NULL, &[json.into()], "tell")?;
        }
        Ok(())
    }
    fn marks(&self) -> R<Array> {
        items(&pget(&self.st, "marks")?)
    }
    fn total(&self) -> R<f64> {
        Ok(jnum(&pget(&self.st, "totalLines")?))
    }
    fn close(&self) {
        self.open.set(false);
        crate::resw::close_resume();
    }
}

async fn update(c: Rc<Res>) -> R<()> {
    let g = &c.g;
    let line = c.line.get();
    let mut mark = JsValue::from("");
    for m in c.marks()?.iter() {
        if pget(&m, "line")? == JsValue::from(line) {
            mark = s(line);
            break;
        }
    }
    // „Fortsetzen“ erst, wenn der Vorspann zur gewählten Zeile da ist
    c.show(&[("line", s(line + 1.0)), ("mark", mark), ("okOff", true.into())])?;
    let mode = g.c("getMachineMode", &[])?;
    let m = g.v("machine");
    let wcs = if pget(&m, "protocol")? == JsValue::from("grbl") { pget(&m, "wcs")? } else { "".into() };
    c.run.set(c.run.get() + 1);
    let (my, at) = (c.run.get(), line);
    let r: R<Option<()>> = async {
        // in der App baut Rust den Vorspann (jobresume.rs), sonst das Fenster – derselbe wie beim Start
        let p = aw(g.c("resumeInRust", &[pget(&c.st, "loadedLines")?, at.into(), mode, wcs])?).await?;
        if my != c.run.get() || !c.open.get() {
            return Ok(None);
        }
        let mut w: Vec<String> = vec![];
        let note = pget(&p, "toolNote")?;
        if note.is_truthy() {
            w.push(jstr(&g.tw("res.toolNote", &[("note", note)])?));
        }
        let pos = pget(&p, "pos")?;
        if pget(&pos, "x")?.is_null() || pget(&pos, "y")?.is_null() {
            w.push(jstr(&g.t("res.noPos")?));
        }
        let rest = pget(&p, "rest")?;
        let lines = Array::new();
        for x in items(&crate::spindlew::resume_pre(&pget(&p, "pre")?))?.iter() {
            lines.push(&x);
        }
        lines.push(&format!("→ {}", jstr(&at_or_undef(&rest, 0)?)).into());
        for x in items(&mc(&rest, "slice", &[1.into(), 3.into()])?)?.iter() {
            lines.push(&x);
        }
        lines.push(&"…".into());
        let pre = mc(&lines, "join", &["\n".into()])?;
        c.show(&[("pre", pre), ("warn", w.join(" ").into()), ("okOff", false.into())])?;
        Ok(Some(()))
    }
    .await;
    match r {
        Ok(None) => return Ok(()),
        Ok(Some(())) => {}
        Err(e) => {
            if my != c.run.get() || !c.open.get() {
                return Ok(());
            }
            let msg = get(&e, "message");
            let warn = if msg.is_truthy() { msg } else { jstr(&e).into() };
            c.show(&[("pre", "".into()), ("warn", warn), ("okOff", true.into())])?;
        }
    }
    // window.dispatchEvent(new CustomEvent("cnc-sim-seek-line", { detail: { line } }))
    let detail = obj(&[("line", c.line.get().into())]);
    let ce = crate::edcmd::global_fn("CustomEvent");
    let ev = js_sys::Reflect::construct(&ce, &Array::of2(&"cnc-sim-seek-line".into(), &obj(&[("detail", detail)])))?;
    web_sys::window().unwrap().dispatch_event(ev.unchecked_ref())?;
    Ok(())
}
/// `a[i]` (auch bei Nicht-Feldern wie in JS: undefined)
fn at_or_undef(a: &JsValue, i: u32) -> R<JsValue> {
    if a.is_null() || a.is_undefined() {
        return Err(terr("Cannot read properties of undefined (reading '0')"));
    }
    Ok(js_sys::Reflect::get_u32(a, i)?)
}
fn kick(c: &Rc<Res>) {
    let _ = crate::edcmd::go(update(c.clone()));
}
fn set_line(c: &Rc<Res>, n: f64) -> R<()> {
    c.line.set(jmin(c.total()? - 1.0, jmax(1.0, js_round(n))));
    kick(c);
    Ok(())
}

/// Fenster „Job fortsetzen“ öffnen. start_line: gewünschte Startzeile (0-basiert) oder undefined
#[wasm_bindgen]
pub fn resume_open(host: JsValue, log: JsValue, start_line: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let lg = |m: JsValue| fcall(&log, &JsValue::NULL, &[m], "log").map(|_| ());
    if g.c("isLathe", &[])?.is_truthy() {
        return lg(g.t("lathe.noResume")?);
    }
    let st = g.v("streamState");
    if !pget(&st, "totalLines")?.is_truthy() {
        return lg(g.t("stream.noGcode")?);
    }
    if pget(&st, "isRunning")?.is_truthy() {
        return lg(g.t("stream.alreadyRunning")?);
    }
    let abort = jnum(&pget(&st, "abortLine")?);
    let near = if abort > 0.0 { jmax(1.0, abort - BACK) } else { -1.0 };
    let total = jnum(&pget(&st, "totalLines")?);
    let want = if start_line.is_null() || start_line.is_undefined() {
        if near > 0.0 {
            near
        } else {
            1.0
        }
    } else {
        jnum(&start_line)
    };
    let line = jmin(total - 1.0, jmax(1.0, want));
    // Fenster aus src-ui/resw.rs
    let texts: JsValue = Object::new().into();
    for k in ["res.title", "res.line", "res.mark", "res.preTitle", "res.hint", "res.go", "dlg.cancel"] {
        set(&texts, k, g.t(k)?);
    }
    let texts = stringify(&texts)?;
    let mut job = jstr(&g.tw("res.job", &[("name", pget(&st, "label")?), ("n", pget(&st, "totalLines")?)])?);
    if abort > 0.0 {
        job += &format!(" {}", jstr(&g.tw("res.abortedAt", &[("n", pget(&st, "abortLine")?)])?));
    }
    let marks = Array::new();
    for m in items(&pget(&st, "marks")?)?.iter() {
        let ml = pget(&m, "line")?;
        if jnum(&ml) > 0.0 {
            let label = format!("{} · {}", jstr(&g.tw("res.lineShort", &[("n", &ml + &JsValue::from(1))])?), jstr(&pget(&m, "label")?));
            marks.push(&obj(&[("v", jstr(&ml).into()), ("label", label.into())]));
        }
    }
    let near_t = if near > 0.0 { g.tw("res.near", &[("n", (near + 1.0).into())])? } else { JsValue::NULL };
    let data = stringify(&obj(&[("total", pget(&st, "totalLines")?), ("near", near_t), ("job", job.into()), ("marks", marks.into())]))?;
    let c = Rc::new(Res {
        g,
        log,
        st,
        near,
        line: Cell::new(line),
        run: Cell::new(0),
        open: Cell::new(true),
        tell: RefCell::new(JsValue::UNDEFINED),
    });
    // wie bisher erst nach dem Laden des Rust-Teils (ein Schritt später)
    let _ = crate::edcmd::go(async move {
        JsFuture::from(Promise::resolve(&JsValue::UNDEFINED)).await?;
        let c1 = c.clone();
        let bind = Closure::<dyn Fn(JsValue)>::new(move |cb: JsValue| *c1.tell.borrow_mut() = cb).into_js_value();
        let c1 = c.clone();
        let line_in = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |v: JsValue| {
            let f = gfn("parseFloat", &v);
            let n = if f.is_nan() || f == 0.0 { 2.0 } else { f };
            set_line(&c1, n - 1.0)
        })
        .into_js_value();
        let c1 = c.clone();
        let mark_in = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |v: JsValue| {
            if v.is_truthy() {
                let n = jnum(&crate::edcmd::global_fn("parseInt").call2(&JsValue::NULL, &v, &10.into())?);
                set_line(&c1, n)?;
            }
            Ok(())
        })
        .into_js_value();
        let c1 = c.clone();
        let near_in = Closure::<dyn Fn() -> R<()>>::new(move || set_line(&c1, c1.near)).into_js_value();
        let c1 = c.clone();
        let close = Closure::<dyn Fn()>::new(move || c1.close()).into_js_value();
        let c1 = c.clone();
        let ok = Closure::<dyn Fn() -> R<()>>::new(move || {
            let g = &c1.g;
            let q = g.tw("res.confirm", &[("n", (c1.line.get() + 1.0).into())])?;
            if !g.c("confirm", &[q])?.is_truthy() {
                return Ok(());
            }
            c1.close();
            // Start nur hier: nach Klick auf „Fortsetzen“ und Ja in der Rückfrage
            let h = g.0.clone();
            let connected = Closure::<dyn Fn() -> JsValue>::new(move || get(&get(&h, "machine"), "connected")).into_js_value();
            g.c("startStreaming", &[connected, c1.log.clone(), c1.line.get().into()])?;
            Ok(())
        })
        .into_js_value();
        let host = obj(&[("bind", bind), ("line", line_in), ("mark", mark_in), ("near", near_in), ("ok", ok), ("close", close)]);
        crate::resw::open_resume(&texts, &data, host)?;
        kick(&c);
        Ok(())
    });
    Ok(())
}
