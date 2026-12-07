//! REITER „BIBLIOTHEK“ FÜR DIE DREHBANK: ABLAUF UND WERKZEUGBILD IN RUST – vorher src/ui/latheLibPage.ts.
//!
//! Drehmeißel, Stechstähle und Bohrer: links die Liste, rechts der Editor mit Bild (Schneide am Teil, Z waagerecht,
//! Futter links) und Drehzahl/Vorschub. Gezeichnet wird in lathelib.rs; die Werkzeugliste selbst bleibt in
//! lathe/latheJob.ts (setLatheTools speichert und meldet „cnc-lathe-tools“).
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Object, Reflect, JSON};
use std::cell::RefCell;
use std::f64::consts::PI;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

thread_local! {
    /// gewähltes Werkzeug (Kennung)
    static SEL: RefCell<Option<String>> = const { RefCell::new(None) };
    static LISTENING: RefCell<bool> = const { RefCell::new(false) };
    static HOST: RefCell<Option<G>> = const { RefCell::new(None) };
}

/// `String(v)` wie in JS (Zahlen in Vorlagen)
fn js(v: f64) -> String {
    jstr(&v.into())
}
/// `v.toFixed(1)`
fn n(v: f64) -> String {
    js_sys::Number::from(v).to_fixed(1).map(String::from).unwrap_or_default()
}
/// `String(Math.round(v * 100) / 100)`
fn f2(v: f64) -> String {
    js(Math::round(v * 100.0) / 100.0)
}

// Farben für das Bild: Stahl (Teil, von oben beleuchtet), Halter (dunkel brüniert), Platte (goldfarben beschichtet)
const DEFS: &str = r##"<defs>
  <linearGradient id="ltgPart" x1="0" x2="0" y1="0" y2="1"><stop offset="0" stop-color="#8590a2"/><stop offset="0.22" stop-color="#d9dee6"/><stop offset="0.6" stop-color="#9ba6b7"/><stop offset="1" stop-color="#788395"/></linearGradient>
  <linearGradient id="ltgHold" x1="0" x2="1" y1="0" y2="0"><stop offset="0" stop-color="#2b2f37"/><stop offset="0.35" stop-color="#656d7a"/><stop offset="0.6" stop-color="#454b56"/><stop offset="1" stop-color="#23262d"/></linearGradient>
  <linearGradient id="ltgIns" x1="0" x2="1" y1="0" y2="1"><stop offset="0" stop-color="#fbe391"/><stop offset="0.45" stop-color="#d9a93a"/><stop offset="1" stop-color="#8f6717"/></linearGradient>
  <radialGradient id="ltgScrew" cx="0.35" cy="0.3" r="0.9"><stop offset="0" stop-color="#8b93a0"/><stop offset="0.6" stop-color="#3a3f48"/><stop offset="1" stop-color="#16181d"/></radialGradient>
</defs>"##;

fn axis(w: f64, h: f64) -> String {
    format!(r##"<path d="M14 {} H{}" stroke="#fff6" stroke-dasharray="9 4 2 4"/>"##, js(h - 14.0), js(w - 14.0))
}
/// Schraube mit Sternprofil (Torx)
fn screw(cx: f64, cy: f64, r: f64) -> String {
    let mut star = String::new();
    for k in 0..12 {
        let a = k as f64 * PI / 6.0;
        let q = r * (if k % 2 == 1 { 0.3 } else { 0.55 });
        star += &format!("{}{} {}", if k > 0 { "L" } else { "M" }, n(cx + q * Math::cos(a)), n(cy + q * Math::sin(a)));
    }
    format!(r##"<circle cx="{}" cy="{}" r="{}" fill="url(#ltgScrew)" stroke="#0c0d10"/><path d="{star}z" fill="#0c0d10"/>"##, n(cx), n(cy), js(r))
}
fn svg(w: f64, h: f64, inner: &str) -> String {
    format!(
        r##"<svg viewBox="0 0 {w} {h}" width="{w}" height="{h}" style="max-width:100%" xmlns="http://www.w3.org/2000/svg">{DEFS}<clipPath id="ltgClip"><rect x="1" y="1" width="{w2}" height="{h2}" rx="12"/></clipPath><rect x="1" y="1" width="{w2}" height="{h2}" rx="12" fill="#121218" stroke="rgba(255,255,255,0.08)"/><g clip-path="url(#ltgClip)">{inner}</g></svg>"##,
        w = js(w),
        h = js(h),
        w2 = js(w - 2.0),
        h2 = js(h - 2.0)
    )
}
fn pair(a: f64, b: f64) -> JsValue {
    [JsValue::from(a), JsValue::from(b)].iter().collect::<Array>().into()
}

/// Schneide am Teil: oben das Werkzeug, darunter das Material (Z waagerecht, Futter links)
fn tool_svg(g: &G, x: &JsValue, w: f64, h: f64) -> R<String> {
    let s = |k: &str| get(x, k).as_string().unwrap_or_default();
    let f = |k: &str| jnum(&get(x, k));
    let (typ, hand) = (s("type"), get(x, "hand"));
    let px = w / 2.0;
    let base = h - 52.0;
    let py = if typ == "turn" { base + 14.0 } else { base };
    let part = format!(
        r##"{}<rect x="14" y="{}" width="{}" height="{}" fill="url(#ltgPart)"/>{}"##,
        if hand == JsValue::from("N") {
            String::new()
        } else {
            format!(r##"<rect x="14" y="{}" width="{}" height="15" fill="url(#ltgPart)"/>"##, js(base), js(px - 14.0))
        },
        js(base + 14.0),
        js(w - 28.0),
        js(h - base - 28.0),
        axis(w, h)
    );
    if typ == "drill" {
        // Spiralbohrer als gerechnetes Bild (wie in der Fräser-Bibliothek), liegend: Spitze links, Achse auf der Mittellinie
        let dia = f("dia");
        let d = Math::max(8.0, Math::min(36.0, dia * 3.0));
        let len = w / 2.0;
        let mm = Math::max(0.3, dia);
        let l = len / d * mm;
        let tip_x = px - 20.0;
        let flute = l * 0.72;
        let gg = obj(&[
            ("type", "drill".into()),
            ("diameter", mm.into()),
            ("shankDia", mm.into()),
            ("fluteLen", flute.into()),
            ("length", l.into()),
            ("flutes", 2.into()),
            ("helix", "up".into()),
            ("angle", 118.into()),
            ("tipDia", 0.into()),
            ("cornerR", 0.into()),
        ]);
        let hh = (mm / 2.0) / Math::tan(59.0 * PI / 180.0);
        let cut: Array = [pair(0.0, 0.0), pair(mm / 2.0, hh), pair(mm / 2.0, flute)].iter().collect();
        let rest: Array = [pair(mm / 2.0, flute), pair(mm / 2.0, l)].iter().collect();
        let spec = obj(&[("g", gg), ("cut", cut.into()), ("rest", rest.into())]);
        let frame = obj(&[("x0", (-mm / 2.0).into()), ("x1", (mm / 2.0).into()), ("y0", 0.into()), ("y1", l.into())]);
        let attrs = format!(r#"x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none""#, n(-d / 2.0), n(-len), n(d), n(len));
        let img = g.c("toolImageTag", &[spec, "side".into(), frame, d.into(), len.into(), attrs.into()])?;
        let drill = if img.is_truthy() {
            format!(r#"<g transform="translate({} {}) rotate(90)">{}</g>"#, n(tip_x), js(h - 14.0), jstr(&img))
        } else {
            format!(
                r##"<path d="M{} {} l14 -{} H{} V{} z" fill="url(#ltgIns)" stroke="#6b4d0c"/>"##,
                js(tip_x),
                js(h - 14.0),
                js(d / 2.0),
                js(w - 20.0),
                js(h - 14.0)
            )
        };
        let tool = format!(r##"<rect x="14" y="{}" width="{}" height="{}" fill="url(#ltgPart)"/>{drill}{}"##, js(py), js(w - 90.0), js(h - py - 14.0), axis(w, h));
        return Ok(svg(w, h, &tool));
    }
    if typ == "groove" {
        // Stechschwert (Halter) mit goldfarbener Stechplatte unten
        let wd = Math::max(8.0, Math::min(50.0, f("width") * 9.0));
        let x0 = px - wd / 2.0;
        let tip = Math::min(26.0, wd * 1.6);
        let mut o = format!(
            r##"<path d="M14 {} H{} V{} H{} V{} H{} V{} H14 z" fill="url(#ltgPart)"/>"##,
            js(py),
            n(x0),
            js(py + 24.0),
            n(x0 + wd),
            js(py),
            js(w - 14.0),
            js(h - 14.0)
        );
        o += &format!(
            r##"<rect x="{}" y="14" width="{}" height="{}" fill="url(#ltgHold)" stroke="#14161a"/>"##,
            n(x0 + 1.0),
            n(wd - 2.0),
            n(py + 24.0 - tip - 14.0)
        );
        o += &format!(
            r##"<path d="M{} {} L{} {} H{} L{} {} z" fill="url(#ltgIns)" stroke="#6b4d0c" stroke-linejoin="round"/>"##,
            n(x0 + 1.0),
            n(py + 24.0 - tip),
            n(x0),
            js(py + 24.0),
            n(x0 + wd),
            n(x0 + wd - 1.0),
            n(py + 24.0 - tip)
        );
        o += &format!(r##"<path d="M{} {} H{}" stroke="#fff5"/>{}"##, n(x0 + 2.0), n(py + 24.0 - tip * 0.45), n(x0 + wd - 2.0), axis(w, h));
        return Ok(svg(w, h, &o));
    }
    // Kanten ab der Spitze: Hauptschneide unter kappa, Nebenschneide eps weiter (bei L gespiegelt)
    let eps = Math::max(10.0, f("eps"));
    let k = if hand == JsValue::from("N") { (180.0 - eps) / 2.0 } else { f("kappa") };
    let m = if hand == JsValue::from("L") { -1.0 } else { 1.0 };
    let l = 74.0;
    let dir = |deg: f64| {
        let a = deg * PI / 180.0;
        (-Math::cos(a) * m, -Math::sin(a))
    };
    let (ax, ay) = dir(k);
    let (bx, by) = dir(k + eps);
    let rn = Math::min(16.0, f("nose") * 14.0);
    let q = Math::min(l * 0.6, rn / Math::tan(eps * PI / 360.0));
    let (a_x, a_y) = (px + ax * l, py + ay * l);
    let (b_x, b_y) = (px + bx * l, py + by * l);
    let (c_x, c_y) = (a_x + bx * l, a_y + by * l);
    let arc = if rn > 0.5 {
        format!("A{} {} 0 0 {} {} {}", n(rn), n(rn), if m > 0.0 { 0 } else { 1 }, n(px + bx * q), n(py + by * q))
    } else {
        String::new()
    };
    let p = format!(
        "M{} {} L{} {} {arc} L{} {} L{} {} z",
        n(a_x),
        n(a_y),
        n(px + ax * q),
        n(py + ay * q),
        n(b_x),
        n(b_y),
        n(c_x),
        n(c_y)
    );
    let cx = (a_x + b_x) / 2.0;
    let cy = (a_y + b_y) / 2.0;
    // Halter: Schaft nach oben aus dem Bild, unten folgt er der Platte (etwas kleiner, damit die Schneiden frei stehen)
    let hw = 30.0;
    let seat = format!(
        "M{} 2 V{} L{} {} L{} {} L{} {} L{} {} V2 z",
        n(cx - hw),
        n(cy - 6.0),
        n(cx + (a_x - cx) * 0.8),
        n(cy + (a_y - cy) * 0.8),
        n(cx + (px - cx) * 0.62),
        n(cy + (py - cy) * 0.62),
        n(cx + (b_x - cx) * 0.8),
        n(cy + (b_y - cy) * 0.8),
        n(cx + hw),
        n(cy - 6.0)
    );
    let tool = format!(
        r##"<path d="{seat}" fill="url(#ltgHold)" stroke="#14161a" stroke-linejoin="round"/><path d="{p}" fill="url(#ltgIns)" stroke="#6b4d0c" stroke-linejoin="round"/><path d="{p}" transform="translate({} {}) scale(0.7) translate({} {})" fill="#ffffff14" stroke="#fff6" stroke-width="1.4" stroke-linejoin="round"/>{}"##,
        n(cx),
        n(cy),
        n(-cx),
        n(-cy),
        screw(cx, cy, 8.0)
    );
    let body = if m > 0.0 { part } else { format!(r#"<g transform="translate({} 0) scale(-1 1)">{part}</g>"#, js(w)) };
    Ok(svg(w, h, &format!("{body}{tool}")))
}

fn info(g: &G, x: &JsValue) -> R<String> {
    let typ = jstr(&get(x, "type"));
    let f = |k: &str| f2(jnum(&get(x, k)));
    let second = if typ == "turn" {
        format!("{} · κ {}° ε {}° R {}", jstr(&g.t(&format!("lathe.hand.{}", jstr(&get(x, "hand"))))?), f("kappa"), f("eps"), f("nose"))
    } else if typ == "groove" {
        format!("{} mm", f("width"))
    } else {
        format!("Ø {} mm", f("dia"))
    };
    Ok(format!("{} · {second}", jstr(&g.t(&format!("lathe.type.{typ}"))?)))
}

/// Drehzahl und Vorschub zum Werkzeug (Zeile unter dem Bild)
fn calc_text(g: &G, x: &JsValue) -> R<JsValue> {
    let j = pget(&g.c("latheSettings", &[])?, "job")?;
    let vc = jnum(&pget(&j, "vc")?) * jnum(&get(x, "vcPct")) / 100.0;
    let d = if get(x, "type") == JsValue::from("drill") { jnum(&get(x, "dia")) } else { jnum(&pget(&j, "stockD")?) };
    let rpm = g.c("rpmFor", &[vc.into(), d.into(), pget(&j, "maxRpm")?])?;
    let f = Math::round(jnum(&get(x, "feed")) * jnum(&g.c("rpmFor", &[vc.into(), d.into(), pget(&j, "maxRpm")?])?));
    g.tw("latlib.calc", &[("d", f2(d).into()), ("n", rpm), ("f", f.into())])
}

fn tools(g: &G) -> R<Array> {
    items(&g.c("latheTools", &[])?)
}

/// neues Werkzeug ans Ende (Kennung l1, l2 … und Nummer eins höher als die größte); gibt die Kennung
fn add_tool(g: &G, tool: &JsValue) -> R<String> {
    let list = tools(g)?;
    let ids: Vec<String> = list.iter().map(|x| jstr(&get(&x, "id"))).collect();
    let mut k = 1;
    while ids.contains(&format!("l{k}")) {
        k += 1;
    }
    let id = format!("l{k}");
    let most = list.iter().fold(0.0, |m, x| Math::max(m, jnum(&get(&x, "num"))));
    let num = Math::min(999.0, most + 1.0);
    let o = Object::assign(&Object::new(), tool.unchecked_ref());
    Reflect::set(&o, &"id".into(), &id.clone().into())?;
    Reflect::set(&o, &"num".into(), &num.into())?;
    let next = list.concat(&[JsValue::from(o)].iter().collect::<Array>());
    g.c("setLatheTools", &[next.into()])?;
    Ok(id)
}

fn sel() -> Option<String> {
    SEL.with(|s| s.borrow().clone())
}
fn set_sel(v: Option<String>) {
    SEL.with(|s| *s.borrow_mut() = v);
}

/// Seite neu zeichnen (wenn sie da ist)
fn render(g: &G) -> R<()> {
    let Some(page) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("lathe-lib-page")) else { return Ok(()) };
    let list = tools(g)?;
    let cur = sel();
    if cur.as_ref().map_or(true, |s| !list.iter().any(|x| get(&x, "id") == JsValue::from(s.as_str()))) {
        set_sel(if list.length() > 0 { Some(jstr(&get(&list.get(0), "id"))) } else { None });
    }
    let cur = sel();
    let texts = Object::new();
    let keys = Array::new();
    for p in ["latlib.", "lathe.type.", "lathe.hand"] {
        for k in items(&g.c("keysWithPrefix", &[p.into()])?)?.iter() {
            keys.push(&k);
        }
    }
    for k in ["lathe.toolName", "lathe.width", "lathe.stockD", "lathe.feedRev", "lathe.remove", "tool.save"] {
        keys.push(&k.into());
    }
    for k in keys.iter() {
        Reflect::set(&texts, &k, &g.c("t", &[k.clone()])?)?;
    }
    let src = cur.as_ref().and_then(|s| list.iter().find(|x| get(x, "id") == JsValue::from(s.as_str())));
    let rows = Array::new();
    for x in list.iter() {
        let nm = get(&x, "name");
        let label = if nm.is_truthy() { nm } else { g.t(&format!("lathe.type.{}", jstr(&get(&x, "type"))))? };
        rows.push(&obj(&[("id", get(&x, "id")), ("num", get(&x, "num")), ("label", label), ("info", info(g, &x)?.into())]));
    }
    let edit = match &src {
        Some(s) => {
            let vals = Object::new();
            for e in Object::entries(&Object::from(s.clone())).iter() {
                let e = Array::from(&e);
                Reflect::set(&vals, &e.get(0), &jstr(&e.get(1)).into())?;
            }
            obj(&[("tool", s.clone()), ("vals", vals.into())])
        }
        None => JsValue::NULL,
    };
    let data = obj(&[
        ("sel", cur.clone().map(JsValue::from).unwrap_or(JsValue::NULL)),
        ("canDel", (list.length() > 1).into()),
        ("tools", rows.into()),
        ("edit", edit),
    ]);
    let host = page_host(g, src);
    // Stand jetzt festhalten, gezeichnet wird danach (nicht mitten im Klick, der gerade die alte Seite bedient)
    let (texts, data) = (stringify(&texts.into())?, stringify(&data)?);
    wasm_bindgen_futures::spawn_local(async move {
        let _ = crate::lathelib::mount_lathe_lib(page.unchecked_into(), &texts, &data, host);
    });
    Ok(())
}

fn page_host(g: &G, src: Option<JsValue>) -> JsValue {
    let h: JsValue = Object::new().into();
    let g1 = g.clone();
    set(
        &h,
        "select",
        Closure::<dyn Fn(String) -> R<()>>::new(move |id: String| {
            set_sel(Some(id));
            render(&g1)
        })
        .into_js_value(),
    );
    let g1 = g.clone();
    // neues Werkzeug einer Art (Startwerte der ersten Vorlage)
    set(
        &h,
        "add",
        Closure::<dyn Fn(String) -> R<()>>::new(move |k: String| {
            let pre = items(&g1.v("LATHE_PRESETS"))?.iter().find(|p| get(&get(p, "tool"), "type") == JsValue::from(k.as_str()));
            let base = pget(&pre.unwrap_or(JsValue::UNDEFINED), "tool")?;
            let o = Object::assign(&Object::new(), base.unchecked_ref());
            Reflect::set(&o, &"name".into(), &g1.t(&format!("lathe.type.{k}"))?)?;
            set_sel(Some(add_tool(&g1, &o.into())?));
            render(&g1)
        })
        .into_js_value(),
    );
    let g1 = g.clone();
    set(&h, "presets", Closure::<dyn Fn() -> R<()>>::new(move || open_presets(&g1)).into_js_value());
    let g1 = g.clone();
    set(
        &h,
        "svg",
        Closure::<dyn Fn(String) -> R<String>>::new(move |j: String| tool_svg(&g1, &JSON::parse(&j)?, 260.0, 190.0)).into_js_value(),
    );
    let g1 = g.clone();
    set(&h, "calc", Closure::<dyn Fn(String) -> R<JsValue>>::new(move |j: String| calc_text(&g1, &JSON::parse(&j)?)).into_js_value());
    let (g1, s1) = (g.clone(), src.clone());
    set(
        &h,
        "save",
        Closure::<dyn Fn(String) -> R<()>>::new(move |j: String| {
            let Some(s) = &s1 else { return Ok(()) };
            let x = JSON::parse(&j)?;
            let id = get(s, "id");
            let next: Array = tools(&g1)?.iter().map(|q| if get(&q, "id") == id { x.clone() } else { q }).collect();
            g1.c("setLatheTools", &[next.into()])?;
            render(&g1)
        })
        .into_js_value(),
    );
    let (g1, s1) = (g.clone(), src.clone());
    set(
        &h,
        "dup",
        Closure::<dyn Fn() -> R<()>>::new(move || {
            let Some(s) = &s1 else { return Ok(()) };
            let o = Object::assign(&Object::new(), s.unchecked_ref());
            Reflect::delete_property(&o, &"id".into())?;
            Reflect::delete_property(&o, &"num".into())?;
            set_sel(Some(add_tool(&g1, &o.into())?));
            render(&g1)
        })
        .into_js_value(),
    );
    let g1 = g.clone();
    set(
        &h,
        "del",
        Closure::<dyn Fn() -> R<()>>::new(move || {
            let Some(s) = &src else { return Ok(()) };
            let msg = jstr(&g1.tw("laser.confirmDelete", &[("name", get(s, "name"))])?);
            if !web_sys::window().map(|w| w.confirm_with_message(&msg).unwrap_or(false)).unwrap_or(false) {
                return Ok(());
            }
            let id = get(s, "id");
            let next: Array = tools(&g1)?.iter().filter(|q| get(q, "id") != id).collect();
            g1.c("setLatheTools", &[next.into()])?;
            set_sel(None);
            render(&g1)
        })
        .into_js_value(),
    );
    h
}

/// gängige Werkzeuge zum Übernehmen
fn open_presets(g: &G) -> R<()> {
    let texts = Object::new();
    for k in ["latlib.pre", "latlib.preHint", "dlg.close"] {
        Reflect::set(&texts, &k.into(), &g.t(k)?)?;
    }
    let pres = items(&g.v("LATHE_PRESETS"))?;
    let mut seen: Vec<JsValue> = Vec::new();
    for p in pres.iter() {
        let gr = get(&p, "group");
        if !seen.iter().any(|x| *x == gr) {
            seen.push(gr);
        }
    }
    let groups = Array::new();
    for gr in &seen {
        let list = Array::new();
        for (i, p) in pres.iter().enumerate() {
            if get(&p, "group") == *gr {
                list.push(&obj(&[("i", (i as u32).into()), ("name", get(&p, "name"))]));
            }
        }
        groups.push(&obj(&[("label", g.t(&format!("latlib.g.{}", jstr(gr)))?), ("items", list.into())]));
    }
    let g1 = g.clone();
    let add = Closure::<dyn Fn(u32) -> R<()>>::new(move |i: u32| {
        let p = items(&g1.v("LATHE_PRESETS"))?.get(i);
        let o = Object::assign(&Object::new(), pget(&p, "tool")?.unchecked_ref());
        Reflect::set(&o, &"name".into(), &pget(&p, "name")?)?;
        set_sel(Some(add_tool(&g1, &o.into())?));
        Ok(())
    })
    .into_js_value();
    let g2 = g.clone();
    let close = Closure::<dyn Fn() -> R<()>>::new(move || render(&g2)).into_js_value();
    // erst nach dem Klick öffnen: sonst gehört das Fenster zum Reiter und verschwindet mit ihm beim Neuzeichnen
    let (texts, groups) = (stringify(&texts.into())?, stringify(&groups.into())?);
    wasm_bindgen_futures::spawn_local(async move {
        if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("lathe-pre")) {
            e.remove();
        }
        let _ = crate::lathelib::open_lathe_presets(&texts, &groups, obj(&[("add", add), ("close", close)]));
    });
    Ok(())
}

/// host: { t, keysWithPrefix, latheSettings (Abfrage), latheTools (Abfrage), setLatheTools, LATHE_PRESETS, rpmFor, toolImageTag }
#[wasm_bindgen]
pub fn lathe_lib_init(host: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    HOST.with(|h| *h.borrow_mut() = Some(g.clone()));
    if !LISTENING.with(|l| l.replace(true)) {
        let cb = Closure::<dyn Fn()>::new(|| {
            let busy = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| Some((d.get_element_by_id("lathe-lib-page")?, d.active_element())))
                .is_some_and(|(p, a)| a.is_some_and(|a| p.contains(Some(&a))));
            if !busy {
                if let Some(g) = HOST.with(|h| h.borrow().clone()) {
                    let _ = render(&g);
                }
            }
        });
        if let Some(w) = web_sys::window() {
            w.add_event_listener_with_callback("cnc-lathe-tools", cb.as_ref().unchecked_ref())?;
        }
        cb.forget();
    }
    render(&g)
}

#[wasm_bindgen]
pub fn lathe_lib_render(host: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    HOST.with(|h| *h.borrow_mut() = Some(g.clone()));
    render(&g)
}

/// Einzelteile (für den Vergleich mit der alten Fassung)
#[wasm_bindgen]
pub fn lathe_lib_parts(host: JsValue, x: JsValue, w: f64, h: f64) -> Result<JsValue, JsValue> {
    let g = G(host);
    Ok(obj(&[("svg", tool_svg(&g, &x, w, h)?.into()), ("info", info(&g, &x)?.into()), ("calc", calc_text(&g, &x)?)]))
}
