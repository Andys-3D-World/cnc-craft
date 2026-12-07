//! GEMEINSAME HELFER FÜR DEN „KLEBER“ DER GENERATOR-FENSTER (vorher je Generator in src/editor/*Gen.ts):
//! gespeicherte Werte lesen, Texte fürs Fenster sammeln, Ebenen wählen, Formen bauen und in die Zeichnung legen.
//! Jede Hülle reicht ihr eigenes `host`-Objekt herein (Einstellungen, Übersetzung, Formen-Bau, Listen der Arten);
//! `G` hält es fest, damit auch spätere Rückrufe („Aufs Bett“) das richtige benutzen.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{fixed, get, js_str, obj};
use crate::polyclip::{self, Multi, Op};
use js_sys::{Array, Function, JsString, Math, Object, Promise, Reflect, JSON};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

pub(crate) type R<T> = Result<T, JsValue>;

pub(crate) fn terr(m: &str) -> JsValue {
    js_sys::TypeError::new(m).into()
}
pub(crate) fn fcall(f: &JsValue, this: &JsValue, args: &[JsValue], name: &str) -> R<JsValue> {
    let f: Function = f.clone().dyn_into().map_err(|_| terr(&format!("{name} is not a function")))?;
    f.apply(this, &args.iter().collect::<Array>())
}
/// `o.k` (wirft bei null/undefined wie JS)
pub(crate) fn pget(o: &JsValue, k: &str) -> R<JsValue> {
    if o.is_null() || o.is_undefined() {
        return Err(terr(&format!("Cannot read properties of {} (reading '{k}')", jstr(o))));
    }
    if o.is_object() || o.is_function() {
        return Ok(Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED));
    }
    if k == "length" {
        if let Some(s) = o.dyn_ref::<JsString>() {
            return Ok(s.length().into());
        }
    }
    // einfache Werte: Methoden kommen wie in JS aus String/Number/Boolean.prototype
    let ctor = if o.is_string() {
        "String"
    } else if o.as_f64().is_some() {
        "Number"
    } else if o.as_bool().is_some() {
        "Boolean"
    } else {
        return Ok(JsValue::UNDEFINED);
    };
    let proto = Reflect::get(&Reflect::get(&js_sys::global(), &ctor.into())?, &"prototype".into())?;
    Ok(Reflect::get(&proto, &k.into()).unwrap_or(JsValue::UNDEFINED))
}
pub(crate) fn mc(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    fcall(&pget(o, k)?, o, args, k)
}
pub(crate) fn set(o: &JsValue, k: &str, v: impl Into<JsValue>) {
    let _ = Reflect::set(o, &k.into(), &v.into());
}
/// `for (const x of v)` über ein Feld (sonst TypeError)
pub(crate) fn items(v: &JsValue) -> R<Array> {
    if Array::is_array(v) {
        Ok(Array::from(v))
    } else {
        Err(terr(&format!("{} is not iterable", jstr(v))))
    }
}
pub(crate) fn at(a: &JsValue, i: u32) -> R<JsValue> {
    if a.is_null() || a.is_undefined() {
        return Err(terr(&format!("Cannot read properties of {} (reading '{i}')", jstr(a))));
    }
    Ok(Reflect::get(a, &i.into()).unwrap_or(JsValue::UNDEFINED))
}
pub(crate) fn len(v: &JsValue) -> R<f64> {
    Ok(jnum(&pget(v, "length")?))
}
/// `[x, y]` eines Punktes
pub(crate) fn pxy(q: &JsValue) -> R<(f64, f64)> {
    Ok((jnum(&at(q, 0)?), jnum(&at(q, 1)?)))
}
/// `a.slice(0, -1)`
pub(crate) fn drop_last(a: &JsValue) -> R<Array> {
    let a = items(a)?;
    let n = a.length();
    Ok(a.slice(0, n.saturating_sub(1)))
}
pub(crate) fn xy(x: f64, y: f64) -> JsValue {
    Array::of2(&x.into(), &y.into()).into()
}
pub(crate) fn pt(x: f64, y: f64) -> JsValue {
    obj(&[("x", x.into()), ("y", y.into())])
}
/// `String(Number(v.toFixed(n)))`
pub(crate) fn fnum(v: f64, n: u8) -> String {
    js_str(jnum(&JsValue::from(fixed(v, n))))
}
/// `s.slice(0, n)` (UTF-16 wie JS)
pub(crate) fn slice(s: &JsValue, n: u32) -> JsValue {
    match s.dyn_ref::<JsString>() {
        Some(j) => j.slice(0, n).into(),
        None => JsString::from(jstr(s)).slice(0, n).into(),
    }
}
/// `{...s, k: v, …}`
pub(crate) fn spread_with(s: &JsValue, kv: &[(&str, JsValue)]) -> JsValue {
    let o: JsValue = Object::assign(&Object::new(), s.unchecked_ref()).into();
    for (k, v) in kv {
        set(&o, k, v.clone());
    }
    o
}
/// `l ? { laserLayerId: l.id } : {}`
pub(crate) fn layer_of(l: &JsValue) -> JsValue {
    if l.is_truthy() {
        obj(&[("laserLayerId", get(l, "id"))])
    } else {
        Object::new().into()
    }
}
/// `{ ...layer_of(l), k: v, … }`
pub(crate) fn extra(l: &JsValue, kv: &[(&str, JsValue)]) -> JsValue {
    spread_with(&layer_of(l), kv)
}
pub(crate) fn stringify(v: &JsValue) -> R<String> {
    Ok(JSON::stringify(v)?.as_string().unwrap_or_default())
}
/// Objekt in fester Reihenfolge (die Vorgaben der Fenster)
pub(crate) fn defobj(kv: &[(&str, JsValue)]) -> JsValue {
    obj(kv)
}
/// Zahl-Felder übernehmen: `Number.isFinite(Number(s[k])) && Number(s[k]) >= 0` (bzw. `> 0`)
pub(crate) fn take_nums(s: &JsValue, o: &JsValue, keys: &[&str], positive: bool) -> R<()> {
    for k in keys {
        let v = jnum(&pget(s, k)?);
        if v.is_finite() && (if positive { v > 0.0 } else { v >= 0.0 }) {
            set(o, k, v);
        }
    }
    Ok(())
}
pub(crate) fn take_bool(s: &JsValue, o: &JsValue, k: &str) -> R<()> {
    let v = pget(s, k)?;
    if v.as_bool().is_some() {
        set(o, k, v);
    }
    Ok(())
}
/// Rückruf `log(msg)`
pub(crate) fn log(f: &JsValue, msg: JsValue) -> R<()> {
    fcall(f, &JsValue::NULL, &[msg], "log").map(|_| ())
}
pub(crate) fn done(f: &JsValue) -> R<()> {
    fcall(f, &JsValue::NULL, &[], "done").map(|_| ())
}
pub(crate) fn func<F: Fn(String) -> R<()> + 'static>(f: F) -> Function {
    Closure::<dyn Fn(String) -> R<()>>::new(f).into_js_value().unchecked_into()
}

#[derive(Clone)]
pub(crate) struct G(pub(crate) JsValue);

impl G {
    pub(crate) fn v(&self, k: &str) -> JsValue {
        get(&self.0, k)
    }
    pub(crate) fn c(&self, k: &str, args: &[JsValue]) -> R<JsValue> {
        fcall(&self.v(k), &JsValue::NULL, args, k)
    }
    pub(crate) fn t(&self, k: &str) -> R<JsValue> {
        self.c("t", &[k.into()])
    }
    pub(crate) fn tw(&self, k: &str, kv: &[(&str, JsValue)]) -> R<JsValue> {
        self.c("t", &[k.into(), obj(kv)])
    }
    /// `Object.fromEntries(keys.map(k => [k, t(k)]))` + `_icon`, als JSON
    pub(crate) fn texts(&self, keys: &[String], icon: &str) -> R<String> {
        let out: JsValue = Object::new().into();
        for k in keys {
            let v = self.t(k)?;
            set(&out, k, v);
        }
        set(&out, "_icon", self.c("icon", &[icon.into(), 20.into()])?);
        stringify(&out)
    }
    /// Schlüssel `pre + k` für jede Art aus der Liste `list` der Hülle
    pub(crate) fn keys_of(&self, list: &str, pre: &str) -> Vec<String> {
        Array::from(&self.v(list)).iter().map(|k| format!("{pre}{}", jstr(&k))).collect()
    }
    /// `JSON.parse(loadSettings(key) || "{}")`
    pub(crate) fn raw(&self, key: &str) -> R<JsValue> {
        let s = self.c("loadSettings", &[key.into()])?;
        let s = if s.is_truthy() { jstr(&s) } else { "{}".to_string() };
        JSON::parse(&s)
    }
    pub(crate) fn save(&self, key: &str, o: &JsValue) -> R<()> {
        self.c("saveSettings", &[key.into(), o.clone()]).map(|_| ())
    }
    /// `LIST.includes(v)`
    pub(crate) fn incl(&self, list: &str, v: &JsValue) -> bool {
        self.v(list).dyn_ref::<Array>().is_some_and(|a| a.includes(v, 0))
    }
    pub(crate) fn take_enum(&self, s: &JsValue, o: &JsValue, k: &str, list: &str) -> R<()> {
        let v = pget(s, k)?;
        if self.incl(list, &v) {
            set(o, k, v);
        }
        Ok(())
    }
    /// Linien-Ebenen nach Leistung: `getLayers().filter(l => l.mode === "line").sort(…)`
    pub(crate) fn line_layers(&self, desc: bool) -> R<Array> {
        let l: Array = items(&self.c("getLayers", &[])?)?.iter().filter(|x| get(x, "mode") == JsValue::from("line")).collect();
        let cmp = Closure::<dyn FnMut(JsValue, JsValue) -> f64>::new(move |a: JsValue, b: JsValue| {
            let (pa, pb) = (jnum(&get(&a, "power")), jnum(&get(&b, "power")));
            if desc {
                pb - pa
            } else {
                pa - pb
            }
        });
        mc(&l, "sort", &[cmp.as_ref().clone()])?;
        Ok(l)
    }
    /// stärkste Linien-Ebene (durchschneiden)
    pub(crate) fn cut_layer(&self) -> R<JsValue> {
        Ok(self.line_layers(true)?.get(0))
    }
    pub(crate) fn bed(&self) -> R<(f64, f64)> {
        let b = self.c("bedSizeMm", &[])?;
        Ok((jnum(&pget(&b, "w")?), jnum(&pget(&b, "h")?)))
    }
    pub(crate) fn mm(&self) -> f64 {
        jnum(&self.v("MM_TO_PIXEL"))
    }
    pub(crate) fn new_id(&self) -> R<String> {
        Ok(jstr(&self.c("newId", &[])?))
    }
    pub(crate) fn poly(&self, pts: JsValue, closed: JsValue, mode: &str, extra: &JsValue) -> R<JsValue> {
        self.c("createPolyline", &[pts, closed, mode.into(), extra.clone()])
    }
    pub(crate) fn to_shapes(&self, m: JsValue, extra: JsValue) -> R<Array> {
        items(&self.c("toShapes", &[m, extra])?)
    }
    /// `st.shapes = [...st.shapes, ...made]; st.selectedShapeIds = made.map(s => s.id)`
    pub(crate) fn commit(&self, made: &Array) -> R<()> {
        let st = self.c("app", &[])?;
        let all = Array::new();
        for s in items(&pget(&st, "shapes")?)?.iter() {
            all.push(&s);
        }
        for s in made.iter() {
            all.push(&s);
        }
        set(&st, "shapes", &all);
        set(&st, "selectedShapeIds", made.iter().map(|s| get(&s, "id")).collect::<Array>());
        Ok(())
    }
    /// Werkzeug der Fräse (sonst null): `getMachineMode() === "mill" ? toolForShape(null) : null`
    pub(crate) fn mill(&self) -> R<bool> {
        Ok(self.c("getMachineMode", &[])? == JsValue::from("mill"))
    }
    pub(crate) fn tool(&self, mill: bool) -> R<JsValue> {
        if mill {
            self.c("toolForShape", &[JsValue::NULL])
        } else {
            Ok(JsValue::NULL)
        }
    }
}

// ------------------------------------------------------------------ Flächen, Schrift, Reihen (für mehrere Generatoren)

pub(crate) fn multi_js(m: &Multi) -> JsValue {
    m.iter()
        .map(|p| -> JsValue { p.iter().map(|r| -> JsValue { r.iter().map(|q| xy(q[0], q[1])).collect::<Array>().into() }).collect::<Array>().into() })
        .collect::<Array>()
        .into()
}
pub(crate) fn multi_of(v: &JsValue) -> R<Multi> {
    serde_json::from_str(&stringify(v)?).map_err(|e| JsValue::from(js_sys::Error::new(&e.to_string())))
}
/// `rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1))` (jedes Element ein Polygon)
pub(crate) fn xor_all(rings: Vec<Vec<Vec<[f64; 2]>>>) -> R<Multi> {
    if rings.len() == 1 {
        return Ok(rings);
    }
    let geoms: Vec<Multi> = rings.into_iter().map(|p| vec![p]).collect();
    polyclip::run(Op::Xor, &geoms).map_err(|e| JsValue::from(js_sys::Error::new(&e)))
}
/// `bounds(m)` aus nameConnect.ts: Rahmen über den Außenringen (`poly[0] || []`)
pub(crate) fn bounds_js(m: &JsValue) -> R<(f64, f64, f64, f64)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for poly in items(m)?.iter() {
        let r0 = at(&poly, 0)?;
        if !r0.is_truthy() {
            continue;
        }
        for q in items(&r0)?.iter() {
            let (x, y) = pxy(&q)?;
            x0 = Math::min(x0, x);
            x1 = Math::max(x1, x);
            y0 = Math::min(y0, y);
            y1 = Math::max(y1, y);
        }
    }
    Ok((x0, y0, x1, y1))
}
/// Fläche Punkt für Punkt umrechnen: `m.map(p => p.map(rg => rg.map(([x, y]) => f(x, y))))`
pub(crate) fn map_area(m: &JsValue, f: impl Fn(f64, f64) -> (f64, f64)) -> R<JsValue> {
    let out = Array::new();
    for p in items(m)?.iter() {
        let pp = Array::new();
        for rg in items(&p)?.iter() {
            let rr = Array::new();
            for q in items(&rg)?.iter() {
                let (x, y) = pxy(&q)?;
                let (a, b) = f(x, y);
                rr.push(&xy(a, b));
            }
            pp.push(&rr);
        }
        out.push(&pp);
    }
    Ok(out.into())
}
/// Punkte `[x, y]` umrechnen in `{x, y}`
pub(crate) fn map_pts(pts: &JsValue, f: impl Fn(f64, f64) -> (f64, f64)) -> R<JsValue> {
    let out = Array::new();
    for q in items(pts)?.iter() {
        let (x, y) = pxy(&q)?;
        let (a, b) = f(x, y);
        out.push(&pt(a, b));
    }
    Ok(out.into())
}
/// Platten in Reihen (box.ts-Fenster): `layout(panels, gap, maxW)` – Lage jeder Platte in mm
pub(crate) fn rows_layout(panels: &JsValue, gap: f64, max_w: f64) -> R<Vec<(f64, f64)>> {
    let mut pos = vec![];
    let (mut x, mut y, mut row_h) = (0.0f64, 0.0f64, 0.0f64);
    for p in items(panels)?.iter() {
        let w = jnum(&pget(&p, "w")?);
        if x > 0.0 && x + w > max_w {
            x = 0.0;
            y += row_h + gap;
            row_h = 0.0;
        }
        pos.push((x, y));
        x += w + gap;
        row_h = Math::max(row_h, jnum(&pget(&p, "h")?));
    }
    Ok(pos)
}
/// Text-Konturen (traceTextWithFont().traced) als Anhänger-Text: geschlossene Konturen als Fläche (Gerade/Ungerade),
/// Einzellinien-Schrift als Linien
pub(crate) fn orn_text(tr: &JsValue) -> R<JsValue> {
    let mut loops: Vec<Vec<[f64; 2]>> = vec![];
    for l in items(&pget(tr, "loops")?)?.iter() {
        let mut r = vec![];
        for p in items(&l)?.iter() {
            r.push([jnum(&pget(&p, "x")?), jnum(&pget(&p, "y")?)]);
        }
        loops.push(r);
    }
    let closed = pget(tr, "closed")?;
    let has_closed = !(closed.is_null() || closed.is_undefined());
    let ring_js = |r: &Vec<[f64; 2]>| -> JsValue { r.iter().map(|q| xy(q[0], q[1])).collect::<Array>().into() };
    if has_closed && mc(&closed, "some", &[Closure::<dyn FnMut(JsValue) -> bool>::new(|c: JsValue| !c.is_truthy()).into_js_value()])?.is_truthy() {
        let lines = Array::new();
        for (i, l) in loops.iter().filter(|l| l.len() >= 2).enumerate() {
            let ci = at(&closed, i as u32)?;
            lines.push(&obj(&[("pts", ring_js(l)), ("closed", (ci != JsValue::FALSE).into())]));
        }
        return Ok(obj(&[("area", Array::new().into()), ("lines", lines.into())]));
    }
    let rings: Vec<Vec<Vec<[f64; 2]>>> = loops.into_iter().filter(|l| l.len() >= 3).map(|l| vec![l]).collect();
    let area = if rings.is_empty() { Array::new().into() } else { multi_js(&xor_all(rings)?) };
    Ok(obj(&[("area", area), ("lines", Array::new().into())]))
}
pub(crate) const EMPTY_TEXT: &str = "{\"area\":[],\"lines\":[]}";
/// `traceName`/`traceText` der Anhänger: Zeilen zuschneiden, nachzeichnen (10 mm), als Anhänger-Text
pub(crate) async fn trace_orn(g: &G, text: &JsValue, line2: &JsValue, font: JsValue, bold: JsValue, spacing: f64) -> R<JsValue> {
    let mut l = vec![];
    for s in [text, line2] {
        let v = mc(s, "trim", &[])?;
        if v.is_truthy() {
            l.push(jstr(&v));
        }
    }
    let text = l.join("\n");
    if text.is_empty() {
        return Ok(obj(&[("area", Array::new().into()), ("lines", Array::new().into())]));
    }
    let arg = obj(&[
        ("text", text.into()),
        ("font", font),
        ("heightMm", 10.into()),
        ("bold", bold),
        ("italic", false.into()),
        ("align", "center".into()),
        ("lineSpacing", spacing.into()),
        ("letterSpacing", 0.into()),
    ]);
    let r = JsFuture::from(Promise::resolve(&g.c("traceTextWithFont", &[arg])?)).await?;
    orn_text(&pget(&r, "traced")?)
}
/// Ergebnis eines Nachzeichnens als JSON an `cb` (bei Fehler `fail`)
pub(crate) fn answer<F: std::future::Future<Output = R<JsValue>> + 'static>(fut: F, cb: JsValue, fail: &'static str) {
    spawn_local(async move {
        let s = match fut.await.and_then(|v| stringify(&v)) {
            Ok(s) => s,
            Err(_) => fail.to_string(),
        };
        let _ = fcall(&cb, &JsValue::NULL, &[s.into()], "cb");
    });
}

pub(crate) fn local_get(k: &str) -> R<JsValue> {
    let ls = Reflect::get(&js_sys::global(), &"localStorage".into())?;
    mc(&ls, "getItem", &[k.into()])
}
pub(crate) fn local_set(k: &str, v: &str) -> R<()> {
    let ls = Reflect::get(&js_sys::global(), &"localStorage".into())?;
    mc(&ls, "setItem", &[k.into(), v.into()]).map(|_| ())
}
const VIEW_KEY: &str = "cnc_craft_box_view"; // Vorschau der Kisten: "2d" (Platten) oder "3d" (fertige Kiste)
pub(crate) fn view_mode() -> &'static str {
    if local_get(VIEW_KEY).map(|v| v == JsValue::from("3d")).unwrap_or(false) {
        "3d"
    } else {
        "2d"
    }
}
/// Rückrufe der Kisten-Fenster: 3D-Ansicht (zeichnet weiter box3d.ts, das Fenster gibt Leinwand und Platten) und Wahl merken
pub(crate) fn view_host(g: &G) -> JsValue {
    let ctor = g.v("Box3DView");
    let mk3d = Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |canvas: JsValue| {
        let c: Function = ctor.clone().dyn_into()?;
        let v = Reflect::construct(&c, &Array::of1(&canvas))?;
        Ok(Closure::<dyn Fn(String, JsValue, JsValue) -> R<JsValue>>::new(move |json: String, th: JsValue, ex: JsValue| {
            mc(&v, "setPanels", &[JSON::parse(&json)?, th, ex])
        })
        .into_js_value())
    })
    .into_js_value();
    let save_view = Closure::<dyn Fn(String)>::new(|m: String| {
        let _ = local_set(VIEW_KEY, &m);
    })
    .into_js_value();
    obj(&[("mk3d", mk3d), ("saveView", save_view)])
}
