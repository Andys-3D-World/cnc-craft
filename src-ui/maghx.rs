//! WERKZEUGMAGAZIN: ABLAUF DES FENSTERS IN RUST – vorher src/ui/magazineDialog.ts.
//!
//! Was das Fenster (magw.rs) zeigt, Eingaben übernehmen (Ausgänge, Zahlen, Plätze), „Hier“ (Position übernehmen),
//! Plätze löschen/anfügen, Spindel-Inhalt, Holen/Ablegen/Anschauen. Bewegt wird die Maschine nur über atcManual
//! (toolChange.ts); vorher schließt das Fenster, damit oben „Stopp“ frei ist. Gespeichert wird über magazine.rs
//! (rustOnly "magazine_forget") und saveMagazine.
//! host: t, keysWithPrefix, rustOnly, machine, MACHINE_EVENT, getTools, toolLabel, insertRackZone, drawingZero,
//! cleanOutput, MAX_SLOTS, rackBox, rackRules, magazine, MAGAZINE_CHANGED, saveMagazine, atcBlocked, atcManual,
//! onToolChange, toolChangeBusy, confirmSpindle, spindleKnown, spindleText, reportsInches, isMill.
use crate::edcmd::{aw, doc, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Object, Promise, Reflect, JSON};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

struct Ctx {
    g: G,
    log: JsValue,
}
type Paint = Rc<dyn Fn() -> R<()>>;
thread_local! {
    static LISTENING: Cell<bool> = const { Cell::new(false) };
    static PAINT: RefCell<Option<Paint>> = const { RefCell::new(None) };
}
fn paint_open() -> R<()> {
    let p = PAINT.with(|p| p.borrow().clone());
    match p {
        Some(f) => f(),
        None => Ok(()),
    }
}
fn lg(c: &Ctx, m: JsValue) -> R<()> {
    fcall(&c.log, &JsValue::NULL, &[m], "log").map(|_| ())
}
fn spread(v: &JsValue) -> JsValue {
    Object::assign(&Object::new(), &Object::from(v.clone())).into()
}
/// `JSON.parse(JSON.stringify(v))`
fn json_copy(v: &JsValue) -> R<JsValue> {
    let s: JsValue = JSON::stringify(v)?.into();
    JSON::parse(&jstr(&s))
}
fn parse_float(v: &JsValue) -> f64 {
    jnum(&crate::edcmd::global_fn("parseFloat").call1(&JsValue::NULL, v).unwrap_or(JsValue::UNDEFINED))
}
fn parse_int(v: &JsValue) -> f64 {
    jnum(&crate::edcmd::global_fn("parseInt").call2(&JsValue::NULL, v, &10.into()).unwrap_or(JsValue::UNDEFINED))
}
/// JS `x | 0`
fn to_int32(f: f64) -> i32 {
    if !f.is_finite() {
        return 0;
    }
    let m = f.trunc().rem_euclid(4294967296.0);
    (if m >= 2147483648.0 { m - 4294967296.0 } else { m }) as i32
}
fn busy_tc(c: &Ctx) -> R<bool> {
    Ok(c.g.c("toolChangeBusy", &[])?.is_truthy())
}

/// neuen Stand speichern – in Rust (magazine.rs als WebAssembly)
fn put(c: &Ctx, next: &JsValue) -> R<()> {
    let prev = c.g.c("magazine", &[])?;
    let raw = if next.is_null() || next.is_undefined() { JsValue::NULL } else { next.clone() };
    let args = obj(&[("prev", json_copy(&prev)?), ("raw", json_copy(&raw)?)]);
    let pick = Closure::<dyn Fn(JsValue) -> JsValue>::new(|x| x).into_js_value();
    let ok = Closure::<dyn Fn(JsValue) -> JsValue>::new(|x: JsValue| {
        (x.is_truthy() && x.is_object() && Array::is_array(&get(&x, "slots"))).into()
    })
    .into_js_value();
    let r = c.g.c("rustOnly", &["magazine_forget".into(), args, "magazineForget".into(), pick, ok])?;
    c.g.c("saveMagazine", &[r])?;
    Ok(())
}
fn busy_now(c: &Ctx) -> R<JsValue> {
    let a = c.g.c("toolChangeBusy", &[])?;
    if a.is_truthy() {
        return Ok(a);
    }
    pget(&pget(&c.g.v("machine"), "job")?, "active")
}
fn rack_state(c: &Ctx, m: &JsValue) -> R<(bool, JsValue)> {
    let g = &c.g;
    let b = if pget(m, "kind")? == JsValue::from("rack") { g.c("atcBlocked", &[])? } else { obj(&[("why", "".into()), ("n", 0.into())]) };
    let env = obj(&[("grbl", true.into()), ("firmware", "".into()), ("homed", true.into()), ("inches", false.into()), ("sensor", true.into())]);
    let p = pget(&g.c("rackRules", &[m.clone(), env])?, "problem")?;
    let (pw, bw) = (pget(&p, "why")?, pget(&b, "why")?);
    let warn = pw.is_truthy() || bw.is_truthy();
    let text = if pw.is_truthy() {
        format!("⚠ {}", jstr(&g.tw(&format!("mag.why.{}", jstr(&pw)), &[("n", pget(&p, "n")?)])?))
    } else if bw.is_truthy() {
        format!("⚠ {}", jstr(&g.tw(&format!("mag.why.{}", jstr(&bw)), &[("n", pget(&b, "n")?)])?))
    } else {
        format!("✔ {}", jstr(&g.t("mag.ready")?))
    };
    Ok((warn, text.into()))
}

// Bedienung: das Fenster gibt das Feld selbst (data-g / data-s, Zeile tr[data-n]); Werte über feld.value,
// damit die Zoll-Schicht (unitFields) wie bisher umrechnet
fn g_change(c: &Ctx, i: &JsValue, paint: &Paint) -> R<()> {
    let g = &c.g;
    if busy_tc(c)? {
        mc(i, "blur", &[])?;
        return paint();
    }
    let k = pget(&pget(i, "dataset")?, "g")?;
    let cur = spread(&g.c("magazine", &[])?);
    let ks = jstr(&k);
    let value = pget(i, "value")?;
    if ks == "open" || ks == "close" {
        let cl = g.c("cleanOutput", &[value.clone()])?;
        if mc(&value, "trim", &[])?.is_truthy() && !cl.is_truthy() {
            lg(c, g.t("mag.badOut")?)?;
        }
        Reflect::set(&cur, &k, &cl)?;
    } else if ks == "always" || ks == "auto" {
        Reflect::set(&cur, &k, &pget(i, "checked")?)?;
    } else if pget(i, "tagName")? == JsValue::from("SELECT") {
        Reflect::set(&cur, &k, &value)?;
    } else {
        let v = parse_float(&value);
        if v.is_finite() {
            Reflect::set(&cur, &k, &v.into())?;
        }
    }
    mc(i, "blur", &[])?;
    put(c, &cur)?;
    paint()
}
fn slot_change(c: &Ctx, n: &JsValue, f: impl Fn(JsValue) -> R<JsValue>, paint: &Paint) -> R<()> {
    if busy_tc(c)? {
        return paint();
    }
    let cur = c.g.c("magazine", &[])?;
    let slots = Array::new();
    for s in items(&pget(&cur, "slots")?)?.iter() {
        slots.push(&if pget(&s, "n")? == *n { f(spread(&s))? } else { s });
    }
    let next = spread(&cur);
    set(&next, "slots", slots);
    put(c, &next)?;
    paint()
}
fn s_change(c: &Ctx, i: &JsValue, paint: &Paint) -> R<()> {
    let tr = mc(i, "closest", &["tr[data-n]".into()])?;
    let n: JsValue = parse_int(&pget(&pget(&tr, "dataset")?, "n")?).into();
    let k = pget(&pget(i, "dataset")?, "s")?;
    mc(i, "blur", &[])?;
    if k == JsValue::from("toolId") {
        let i2 = i.clone();
        return slot_change(
            c,
            &n,
            move |s| {
                let o = spread(&s);
                set(&o, "toolId", pget(&i2, "value")?);
                Ok(o)
            },
            paint,
        );
    }
    // eine Stelle gilt erst, wenn alle drei Zahlen da sind
    let val = |a: &str| -> R<f64> {
        let el = mc(&tr, "querySelector", &[format!("[data-s=\"{a}\"]").into()])?;
        Ok(parse_float(&pget(&el, "value")?))
    };
    let (x, y, z) = (val("x")?, val("y")?, val("z")?);
    if x.is_finite() && y.is_finite() && z.is_finite() {
        slot_change(c, &n, move |s| Ok(with_pos(&s, x.into(), y.into(), z.into())), paint)?;
    }
    Ok(())
}
fn with_pos(s: &JsValue, x: JsValue, y: JsValue, z: JsValue) -> JsValue {
    let o = spread(s);
    set(&o, "x", x);
    set(&o, "y", y);
    set(&o, "z", z);
    set(&o, "set", true);
    o
}
fn here(c: &Ctx, n: &JsValue, paint: &Paint) -> R<()> {
    let g = &c.g;
    let m = g.v("machine");
    let settings = pget(&m, "settings")?;
    let s22 = mc(&settings, "get", &["$22".into()])?;
    let s22 = if s22.is_null() || s22.is_undefined() { JsValue::from("") } else { s22 };
    let hs = pget(&m, "homeState")?;
    let homed = to_int32(parse_float(&s22)) & 1 == 1 && hs != JsValue::from("lost") && hs != JsValue::from("pending");
    let why = if !pget(&m, "connected")?.is_truthy() || pget(&m, "protocol")? != JsValue::from("grbl") {
        "grbl"
    } else if !homed {
        "home"
    } else if g.c("reportsInches", &[mc(&settings, "get", &["$13".into()])?])?.is_truthy() {
        "inch"
    } else {
        ""
    };
    if !why.is_empty() {
        return lg(c, g.tw(&format!("mag.why.{why}"), &[("n", n.clone())])?);
    }
    let state = pget(&pget(&m, "status")?, "state")?;
    if state != JsValue::from("Idle") || busy_tc(c)? {
        return lg(c, g.tw("m.jogNotIdle", &[("s", state)])?);
    }
    let mut v = vec![];
    for p in items(&pget(&pget(&m, "status")?, "mpos")?)?.iter() {
        v.push(JsValue::from(jnum(&mc(&p, "toFixed", &[3.into()])?)));
    }
    let at3 = |i: usize| v.get(i).cloned().unwrap_or(JsValue::UNDEFINED);
    let (x, y, z) = (at3(0), at3(1), at3(2));
    let (x2, y2, z2) = (x.clone(), y.clone(), z.clone());
    slot_change(c, n, move |s| Ok(with_pos(&s, x2.clone(), y2.clone(), z2.clone())), paint)?;
    lg(c, g.tw("mag.hereDone", &[("n", n.clone()), ("x", x), ("y", y), ("z", z)])?)
}
fn del_slot(c: &Ctx, n: &JsValue, paint: &Paint) -> R<()> {
    if busy_tc(c)? {
        return Ok(());
    }
    let cur = c.g.c("magazine", &[])?;
    let slots = Array::new();
    for s in items(&pget(&cur, "slots")?)?.iter() {
        if pget(&s, "n")? != *n {
            slots.push(&s);
        }
    }
    let next = spread(&cur);
    set(&next, "slots", slots);
    put(c, &next)?;
    paint()
}
fn add_slot(c: &Ctx) -> R<()> {
    let cur = c.g.c("magazine", &[])?;
    let list = items(&pget(&cur, "slots")?)?;
    let n = if list.length() > 0 {
        let mut mx = f64::NEG_INFINITY;
        for s in list.iter() {
            let v = jnum(&pget(&s, "n")?);
            mx = if mx.is_nan() || v.is_nan() { f64::NAN } else { mx.max(v) };
        }
        mx + 1.0
    } else {
        1.0
    };
    let slots = Array::new();
    for s in list.iter() {
        slots.push(&s);
    }
    slots.push(&obj(&[
        ("n", n.into()),
        ("toolId", "".into()),
        ("x", 0.into()),
        ("y", 0.into()),
        ("z", 0.into()),
        ("set", false.into()),
        ("okGet", false.into()),
        ("okPut", false.into()),
    ]));
    let next = spread(&cur);
    set(&next, "slots", slots);
    put(c, &next)
}
fn spindle_change(c: &Ctx, v: &JsValue) -> R<()> {
    let next = spread(&c.g.c("magazine", &[])?);
    set(&next, "inSpindle", parse_int(v));
    c.g.c("saveMagazine", &[next])?;
    if jnum(&pget(&c.g.c("magazine", &[])?, "inSpindle")?) >= 0.0 {
        c.g.c("spindleKnown", &[])?;
    }
    Ok(())
}
async fn do_move(c: Rc<Ctx>, what: String, n: JsValue, paint: Paint, close: Rc<dyn Fn()>) -> R<()> {
    let g = &c.g;
    if what != "look" {
        let b = g.c("atcBlocked", &[])?;
        let why = pget(&b, "why")?;
        if why.is_truthy() {
            return lg(&c, g.tw(&format!("mag.why.{}", jstr(&why)), &[("n", pget(&b, "n")?)])?);
        }
        if !aw(g.c("confirmSpindle", &[])?).await?.is_truthy() {
            return paint();
        }
    }
    // oben muss „Stopp“ frei sein, solange sich etwas bewegt
    close();
    if !aw(g.c("atcManual", &[what.clone().into(), n])?).await?.is_truthy() {
        return Ok(());
    }
    if what != "look" {
        g.c("spindleKnown", &[])?;
    }
    open(&c)
}
fn listen(c: &Ctx) -> R<()> {
    if LISTENING.with(|l| l.get()) {
        return Ok(());
    }
    LISTENING.with(|l| l.set(true));
    let w: JsValue = web_sys::window().unwrap().into();
    let p = || Closure::<dyn Fn() -> R<()>>::new(paint_open).into_js_value();
    mc(&w, "addEventListener", &[c.g.v("MAGAZINE_CHANGED"), p()])?;
    mc(&w, "addEventListener", &["cnc-language-changed".into(), p()])?;
    let on_machine = Closure::<dyn Fn(JsValue) -> R<()>>::new(|e: JsValue| {
        let d = get(&e, "detail");
        let ty = if d.is_null() || d.is_undefined() { JsValue::UNDEFINED } else { get(&d, "type") };
        if ty.is_truthy() && ty != JsValue::from("status") && ty != JsValue::from("text") {
            return paint_open();
        }
        Ok(())
    })
    .into_js_value();
    mc(&w, "addEventListener", &[c.g.v("MACHINE_EVENT"), on_machine])?;
    c.g.c("onToolChange", &[p()])?;
    Ok(())
}

/// Alles, was das Rust-Fenster zeichnet – schon übersetzt und als Text
fn mag_model(c: &Ctx) -> R<JsValue> {
    let g = &c.g;
    let m = g.c("magazine", &[])?;
    let busy = busy_now(c)?;
    let (warn, text) = rack_state(c, &m)?;
    let s = |v: &JsValue| JsValue::from(jstr(v));
    let tx: JsValue = Object::new().into();
    let mut keys: Vec<JsValue> = items(&g.c("keysWithPrefix", &["mag.".into()])?)?.iter().collect();
    keys.push("rem.delete".into());
    keys.push("dlg.close".into());
    for k in keys {
        let v = g.c("t", &[k.clone()])?;
        Reflect::set(&tx, &k, &v)?;
    }
    let kind = pget(&m, "kind")?;
    let hint = g.t(&format!("mag.hint.{}", jstr(&kind)))?;
    let tools = Array::new();
    for x in items(&g.c("getTools", &[])?)?.iter() {
        tools.push(&obj(&[("id", pget(&x, "id")?), ("label", g.c("toolLabel", &[x.clone()])?)]));
    }
    let slots_v = pget(&m, "slots")?;
    let slots = Array::new();
    for sl in items(&slots_v)?.iter() {
        let set_ = pget(&sl, "set")?;
        let num = |k: &str| -> R<JsValue> { Ok(if set_.is_truthy() { s(&pget(&sl, k)?) } else { "".into() }) };
        slots.push(&obj(&[
            ("n", pget(&sl, "n")?),
            ("toolId", pget(&sl, "toolId")?),
            ("x", num("x")?),
            ("y", num("y")?),
            ("z", num("z")?),
            ("set", set_.clone()),
            ("okGet", pget(&sl, "okGet")?),
            ("okPut", pget(&sl, "okPut")?),
        ]));
    }
    let can_add = jnum(&pget(&slots_v, "length")?) < jnum(&g.v("MAX_SLOTS"));
    let in_sp = pget(&m, "inSpindle")?;
    let sp_opts = Array::new();
    for sl in items(&slots_v)?.iter() {
        let nn = pget(&sl, "n")?;
        sp_opts.push(&obj(&[("v", s(&nn)), ("label", g.c("spindleText", &[nn])?)]));
    }
    let put_off = if busy.is_truthy() { busy.clone() } else { (jnum(&in_sp) <= 0.0).into() };
    let nums: JsValue = Object::new().into();
    for k in ["openS", "spinS", "slide", "zClear", "approach", "feedXY", "feedZ", "slow", "size", "top"] {
        set(&nums, k, s(&pget(&m, k)?));
    }
    let zone_off = !g.c("rackBox", &[m.clone(), obj(&[("x", 0.into()), ("y", 0.into())])])?.is_truthy();
    let shown = g.t(if g.c("drawingZero", &[])?.is_truthy() { "mag.shown" } else { "mag.notShown" })?;
    Ok(obj(&[
        ("tx", tx),
        ("kind", kind),
        ("busy", busy),
        ("hint", hint),
        ("tools", tools.into()),
        ("slots", slots.into()),
        ("canAdd", can_add.into()),
        ("inSpindle", s(&in_sp)),
        ("spOpts", sp_opts.into()),
        ("putOff", put_off),
        ("open", pget(&m, "open")?),
        ("close", pget(&m, "close")?),
        ("always", pget(&m, "always")?),
        ("auto", pget(&m, "auto")?),
        ("entry", pget(&m, "entry")?),
        ("dir", pget(&m, "dir")?),
        ("nums", nums),
        ("zoneOff", zone_off.into()),
        ("shown", shown),
        ("stateWarn", warn.into()),
        ("state", text),
    ]))
}

fn magazine_rust(c: Rc<Ctx>) -> R<()> {
    let push: Rc<RefCell<JsValue>> = Rc::new(RefCell::new(JsValue::NULL));
    let p1 = push.clone();
    let close: Rc<dyn Fn()> = Rc::new(move || {
        PAINT.with(|p| *p.borrow_mut() = None);
        *p1.borrow_mut() = JsValue::NULL;
        crate::magw::close_magazine();
    });
    let (c1, p1) = (c.clone(), push.clone());
    let paint: Paint = Rc::new(move || {
        let ov = mc(&doc(), "getElementById", &["mag-overlay".into()])?;
        let act = pget(&doc(), "activeElement")?;
        // nicht unter dem Tippen wegziehen
        if ov.is_truthy() && act.is_truthy() && mc(&ov, "contains", &[act.clone()])?.is_truthy() && pget(&act, "tagName")? == JsValue::from("INPUT") {
            return Ok(());
        }
        let cb = p1.borrow().clone();
        if !cb.is_null() && !cb.is_undefined() {
            let json = stringify(&mag_model(&c1)?)?;
            fcall(&cb, &JsValue::NULL, &[json.into()], "push")?;
        }
        Ok(())
    });
    let ov = mc(&doc(), "getElementById", &["mag-overlay".into()])?;
    if !ov.is_null() && !ov.is_undefined() {
        mc(&ov, "remove", &[])?;
    }
    let data = stringify(&mag_model(&c)?)?;
    let p1 = push.clone();
    let bind = Closure::<dyn Fn(JsValue)>::new(move |cb: JsValue| *p1.borrow_mut() = cb).into_js_value();
    let (c1, pa) = (c.clone(), paint.clone());
    let gf = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |el: JsValue| g_change(&c1, &el, &pa)).into_js_value();
    let (c1, pa) = (c.clone(), paint.clone());
    let sf = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |el: JsValue| s_change(&c1, &el, &pa)).into_js_value();
    let (c1, pa, cl) = (c.clone(), paint.clone(), close.clone());
    let act = Closure::<dyn Fn(JsValue, JsValue) -> R<()>>::new(move |a: JsValue, n: JsValue| {
        let a = jstr(&a);
        if a == "here" {
            here(&c1, &n, &pa)?;
        } else if a == "del" {
            del_slot(&c1, &n, &pa)?;
        } else if a == "look" || a == "get" {
            let _ = crate::edcmd::go(do_move(c1.clone(), a, n, pa.clone(), cl.clone()));
        }
        Ok(())
    })
    .into_js_value();
    let c1 = c.clone();
    let add = Closure::<dyn Fn() -> R<()>>::new(move || add_slot(&c1)).into_js_value();
    let c1 = c.clone();
    let zone = Closure::<dyn Fn() -> R<JsValue>>::new(move || c1.g.c("insertRackZone", &[c1.log.clone()])).into_js_value();
    let (c1, pa, cl) = (c.clone(), paint.clone(), close.clone());
    let putf = Closure::<dyn Fn() -> R<()>>::new(move || {
        let n = pget(&c1.g.c("magazine", &[])?, "inSpindle")?;
        let _ = crate::edcmd::go(do_move(c1.clone(), "put".into(), n, pa.clone(), cl.clone()));
        Ok(())
    })
    .into_js_value();
    let c1 = c.clone();
    let spindle = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |v: JsValue| spindle_change(&c1, &v)).into_js_value();
    let cl = close.clone();
    let closef = Closure::<dyn Fn()>::new(move || cl()).into_js_value();
    let host = obj(&[
        ("bind", bind),
        ("g", gf),
        ("s", sf),
        ("act", act),
        ("add", add),
        ("zone", zone),
        ("put", putf),
        ("spindle", spindle),
        ("close", closef),
    ]);
    crate::magw::open_magazine(&data, host)?;
    PAINT.with(|p| *p.borrow_mut() = Some(paint));
    listen(&c)
}

fn open(c: &Rc<Ctx>) -> R<()> {
    if !c.g.c("isMill", &[])?.is_truthy() {
        return Ok(());
    }
    let c1 = c.clone();
    // wie bisher erst nach dem Laden des Rust-Teils (ein Schritt später)
    let _ = crate::edcmd::go(async move {
        JsFuture::from(Promise::resolve(&JsValue::UNDEFINED)).await?;
        magazine_rust(c1)
    });
    Ok(())
}

/// Fenster „Werkzeugmagazin“ öffnen (nur Fräse)
#[wasm_bindgen]
pub fn mag_open(host: JsValue, log: JsValue) -> Result<(), JsValue> {
    open(&Rc::new(Ctx { g: G(host), log }))
}
