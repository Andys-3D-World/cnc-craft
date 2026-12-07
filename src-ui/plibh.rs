//! REITER „PLASMA-BIBLIOTHEK“: ABLAUF UND SEITENANSICHT IN RUST – vorher src/ui/plasmaLibPage.ts.
//!
//! Links die Liste der Plasma-Schnitte (★ = Standard), rechts der Editor mit Seitenansicht (Einstechhöhe, Schneidhöhe,
//! Anfahrt, Schnittspalt). Gezeichnet wird in plasmalib.rs; die Schnitte selbst bleiben in plasmaCuts.ts.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Object, JSON};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

thread_local! {
    /// gewählter Schnitt (Kennung) und „neuer Schnitt“ im Editor
    static SEL: RefCell<JsValue> = RefCell::new(JsValue::NULL);
    static IS_NEW: RefCell<bool> = const { RefCell::new(false) };
    /// Gerüst schon gezeichnet?
    static SKEL: RefCell<bool> = const { RefCell::new(false) };
    static LISTENING: RefCell<bool> = const { RefCell::new(false) };
    static HOST: RefCell<Option<G>> = const { RefCell::new(None) };
}

fn sel() -> JsValue {
    SEL.with(|s| s.borrow().clone())
}
fn set_sel(v: JsValue) {
    SEL.with(|s| *s.borrow_mut() = v);
}
fn is_new() -> bool {
    IS_NEW.with(|s| *s.borrow())
}
fn set_new(v: bool) {
    IS_NEW.with(|s| *s.borrow_mut() = v);
}

pub(crate) fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}
/// `String(v)`
pub(crate) fn js(v: f64) -> String {
    jstr(&v.into())
}
/// `String(Math.round(v * 100) / 100)`
pub(crate) fn f2(v: f64) -> String {
    js(Math::round(v * 100.0) / 100.0)
}
/// `parseFloat(String(v))`
pub(crate) fn pf(v: &JsValue) -> f64 {
    js_sys::Number::parse_float(&jstr(v))
}
fn nz(v: f64) -> f64 {
    if v.is_finite() && v >= 0.0 {
        v
    } else {
        0.0
    }
}

const MAT_SUGGEST: [&str; 6] = ["mild", "stainless", "alu", "galv", "copper", "brass"];

struct Pv {
    color: String,
    pierce_height: f64,
    cut_height: f64,
    pierce_delay: f64,
    lead_in: f64,
    kerf: f64,
    thickness: f64,
}

/// Seitenansicht: Brenner beim Einstechen und beim Schneiden
fn preview_svg(g: &G, c: &Pv) -> R<String> {
    let (w, h) = (260.0, 210.0);
    let plate_top = 150.0;
    let th = if c.thickness == 0.0 || c.thickness.is_nan() { 3.0 } else { c.thickness };
    let plate_h = Math::max(6.0, Math::min(26.0, th * 3.0));
    let sc = 9.0;
    let ph = Math::min(60.0, Math::max(4.0, c.pierce_height * sc));
    let ch = Math::min(60.0, Math::max(3.0, c.cut_height * sc));
    let (xp, xc) = (70.0, 190.0);
    let kerf = Math::max(3.0, Math::min(18.0, c.kerf * 5.0));
    let torch = |x: f64, gap: f64, dashed: bool| {
        let y = plate_top - gap;
        format!(
            "<g {}>\n      <path d=\"M{} {} h30 v40 l-8 16 h-14 l-8 -16 z\" fill=\"#3a3a48\" stroke=\"#8a8aa0\" stroke-width=\"1.2\" {}/>\n      <rect x=\"{}\" y=\"{}\" width=\"8\" height=\"7\" fill=\"#b07a3a\"/>\n    </g>",
            if dashed { "opacity=\"0.55\"" } else { "" },
            js(x - 15.0),
            js(y - 62.0),
            if dashed { "stroke-dasharray=\"3 2\"" } else { "" },
            js(x - 4.0),
            js(y - 7.0)
        )
    };
    let dim = |x: f64, y1: f64, y2: f64, text: &str, left: bool| {
        let tx = if left { x - 26.0 } else { x + 26.0 };
        format!(
            "<g class=\"plp-dim\">\n      <line x1=\"{x}\" y1=\"{y1}\" x2=\"{x}\" y2=\"{y2}\"/>\n      <path d=\"M{} {} L{x} {y1} L{} {} M{} {} L{x} {y2} L{} {}\"/>\n      {}\n    </g>",
            js(x - 3.0),
            js(y1 + 5.0),
            js(x + 3.0),
            js(y1 + 5.0),
            js(x - 3.0),
            js(y2 - 5.0),
            js(x + 3.0),
            js(y2 - 5.0),
            format!("<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{text}</text>", js(tx), js((y1 + y2) / 2.0 + 4.0)),
            x = js(x),
            y1 = js(y1),
            y2 = js(y2)
        )
    };
    let col = &c.color;
    let t = |k: &str| -> R<String> { Ok(esc(&jstr(&g.t(k)?))) };
    let tv = |k: &str, v: f64| -> R<String> { Ok(esc(&jstr(&g.tw(k, &[("v", f2(v).into())])?))) };
    let labels = format!(
        "\n    <g class=\"plp-lbl\">\n      <text x=\"{xp}\" y=\"22\" text-anchor=\"middle\">{}</text>\n      <text x=\"{xp}\" y=\"36\" text-anchor=\"middle\" class=\"plp-sub\">{} s</text>\n      <text x=\"{xc}\" y=\"22\" text-anchor=\"middle\">{}</text>\n      <text x=\"{}\" y=\"{}\" text-anchor=\"middle\" class=\"plp-sub\">{}</text>\n      <text x=\"{xc}\" y=\"{}\" text-anchor=\"start\" dx=\"{}\" class=\"plp-sub\">{}</text>\n    </g>",
        t("plib.pv.pierce")?,
        f2(c.pierce_delay),
        t("plib.pv.cut")?,
        js((xp + xc) / 2.0),
        js(plate_top + plate_h + 20.0),
        tv("plib.pv.lead", c.lead_in)?,
        js(plate_top + plate_h + 20.0),
        js(kerf / 2.0 + 6.0),
        tv("plib.pv.kerf", c.kerf)?,
        xp = js(xp),
        xc = js(xc)
    );
    Ok(format!(
        "<svg class=\"plp-svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" xmlns=\"http://www.w3.org/2000/svg\">
    <rect x=\"1\" y=\"1\" width=\"{}\" height=\"{}\" rx=\"12\" fill=\"#121218\" stroke=\"rgba(255,255,255,0.08)\"/>
    <!-- Blech mit Schnittspalt unter dem Brenner -->
    <rect x=\"14\" y=\"{pt}\" width=\"{}\" height=\"{phh}\" fill=\"#6d727c\"/>
    <rect x=\"{}\" y=\"{pt}\" width=\"{}\" height=\"{phh}\" fill=\"#6d727c\"/>
    <!-- Anfahrt -->
    <path d=\"M{xp} {} H{}\" stroke=\"{col}\" stroke-width=\"2\" stroke-dasharray=\"5 3\" fill=\"none\"/>
    <path d=\"M{} {} L{} {} L{} {}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"2\"/>
    {}
    {}
    <!-- Lichtbogen -->
    <path d=\"M{xc} {} L{} {} L{} {} L{xc} {}\" stroke=\"#7fd8ff\" stroke-width=\"2.4\" fill=\"none\"/>
    {}
    {}
    {labels}
  </svg>",
        js(w - 2.0),
        js(h - 2.0),
        js(xc - kerf / 2.0 - 14.0),
        js(xc + kerf / 2.0),
        js(w - 14.0 - xc - kerf / 2.0),
        js(plate_top - 3.0),
        js(xc - 8.0),
        js(xc - 14.0),
        js(plate_top - 7.0),
        js(xc - 6.0),
        js(plate_top - 3.0),
        js(xc - 14.0),
        js(plate_top + 1.0),
        torch(xp, ph, true),
        torch(xc, ch, false),
        js(plate_top - ch),
        js(xc - 2.0),
        js(plate_top - ch * 0.6),
        js(xc + 2.0),
        js(plate_top - ch * 0.35),
        js(plate_top + plate_h),
        dim(xp - 28.0, plate_top - ph, plate_top, &f2(c.pierce_height), true),
        dim(xc + 28.0, plate_top - ch, plate_top, &f2(c.cut_height), false),
        w = js(w),
        h = js(h),
        pt = js(plate_top),
        phh = js(plate_h),
        xp = js(xp),
        xc = js(xc),
    ))
}

fn info_line(g: &G, c: &JsValue) -> R<String> {
    let th = jnum(&get(c, "thickness"));
    let amps = jnum(&get(c, "amps"));
    let mut parts: Vec<String> = Vec::new();
    if th > 0.0 {
        parts.push(format!("{} {}", jstr(&g.c("fmtLenShort", &[th.into(), 2.into()])?), jstr(&g.c("unitName", &[])?)));
    }
    let m = get(c, "material");
    if m.is_truthy() {
        parts.push(jstr(&m));
    }
    if amps > 0.0 {
        parts.push(format!("{} A", f2(amps)));
    }
    let mat = parts.join(" ");
    let info = jstr(&g.c("cutInfo", &[c.clone()])?);
    Ok(if mat.is_empty() { info } else { format!("{mat} · {info}") })
}

fn cuts(g: &G) -> R<Array> {
    items(&g.c("getCuts", &[])?)
}

fn texts(g: &G) -> R<String> {
    let o = Object::new();
    let keys = Array::new();
    for p in ["plib.", "plasma."] {
        for k in items(&g.c("keysWithPrefix", &[p.into()])?)?.iter() {
            keys.push(&k);
        }
    }
    for k in ["llib.pre.button", "ppre.tip", "laser.name", "laser.color", "llib.matName", "laser.speed", "tl.notes", "dlg.cancel", "tool.save", "tool.create"] {
        keys.push(&k.into());
    }
    for k in keys.iter() {
        js_sys::Reflect::set(&o, &k, &g.c("t", &[k.clone()])?)?;
    }
    stringify(&o.into())
}

fn state(g: &G) -> R<JsValue> {
    let list = cuts(g)?;
    let (s, nw) = (sel(), is_new());
    let act = g.c("activeCut", &[])?;
    let rows = Array::new();
    for c in list.iter() {
        rows.push(&obj(&[
            ("id", get(&c, "id")),
            ("color", get(&c, "color")),
            ("name", get(&c, "name")),
            ("info", info_line(g, &c)?.into()),
            ("sel", (!nw && get(&c, "id") == s).into()),
            ("def", (get(&act, "id") == get(&c, "id")).into()),
        ]));
    }
    let ps = g.v("plasmaSettings");
    let last = if list.length() > 0 { list.get(list.length() - 1) } else { JsValue::UNDEFINED };
    Ok(obj(&[
        ("items", rows.into()),
        ("isNew", nw.into()),
        ("safeZ", jstr(&get(&ps, "safeZ")).into()),
        ("overcut", jstr(&get(&ps, "overcut")).into()),
        ("useZ", get(&ps, "useZ")),
        ("dupOff", (nw || !s.is_truthy()).into()),
        ("upOff", (nw || get(&list.get(0), "id") == s).into()),
        ("downOff", (nw || get(&last, "id") == s).into()),
    ]))
}

fn editor(g: &G) -> R<JsValue> {
    let cut = if is_new() { JsValue::NULL } else { g.c("getCut", &[sel()])? };
    let has = cut.is_truthy();
    let colors = g.v("LAYER_COLORS");
    let src: JsValue = if has {
        Object::assign(&Object::new(), cut.unchecked_ref::<Object>()).into()
    } else {
        // Startwerte für einen neuen Schnitt (Farbe: die erste noch freie)
        let used: Vec<JsValue> = cuts(g)?.iter().map(|c| get(&c, "color")).collect();
        let cl = items(&colors)?;
        let free = cl.iter().find(|c| !used.iter().any(|u| u == c));
        let color = match free {
            Some(c) if c.is_truthy() => c,
            _ => cl.get(0),
        };
        obj(&[
            ("id", "".into()),
            ("name", "".into()),
            ("color", color),
            ("speed", 1500.into()),
            ("kerf", 1.5.into()),
            ("pierceHeight", 3.8.into()),
            ("pierceDelay", 0.5.into()),
            ("cutHeight", 1.5.into()),
            ("leadIn", 3.into()),
            ("leadOut", 0.into()),
            ("material", "".into()),
            ("thickness", 0.into()),
            ("amps", 0.into()),
            ("notes", "".into()),
        ])
    };
    let sv = |k: &str| -> JsValue { jstr(&get(&src, k)).into() };
    let notes = get(&src, "notes");
    let mats = Array::new();
    for m in MAT_SUGGEST {
        mats.push(&g.t(&format!("plib.mat.{m}"))?);
    }
    Ok(obj(&[
        ("id", if has { get(&cut, "id") } else { JsValue::NULL }),
        ("head", if has { obj(&[("color", get(&cut, "color")), ("name", get(&cut, "name"))]) } else { JsValue::NULL }),
        ("name", get(&src, "name")),
        ("color", get(&src, "color")),
        ("material", get(&src, "material")),
        ("notes", if notes.is_truthy() { notes } else { "".into() }),
        (
            "vals",
            obj(&[
                ("thick", sv("thickness")),
                ("amps", sv("amps")),
                ("speed", sv("speed")),
                ("kerf", sv("kerf")),
                ("lead", sv("leadIn")),
                ("leadout", sv("leadOut")),
                ("ph", sv("pierceHeight")),
                ("pd", sv("pierceDelay")),
                ("ch", sv("cutHeight")),
            ]),
        ),
        ("colors", colors),
        ("mats", mats.into()),
        ("canDel", (has && cuts(g)?.length() > 1).into()),
    ]))
}

/// Seite neu zeichnen (wenn sie da ist); Stand jetzt festhalten, gezeichnet wird danach
fn render(g: &G, with_editor: bool) -> R<()> {
    let Some(page) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("plasma-lib-page")) else { return Ok(()) };
    let list = cuts(g)?;
    if !is_new() && (!sel().is_truthy() || !g.c("getCut", &[sel()])?.is_truthy()) {
        let a = get(&g.c("activeCut", &[])?, "id");
        let f = get(&list.get(0), "id");
        set_sel(if a.is_truthy() {
            a
        } else if f.is_truthy() {
            f
        } else {
            JsValue::NULL
        });
    }
    let st = stringify(&state(g)?)?;
    let ed = if with_editor { Some(stringify(&editor(g)?)?) } else { None };
    let g1 = g.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let _ = (|| -> R<()> {
            if !SKEL.with(|s| *s.borrow()) || page.query_selector(".tlp").ok().flatten().is_none() {
                crate::plasmalib::mount_plasma_lib(page.clone().unchecked_into(), &texts(&g1)?, page_host(&g1))?;
                SKEL.with(|s| *s.borrow_mut() = true);
            }
            crate::plasmalib::plasma_lib_state(&st)?;
            if let Some(ed) = ed {
                crate::plasmalib::plasma_lib_editor(&ed)?;
            }
            Ok(())
        })();
    });
    Ok(())
}

fn page_host(g: &G) -> JsValue {
    let h: JsValue = Object::new().into();
    let f0 = |g: &G, f: fn(&G) -> R<()>| {
        let g = g.clone();
        Closure::<dyn Fn() -> R<()>>::new(move || f(&g)).into_js_value()
    };
    let g1 = g.clone();
    set(
        &h,
        "select",
        Closure::<dyn Fn(JsValue) -> R<()>>::new(move |id: JsValue| {
            set_sel(id);
            set_new(false);
            render(&g1, true)
        })
        .into_js_value(),
    );
    let g1 = g.clone();
    set(&h, "def", Closure::<dyn Fn(JsValue) -> R<()>>::new(move |id: JsValue| g1.c("setActiveCut", &[id]).map(|_| ())).into_js_value());
    set(
        &h,
        "add",
        f0(g, |g| {
            set_new(true);
            render(g, true)
        }),
    );
    set(
        &h,
        "presets",
        f0(g, |g| {
            let g1 = g.clone();
            let cb = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |id: JsValue| {
                set_sel(id);
                set_new(false);
                render(&g1, true)
            })
            .into_js_value();
            g.c("openPlasmaPresetDialog", &[cb]).map(|_| ())
        }),
    );
    set(
        &h,
        "dup",
        f0(g, |g| {
            let s = sel();
            if !s.is_truthy() {
                return Ok(());
            }
            let c = g.c("duplicateCut", &[s])?;
            if c.is_truthy() {
                set_sel(get(&c, "id"));
                render(g, true)?;
            }
            Ok(())
        }),
    );
    set(
        &h,
        "up",
        f0(g, |g| {
            let s = sel();
            if s.is_truthy() {
                g.c("moveCut", &[s, (-1).into()])?;
            }
            Ok(())
        }),
    );
    set(
        &h,
        "down",
        f0(g, |g| {
            let s = sel();
            if s.is_truthy() {
                g.c("moveCut", &[s, 1.into()])?;
            }
            Ok(())
        }),
    );
    let g1 = g.clone();
    set(
        &h,
        "useZ",
        Closure::<dyn Fn(JsValue) -> R<()>>::new(move |b: JsValue| g1.c("setPlasmaSettings", &[obj(&[("useZ", b)])]).map(|_| ())).into_js_value(),
    );
    let g1 = g.clone();
    set(
        &h,
        "setting",
        Closure::<dyn Fn(String, JsValue) -> R<String>>::new(move |key: String, v: JsValue| {
            g1.c("setPlasmaSettings", &[obj(&[(key.as_str(), pf(&v).into())])])?;
            Ok(jstr(&get(&g1.v("plasmaSettings"), &key)))
        })
        .into_js_value(),
    );
    let g1 = g.clone();
    set(
        &h,
        "preview",
        Closure::<dyn Fn(String) -> R<String>>::new(move |json: String| {
            let d = JSON::parse(&json)?;
            let v = get(&d, "vals");
            let n = |k: &str| nz(pf(&get(&v, k)));
            let c = Pv {
                color: jstr(&get(&d, "color")),
                pierce_height: n("ph"),
                cut_height: n("ch"),
                pierce_delay: n("pd"),
                lead_in: n("lead"),
                kerf: n("kerf"),
                thickness: n("thick"),
            };
            let label = g1.tw("plasma.info", &[("f", f2(n("speed")).into()), ("k", f2(c.kerf).into()), ("d", f2(c.pierce_delay).into())])?;
            stringify(&obj(&[("svg", preview_svg(&g1, &c)?.into()), ("label", label)]))
        })
        .into_js_value(),
    );
    let g1 = g.clone();
    set(
        &h,
        "ok",
        Closure::<dyn Fn(String) -> R<()>>::new(move |json: String| {
            let d = JSON::parse(&json)?;
            let v = get(&d, "vals");
            let p = |k: &str| JsValue::from(pf(&get(&v, k)));
            let or0 = |k: &str| {
                let x = pf(&get(&v, k));
                JsValue::from(if x.is_nan() || x == 0.0 { 0.0 } else { x })
            };
            let data = obj(&[
                ("name", get(&d, "name")),
                ("color", get(&d, "color")),
                ("speed", p("speed")),
                ("kerf", p("kerf")),
                ("leadIn", p("lead")),
                ("leadOut", p("leadout")),
                ("pierceHeight", p("ph")),
                ("pierceDelay", p("pd")),
                ("cutHeight", p("ch")),
                ("material", get(&d, "material")),
                ("thickness", or0("thick")),
                ("amps", or0("amps")),
                ("notes", get(&d, "notes")),
            ]);
            // bestehenden Schnitt ändern oder neuen anlegen
            let id = get(&d, "id");
            if id.is_truthy() {
                g1.c("updateCut", &[id.clone(), data])?;
                set_sel(id);
            } else {
                let n = g1.c("addCut", &[data])?;
                set_sel(get(&n, "id"));
                set_new(false);
            }
            render(&g1, true)
        })
        .into_js_value(),
    );
    set(
        &h,
        "cancel",
        f0(g, |g| {
            set_new(false);
            render(g, true)
        }),
    );
    let g1 = g.clone();
    set(
        &h,
        "del",
        Closure::<dyn Fn(JsValue) -> R<()>>::new(move |id: JsValue| {
            let c = g1.c("getCut", &[id])?;
            if !c.is_truthy() {
                return Ok(());
            }
            let msg = jstr(&g1.tw("laser.confirmDelete", &[("name", get(&c, "name"))])?);
            if !web_sys::window().map(|w| w.confirm_with_message(&msg).unwrap_or(false)).unwrap_or(false) {
                return Ok(());
            }
            set_sel(JsValue::NULL);
            g1.c("removeCut", &[get(&c, "id")])?;
            render(&g1, true)
        })
        .into_js_value(),
    );
    h
}

/// host: { t, keysWithPrefix, PLASMA_CHANGED, getCuts, getCut, addCut, updateCut, removeCut, duplicateCut, moveCut,
/// activeCut (Abfrage), setActiveCut, cutInfo, plasmaSettings, setPlasmaSettings, LAYER_COLORS, openPlasmaPresetDialog,
/// fmtLenShort, unitName }
#[wasm_bindgen]
pub fn plasma_page_init(host: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    HOST.with(|h| *h.borrow_mut() = Some(g.clone()));
    if !LISTENING.with(|l| l.replace(true)) {
        let cb = Closure::<dyn Fn()>::new(|| {
            if let Some(g) = HOST.with(|h| h.borrow().clone()) {
                let _ = render(&g, false);
            }
        });
        if let Some(w) = web_sys::window() {
            w.add_event_listener_with_callback(&jstr(&g.v("PLASMA_CHANGED")), cb.as_ref().unchecked_ref())?;
        }
        cb.forget();
    }
    render(&g, true)
}

/// Seite ganz neu aufbauen (z. B. nach Sprachwechsel)
#[wasm_bindgen]
pub fn plasma_page_rebuild(host: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    HOST.with(|h| *h.borrow_mut() = Some(g.clone()));
    if let Some(p) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("plasma-lib-page")) {
        p.set_inner_html("");
    }
    SKEL.with(|s| *s.borrow_mut() = false);
    render(&g, true)
}

/// Einzelteile (für den Vergleich mit der alten Fassung): Seitenansicht und Kurzinfo
#[wasm_bindgen]
pub fn plasma_page_parts(host: JsValue, c: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    let n = |k: &str| jnum(&get(&c, k));
    let pv = Pv {
        color: jstr(&get(&c, "color")),
        pierce_height: n("pierceHeight"),
        cut_height: n("cutHeight"),
        pierce_delay: n("pierceDelay"),
        lead_in: n("leadIn"),
        kerf: n("kerf"),
        thickness: n("thickness"),
    };
    Ok(obj(&[("svg", preview_svg(&g, &pv)?.into()), ("info", info_line(&g, &c)?.into())]))
}
