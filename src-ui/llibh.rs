//! REITER „LASER-BIBLIOTHEK“: ABLAUF UND VORSCHAU-BILD IN RUST – vorher src/ui/laserLibPage.ts.
//!
//! Links die Liste der Laser-Ebenen (★ = Standard-Ebene) mit den Laser-Einstellungen, rechts der Editor mit Vorschau
//! (Linie / Füllen mit Linienabstand und Winkel). Gezeichnet wird in laserlib.rs; die Ebenen bleiben in laserLayers.ts.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::plibh::{esc, f2, js, pf};
use js_sys::{Array, Math, Number, Object, JSON};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

thread_local! {
    /// gewählte Ebene (Kennung) und „neue Ebene“ im Editor
    static SEL: RefCell<JsValue> = RefCell::new(JsValue::NULL);
    static IS_NEW: RefCell<bool> = const { RefCell::new(false) };
    /// Gerüst schon gezeichnet (Sprache gewechselt → neu aufbauen)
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
/// `v.toFixed(n)`
fn fx(v: f64, n: u8) -> String {
    Number::from(v).to_fixed(n).map(String::from).unwrap_or_default()
}
/// `v || d`
fn or(v: f64, d: f64) -> f64 {
    if v == 0.0 || v.is_nan() {
        d
    } else {
        v
    }
}

/// Vorschläge für das Material-Feld (frei überschreibbar)
const MAT_SUGGEST: [&str; 13] =
    ["plywood", "hardwood", "mdf", "acrylic", "cardboard", "paper", "leather", "cork", "felt", "slate", "glass", "anodized", "steel"];
const MODES: [&str; 3] = ["line", "fill", "fill+line"];

struct Pv {
    color: String,
    mode: String,
    interval: f64,
    angle: f64,
    power: f64,
    passes: f64,
    air: bool,
    fill_kind: String,
}

/// Kleines Bild: Form mit Loch, je nach Art umrandet und/oder schraffiert
fn preview_svg(l: &Pv, size: f64) -> String {
    let fill = l.mode != "line";
    let line = l.mode != "fill";
    // Linienabstand übertrieben groß zeigen, sonst sieht man nichts
    let gap = Math::max(3.5, Math::min(16.0, l.interval * 45.0));
    let op = fx(0.35 + 0.65 * Math::max(0.0, Math::min(100.0, l.power)) / 100.0, 2);
    let path = "M40 45 h120 a14 14 0 0 1 14 14 v82 a14 14 0 0 1 -14 14 h-120 a14 14 0 0 1 -14 -14 v-82 a14 14 0 0 1 14 -14 z M100 74 a26 26 0 1 0 0.01 0 z";
    let col = &l.color;
    let mut hatch = String::new();
    if fill {
        let mut lines = String::new();
        let mut y = -150.0;
        while y <= 150.0 {
            let v = fx(y, 2);
            lines += &format!(r#"<line x1="-150" y1="{v}" x2="150" y2="{v}"/>"#);
            y += gap;
        }
        let g = |a: f64| format!(r#"<g transform="translate(100 100) rotate({})" stroke="{col}" stroke-width="1.6" opacity="{op}">{lines}</g>"#, js(a));
        // Ringe: nur angedeutet (Kreise um das Loch und Rechtecke an der Wand reichen fürs Bild)
        let inner = if l.fill_kind == "rings" {
            let mut o = String::new();
            let mut r = 26.0 + gap;
            while r < 120.0 {
                o += &format!(r#"<circle cx="100" cy="100" r="{}"/>"#, fx(r, 1));
                r += gap;
            }
            format!(r#"<g fill="none" stroke="{col}" stroke-width="1.6" opacity="{op}">{o}</g>"#)
        } else {
            g(-l.angle) + &(if l.fill_kind == "cross" { g(90.0 - l.angle) } else { String::new() })
        };
        hatch = format!(r#"<g clip-path="url(#llp-clip)">{inner}</g>"#);
    }
    let outline = if line {
        format!(r#"<path d="{path}" fill="none" fill-rule="evenodd" stroke="{col}" stroke-width="2.4" opacity="{op}"/>"#)
    } else {
        String::new()
    };
    let mut badges = String::new();
    if l.passes > 1.0 {
        badges += &format!(
            r#"<g transform="translate(150 12)"><rect width="40" height="20" rx="10" fill="rgba(255,255,255,0.12)"/><text x="20" y="14.5" text-anchor="middle">{}×</text></g>"#,
            js(l.passes)
        );
    }
    if l.air {
        badges += r#"<g transform="translate(10 12)"><rect width="40" height="20" rx="10" fill="rgba(80,170,255,0.18)"/><text x="20" y="14.5" text-anchor="middle">💨</text></g>"#;
    }
    let sz = js(size);
    format!(
        "<svg class=\"llp-svg\" viewBox=\"0 0 200 200\" width=\"{sz}\" height=\"{sz}\" xmlns=\"http://www.w3.org/2000/svg\">
    <defs><clipPath id=\"llp-clip\"><path d=\"{path}\" clip-rule=\"evenodd\"/></clipPath></defs>
    <rect x=\"1\" y=\"1\" width=\"198\" height=\"198\" rx=\"12\" fill=\"#121218\" stroke=\"rgba(255,255,255,0.08)\"/>
    {hatch}{outline}
    <g class=\"llp-badge\" font-size=\"11\" fill=\"#ddd\">{badges}</g>
  </svg>"
    )
}

fn pv_of(l: &JsValue) -> Pv {
    let n = |k: &str| jnum(&get(l, k));
    Pv {
        color: jstr(&get(l, "color")),
        mode: jstr(&get(l, "mode")),
        interval: n("interval"),
        angle: n("angle"),
        power: n("power"),
        passes: n("passes"),
        air: get(l, "air").is_truthy(),
        fill_kind: jstr(&get(l, "fillKind")),
    }
}

fn info_line(g: &G, l: &JsValue) -> R<String> {
    let th = jnum(&get(l, "thickness"));
    let mut parts: Vec<String> = Vec::new();
    if th > 0.0 {
        parts.push(format!("{} {}", jstr(&g.c("fmtLenShort", &[th.into(), 2.into()])?), jstr(&g.c("unitName", &[])?)));
    }
    let m = get(l, "material");
    if m.is_truthy() {
        parts.push(jstr(&m));
    }
    let mat = parts.join(" ");
    let info = jstr(&g.c("layerInfo", &[l.clone()])?);
    Ok(if mat.is_empty() { info } else { format!("{info} · {mat}") })
}

fn glyph(l: &JsValue) -> &'static str {
    let m = get(l, "mode");
    if m == JsValue::from("line") {
        ""
    } else if m == JsValue::from("fill") {
        "▦"
    } else {
        "▣"
    }
}

fn layers(g: &G) -> R<Array> {
    items(&g.c("getLayers", &[])?)
}

fn texts(g: &G) -> R<String> {
    let o = Object::new();
    let keys = Array::new();
    for p in ["llib.", "laser."] {
        for k in items(&g.c("keysWithPrefix", &[p.into()])?)?.iter() {
            keys.push(&k);
        }
    }
    for k in ["tl.notes", "dlg.cancel", "tool.save", "tool.create"] {
        keys.push(&k.into());
    }
    for k in keys.iter() {
        js_sys::Reflect::set(&o, &k, &g.c("t", &[k.clone()])?)?;
    }
    stringify(&o.into())
}

fn state(g: &G) -> R<JsValue> {
    let list = layers(g)?;
    let (s, nw) = (sel(), is_new());
    let act = g.c("activeLayer", &[])?;
    let rows = Array::new();
    for (i, l) in list.iter().enumerate() {
        rows.push(&obj(&[
            ("id", get(&l, "id")),
            ("color", get(&l, "color")),
            ("glyph", glyph(&l).into()),
            ("no", (i + 1).to_string().into()),
            ("name", get(&l, "name")),
            ("info", info_line(g, &l)?.into()),
            ("sel", (!nw && get(&l, "id") == s).into()),
            ("def", (get(&act, "id") == get(&l, "id")).into()),
        ]));
    }
    let ls = g.v("laserSettings");
    let last = if list.length() > 0 { list.get(list.length() - 1) } else { JsValue::UNDEFINED };
    Ok(obj(&[
        ("items", rows.into()),
        ("isNew", nw.into()),
        ("smax", jstr(&get(&ls, "sMax")).into()),
        ("dyn", get(&ls, "dynamic")),
        ("corner", get(&ls, "cornerPower")),
        ("cacc", jstr(&get(&ls, "cornerAccel")).into()),
        ("cmin", jstr(&get(&ls, "cornerMin")).into()),
        ("kerf", jstr(&get(&ls, "kerf")).into()),
        ("scan", g.c("formatScanText", &[get(&ls, "scanOffsets")])?),
        ("dupOff", (nw || !s.is_truthy()).into()),
        ("upOff", (nw || get(&list.get(0), "id") == s).into()),
        ("downOff", (nw || get(&last, "id") == s).into()),
    ]))
}

/// Knopf-Inhalt einer Art (kleines Bild + Name)
fn mode_button_html(g: &G, m: &str) -> R<String> {
    let pv = Pv {
        color: "#c9c9d6".into(),
        mode: m.into(),
        interval: 0.22,
        angle: 45.0,
        power: 100.0,
        passes: 1.0,
        air: false,
        fill_kind: "undefined".into(),
    };
    Ok(format!("\n      {}<span>{}</span>", preview_svg(&pv, 40.0), esc(&jstr(&g.t(&format!("laser.mode.{m}"))?))))
}

fn editor(g: &G) -> R<JsValue> {
    let layer = if is_new() { JsValue::NULL } else { g.c("getLayer", &[sel()])? };
    let has = layer.is_truthy();
    let colors = g.v("LAYER_COLORS");
    let src: JsValue = if has {
        Object::assign(&Object::new(), layer.unchecked_ref::<Object>()).into()
    } else {
        // Startwerte für eine neue Ebene (Farbe: die erste noch freie)
        let used: Vec<JsValue> = layers(g)?.iter().map(|l| get(&l, "color")).collect();
        let cl = items(&colors)?;
        let color = match cl.iter().find(|c| !used.iter().any(|u| u == c)) {
            Some(c) if c.is_truthy() => c,
            _ => cl.get(0),
        };
        obj(&[
            ("id", "".into()),
            ("name", "".into()),
            ("color", color),
            ("mode", "line".into()),
            ("power", 50.into()),
            ("speed", 1000.into()),
            ("fillPower", 50.into()),
            ("fillSpeed", 1000.into()),
            ("passes", 1.into()),
            ("interval", 0.1.into()),
            ("angle", 0.into()),
            ("fillKind", "lines".into()),
            ("air", false.into()),
            ("leadIn", 0.into()),
            ("overcut", 0.into()),
            ("zStep", 0.into()),
            ("material", "".into()),
            ("thickness", 0.into()),
            ("notes", "".into()),
        ])
    };
    let sv = |k: &str| -> JsValue { jstr(&get(&src, k)).into() };
    let notes = get(&src, "notes");
    let modes = Array::new();
    for m in MODES {
        modes.push(&obj(&[("m", m.into()), ("html", mode_button_html(g, m)?.into()), ("tip", g.t(&format!("llib.modeTip.{m}"))?)]));
    }
    let kinds = Array::new();
    for k in items(&g.v("FILL_KINDS"))?.iter() {
        kinds.push(&obj(&[("k", k.clone()), ("label", g.t(&format!("laser.fillKind.{}", jstr(&k)))?)]));
    }
    let mats = Array::new();
    for m in MAT_SUGGEST {
        mats.push(&g.t(&format!("llib.mat.{m}"))?);
    }
    Ok(obj(&[
        ("id", if has { get(&layer, "id") } else { JsValue::NULL }),
        (
            "head",
            if has {
                obj(&[("color", get(&layer, "color")), ("glyph", glyph(&layer).into()), ("name", get(&layer, "name"))])
            } else {
                JsValue::NULL
            },
        ),
        ("name", get(&src, "name")),
        ("color", get(&src, "color")),
        ("mode", get(&src, "mode")),
        ("material", get(&src, "material")),
        ("notes", if notes.is_truthy() { notes } else { "".into() }),
        ("air", get(&src, "air")),
        ("fillKind", get(&src, "fillKind")),
        (
            "vals",
            obj(&[
                ("power", sv("power")),
                ("speed", sv("speed")),
                ("passes", sv("passes")),
                ("leadin", sv("leadIn")),
                ("overcut", sv("overcut")),
                ("zstep", sv("zStep")),
                ("fill-power", sv("fillPower")),
                ("fill-speed", sv("fillSpeed")),
                ("interval", sv("interval")),
                ("angle", sv("angle")),
                ("thick", sv("thickness")),
            ]),
        ),
        ("colors", colors),
        ("modes", modes.into()),
        ("kinds", kinds.into()),
        ("mats", mats.into()),
        ("canDel", (has && layers(g)?.length() > 1).into()),
    ]))
}

/// Vorschau-Bild, Zeile darunter und dpi aus den Feldwerten
fn preview_of(g: &G, d: &JsValue) -> R<(Pv, String, String)> {
    let v = get(d, "vals");
    let val = |k: &str| pf(&get(&v, k));
    let mode = jstr(&get(d, "mode"));
    let prev = Pv {
        color: jstr(&get(d, "color")),
        mode: mode.clone(),
        interval: or(val("interval"), 0.1),
        angle: or(val("angle"), 0.0),
        power: or(val("power"), 0.0),
        passes: Math::max(1.0, Math::round(or(val("passes"), 1.0))),
        air: get(d, "air").is_truthy(),
        fill_kind: jstr(&get(d, "fillKind")),
    };
    let mut label = jstr(&g.tw(
        "laser.info",
        &[("mode", g.t(&format!("laser.mode.{mode}"))?), ("p", f2(prev.power).into()), ("f", f2(or(val("speed"), 0.0)).into())],
    )?);
    if prev.passes > 1.0 {
        label += &format!(" · {}×", js(prev.passes));
    }
    let iv = val("interval");
    let dpi = if iv > 0.0 { jstr(&g.tw("llib.dpi", &[("dpi", Math::round(25.4 / iv).into())])?) } else { String::new() };
    Ok((prev, label, dpi))
}

/// Seite neu zeichnen (wenn sie da ist); Stand jetzt festhalten, gezeichnet wird danach
fn render(g: &G, with_editor: bool) -> R<()> {
    let Some(page) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("laser-lib-page")) else { return Ok(()) };
    let list = layers(g)?;
    if !is_new() && (!sel().is_truthy() || !g.c("getLayer", &[sel()])?.is_truthy()) {
        let a = get(&g.c("activeLayer", &[])?, "id");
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
                crate::laserlib::mount_laser_lib(page.clone().unchecked_into(), &texts(&g1)?, page_host(&g1))?;
                SKEL.with(|s| *s.borrow_mut() = true);
            }
            crate::laserlib::laser_lib_state(&st)?;
            if let Some(ed) = ed {
                crate::laserlib::laser_lib_editor(&ed)?;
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
    let f1 = |g: &G, f: fn(&G, JsValue) -> R<()>| {
        let g = g.clone();
        Closure::<dyn Fn(JsValue) -> R<()>>::new(move |a: JsValue| f(&g, a)).into_js_value()
    };
    set(
        &h,
        "select",
        f1(g, |g, id| {
            set_sel(id);
            set_new(false);
            render(g, true)
        }),
    );
    set(&h, "def", f1(g, |g, id| g.c("setActiveLayer", &[id]).map(|_| ())));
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
            g.c("openLaserPresetDialog", &[cb]).map(|_| ())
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
            let c = g.c("duplicateLayer", &[s])?;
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
                g.c("moveLayer", &[s, (-1).into()])?;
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
                g.c("moveLayer", &[s, 1.into()])?;
            }
            Ok(())
        }),
    );
    set(&h, "dyn", f1(g, |g, b| g.c("setLaserSettings", &[obj(&[("dynamic", b)])]).map(|_| ())));
    set(&h, "corner", f1(g, |g, b| g.c("setLaserSettings", &[obj(&[("cornerPower", b)])]).map(|_| ())));
    let g1 = g.clone();
    // Einstellung übernehmen; Rückgabe = Text fürs Feld (nur bei S-Max, Spalt und Versatz)
    set(
        &h,
        "setting",
        Closure::<dyn Fn(String, JsValue) -> R<JsValue>>::new(move |key: String, v: JsValue| {
            let ls = || g1.v("laserSettings");
            let put = |k: &str, x: JsValue| g1.c("setLaserSettings", &[obj(&[(k, x)])]);
            match key.as_str() {
                "sMax" | "kerf" => {
                    put(&key, pf(&v).into())?;
                    Ok(jstr(&get(&ls(), &key)).into())
                }
                "scan" => {
                    put("scanOffsets", g1.c("parseScanText", &[v])?)?;
                    g1.c("formatScanText", &[get(&ls(), "scanOffsets")])
                }
                "cornerAccel" | "cornerMin" => {
                    put(&key, pf(&v).into())?;
                    Ok(JsValue::UNDEFINED)
                }
                _ => Ok(JsValue::UNDEFINED),
            }
        })
        .into_js_value(),
    );
    let g1 = g.clone();
    set(
        &h,
        "preview",
        Closure::<dyn Fn(String) -> R<String>>::new(move |json: String| {
            let d = JSON::parse(&json)?;
            let (prev, label, dpi) = preview_of(&g1, &d)?;
            stringify(&obj(&[("svg", preview_svg(&prev, 210.0).into()), ("label", label.into()), ("dpi", dpi.into())]))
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
            let o0 = |k: &str| JsValue::from(or(pf(&get(&v, k)), 0.0));
            let data = obj(&[
                ("name", get(&d, "name")),
                ("color", get(&d, "color")),
                ("mode", get(&d, "mode")),
                ("power", p("power")),
                ("speed", p("speed")),
                ("passes", p("passes")),
                ("interval", p("interval")),
                ("angle", p("angle")),
                ("air", get(&d, "air")),
                ("leadIn", o0("leadin")),
                ("overcut", o0("overcut")),
                ("zStep", o0("zstep")),
                ("fillKind", get(&d, "fillKind")),
                ("fillPower", p("fill-power")),
                ("fillSpeed", p("fill-speed")),
                ("material", mc(&get(&d, "material"), "trim", &[])?),
                ("thickness", o0("thick")),
                ("notes", get(&d, "notes")),
            ]);
            // bestehende Ebene ändern oder neue anlegen
            let id = get(&d, "id");
            if id.is_truthy() {
                g1.c("updateLayer", &[id.clone(), data])?;
                set_sel(id);
            } else {
                let n = g1.c("addLayer", &[data])?;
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
    set(
        &h,
        "del",
        f1(g, |g, id| {
            let l = g.c("getLayer", &[id])?;
            if !l.is_truthy() {
                return Ok(());
            }
            let msg = jstr(&g.tw("laser.confirmDelete", &[("name", get(&l, "name"))])?);
            if !web_sys::window().map(|w| w.confirm_with_message(&msg).unwrap_or(false)).unwrap_or(false) {
                return Ok(());
            }
            set_sel(JsValue::NULL);
            g.c("removeLayer", &[get(&l, "id")])?;
            render(g, true)
        }),
    );
    h
}

/// host: { t, keysWithPrefix, LAYERS_CHANGED, getLayers, getLayer, addLayer, updateLayer, removeLayer, duplicateLayer, moveLayer,
/// activeLayer (Abfrage), setActiveLayer, layerInfo, laserSettings, setLaserSettings, FILL_KINDS, LAYER_COLORS, openLaserPresetDialog,
/// fmtLenShort, unitName, formatScanText, parseScanText }
#[wasm_bindgen]
pub fn laser_page_init(host: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    HOST.with(|h| *h.borrow_mut() = Some(g.clone()));
    if !LISTENING.with(|l| l.replace(true)) {
        let cb = Closure::<dyn Fn()>::new(|| {
            if let Some(g) = HOST.with(|h| h.borrow().clone()) {
                let _ = render(&g, false);
            }
        });
        if let Some(w) = web_sys::window() {
            w.add_event_listener_with_callback(&jstr(&g.v("LAYERS_CHANGED")), cb.as_ref().unchecked_ref())?;
        }
        cb.forget();
    }
    render(&g, true)
}

/// Sprache gewechselt: komplett neu aufbauen
#[wasm_bindgen]
pub fn laser_page_rebuild(host: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    HOST.with(|h| *h.borrow_mut() = Some(g.clone()));
    if let Some(p) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("laser-lib-page")) {
        p.set_inner_html("");
    }
    SKEL.with(|s| *s.borrow_mut() = false);
    render(&g, true)
}

/// Einzelteile (für den Vergleich mit der alten Fassung): Vorschau-Bild, Kurzinfo, Knopf-Inhalt und Vorschau aus Feldwerten
#[wasm_bindgen]
pub fn laser_page_parts(host: JsValue, l: JsValue, size: f64, form: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    let (prev, label, dpi) = preview_of(&g, &form)?;
    let btns = Array::new();
    for m in MODES {
        btns.push(&mode_button_html(&g, m)?.into());
    }
    Ok(obj(&[
        ("svg", preview_svg(&pv_of(&l), size).into()),
        ("info", info_line(&g, &l)?.into()),
        ("modes", btns.into()),
        ("form", obj(&[("svg", preview_svg(&prev, 210.0).into()), ("label", label.into()), ("dpi", dpi.into())])),
    ]))
}
