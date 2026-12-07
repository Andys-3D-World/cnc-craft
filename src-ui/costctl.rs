//! KOSTENRECHNER: ABLAUF IN RUST – vorher src/ui/costCalc.ts.
//!
//! Was kostet das Teil, was sollte es kosten? Maschinenzeit (Laufzeit aus dem G-Code × Stundensatz), Material (Fläche der
//! Teile + Rand oder ganze Platte × Preis pro m² + Verschnitt), Arbeit (Einrichten + Nacharbeit), Extras, Stückzahl,
//! Aufschlag und Mengenrabatt. Hier: gemerkte Werte laden und prüfen, Felder lesen, Preisliste, Ergebnis-Zeilen, Text zum
//! Kopieren und CSV. Gerechnet wird in calc (op "cost"), das Fenster ist cost.rs. Zahlen und Texte werden mit den
//! Browser-Funktionen geformt (toLocaleString, toFixed, trim …), damit alles wie vorher aussieht.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Function, Math, Object, Promise, Reflect, Uint8Array, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

const KEY: &str = "cnc_craft_cost";
const NUMS: [&str; 9] = ["machineRate", "matPrice", "waste", "setupMin", "pieceMin", "laborRate", "extra", "qty", "markup"];
const DEF_TIERS: [(f64, f64); 3] = [(10.0, 25.0), (50.0, 20.0), (100.0, 15.0)];

fn tiers_def() -> Array {
    DEF_TIERS.iter().map(|&(q, m)| obj(&[("qty", q.into()), ("markup", m.into())])).collect()
}
/// Vorgaben (Reihenfolge der Schlüssel wie vorher)
fn def() -> JsValue {
    obj(&[
        ("machineRate", 3.into()),
        ("matPrice", 15.into()),
        ("matArea", "parts".into()),
        ("waste", 15.into()),
        ("setupMin", 10.into()),
        ("pieceMin", 5.into()),
        ("laborRate", 20.into()),
        ("extra", 0.into()),
        ("qty", 1.into()),
        ("markup", 30.into()),
        ("currency", "€".into()),
        ("prices", Array::new().into()),
        ("matName", "".into()),
        ("tiersOn", false.into()),
        ("tiers", tiers_def().into()),
    ])
}
fn n(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}
/// String-Methoden wie im Browser (trim, slice, toLowerCase …)
fn sm(s: &JsValue, m: &str, args: &[JsValue]) -> R<JsValue> {
    mc(s, m, args)
}
fn trim(s: &JsValue) -> R<JsValue> {
    sm(s, "trim", &[])
}
fn lower(s: &JsValue) -> R<String> {
    Ok(jstr(&sm(s, "toLowerCase", &[])?))
}
fn pf(s: &JsValue) -> f64 {
    js_sys::parse_float(&jstr(s))
}
fn fixed(v: f64, d: u32) -> R<f64> {
    Ok(jnum(&mc(&v.into(), "toFixed", &[d.into()])?))
}

/// Gemerkte Werte laden; Unbrauchbares → Vorgabe
fn load() -> JsValue {
    let r: R<JsValue> = (|| {
        let raw = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .ok_or_else(|| terr("no storage"))?
            .get_item(KEY)?
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "{}".into());
        let s = JSON::parse(&raw)?;
        if s.is_null() || s.is_undefined() {
            return Err(terr("null"));
        }
        let o = def();
        for k in NUMS {
            let v = n(&s, k);
            if v.is_finite() && v >= 0.0 {
                set(&o, k, v);
            }
        }
        if get(&s, "matArea").as_string().as_deref() == Some("sheet") {
            set(&o, "matArea", "sheet");
        }
        let cur = get(&s, "currency");
        if cur.is_string() && trim(&cur)?.is_truthy() {
            set(&o, "currency", sm(&trim(&cur)?, "slice", &[0.into(), 4.into()])?);
        }
        set(&o, "qty", Math::max(1.0, Math::round(n(&o, "qty"))));
        let prices = Array::new();
        let sp = get(&s, "prices");
        if Array::is_array(&sp) {
            for x in Array::from(&sp).iter() {
                let name = get(&x, "name");
                if !(x.is_truthy() && name.is_string() && trim(&name)?.is_truthy() && n(&x, "price") >= 0.0) {
                    continue;
                }
                if prices.length() >= 100 {
                    break;
                }
                prices.push(&obj(&[("name", sm(&trim(&name)?, "slice", &[0.into(), 60.into()])?), ("price", n(&x, "price").into())]));
            }
        }
        set(&o, "prices", prices.clone());
        let mn = get(&s, "matName");
        let ok = mn.is_string() && prices.iter().any(|x| get(&x, "name") == mn);
        set(&o, "matName", if ok { mn } else { "".into() });
        set(&o, "tiersOn", get(&s, "tiersOn") == JsValue::TRUE);
        let st = get(&s, "tiers");
        let tiers: Array = DEF_TIERS
            .iter()
            .enumerate()
            .map(|(i, &(dq, dm))| {
                let x = if Array::is_array(&st) { Array::from(&st).get(i as u32) } else { JsValue::NULL };
                let (q, m) = (n(&x, "qty"), n(&x, "markup"));
                obj(&[
                    ("qty", (if q >= 0.0 { Math::round(q) } else { dq }).into()),
                    ("markup", (if m >= 0.0 { m } else { dm }).into()),
                ])
            })
            .collect();
        set(&o, "tiers", tiers);
        Ok(o)
    })();
    r.unwrap_or_else(|_| def())
}

fn hms(s: f64) -> String {
    let h = Math::floor(s / 3600.0);
    let m = Math::floor((s % 3600.0) / 60.0);
    let sec = Math::round(s % 60.0);
    let js = |v: f64| jstr(&v.into());
    let pad = |v: f64| {
        let t = js(v);
        if t.encode_utf16().count() < 2 { format!("0{t}") } else { t }
    };
    if h > 0.0 {
        format!("{} h {} min", js(h), pad(m))
    } else if m > 0.0 {
        format!("{} min {} s", js(m), pad(sec))
    } else {
        format!("{} s", js(sec))
    }
}

/// Felder lesen (vals: Feld-Kennung → Text); ungültig/negativ → Vorgabe
fn read_cost(vals: &JsValue, tiers_on: bool, prices: &JsValue) -> R<JsValue> {
    let val = |id: &str| -> JsValue {
        let v = get(vals, id);
        if v.is_null() || v.is_undefined() { "".into() } else { jstr(&v).into() }
    };
    let nf = |id: &str, d: f64| {
        let v = pf(&val(id));
        if v.is_finite() && v >= 0.0 { v } else { d }
    };
    let cur = sm(&trim(&val("co-cur"))?, "slice", &[0.into(), 4.into()])?;
    let tiers: Array = (0..3)
        .map(|i| obj(&[("qty", Math::round(nf(&format!("co-tq{i}"), 0.0)).into()), ("markup", nf(&format!("co-tm{i}"), 0.0).into())]))
        .collect();
    Ok(obj(&[
        ("machineRate", nf("co-mrate", 3.0).into()),
        ("matPrice", nf("co-mprice", 15.0).into()),
        ("matArea", (if jstr(&val("co-area")) == "sheet" { "sheet" } else { "parts" }).into()),
        ("waste", nf("co-waste", 15.0).into()),
        ("setupMin", nf("co-setup", 10.0).into()),
        ("pieceMin", nf("co-piece", 5.0).into()),
        ("laborRate", nf("co-lrate", 20.0).into()),
        ("extra", nf("co-extra", 0.0).into()),
        ("qty", Math::max(1.0, Math::round(nf("co-qty", 1.0))).into()),
        ("markup", nf("co-markup", 30.0).into()),
        ("currency", if cur.is_truthy() { cur } else { "€".into() }),
        ("prices", prices.clone()),
        ("matName", val("co-mat")),
        ("tiersOn", tiers_on.into()),
        ("tiers", tiers.into()),
    ]))
}

/// Eintrag der Preisliste speichern (gleicher Name ohne Groß/klein = ändern); gibt den gewählten Namen, null = Name fehlt
fn add_price(prices: &Array, raw_name: &JsValue, raw_price: &JsValue) -> R<JsValue> {
    let name = sm(&trim(raw_name)?, "slice", &[0.into(), 60.into()])?;
    let v = pf(raw_price);
    if !name.is_truthy() {
        return Ok(JsValue::NULL);
    }
    let price = if v.is_finite() && v >= 0.0 { v } else { 0.0 };
    let ln = lower(&name)?;
    let mut hit = JsValue::UNDEFINED;
    for p in prices.iter() {
        if lower(&get(&p, "name"))? == ln {
            hit = p;
            break;
        }
    }
    if hit.is_undefined() {
        prices.push(&obj(&[("name", name.clone()), ("price", price.into())]));
    } else {
        set(&hit, "price", price);
    }
    prices.sort_by(&mut |a: JsValue, b: JsValue| -> i32 {
        jnum(&mc(&get(&a, "name"), "localeCompare", &[get(&b, "name")]).unwrap_or(JsValue::from(0))) as i32
    });
    Ok(if hit.is_undefined() { name } else { get(&hit, "name") })
}

fn row(k: JsValue, v: String, s: bool) -> JsValue {
    obj(&[("t", "row".into()), ("k", k), ("v", v.into()), ("s", s.into())])
}

/// Ergebnis für Anzeige, Kopieren und CSV: { items, csvRows, text }
fn cost_result(g: &G, r: &JsValue, o: &JsValue) -> R<JsValue> {
    let lang = g.c("currentLanguage", &[])?;
    let loc = |v: f64, opts: JsValue| -> R<String> { Ok(jstr(&mc(&v.into(), "toLocaleString", &[lang.clone(), opts])?)) };
    let fmt = |v: f64| loc(v, obj(&[("minimumFractionDigits", 2.into()), ("maximumFractionDigits", 2.into())]));
    let cur = jstr(&get(o, "currency"));
    let c = |v: f64| -> R<String> { Ok(format!("{} {}", fmt(v)?, cur)) };
    let t = |k: &str| g.t(k);
    let tn = || g.tw("cost.priceTotal", &[("n", get(o, "qty"))]);
    let qty = n(o, "qty");
    let qs = jstr(&get(o, "qty"));
    let rv = |k: &str| n(r, k);
    let times = |s: String| if qty > 1.0 { format!("{s} × {qs}") } else { s };
    let hr = || obj(&[("t", "hr".into())]);
    let items = Array::new();
    items.push(&row(t("cost.time")?, times(hms(rv("timeS"))), false));
    let area = loc(rv("areaM2"), obj(&[("maximumSignificantDigits", 3.into())]))?;
    items.push(&row(t("cost.area")?, times(format!("{area} m²")), false));
    items.push(&hr());
    items.push(&row(t("cost.gMachine")?, c(rv("machine"))?, false));
    items.push(&row(t("cost.gMaterial")?, c(rv("material"))?, false));
    items.push(&row(t("cost.gLabor")?, c(rv("labor"))?, false));
    if rv("extras") > 0.0 {
        items.push(&row(t("cost.extras")?, c(rv("extras"))?, false));
    }
    items.push(&hr());
    items.push(&row(t("cost.total")?, c(rv("total"))?, true));
    if qty > 1.0 {
        items.push(&row(t("cost.perPiece")?, c(rv("perPiece"))?, false));
    }
    items.push(&hr());
    let tier = get(r, "tier").is_truthy();
    items.push(&row(t(if tier { "cost.markupTier" } else { "cost.markup" })?, format!("{} %", fmt(rv("markup"))?), false));
    let green = Array::new();
    green.push(&row(t("cost.pricePiece")?, c(rv("pricePiece"))?, true));
    if qty > 1.0 {
        green.push(&row(tn()?, c(rv("priceTotal"))?, true));
    }
    items.push(&obj(&[("t", "green".into()), ("rows", green.into())]));
    items.push(&row(t("cost.profit")?, c(rv("priceTotal") - rv("total"))?, false));

    let csv = Array::new();
    let line = |a: JsValue, b: JsValue, u: JsValue| -> JsValue { [a, b, u].iter().collect::<Array>().into() };
    let curv: JsValue = cur.clone().into();
    csv.push(&line(t("cost.qty")?, get(o, "qty"), t("cost.pcs")?));
    csv.push(&line(t("cost.time")?, fixed(rv("timeS") / 60.0, 2)?.into(), "min".into()));
    csv.push(&line(t("cost.area")?, fixed(rv("areaM2"), 5)?.into(), "m²".into()));
    let mn = get(o, "matName");
    if mn.is_truthy() {
        csv.push(&line(t("cost.matList")?, mn, "".into()));
    }
    for (k, v) in [("cost.gMachine", "machine"), ("cost.gMaterial", "material"), ("cost.gLabor", "labor"), ("cost.extras", "extras"), ("cost.total", "total"), ("cost.perPiece", "perPiece")] {
        csv.push(&line(t(k)?, fixed(rv(v), 2)?.into(), curv.clone()));
    }
    csv.push(&line(t("cost.markup")?, fixed(rv("markup"), 2)?.into(), "%".into()));
    csv.push(&line(t("cost.pricePiece")?, fixed(rv("pricePiece"), 2)?.into(), curv.clone()));
    csv.push(&line(tn()?, fixed(rv("priceTotal"), 2)?.into(), curv.clone()));
    csv.push(&line(t("cost.profit")?, fixed(rv("priceTotal") - rv("total"), 2)?.into(), curv.clone()));

    let ts = |k: &str| -> R<String> { Ok(jstr(&t(k)?)) };
    let mut text = vec![
        format!("{} – {} {}", ts("cost.title")?, qs, ts("cost.pcs")?),
        format!("{}: {}", ts("cost.time")?, hms(rv("timeS"))),
        format!("{}: {}", ts("cost.gMachine")?, c(rv("machine"))?),
        format!("{}: {}", ts("cost.gMaterial")?, c(rv("material"))?),
        format!("{}: {}", ts("cost.gLabor")?, c(rv("labor"))?),
    ];
    if rv("extras") > 0.0 {
        text.push(format!("{}: {}", ts("cost.extras")?, c(rv("extras"))?));
    }
    text.push(format!("{}: {}", ts("cost.total")?, c(rv("total"))?));
    text.push(format!("{}: {}", ts("cost.pricePiece")?, c(rv("pricePiece"))?));
    if qty > 1.0 {
        text.push(format!("{}: {}", jstr(&tn()?), c(rv("priceTotal"))?));
    }
    Ok(obj(&[("items", items.into()), ("csvRows", csv.into()), ("text", text.join("\n").into())]))
}

fn say(log: &JsValue, s: JsValue) -> R<()> {
    fcall(log, &JsValue::NULL, &[s], "log").map(|_| ())
}

/// Kopieren (geht das nicht: Text in die Konsole)
async fn copy_text(g: &G, text: String, log: &JsValue) -> R<()> {
    let r: R<()> = async {
        let nav = Reflect::get(&js_sys::global(), &"navigator".into())?;
        let cb = pget(&nav, "clipboard")?;
        JsFuture::from(Promise::resolve(&mc(&cb, "writeText", &[text.clone().into()])?)).await?;
        Ok(())
    }
    .await;
    match r {
        Ok(()) => say(log, g.t("cost.copied")?),
        Err(_) => say(log, text.into()),
    }
}

/// CSV: Dezimalkomma-Sprachen bekommen „;“ als Trenner (so öffnet Excel die Datei richtig)
async fn save_csv(g: &G, rows: &JsValue, log: &JsValue) -> R<()> {
    let lang = g.c("currentLanguage", &[])?;
    let comma = jstr(&mc(&1.5.into(), "toLocaleString", &[lang])?).contains(',');
    let sep = if comma { ";" } else { "," };
    let cell = |v: &JsValue| -> String {
        let s = if v.as_f64().is_some() {
            let s = jstr(v);
            if comma { s.replacen('.', ",", 1) } else { s }
        } else {
            jstr(v)
        };
        if s.contains(['"', ';', ',', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    };
    let mut lines = vec![[g.t("cost.csvItem")?, g.t("cost.csvValue")?, g.t("cost.csvUnit")?].iter().map(&cell).collect::<Vec<_>>().join(sep)];
    for r in items(rows)?.iter() {
        lines.push(Array::from(&r).iter().map(|v| cell(&v)).collect::<Vec<_>>().join(sep));
    }
    let csv = format!("\u{feff}{}\r\n", lines.join("\r\n"));
    let r: R<()> = async {
        let filters: Array = [obj(&[("name", "CSV".into()), ("extensions", ["csv"].iter().map(|s| JsValue::from(*s)).collect::<Array>().into())])].iter().collect();
        let p = g.c("save", &[obj(&[("title", g.t("cost.csv")?), ("defaultPath", g.t("cost.csvFile")?), ("filters", filters.into())])])?;
        let path = JsFuture::from(Promise::resolve(&p)).await?;
        if !path.is_truthy() {
            return Ok(());
        }
        let data = Uint8Array::from(csv.as_bytes());
        JsFuture::from(Promise::resolve(&g.c("writeFile", &[path.clone(), data.into()])?)).await?;
        say(log, g.tw("cost.csvSaved", &[("p", path)])?)
    }
    .await;
    if let Err(e) = r {
        say(log, g.tw("gcw.saveError", &[("e", jstr(&e).into())])?)?;
    }
    Ok(())
}

/// Werte fürs Fenster: gemerkt, Material aus der Vermutung (Laser-Ebenen) gewählt
fn window_init(guess: &str) -> R<JsValue> {
    let init = load();
    let prices = Array::from(&get(&init, "prices"));
    if !guess.is_empty() {
        let gs = lower(&guess.into())?;
        let mut hit = JsValue::UNDEFINED;
        for x in prices.iter() {
            if lower(&get(&x, "name"))? == gs {
                hit = x;
                break;
            }
        }
        if hit.is_undefined() {
            for x in prices.iter() {
                let nm = lower(&get(&x, "name"))?;
                if nm.contains(&gs) || gs.contains(&nm) {
                    hit = x;
                    break;
                }
            }
        }
        if !hit.is_undefined() {
            set(&init, "matName", get(&hit, "name"));
        }
    }
    let mn = get(&init, "matName");
    if let Some(sel) = prices.iter().find(|x| get(x, "name") == mn) {
        set(&init, "matPrice", get(&sel, "price"));
    }
    Ok(init)
}

struct St {
    text: String,
    csv: JsValue,
    on_result: Option<Function>,
}

fn open_window(g: &G, time_s: f64, parts_m2: f64, st: &JsValue, guess: &str, log: &JsValue) -> R<()> {
    let sheet_m2 = n(st, "w") * n(st, "h") / 1e6;
    let init = window_init(guess)?;
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("cost-overlay")) {
        e.remove();
    }
    let tx = Object::new();
    let keys: Array = items(&g.c("keysWithPrefix", &["cost.".into()])?)?.iter().collect();
    keys.push(&"dlg.close".into());
    for k in keys.iter() {
        Reflect::set(&tx, &k, &g.c("t", &[k.clone()])?)?;
    }
    let prices: Array = Array::from(&get(&init, "prices")).iter().map(|x| -> JsValue { Object::assign(&Object::new(), x.unchecked_ref()).into() }).collect::<Array>();
    let state = Rc::new(RefCell::new(St { text: String::new(), csv: Array::new().into(), on_result: None }));
    // Ergebnis zeigen (nur solange das Fenster offen ist)
    let (g1, s1) = (g.clone(), state.clone());
    let done = Closure::<dyn Fn(JsValue, JsValue) -> R<()>>::new(move |r: JsValue, o: JsValue| {
        if web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("cost-overlay")).is_none() {
            return Ok(());
        }
        let out = cost_result(&g1, &r, &get(&o, "o"))?;
        let cb = {
            let mut s = s1.borrow_mut();
            s.text = jstr(&get(&out, "text"));
            s.csv = get(&out, "csvRows");
            s.on_result.clone()
        };
        if let Some(f) = cb {
            f.call1(&JsValue::NULL, &stringify(&get(&out, "items"))?.into())?;
        }
        Ok(())
    })
    .into_js_value();
    let wrap = Closure::<dyn Fn(JsValue) -> JsValue>::new(|x: JsValue| {
        let base: Object = obj(&[("op", "cost".into())]).unchecked_into();
        let job = Object::assign(&base, x.unchecked_ref::<Object>());
        obj(&[("job", job.into())])
    })
    .into_js_value();
    let g2 = g.clone();
    let fallback = Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |x: JsValue| g2.c("calcCost", &[get(&x, "timeS"), get(&x, "areaM2"), get(&x, "o")]))
        .into_js_value();
    let calc = g.c("dialogCalc", &["calc_check".into(), wrap, fallback, done])?;

    let host = Object::new();
    let put = |k: &str, v: JsValue| set(&host, k, v);
    let s3 = state.clone();
    put(
        "bind",
        Closure::<dyn Fn(Function)>::new(move |cb: Function| s3.borrow_mut().on_result = Some(cb)).into_js_value(),
    );
    let (c4, p4) = (calc.clone(), prices.clone());
    put(
        "update",
        Closure::<dyn Fn(String) -> R<JsValue>>::new(move |vals: String| {
            let v = JSON::parse(&vals)?;
            let o = read_cost(&v, get(&v, "co-tiers") == JsValue::TRUE, &p4)?;
            if let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
                let _ = ls.set_item(KEY, &stringify(&o)?);
            }
            let area = if get(&o, "matArea").as_string().as_deref() == Some("sheet") { sheet_m2 } else { parts_m2 };
            mc(&c4, "request", &[obj(&[("timeS", time_s.into()), ("areaM2", area.into()), ("o", JSON::parse(&stringify(&o)?)?)])])?;
            Ok(get(&o, "currency"))
        })
        .into_js_value(),
    );
    let p5 = prices.clone();
    put(
        "prices",
        Closure::<dyn Fn() -> R<String>>::new(move || stringify(&p5.iter().map(|x| get(&x, "name")).collect::<Array>().into())).into_js_value(),
    );
    let p6 = prices.clone();
    put(
        "priceOf",
        Closure::<dyn Fn(JsValue) -> JsValue>::new(move |name: JsValue| match p6.iter().find(|p| get(p, "name") == name) {
            Some(x) => jstr(&get(&x, "price")).into(),
            None => JsValue::NULL,
        })
        .into_js_value(),
    );
    let p7 = prices.clone();
    put(
        "setPrice",
        Closure::<dyn Fn(JsValue, JsValue)>::new(move |name: JsValue, val: JsValue| {
            let v = pf(&val);
            if let Some(x) = p7.iter().find(|p| get(p, "name") == name) {
                if v.is_finite() && v >= 0.0 {
                    set(&x, "price", v);
                }
            }
        })
        .into_js_value(),
    );
    let p8 = prices.clone();
    put(
        "addPrice",
        Closure::<dyn Fn(JsValue, JsValue) -> R<JsValue>>::new(move |name: JsValue, val: JsValue| add_price(&p8, &name, &val)).into_js_value(),
    );
    let p9 = prices.clone();
    put(
        "delPrice",
        Closure::<dyn Fn(JsValue)>::new(move |name: JsValue| {
            if let Some(i) = p9.iter().position(|p| get(&p, "name") == name) {
                p9.splice(i as u32, 1, &JsValue::UNDEFINED);
            }
        })
        .into_js_value(),
    );
    let (g10, c10, s10, l10) = (g.clone(), calc.clone(), state.clone(), log.clone());
    put(
        "copy",
        Closure::<dyn Fn() -> Promise>::new(move || {
            let (g, c, s, l) = (g10.clone(), c10.clone(), s10.clone(), l10.clone());
            future_to_promise(async move {
                JsFuture::from(Promise::resolve(&mc(&c, "settle", &[])?)).await?;
                let text = s.borrow().text.clone();
                copy_text(&g, text, &l).await?;
                Ok(JsValue::UNDEFINED)
            })
        })
        .into_js_value(),
    );
    let (g11, c11, s11, l11) = (g.clone(), calc.clone(), state.clone(), log.clone());
    put(
        "csv",
        Closure::<dyn Fn() -> Promise>::new(move || {
            let (g, c, s, l) = (g11.clone(), c11.clone(), s11.clone(), l11.clone());
            future_to_promise(async move {
                JsFuture::from(Promise::resolve(&mc(&c, "settle", &[])?)).await?;
                let rows = s.borrow().csv.clone();
                save_csv(&g, &rows, &l).await?;
                Ok(JsValue::UNDEFINED)
            })
        })
        .into_js_value(),
    );
    let c12 = calc.clone();
    put("close", Closure::<dyn Fn() -> R<JsValue>>::new(move || mc(&c12, "close", &[])).into_js_value());

    let s = |k: &str| jstr(&get(&init, k));
    let mn = get(&init, "matName");
    let tiers: Array = Array::from(&get(&init, "tiers"))
        .iter()
        .map(|x| -> JsValue { [jstr(&get(&x, "qty")), jstr(&get(&x, "markup"))].iter().map(|v| JsValue::from(v.as_str())).collect::<Array>().into() })
        .collect();
    let names: Array = prices.iter().map(|x| get(&x, "name")).collect();
    let init_js = obj(&[
        ("machineRate", s("machineRate").into()),
        ("matPrice", s("matPrice").into()),
        ("matArea", get(&init, "matArea")),
        ("waste", s("waste").into()),
        ("setupMin", s("setupMin").into()),
        ("pieceMin", s("pieceMin").into()),
        ("laborRate", s("laborRate").into()),
        ("extra", s("extra").into()),
        ("qty", s("qty").into()),
        ("markup", s("markup").into()),
        ("currency", get(&init, "currency")),
        ("matName", if prices.iter().any(|x| get(&x, "name") == mn) { mn } else { "".into() }),
        ("tiersOn", get(&init, "tiersOn")),
        ("tiers", tiers.into()),
        ("guess", guess.into()),
        ("sheetW", Math::round(n(st, "w")).into()),
        ("sheetH", Math::round(n(st, "h")).into()),
        ("prices", names.into()),
    ]);
    crate::cost::open_cost_dialog(&stringify(&tx.into())?, &stringify(&init_js)?, host.into())
}

/// Material der benutzten Laser-Ebenen, z. B. „Pappel-Sperrholz 4 mm“ (für die Preisliste); sonst ""
fn guess_of(g: &G, shapes: &JsValue) -> R<String> {
    if !g.c("isLaser", &[])?.is_truthy() {
        return Ok(String::new());
    }
    for l in items(&g.c("layersUsedBy", &[shapes.clone()])?)?.iter() {
        let mut parts: Vec<String> = Vec::new();
        let m = get(&l, "material");
        if m.is_truthy() {
            parts.push(jstr(&m));
        }
        let th = n(&l, "thickness");
        if th > 0.0 {
            parts.push(format!("{} mm", jstr(&fixed(th, 2)?.into())));
        }
        let x = parts.join(" ");
        if trim(&x.clone().into())?.is_truthy() {
            return Ok(x);
        }
    }
    Ok(String::new())
}
/// Fläche der Teile: Umriss aller Formen + 5 mm Rand ringsum (m²)
fn parts_m2(g: &G, shapes: &JsValue) -> R<f64> {
    let list: Array = items(shapes)?
        .iter()
        .filter(|s| get(s, "type").as_string().as_deref() != Some("image") && !get(s, "keepOut").is_truthy())
        .collect();
    let b = g.c("groupBounds", &[list.into()])?;
    if !b.is_truthy() {
        return Ok(0.0);
    }
    let mm = jnum(&g.v("MM"));
    Ok(((n(&b, "maxX") - n(&b, "minX")) / mm + 10.0) * ((n(&b, "maxY") - n(&b, "minY")) / mm + 10.0) / 1e6)
}

/// Reiter Fräsen/Laser → „Kosten berechnen“
#[wasm_bindgen]
pub fn cost_open(host: JsValue, shapes: JsValue, log: JsValue) -> Promise {
    let g = G(host);
    future_to_promise(async move {
        let opts = obj(&[("flat", true.into()), ("preview", true.into())]);
        let res = JsFuture::from(Promise::resolve(&g.c("generateGcodeFull", &[shapes.clone(), opts])?)).await?;
        let gcode = get(&res, "gcode");
        if !gcode.is_truthy() {
            say(&log, get(&res, "none"))?;
            return Ok(JsValue::UNDEFINED);
        }
        let lines = mc(&gcode, "split", &["\n".into()])?;
        let prog = g.c("parseGcodeProgram", &[lines, obj(&[("motion", g.c("motionLimits", &[])?)])])?;
        let time_s = n(&prog, "totalTime");
        let pm = parts_m2(&g, &shapes)?;
        let guess = guess_of(&g, &shapes)?;
        open_window(&g, time_s, pm, &g.c("getStock", &[])?, &guess, &log)?;
        Ok(JsValue::UNDEFINED)
    })
}

/// Das Fenster selbst (Laufzeit und Fläche schon bekannt) – auch ohne G-Code prüfbar
#[wasm_bindgen]
pub fn cost_window(host: JsValue, time_s: f64, parts: f64, st: JsValue, guess: String, log: JsValue) -> Result<(), JsValue> {
    open_window(&G(host), time_s, parts, &st, &guess, &log)
}

// Einzelteile (auch für den Vergleichstest)
#[wasm_bindgen]
pub fn cost_load() -> JsValue {
    load()
}
#[wasm_bindgen]
pub fn cost_window_init(guess: String) -> Result<JsValue, JsValue> {
    window_init(&guess)
}
#[wasm_bindgen]
pub fn cost_read(vals: JsValue, tiers_on: bool, prices: JsValue) -> Result<JsValue, JsValue> {
    read_cost(&vals, tiers_on, &prices)
}
#[wasm_bindgen]
pub fn cost_add_price(prices: Array, name: JsValue, price: JsValue) -> Result<JsValue, JsValue> {
    add_price(&prices, &name, &price)
}
#[wasm_bindgen]
pub fn cost_result_of(host: JsValue, r: JsValue, o: JsValue) -> Result<JsValue, JsValue> {
    cost_result(&G(host), &r, &o)
}
#[wasm_bindgen]
pub fn cost_hms(s: f64) -> String {
    hms(s)
}
#[wasm_bindgen]
pub fn cost_guess(host: JsValue, shapes: JsValue) -> Result<String, JsValue> {
    guess_of(&G(host), &shapes)
}
#[wasm_bindgen]
pub fn cost_parts(host: JsValue, shapes: JsValue) -> Result<f64, JsValue> {
    parts_m2(&G(host), &shapes)
}
