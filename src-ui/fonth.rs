//! SCHRIFTEN: ABLAUF IN RUST – vorher src/ui/fontTester.ts.
//!
//! Der eigene Text in jeder Schrift, mit Filtern, Favoriten, eigenen Dateien und der Prüfung „Passt der Fräser?“.
//! Ein Klick nimmt die Schrift für den nächsten Text. Das Fenster zeichnet font.rs; Schriften laden, Systemschriften,
//! Favoriten, eigene Dateien und der größte Fräser kommen über den host (fonts.ts, fontFit.ts, Dateidialog).
//! Schriftnamen kommen aus dem System bzw. aus Dateien: font.rs setzt sie nur als Text ein.
use crate::edcmd::{go, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::toolh::{fr0, fr1, fr2};
use js_sys::{Array, Function, Map, Object, Promise, Reflect, RegExp};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

const KEY: &str = "cnc_craft_font_test";
const CATS: [&str; 7] = ["sans", "serif", "script", "stencil", "display", "mono", "single"];

thread_local! {
    /// Verhältnis Werkzeug-Ø (Pixel) zu Großbuchstaben-Höhe, je Schrift und Text gemerkt (null = nicht messbar)
    static FIT: RefCell<HashMap<String, JsValue>> = RefCell::new(HashMap::new());
}

async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn win() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn storage() -> Option<web_sys::Storage> {
    win().local_storage().ok()?
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn s(v: &str) -> JsValue {
    v.into()
}
fn pf(v: &JsValue) -> f64 {
    let f: Function = Reflect::get(&js_sys::global(), &"parseFloat".into()).unwrap().unchecked_into();
    jnum(&f.call1(&JsValue::NULL, &jstr(v).into()).unwrap_or(JsValue::from(f64::NAN)))
}
fn set_timeout(f: impl FnOnce() + 'static, ms: i32) -> i32 {
    let c = Closure::once_into_js(f);
    win().set_timeout_with_callback_and_timeout_and_arguments_0(c.unchecked_ref(), ms).unwrap_or(0)
}

#[derive(Clone)]
struct Entry {
    family: String,
    source: &'static str,
    cat: JsValue,
    no_pl: bool,
}

/// gemerkte Einstellungen, sonst Standard (o ist ein JS-Objekt wie bisher)
fn load_opts(g: &G) -> R<JsValue> {
    let raw = storage().and_then(|st| st.get_item(KEY).ok().flatten()).unwrap_or_default();
    let raw = if raw.is_empty() { "{}".to_string() } else { raw };
    let saved = js_sys::JSON::parse(&raw).ok().filter(|v| v.is_truthy()).unwrap_or_else(|| Object::new().into());
    let mut dias: Vec<f64> = vec![];
    for x in items(&g.c("getTools", &[])?)?.iter() {
        let ty = jstr(&get(&x, "type"));
        if ty == "endmill" || ty == "ball" || ty == "bullnose" {
            let d = jnum(&get(&x, "diameter"));
            if d > 0.0 && !dias.iter().any(|y| *y == d) {
                dias.push(d);
            }
        }
    }
    dias.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let num_or = |k: &str, def: f64| {
        let v = jnum(&get(&saved, k));
        if v.is_nan() || v == 0.0 {
            def
        } else {
            v
        }
    };
    let text = get(&saved, "text");
    let text = if text.is_truthy() { jstr(&text) } else { jstr(&g.t("ft.sample")?) };
    let d = jnum(&get(&saved, "d"));
    let h = jnum(&get(&saved, "h"));
    Ok(obj(&[
        ("text", text.into()),
        ("cols", 6f64.min(1f64.max(num_or("cols", 2.0))).into()),
        ("size", 90f64.min(14f64.max(num_or("size", 34.0))).into()),
        ("filled", (get(&saved, "filled") != JsValue::FALSE).into()),
        ("cat", s("")),
        ("src", s("")),
        ("show", s("all")),
        ("pl", false.into()),
        ("fit", false.into()),
        ("d", (if d > 0.0 { d } else { dias.first().copied().unwrap_or(3.0) }).into()),
        ("h", (if h > 0.0 { h } else { 30.0 }).into()),
    ]))
}
fn keep_opts(o: &JsValue) {
    let v = obj(&[
        ("text", get(o, "text")),
        ("cols", get(o, "cols")),
        ("size", get(o, "size")),
        ("filled", get(o, "filled")),
        ("d", get(o, "d")),
        ("h", get(o, "h")),
    ]);
    if let (Some(st), Ok(j)) = (storage(), stringify(&v)) {
        let _ = st.set_item(KEY, &j);
    }
}

struct Ft {
    g: G,
    log: JsValue,
    o: JsValue,
    sys: RefCell<Vec<String>>,
    run: Cell<u32>,
    search: RefCell<JsValue>,
    list: RefCell<Vec<Entry>>,
    open: Cell<bool>,
    left: Cell<f64>,
    cb: RefCell<JsValue>,
    obs: RefCell<Option<JsValue>>,
    timer: Cell<i32>,
}

impl Ft {
    fn o(&self, k: &str) -> JsValue {
        get(&self.o, k)
    }
    fn tell(&self, m: &JsValue) -> R<()> {
        let cb = self.cb.borrow().clone();
        if cb.is_null() || cb.is_undefined() {
            return Ok(());
        }
        fcall(&cb, &JsValue::UNDEFINED, &[stringify(m)?.into()], "cb").map(|_| ())
    }
    fn count(&self) -> R<()> {
        self.tell(&obj(&[("count", self.g.tw("ft.count", &[("n", self.left.get().into())])?)]))
    }
    /// alle Schriften: eigene, mitgelieferte, System (jede nur einmal)
    fn entries(&self) -> R<Vec<Entry>> {
        let mut out: Vec<Entry> = vec![];
        let mut put = |e: Entry| {
            if !out.iter().any(|x| x.family == e.family) {
                out.push(e);
            }
        };
        for f in items(&self.g.c("customFontNames", &[])?)?.iter() {
            put(Entry {
                family: jstr(&f),
                source: "custom",
                cat: JsValue::UNDEFINED,
                no_pl: false,
            });
        }
        for b in items(&self.g.v("BUNDLED"))?.iter() {
            put(Entry {
                family: jstr(&get(&b, "family")),
                source: "bundled",
                cat: get(&b, "cat"),
                no_pl: get(&b, "noPl").is_truthy(),
            });
        }
        for f in self.sys.borrow().iter() {
            put(Entry {
                family: f.clone(),
                source: "system",
                cat: JsValue::UNDEFINED,
                no_pl: false,
            });
        }
        Ok(out)
    }
    fn matches(&self, q: &str, e: &Entry, favs: &JsValue, skip: &str) -> R<bool> {
        let lower = |x: &str| -> R<String> { Ok(jstr(&mc(&s(x), "toLowerCase", &[])?)) };
        let has = |f: &str| -> R<bool> { Ok(mc(favs, "has", &[s(f)])?.is_truthy()) };
        let (show, cat, src) = (jstr(&self.o("show")), self.o("cat"), jstr(&self.o("src")));
        Ok((q.is_empty() || lower(&e.family)?.contains(q))
            && (skip == "show" || show != "fav" || has(&e.family)?)
            && (skip == "cat" || !cat.is_truthy() || e.cat == cat)
            && (skip == "src" || src.is_empty() || e.source == src)
            && (!self.o("pl").is_truthy() || (e.source == "bundled" && !e.no_pl)))
    }
    fn query(&self) -> R<String> {
        let q = mc(&self.search.borrow(), "trim", &[])?;
        Ok(jstr(&mc(&q, "toLowerCase", &[])?))
    }
    /// Filterknöpfe mit Anzahl (leere Knöpfe fallen weg, außer „alle“, Favoriten und der gewählte)
    fn groups(&self) -> R<JsValue> {
        let list = self.entries()?;
        let favs = self.g.c("fontFavs", &[])?;
        let q = self.query()?;
        let base = |skip: &str| -> R<Vec<Entry>> {
            let mut v = vec![];
            for e in &list {
                if self.matches(&q, e, &favs, skip)? {
                    v.push(e.clone());
                }
            }
            Ok(v)
        };
        let (s0, c0, r0) = (base("show")?, base("cat")?, base("src")?);
        let bx = |key: &str, items: Vec<(String, JsValue)>, count: &dyn Fn(&str) -> R<usize>| -> R<JsValue> {
            let out = Array::new();
            let cur = jstr(&self.o(key));
            for (v, label) in items {
                let n = count(&v)?;
                if n == 0 && !v.is_empty() && v != "fav" && cur != v {
                    continue;
                }
                out.push(&obj(&[("v", s(&v)), ("label", label), ("n", (n as f64).into()), ("on", (cur == v).into())]));
            }
            Ok(out.into())
        };
        let g = &self.g;
        let show = bx(
            "show",
            vec![("all".into(), g.t("ft.all")?), ("fav".into(), format!("★ {}", jstr(&g.t("ft.favs")?)).into())],
            &|v| {
                if v == "fav" {
                    let mut n = 0;
                    for e in &s0 {
                        if mc(&favs, "has", &[s(&e.family)])?.is_truthy() {
                            n += 1;
                        }
                    }
                    Ok(n)
                } else {
                    Ok(s0.len())
                }
            },
        )?;
        let mut cats = vec![(String::new(), g.t("ft.all")?)];
        for c in CATS {
            cats.push((c.into(), g.t(&format!("text.cat.{c}"))?));
        }
        let cat = bx("cat", cats, &|v| {
            Ok(if v.is_empty() {
                c0.len()
            } else {
                c0.iter().filter(|e| jstr(&e.cat) == v && e.cat.is_string()).count()
            })
        })?;
        let srcs = vec![
            (String::new(), g.t("ft.all")?),
            ("bundled".into(), g.t("text.fontBundled")?),
            ("custom".into(), g.t("text.fontCustom")?),
            ("system".into(), g.t("text.fontSystem")?),
        ];
        let src = bx("src", srcs, &|v| {
            Ok(if v.is_empty() {
                r0.len()
            } else {
                r0.iter().filter(|e| e.source == v).count()
            })
        })?;
        Ok(obj(&[("show", show), ("cat", cat), ("src", src)]))
    }
    fn sub_of(&self, f: &Entry) -> R<JsValue> {
        if f.source == "bundled" {
            return self.g.t(&format!("text.cat.{}", jstr(&f.cat)));
        }
        self.g.t(if f.source == "custom" { "text.fontCustom" } else { "text.fontSystem" })
    }
    fn user_font(&self, family: &str) -> R<Option<JsValue>> {
        for x in items(&self.g.c("userFontList", &[])?)?.iter() {
            if get(&x, "name") == s(family) {
                return Ok(Some(x));
            }
        }
        Ok(None)
    }
    fn close(&self) -> R<()> {
        self.open.set(false);
        self.run.set(self.run.get() + 1);
        win().clear_timeout_with_handle(self.timer.get());
        if let Some(o) = self.obs.borrow().as_ref() {
            mc(o, "disconnect", &[])?;
        }
        crate::font::close_font_tester();
        Ok(())
    }
}

/// Werkzeug-Ø (Pixel) und Großbuchstaben-Höhe einer Schrift messen (null = Einzellinie oder nicht messbar)
async fn measure(g: &G, family: &str, text: &JsValue) -> JsValue {
    let sample = (|| -> R<String> {
        let re = RegExp::new("\\s+", "g");
        let t = mc(&mc(text, "replace", &[re.into(), s(" ")])?, "trim", &[])?;
        Ok(jstr(&mc(&t, "slice", &[0.into(), 14.into()])?))
    })()
    .unwrap_or_default();
    let sample = if sample.is_empty() { "Hamburg".to_string() } else { sample };
    let key = format!("{family}\n{sample}");
    if let Some(had) = FIT.with(|f| f.borrow().get(&key).cloned()) {
        return had;
    }
    let run = async {
        let f = aw(g.c("resolveFont", &[s(family), false.into(), false.into()])?).await?;
        if get(&f, "missing").is_truthy() || get(&f, "singleLine").is_truthy() {
            return Ok(JsValue::NULL);
        }
        let css = jstr(&get(&f, "css"));
        let fonts = pget(&win().document().unwrap().into(), "fonts")?;
        aw(mc(&fonts, "load", &[format!("100px \"{css}\"").into()])?).await?;
        let px = 150.0;
        let cv: JsValue = win().document().unwrap().create_element("canvas")?.into();
        let wrf = obj(&[("willReadFrequently", true.into())]);
        let mut ctx = mc(&cv, "getContext", &[s("2d"), wrf.clone()])?;
        let font = format!("{px}px \"{css}\"");
        set(&ctx, "font", font.clone());
        let m = mc(&ctx, "measureText", &[s(&sample)])?;
        let w = 2400f64.min((jnum(&get(&m, "width")) + px).ceil());
        let h = (px * 2.2).ceil();
        set(&cv, "width", w);
        set(&cv, "height", h);
        ctx = mc(&cv, "getContext", &[s("2d"), wrf])?;
        set(&ctx, "font", font);
        mc(&ctx, "fillText", &[s(&sample), (px / 2.0).into(), (px * 1.45).into()])?;
        let d: js_sys::Uint8ClampedArray = pget(&mc(&ctx, "getImageData", &[0.into(), 0.into(), w.into(), h.into()])?, "data")?.unchecked_into();
        let d = d.to_vec();
        let mask: Vec<u8> = (0..(w as usize * h as usize)).map(|i| u8::from(d[i * 4 + 3] > 127)).collect();
        let mask = js_sys::Uint8Array::from(&mask[..]);
        // den größten Fräser sucht nur Rust (calcops.rs)
        let tool = jnum(&g.c("largestTool", &[mask.into(), w.into(), h.into()])?);
        let cap = jnum(&get(&mc(&ctx, "measureText", &[s("H")])?, "actualBoundingBoxAscent"));
        R::Ok(if tool > 0.0 && cap > 0.0 {
            obj(&[("tool", tool.into()), ("cap", cap.into())])
        } else {
            JsValue::NULL
        })
    };
    let r = run.await.unwrap_or(JsValue::NULL);
    FIT.with(|f| f.borrow_mut().insert(key, r.clone()));
    r
}

/// „Passt der Fräser?“ für eine Schrift: (Text unter dem Namen, Klasse, bleibt sie)
async fn fit_of(ft: &Ft, f: &Entry) -> R<(JsValue, &'static str, bool)> {
    let m = measure(&ft.g, &f.family, &ft.o("text")).await;
    let single = s(&f.family) == ft.g.v("SINGLE_LINE_FONT");
    let h_min = if m.is_truthy() {
        jnum(&ft.g.c("minHeight", &[ft.o("d"), get(&m, "tool"), get(&m, "cap")])?)
    } else {
        f64::INFINITY
    };
    let ok = single || h_min <= jnum(&ft.o("h"));
    let text = if single {
        ft.g.t("ft.fitSingle")?
    } else if m.is_truthy() {
        let h: JsValue = if h_min < 10.0 {
            mc(&h_min.into(), "toFixed", &[1.into()])?
        } else {
            h_min.ceil().into()
        };
        ft.g.tw("ft.fitFrom", &[("d", ft.o("d")), ("h", h)])?
    } else {
        s("")
    };
    Ok((text, if ok { "ft-ok" } else { "ft-no" }, ok))
}

/// eine Kachel: Schrift laden, Vorschau setzen, bei „Passt der Fräser?“ messen
async fn show(ft: Rc<Ft>, me: u32, i: f64) -> R<()> {
    let f = if i >= 0.0 { ft.list.borrow().get(i as usize).cloned() } else { None };
    let Some(f) = f else { return Ok(()) };
    if me != ft.run.get() {
        return Ok(());
    }
    if f.source == "custom" {
        if let Some(uf) = ft.user_font(&f.family)? {
            if let Ok(p) = ft.g.c("loadUserFont", &[uf]) {
                let _ = aw(p).await;
            }
        }
    }
    if me != ft.run.get() {
        return Ok(());
    }
    let font = ft.g.c("previewFamily", &[s(&f.family), s(f.source)])?;
    ft.tell(&obj(&[("tile", obj(&[("gen", me.into()), ("i", i.into()), ("font", font)]))]))?;
    if !ft.o("fit").is_truthy() {
        return Ok(());
    }
    let p = Promise::new(&mut |res, _| {
        set_timeout(move || drop(res.call0(&JsValue::NULL)), 0);
    });
    aw(p.into()).await?;
    let (text, cls, ok) = fit_of(&ft, &f).await?;
    if me != ft.run.get() {
        return Ok(());
    }
    ft.tell(&obj(&[(
        "tile",
        obj(&[("gen", me.into()), ("i", i.into()), ("fit", text), ("cls", s(cls)), ("gone", (!ok).into())]),
    )]))?;
    if !ok {
        ft.left.set(ft.left.get() - 1.0);
        ft.count()?;
    }
    Ok(())
}

fn render(ft: &Rc<Ft>) -> R<()> {
    ft.run.set(ft.run.get() + 1);
    let me = ft.run.get();
    let favs = ft.g.c("fontFavs", &[])?;
    let q = ft.query()?;
    let mut list = vec![];
    for e in ft.entries()? {
        if ft.matches(&q, &e, &favs, "")? {
            list.push(e);
        }
    }
    ft.left.set(list.len() as f64);
    *ft.list.borrow_mut() = list.clone();
    if let Some(o) = ft.obs.borrow().as_ref() {
        mc(o, "disconnect", &[])?;
    }
    let tiles = Array::new();
    for f in &list {
        let del = f.source == "custom" && ft.user_font(&f.family)?.is_some();
        tiles.push(&obj(&[
            ("family", s(&f.family)),
            ("sub", ft.sub_of(f)?),
            ("fav", mc(&favs, "has", &[s(&f.family)])?),
            ("del", del.into()),
        ]));
    }
    let text = ft.o("text");
    let sample = if text.is_truthy() { text } else { s(" ") };
    let r = obj(&[
        ("gen", me.into()),
        ("groups", ft.groups()?),
        ("sample", sample),
        ("count", ft.g.tw("ft.count", &[("n", ft.left.get().into())])?),
        ("tiles", tiles.into()),
    ]);
    ft.tell(&obj(&[("render", r)]))?;
    keep_opts(&ft.o);
    // Kacheln stehen erst nach dem Zeichnen von Rust im Fenster
    let ft = ft.clone();
    set_timeout(
        move || {
            if me != ft.run.get() || !ft.open.get() {
                return;
            }
            if ft.o("fit").is_truthy() {
                let _ = go(async move {
                    let mut i = 0;
                    while i < ft.list.borrow().len() {
                        if me != ft.run.get() || !ft.open.get() {
                            return Ok(());
                        }
                        show(ft.clone(), me, i as f64).await?;
                        i += 1;
                    }
                    Ok(())
                });
                return;
            }
            let _ = observe(&ft, me);
        },
        0,
    );
    Ok(())
}

/// Kacheln erst laden, wenn sie (fast) zu sehen sind
fn observe(ft: &Rc<Ft>, me: u32) -> R<()> {
    let doc = win().document().unwrap();
    let Some(grid) = doc.query_selector("#font-test-overlay #ft-grid")? else {
        return Ok(());
    };
    let at = Map::new();
    let (f, a) = (ft.clone(), at.clone());
    let cb = Closure::<dyn FnMut(JsValue)>::new(move |es: JsValue| {
        for e in items(&es).map(|x| x.to_vec()).unwrap_or_default() {
            if get(&e, "isIntersecting").is_truthy() {
                let target = get(&e, "target");
                if let Some(o) = f.obs.borrow().as_ref() {
                    let _ = mc(o, "unobserve", &[target.clone()]);
                }
                let i = a.get(&target);
                let i = if i.is_undefined() { -1.0 } else { jnum(&i) };
                let _ = go(show(f.clone(), me, i));
            }
        }
    })
    .into_js_value();
    let opts = obj(&[("root", grid.clone().into()), ("rootMargin", s("250px"))]);
    let cls: Function = Reflect::get(&js_sys::global(), &"IntersectionObserver".into())?.unchecked_into();
    let obs = Reflect::construct(&cls, &Array::of2(&cb, &opts))?;
    *ft.obs.borrow_mut() = Some(obs.clone());
    let tiles = grid.query_selector_all(".ft-tile")?;
    for i in 0..tiles.length() {
        let x: JsValue = tiles.get(i).unwrap().into();
        at.set(&x, &(i as f64).into());
        mc(&obs, "observe", &[x])?;
    }
    Ok(())
}

fn later(ft: &Rc<Ft>) {
    win().clear_timeout_with_handle(ft.timer.get());
    let f = ft.clone();
    ft.timer.set(set_timeout(
        move || {
            if f.open.get() {
                let _ = render(&f);
            }
        },
        150,
    ));
}

/// eigene Schriftdateien wählen und aufnehmen; Some(true) = neue Schriften da, None = abgebrochen oder Fehler
async fn add_fonts(ft: &Ft) -> R<Option<bool>> {
    let g = &ft.g;
    let run = async {
        let ext = Array::new();
        for e in ["ttf", "otf", "woff", "woff2", "zip"] {
            ext.push(&s(e));
        }
        let filt = Array::of1(&obj(&[("name", g.t("text.fontFileFilter")?), ("extensions", ext.into())]));
        let o = obj(&[
            ("multiple", true.into()),
            ("directory", false.into()),
            ("title", g.t("ft.add")?),
            ("filters", filt.into()),
        ]);
        let sel = aw(g.c("open", &[o])?).await?;
        if !sel.is_truthy() {
            return Ok(None);
        }
        let paths: Vec<JsValue> = if Array::is_array(&sel) { items(&sel)?.to_vec() } else { vec![sel] };
        let files = Array::new();
        for p in paths {
            let name: JsValue = jstr(&p).into();
            let data = aw(g.c("readFile", &[name.clone()])?).await?;
            files.push(&obj(&[("name", name), ("data", data)]));
        }
        let r = aw(g.c("addFontFiles", &[files.into()])?).await?;
        let n = len(&pget(&r, "names")?)?;
        let bad = pget(&r, "bad")?;
        let mut m = jstr(&g.tw("ft.added", &[("n", n.into())])?);
        if bad.is_truthy() {
            m += &format!(" {}", jstr(&g.tw("ft.addedBad", &[("n", bad)])?));
        }
        fcall(&ft.log, &JsValue::NULL, &[m.into()], "log")?;
        R::Ok(Some(n > 0.0))
    };
    match run.await {
        Ok(r) => Ok(r),
        Err(e) => {
            fcall(&ft.log, &JsValue::NULL, &[g.tw("text.fontLoadError", &[("e", jstr(&e).into())])?], "log")?;
            Ok(None)
        }
    }
}

/// Fenster „Schriften“ öffnen
#[wasm_bindgen]
pub fn font_tester_open(host: JsValue, log: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    if let Some(e) = win().document().unwrap().get_element_by_id("font-test-overlay") {
        e.remove();
    }
    let o = load_opts(&g)?;
    let ft = Rc::new(Ft {
        g,
        log,
        o,
        sys: RefCell::new(vec![]),
        run: Cell::new(0),
        search: RefCell::new(s("")),
        list: RefCell::new(vec![]),
        open: Cell::new(true),
        left: Cell::new(0.0),
        cb: RefCell::new(JsValue::NULL),
        obs: RefCell::new(None),
        timer: Cell::new(0),
    });
    let g = &ft.g;
    let texts: JsValue = Object::new().into();
    let mut keys: Vec<String> = items(&g.c("keysWithPrefix", &[s("ft.")])?)?.iter().map(|k| jstr(&k)).collect();
    keys.extend(["text.fontSearch", "upd.close", "lathe.remove"].map(String::from));
    for k in &keys {
        set(&texts, k, g.t(k)?);
    }
    let o = &ft.o;
    let head = format!("{}{}", jstr(&g.c("icon", &[s("text"), 20.into()])?), esc(&jstr(&g.t("ft.title")?)));
    let init = obj(&[
        ("text", get(o, "text")),
        ("cols", get(o, "cols")),
        ("size", get(o, "size")),
        ("filled", get(o, "filled")),
        ("d", jstr(&get(o, "d")).into()),
        ("h", jstr(&get(o, "h")).into()),
        ("head", head.into()),
    ]);
    let f = ft.clone();
    let bind = fr1(move |cb| {
        *f.cb.borrow_mut() = cb;
        Ok(JsValue::UNDEFINED)
    });
    let f = ft.clone();
    let start = fr0(move || {
        render(&f)?;
        let ready = f.g.v("userFontsReady");
        let f2 = f.clone();
        spawn_local(async move {
            if aw(ready).await.is_ok() && f2.open.get() {
                let _ = render(&f2);
            }
        });
        let sysp = f.g.c("systemFonts", &[])?;
        let f2 = f.clone();
        spawn_local(async move {
            let Ok(m) = aw(sysp).await else { return }; // ohne Systemschriften geht es auch
            if !f2.open.get() {
                return;
            }
            let keys = Array::from(&mc(&m, "keys", &[]).unwrap_or(Array::new().into()));
            let cmp = Closure::<dyn Fn(JsValue, JsValue) -> f64>::new(|a: JsValue, b: JsValue| jnum(&mc(&a, "localeCompare", &[b]).unwrap_or(0.into())));
            let _ = mc(&keys, "sort", &[cmp.as_ref().clone()]);
            *f2.sys.borrow_mut() = keys.iter().map(|k| jstr(&k)).collect();
            let _ = render(&f2);
        });
        Ok(JsValue::UNDEFINED)
    });
    let f = ft.clone();
    let text = fr1(move |v| {
        set(&f.o, "text", v);
        later(&f);
        Ok(JsValue::UNDEFINED)
    });
    let f = ft.clone();
    let search = fr1(move |v| {
        *f.search.borrow_mut() = v;
        later(&f);
        Ok(JsValue::UNDEFINED)
    });
    let num_set = |k: &'static str, bool_v: bool| {
        let f = ft.clone();
        fr1(move |v| {
            if bool_v {
                set(&f.o, k, v);
            } else {
                set(&f.o, k, jnum(&v));
            }
            keep_opts(&f.o);
            Ok(JsValue::UNDEFINED)
        })
    };
    let rerender = |k: &'static str| {
        let f = ft.clone();
        fr1(move |on| {
            set(&f.o, k, on);
            render(&f)?;
            Ok(JsValue::UNDEFINED)
        })
    };
    let f = ft.clone();
    let num = fr2(move |k, v| {
        let x = pf(&v);
        let k = jstr(&k);
        if (k == "d" || k == "h") && x > 0.0 {
            set(&f.o, &k, x);
            if f.o("fit").is_truthy() {
                later(&f);
            } else {
                keep_opts(&f.o);
            }
        }
        Ok(JsValue::UNDEFINED)
    });
    let f = ft.clone();
    let filter = fr2(move |key, v| {
        let k = jstr(&key);
        if key.is_string() && (k == "show" || k == "cat" || k == "src") {
            set(&f.o, &k, v);
            render(&f)?;
        }
        Ok(JsValue::UNDEFINED)
    });
    let at = |f: &Ft, i: &JsValue| -> Option<Entry> {
        let i = i.as_f64()?;
        if i < 0.0 || i.fract() != 0.0 {
            return None;
        }
        f.list.borrow().get(i as usize).cloned()
    };
    let f = ft.clone();
    let star = fr1(move |i| {
        let Some(e) = at(&f, &i) else { return Ok(JsValue::UNDEFINED) };
        let on = f.g.c("toggleFontFav", &[s(&e.family)])?;
        let m = obj(&[("tile", obj(&[("gen", f.run.get().into()), ("i", i), ("fav", on)])), ("groups", f.groups()?)]);
        f.tell(&m)?;
        Ok(JsValue::UNDEFINED)
    });
    let f = ft.clone();
    let del = fr1(move |i| {
        let f = f.clone();
        Ok(go(async move {
            let e = at(&f, &i);
            let uf = match &e {
                Some(e) => f.user_font(&e.family)?,
                None => None,
            };
            let (Some(e), Some(uf)) = (e, uf) else { return Ok(()) };
            let q = jstr(&f.g.tw("ft.confirmRemove", &[("font", s(&e.family))])?);
            if !win().confirm_with_message(&q)? {
                return Ok(());
            }
            let r = match f.g.c("removeUserFont", &[uf]) {
                Ok(p) => aw(p).await,
                Err(e) => Err(e),
            };
            if let Err(err) = r {
                fcall(
                    &f.log,
                    &JsValue::NULL,
                    &[format!("{} {}", jstr(&f.g.t("log.error")?), jstr(&err)).into()],
                    "log",
                )?;
            }
            if f.open.get() {
                render(&f)?;
            }
            Ok(())
        }))
    });
    let f = ft.clone();
    let pick = fr1(move |i| {
        let Some(e) = at(&f, &i) else { return Ok(JsValue::UNDEFINED) };
        f.g.c("setNextTextFont", &[s(&e.family)])?;
        fcall(&f.log, &JsValue::NULL, &[f.g.tw("ft.picked", &[("font", s(&e.family))])?], "log")?;
        f.close()?;
        Ok(JsValue::UNDEFINED)
    });
    let f = ft.clone();
    let add = fr0(move || {
        let f = f.clone();
        Ok(go(async move {
            let r = add_fonts(&f).await?;
            let Some(r) = r else { return Ok(()) };
            if !f.open.get() {
                return Ok(());
            }
            if r {
                set(&f.o, "src", "custom");
                set(&f.o, "cat", "");
                set(&f.o, "show", "all");
                *f.search.borrow_mut() = s("");
                f.tell(&obj(&[("search", s(""))]))?;
            }
            render(&f)?;
            Ok(())
        }))
    });
    let f = ft.clone();
    let close = fr0(move || f.close().map(|_| JsValue::UNDEFINED));
    let host = obj(&[
        ("bind", bind),
        ("start", start),
        ("text", text),
        ("search", search),
        ("cols", num_set("cols", false)),
        ("size", num_set("size", false)),
        ("fill", num_set("filled", true)),
        ("pl", rerender("pl")),
        ("fit", rerender("fit")),
        ("num", num),
        ("filter", filter),
        ("star", star),
        ("del", del),
        ("pick", pick),
        ("add", add),
        ("close", close),
    ]);
    crate::font::open_font_tester(&stringify(&texts)?, &stringify(&init)?, host)
}
