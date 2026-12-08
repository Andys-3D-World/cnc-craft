//! RELIEF: ABLAUF DES FENSTERS IN RUST – vorher src/ui/reliefDialog.ts.
//!
//! Aus einem Bild oder aus geschlossenen Konturen eine Reliefoberfläche machen: Werte merken, 3D-Vorschau auf einem
//! kleinen Raster (Dreiecke und Normalen rechnet dieses Modul), „Weiter“ rechnet das volle Raster (relief.rs) und öffnet
//! das normale 3D-Fräsen-Fenster. Das Formular zeichnet relief.rs.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Float32Array, Float64Array, Math, Object, Promise, Reflect};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, spawn_local, JsFuture};

const KEY: &str = "cnc_craft_relief";
const PREVIEW_CELLS: f64 = 240.0;
const CHECKS: [(&str, &str); 2] = [("rlf-keep", "keep"), ("rlf-invert", "invert")];
const SELECTS: [(&str, &str); 3] = [("rlf-fadeto", "fadeTo"), ("rlf-profile", "vProfile"), ("rlf-detail", "detail")];

thread_local! {
    static CURRENT: RefCell<Option<Rc<Rl>>> = const { RefCell::new(None) };
}

/// `{ low: 300, mid: 600, high: 1000 }` – als JS-Objekt, damit `k in DETAIL` und `DETAIL[k]` genau wie vorher gehen
fn detail_obj() -> JsValue {
    obj(&[("low", 300.into()), ("mid", 600.into()), ("high", 1000.into())])
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}
fn parse_float(v: &JsValue) -> f64 {
    jnum(&crate::edcmd::global_fn("parseFloat").call1(&JsValue::NULL, v).unwrap_or(JsValue::UNDEFINED))
}
/// `+(v).toFixed(n)`
fn fixed_num(v: f64, n: u32) -> R<f64> {
    Ok(jnum(&mc(&v.into(), "toFixed", &[n.into()])?))
}
fn fixed(v: &JsValue, n: u32) -> R<JsValue> {
    mc(v, "toFixed", &[n.into()])
}
/// Zahlen aus einem Float32Array/Float64Array/Array
fn nums(v: &JsValue) -> Vec<f64> {
    if let Some(a) = v.dyn_ref::<Float32Array>() {
        return a.to_vec().into_iter().map(|x| x as f64).collect();
    }
    if v.is_null() || v.is_undefined() {
        return vec![];
    }
    Float64Array::new(v).to_vec()
}
/// `Math.round` wie in JS (halbe nach oben)
fn js_round(x: f64) -> f64 {
    let r = x.ceil();
    if r - 0.5 > x {
        r - 1.0
    } else {
        r
    }
}
/// `Math.hypot(a, b, c)` wie in V8 und JavaScriptCore (auf den größten Wert normiert, Kahan-Summe)
pub(crate) fn hypot3(a: f64, b: f64, c: f64) -> f64 {
    let v = [a.abs(), b.abs(), c.abs()];
    let (mut max, mut nan) = (0.0f64, false);
    for &x in &v {
        if x.is_nan() {
            nan = true;
        } else if x > max {
            max = x;
        }
    }
    if max == f64::INFINITY {
        return f64::INFINITY;
    }
    if nan {
        return f64::NAN;
    }
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut comp) = (0.0f64, 0.0f64);
    for &x in &v {
        let n = x / max;
        let summand = n * n - comp;
        let pre = sum + summand;
        comp = (pre - sum) - summand;
        sum = pre;
    }
    sum.sqrt() * max
}

/// Dreiecke → Anzeige; die Oberfläche (die ersten top Werte) bekommt weiche Normalen aus dem Feld.
/// Schalter „Rust“: Material wie die Simulation (look.ts) – Oberfläche nach Höhe, Seitenwände als Schnittfläche
fn view_mesh(g: &G, tris: &JsValue, f: &JsValue, top_len: f64, lift: f64) -> R<JsValue> {
    let t = nums(tris);
    let (fnx, fny, fw, fh) = (jnum(&get(f, "nx")), jnum(&get(f, "ny")), jnum(&get(f, "w")), jnum(&get(f, "h")));
    let z = nums(&get(f, "z"));
    let (dx, dy) = (fw / (fnx - 1.0), fh / (fny - 1.0));
    let zat = |i: f64, j: f64| -> f64 {
        let jj = Math::max(0.0, Math::min(fny - 1.0, j));
        let ii = Math::max(0.0, Math::min(fnx - 1.0, i));
        let k = jj * fnx + ii;
        if k.is_nan() || k < 0.0 || k.fract() != 0.0 {
            return f64::NAN;
        }
        z.get(k as usize).copied().unwrap_or(f64::NAN)
    };
    let n_all = t.len();
    let mut pos = vec![0.0f64; n_all];
    let mut nrm = vec![0.0f64; n_all];
    let mut k = 0usize;
    while k < n_all {
        let mut flat: Option<[f64; 3]> = None;
        let mut c = 0;
        while c < 9 {
            let at = |q: usize| t.get(q).copied().unwrap_or(f64::NAN);
            let (x, y, zz) = (at(k + c), at(k + c + 1), at(k + c + 2));
            if k + c < n_all {
                pos[k + c] = x;
            }
            if k + c + 1 < n_all {
                pos[k + c + 1] = y;
            }
            if k + c + 2 < n_all {
                pos[k + c + 2] = zz + lift;
            }
            let n: [f64; 3] = if (k as f64) < top_len {
                let (i, j) = (js_round(x / dx), js_round(y / dy));
                [
                    -(zat(i + 1.0, j) - zat(i - 1.0, j)) / (2.0 * dx),
                    -(zat(i, j + 1.0) - zat(i, j - 1.0)) / (2.0 * dy),
                    1.0,
                ]
            } else {
                *flat.get_or_insert_with(|| {
                    let u = [at(k + 3) - at(k), at(k + 4) - at(k + 1), at(k + 5) - at(k + 2)];
                    let v = [at(k + 6) - at(k), at(k + 7) - at(k + 1), at(k + 8) - at(k + 2)];
                    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
                })
            };
            let mut l = hypot3(n[0], n[1], n[2]);
            if l == 0.0 || l.is_nan() {
                l = 1.0;
            }
            for (q, nv) in n.iter().enumerate() {
                if k + c + q < n_all {
                    nrm[k + c + q] = nv / l;
                }
            }
            c += 3;
        }
        k += 9;
    }
    let arr = |v: &[f64]| -> JsValue { Array::from(&Float64Array::from(v).into()).into() };
    let color: JsValue = [0.78, 0.62, 0.42].iter().map(|&v| JsValue::from(v)).collect::<Array>().into();
    if !g.c("lookOn", &[])?.is_truthy() {
        return Ok(Array::of1(&obj(&[("pos", arr(&pos)), ("nrm", arr(&nrm)), ("color", color)])).into());
    }
    // wie das Fenster „3D-Fräsen“: Material der Materialansicht, sonst Birke
    let mats = items(&g.v("MATERIALS"))?;
    let mut mat = g.c("materialView", &[])?;
    if !mat.is_truthy() {
        mat = mats.iter().find(|m| get(m, "id") == JsValue::from("birch")).unwrap_or(JsValue::UNDEFINED);
    }
    if !mat.is_truthy() {
        mat = mats.get(0);
    }
    // `slice(0, topLen)` / `slice(topLen)` wie bei JS-Feldern
    let cut = if top_len.is_nan() {
        0
    } else {
        Math::max(0.0, Math::min(n_all as f64, top_len)) as usize
    };
    let a = obj(&[
        ("pos", arr(&pos[..cut])),
        ("nrm", arr(&nrm[..cut])),
        ("color", color.clone()),
        (
            "look",
            obj(&[("mat", mat.clone()), ("kind", 0.into()), ("top", lift.into()), ("deep", lift.into())]),
        ),
    ]);
    let b = obj(&[
        ("pos", arr(&pos[cut..])),
        ("nrm", arr(&nrm[cut..])),
        ("color", color),
        ("look", obj(&[("mat", mat), ("kind", 1.into()), ("top", lift.into())])),
    ]);
    Ok(Array::of2(&a, &b).into())
}

/// Woher das Relief kommt
enum Src {
    Image {
        gray: JsValue,
        w: f64,
        h: f64,
        small: JsValue,
        pw: f64,
        ph: f64,
    },
    Vector {
        loops: JsValue,
        b: JsValue,
    },
}
struct Field {
    id: &'static str,
    k: &'static str,
    lo: f64,
    hi: f64,
}
const fn fd(id: &'static str, k: &'static str, lo: f64, hi: f64) -> Field {
    Field { id, k, lo, hi }
}
const IMAGE_FIELDS: [Field; 9] = [
    fd("rlf-w", "w", 1.0, 5000.0),
    fd("rlf-h", "h", 1.0, 5000.0),
    fd("rlf-depth", "depth", 0.01, 200.0),
    fd("rlf-base", "base", 0.0, 500.0),
    fd("rlf-smooth", "smooth", 0.0, 50.0),
    fd("rlf-contrast", "contrast", 0.2, 5.0),
    fd("rlf-gamma", "gamma", 0.2, 5.0),
    fd("rlf-border", "border", 0.0, 500.0),
    fd("rlf-fade", "fade", 0.0, 500.0),
];
const VECTOR_FIELDS: [Field; 5] = [
    fd("rlf-vheight", "vHeight", 0.01, 200.0),
    fd("rlf-base", "base", 0.0, 500.0),
    fd("rlf-vwidth", "vWidth", 0.0, 500.0),
    fd("rlf-vsmooth", "vSmooth", 0.0, 50.0),
    fd("rlf-vpad", "vPad", 0.0, 500.0),
];

struct Rl {
    g: G,
    log: JsValue,
    name: JsValue,
    src: Src,
    o: JsValue,
    detail: JsValue,
    viewer: RefCell<JsValue>,
    closed: Cell<bool>,
    first: Cell<bool>,
    timer: Cell<i32>,
    flat_now: Cell<bool>,
    cb: RefCell<JsValue>,
    me: RefCell<Weak<Rl>>,
}
type L = Rc<Rl>;

impl Rl {
    fn tell(&self, m: JsValue) -> R<()> {
        let cb = self.cb.borrow().clone();
        if cb.is_function() {
            fcall(&cb, &JsValue::NULL, &[stringify(&m)?.into()], "cb")?;
        }
        Ok(())
    }
    fn on(&self, k: &str) -> f64 {
        jnum(&get(&self.o, k))
    }
    fn aspect(&self) -> Option<f64> {
        match &self.src {
            Src::Image { w, h, .. } => Some(w / h).filter(|a| *a != 0.0 && !a.is_nan()),
            Src::Vector { .. } => None,
        }
    }
    fn fields(&self) -> &'static [Field] {
        match self.src {
            Src::Image { .. } => &IMAGE_FIELDS,
            Src::Vector { .. } => &VECTOR_FIELDS,
        }
    }
    fn detail_cells(&self) -> JsValue {
        get(&self.detail, &jstr(&get(&self.o, "detail")))
    }
    fn image_opts(&self, long: &JsValue) -> R<JsValue> {
        let o = &self.o;
        let gr = self.g.c("gridFor", &[get(o, "w"), get(o, "h"), long.clone()])?;
        Ok(obj(&[
            ("w", get(o, "w")),
            ("h", get(o, "h")),
            ("nx", pget(&gr, "nx")?),
            ("ny", pget(&gr, "ny")?),
            ("depth", get(o, "depth")),
            ("invert", get(o, "invert")),
            ("smooth", get(o, "smooth")),
            ("contrast", get(o, "contrast")),
            ("gamma", get(o, "gamma")),
            ("border", get(o, "border")),
            ("fade", get(o, "fade")),
            ("fadeTo", get(o, "fadeTo")),
        ]))
    }
    fn vector_opts(&self, long: &JsValue) -> JsValue {
        let o = &self.o;
        obj(&[
            ("height", get(o, "vHeight")),
            ("profile", get(o, "vProfile")),
            ("width", get(o, "vWidth")),
            ("pad", get(o, "vPad")),
            ("smooth", get(o, "vSmooth")),
            ("long", long.clone()),
        ])
    }
    /// kleines Raster für die Ansicht: { field, flat } oder null
    fn preview(&self) -> R<JsValue> {
        let long: JsValue = PREVIEW_CELLS.into();
        match &self.src {
            Src::Image { small, pw, ph, .. } => self.g.c("grayToField", &[small.clone(), (*pw).into(), (*ph).into(), self.image_opts(&long)?]),
            Src::Vector { loops, .. } => self.g.c("loopsToField", &[loops.clone(), self.vector_opts(&long)]),
        }
    }
    fn full(&self) -> R<JsValue> {
        let long = self.detail_cells();
        Ok(match &self.src {
            Src::Image { gray, w, h, .. } => obj(&[
                ("kind", "image".into()),
                ("gray", gray.clone()),
                ("sw", (*w).into()),
                ("sh", (*h).into()),
                ("opts", self.image_opts(&long)?),
            ]),
            Src::Vector { loops, .. } => obj(&[("kind", "vector".into()), ("loops", loops.clone()), ("opts", self.vector_opts(&long))]),
        })
    }
    fn info(&self) -> (f64, f64) {
        match &self.src {
            Src::Image { .. } => (self.on("w"), self.on("h")),
            Src::Vector { b, .. } => {
                let pad = self.on("vPad");
                let n = |k: &str| jnum(&get(b, k));
                (n("x1") - n("x0") + 2.0 * pad, n("y1") - n("y0") + 2.0 * pad)
            }
        }
    }
    fn fill(&self) -> R<()> {
        let vals = Object::new();
        for f in self.fields() {
            Reflect::set(&vals, &f.id.into(), &jstr(&get(&self.o, f.k)).into())?;
        }
        let checks = Object::new();
        for (id, k) in CHECKS {
            Reflect::set(&checks, &id.into(), &get(&self.o, k).is_truthy().into())?;
        }
        let sels = Object::new();
        for (id, k) in SELECTS {
            Reflect::set(&sels, &id.into(), &jstr(&get(&self.o, k)).into())?;
        }
        self.tell(obj(&[(
            "fill",
            obj(&[("vals", vals.into()), ("checks", checks.into()), ("sels", sels.into())]),
        )]))
    }
    fn draw(&self) -> R<()> {
        if self.closed.get() {
            return Ok(());
        }
        let g = &self.g;
        let p = self.preview()?;
        if !p.is_truthy() {
            return Ok(());
        }
        let flat = pget(&p, "flat")?.is_truthy();
        self.flat_now.set(flat);
        let field = pget(&p, "field")?;
        let range = jnum(&g.c("fieldRange", &[field.clone()])?);
        let thick = range + self.on("base");
        let tris = g.c("fieldPreviewTris", &[field.clone(), (-thick).into()])?;
        let viewer = self.viewer.borrow().clone();
        if !viewer.is_null() && !viewer.is_undefined() {
            let top_len = (n(&field, "nx") - 1.0) * (n(&field, "ny") - 1.0) * 18.0;
            let meshes = view_mesh(g, &tris, &field, top_len, thick)?;
            mc(&viewer, "setMeshes", &[meshes, (!self.first.get()).into()])?;
        }
        self.first.set(false);
        let (w, h) = self.info();
        let gr = g.c("gridFor", &[w.into(), h.into(), self.detail_cells()])?;
        let size = g.tw(
            "rlf.sizeInfo",
            &[
                ("w", fixed(&w.into(), 1)?),
                ("h", fixed(&h.into(), 1)?),
                ("d", fixed(&range.into(), 2)?),
                ("t", fixed(&thick.into(), 2)?),
                ("nx", pget(&gr, "nx")?),
                ("ny", pget(&gr, "ny")?),
            ],
        )?;
        self.tell(obj(&[("size", size)]))?;
        let text = if flat { g.t("rlf.flat")? } else { "".into() };
        self.tell(obj(&[("warn", obj(&[("show", flat.into()), ("text", text)]))]))
    }
    fn later(&self) -> R<()> {
        if let Some(s) = storage() {
            let _ = s.set_item(KEY, &stringify(&self.o)?);
        }
        let w = web_sys::window().unwrap();
        w.clear_timeout_with_handle(self.timer.get());
        let me = self.me.borrow().clone();
        let f = Closure::once_into_js(move || {
            if let Some(l) = me.upgrade() {
                let _ = l.draw();
            }
        });
        self.timer.set(w.set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 60)?);
        Ok(())
    }
    fn close(&self) -> R<()> {
        self.closed.set(true);
        web_sys::window().unwrap().clear_timeout_with_handle(self.timer.get());
        let v = self.viewer.borrow().clone();
        if !v.is_null() && !v.is_undefined() {
            mc(&v, "destroy", &[])?;
        }
        crate::relief::close_relief();
        CURRENT.with(|c| c.borrow_mut().take());
        Ok(())
    }
    fn start(&self) -> R<()> {
        let cv = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.query_selector("#rlf-overlay #rlf-cv").ok().flatten())
            .map(JsValue::from)
            .unwrap_or(JsValue::NULL);
        if cv.is_truthy() {
            *self.viewer.borrow_mut() = self.g.c("newViewer", &[cv])?;
        }
        self.fill()?;
        self.draw()
    }
    /// Eingabe in ein Zahlenfeld: beim Tippen nichts verwerfen; beim Verlassen zurücksetzen
    fn num(&self, id: &JsValue, value: &JsValue) -> R<()> {
        let ids = jstr(id);
        let Some(f) = self.fields().iter().find(|f| f.id == ids) else {
            return Ok(());
        };
        let v = parse_float(value);
        if !v.is_finite() || v < f.lo || v > f.hi {
            return Ok(());
        }
        let old = get(&self.o, f.k);
        set(&self.o, f.k, v);
        if let Some(asp) = self.aspect() {
            if get(&self.o, "keep").is_truthy() && (f.k == "w" || f.k == "h") {
                if f.k == "w" {
                    set(&self.o, "h", fixed_num(v / asp, 2)?);
                    self.tell(obj(&[("set", obj(&[("id", "rlf-h".into()), ("v", jstr(&get(&self.o, "h")).into())]))]))?;
                } else {
                    set(&self.o, "w", fixed_num(v * asp, 2)?);
                    self.tell(obj(&[("set", obj(&[("id", "rlf-w".into()), ("v", jstr(&get(&self.o, "w")).into())]))]))?;
                }
            }
        }
        if old.as_f64() != Some(v) {
            self.later()?;
        }
        Ok(())
    }
    fn check(&self, id: &JsValue, on: &JsValue) -> R<()> {
        let ids = jstr(id);
        let Some((_, k)) = CHECKS.iter().find(|c| c.0 == ids) else {
            return Ok(());
        };
        set(&self.o, k, on.clone());
        if *k == "keep" && get(&self.o, "keep").is_truthy() {
            if let Some(asp) = self.aspect() {
                set(&self.o, "h", fixed_num(self.on("w") / asp, 2)?);
                self.fill()?;
            }
        }
        self.later()
    }
    fn select(&self, id: &JsValue, v: &JsValue) -> R<()> {
        let ids = jstr(id);
        let Some((_, k)) = SELECTS.iter().find(|c| c.0 == ids) else {
            return Ok(());
        };
        set(&self.o, k, v.clone());
        self.later()
    }
    fn next_tell(&self, off: bool, text: JsValue) -> R<()> {
        self.tell(obj(&[("next", obj(&[("off", off.into()), ("text", text)]))]))
    }
    async fn next(self: Rc<Self>) -> R<()> {
        let g = &self.g;
        if self.flat_now.get() {
            return self.tell(obj(&[("warn", obj(&[("show", true.into()), ("text", g.t("rlf.flat")?)]))]));
        }
        self.next_tell(true, g.t("rlf.building")?)?;
        let r: R<()> = async {
            // in der App rechnet Rust das Relief (relief.rs, relief_build), ohne App (oder wenn es scheitert) das Fenster
            let job = self.full()?;
            let mut r: Option<JsValue> = None;
            if g.c("importInApp", &[])?.is_truthy() {
                let got: R<JsValue> = async {
                    let buf = JsFuture::from(Promise::resolve(&g.c("invoke", &["relief_build".into(), g.c("reliefBody", &[job.clone()])?])?)).await?;
                    g.c("reliefFromRaw", &[buf])
                }
                .await;
                match got {
                    Ok(v) => r = Some(v),
                    Err(e) => web_sys::console::warn_2(&"relief_build failed in Rust, the window builds the relief:".into(), &e),
                }
            }
            let r = match r {
                Some(v) => v,
                None => {
                    JsFuture::from(Promise::resolve(&JsValue::UNDEFINED)).await?;
                    g.c("buildRelief", &[job])?
                }
            };
            if self.closed.get() || !r.is_truthy() {
                return Ok(());
            }
            let p = self.preview()?;
            let rf = pget(&r, "field")?;
            let thick = jnum(&g.c("fieldRange", &[rf.clone()])?) + self.on("base");
            let pf = if p.is_truthy() { pget(&p, "field")? } else { rf.clone() };
            let preview = g.c("fieldPreviewTris", &[pf, (-thick).into()])?;
            let opts = Object::new();
            if let Src::Vector { .. } = self.src {
                set(&opts, "x0", jnum(&fixed(&pget(&r, "x0")?, 2)?));
                set(&opts, "y0", jnum(&fixed(&pget(&r, "y0")?, 2)?));
            }
            set(&opts, "thick", fixed_num(thick, 2)?);
            set(&opts, "preview", preview);
            set(&opts, "field", rf);
            self.close()?;
            g.c("openCam3D", &[self.name.clone(), pget(&r, "pos")?, self.log.clone(), opts.into()])?;
            Ok(())
        }
        .await;
        if let Err(e) = r {
            if self.closed.get() {
                return Ok(());
            }
            self.next_tell(false, format!("▶ {}", jstr(&g.t("rlf.next")?)).into())?;
            let m = get(&e, "message");
            let m = if m.is_null() || m.is_undefined() { e } else { m };
            self.tell(obj(&[(
                "warn",
                obj(&[("show", true.into()), ("text", g.tw("rlf.error", &[("e", jstr(&m).into())])?)]),
            )]))?;
        }
        Ok(())
    }
}
fn n(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}

/// Werte aus dem Speicher: nur gleiche Art wie die Vorgabe
fn load_vals(g: &G) -> R<JsValue> {
    let o = obj(&[("w", 100.into()), ("h", 100.into()), ("keep", true.into())]);
    Object::assign(o.unchecked_ref::<Object>(), g.v("DEFAULT_IMAGE_RELIEF").unchecked_ref::<Object>());
    for (k, v) in [
        ("base", JsValue::from(3)),
        ("detail", "mid".into()),
        ("vHeight", 4.into()),
        ("vProfile", "round".into()),
        ("vWidth", 1.5.into()),
        ("vPad", 4.into()),
        ("vSmooth", 0.into()),
    ] {
        set(&o, k, v);
    }
    let raw = storage().and_then(|s| s.get_item(KEY).ok().flatten());
    let raw = match raw {
        Some(r) if !r.is_empty() => r,
        _ => "{}".into(),
    };
    if let Ok(s) = js_sys::JSON::parse(&raw) {
        if !s.is_null() && !s.is_undefined() {
            for k in Object::keys(o.unchecked_ref::<Object>()).iter() {
                let ks = jstr(&k);
                let v = get(&s, &ks);
                if v.js_typeof() == get(&o, &ks).js_typeof() {
                    set(&o, &ks, v);
                }
            }
        }
    }
    let detail = detail_obj();
    if !Reflect::has(detail.unchecked_ref(), &get(&o, "detail")).unwrap_or(false) {
        set(&o, "detail", "mid");
    }
    let p = jstr(&get(&o, "vProfile"));
    if !["round", "slope", "dome"].contains(&p.as_str()) {
        set(&o, "vProfile", "round");
    }
    if get(&o, "fadeTo") != JsValue::from("bottom") {
        set(&o, "fadeTo", "top");
    }
    Ok(o)
}

fn window_host(l: &L) -> JsValue {
    let h = Object::new();
    let w = Rc::downgrade(l);
    let put = |name: &str, f: JsValue| {
        let _ = Reflect::set(&h, &name.into(), &f);
    };
    macro_rules! f0 {
        ($body:expr) => {{
            let w = w.clone();
            Closure::<dyn Fn() -> Result<(), JsValue>>::new(move || match w.upgrade() {
                Some(l) => $body(&l),
                None => Ok(()),
            })
            .into_js_value()
        }};
    }
    macro_rules! f2 {
        ($body:expr) => {{
            let w = w.clone();
            Closure::<dyn Fn(JsValue, JsValue) -> Result<(), JsValue>>::new(move |a: JsValue, b: JsValue| match w.upgrade() {
                Some(l) => $body(&l, &a, &b),
                None => Ok(()),
            })
            .into_js_value()
        }};
    }
    let wb = w.clone();
    put(
        "bind",
        Closure::<dyn Fn(JsValue)>::new(move |f: JsValue| {
            if let Some(l) = wb.upgrade() {
                *l.cb.borrow_mut() = f;
            }
        })
        .into_js_value(),
    );
    put("start", f0!(|l: &L| l.start()));
    put("num", f2!(|l: &L, a: &JsValue, b: &JsValue| l.num(a, b)));
    put("changed", f0!(|l: &L| l.fill()));
    put("check", f2!(|l: &L, a: &JsValue, b: &JsValue| l.check(a, b)));
    put("select", f2!(|l: &L, a: &JsValue, b: &JsValue| l.select(a, b)));
    put("close", f0!(|l: &L| l.close()));
    put(
        "next",
        f0!(|l: &L| {
            let l = l.clone();
            spawn_local(async move {
                let _ = l.next().await;
            });
            Ok(())
        }),
    );
    h.into()
}

fn open_dialog(g: G, log: JsValue, src: Src, kind: &str, title: &str, name: JsValue, hint: &str) -> R<()> {
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("rlf-overlay")) {
        e.remove();
    }
    if let Some(old) = CURRENT.with(|c| c.borrow_mut().take()) {
        old.closed.set(true);
        web_sys::window().unwrap().clear_timeout_with_handle(old.timer.get());
    }
    let o = load_vals(&g)?;
    let l: L = Rc::new(Rl {
        g: G(g.0.clone()),
        log,
        name: name.clone(),
        src,
        o,
        detail: detail_obj(),
        viewer: RefCell::new(JsValue::NULL),
        closed: Cell::new(false),
        first: Cell::new(true),
        timer: Cell::new(0),
        flat_now: Cell::new(false),
        cb: RefCell::new(JsValue::NULL),
        me: RefCell::new(Weak::new()),
    });
    *l.me.borrow_mut() = Rc::downgrade(&l);
    if let Some(asp) = l.aspect() {
        set(&l.o, "h", fixed_num(l.on("w") / asp, 2)?);
    }
    let tx = Object::new();
    let mut keys: Vec<JsValue> = items(&g.c("keysWithPrefix", &["rlf.".into()])?)?.iter().collect();
    keys.push("dlg.close".into());
    for k in keys {
        Reflect::set(&tx, &k, &g.c("t", &[k.clone()])?)?;
    }
    let init = obj(&[("kind", kind.into()), ("title", title.into()), ("name", name), ("hint", hint.into())]);
    CURRENT.with(|c| *c.borrow_mut() = Some(l.clone()));
    crate::relief::open_relief(&stringify(&tx.into())?, &stringify(&init)?, window_host(&l))
}

/// Bild als Relief (aus dem Import). host: siehe src/ui/reliefDialog.ts
#[wasm_bindgen]
pub fn relief_from_image(host: JsValue, name: JsValue, bytes: JsValue, log: JsValue) -> Promise {
    future_to_promise(async move {
        let g = G(host);
        let img = JsFuture::from(Promise::resolve(&g.c("loadImage", &[name.clone(), bytes])?)).await?;
        let gr = g.c("toGray", &[img])?;
        let (raw, w, h) = (pget(&gr, "gray")?, jnum(&pget(&gr, "W")?), jnum(&pget(&gr, "H")?));
        let raw = nums(&raw);
        let cnt = (w * h) as usize;
        let mut gray = vec![0f32; cnt];
        for (i, v) in gray.iter_mut().enumerate() {
            *v = (raw.get(i).copied().unwrap_or(f64::NAN) / 255.0) as f32;
        }
        let gray: JsValue = Float32Array::from(&gray[..]).into();
        // kleine Kopie für die Ansicht: bleibt flüssig, auch bei großen Fotos
        let k = Math::min(1.0, 480.0 / Math::max(w, h));
        let pw = Math::max(2.0, js_round(w * k));
        let ph = Math::max(2.0, js_round(h * k));
        let small = g.c("resampleGray", &[gray.clone(), w.into(), h.into(), pw.into(), ph.into()])?;
        let src = Src::Image { gray, w, h, small, pw, ph };
        open_dialog(g, log, src, "image", "rlf.titleImage", name, "rlf.honest")?;
        Ok(JsValue::UNDEFINED)
    })
}

/// Ausgewählte geschlossene Formen als erhabenes Relief
#[wasm_bindgen]
pub fn relief_from_selection(host: JsValue, log: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let say = |m: JsValue| fcall(&log, &JsValue::NULL, &[m], "log").map(|_| ());
    if !g.c("isMill", &[])?.is_truthy() {
        return say(g.t("rlf.onlyMill")?);
    }
    let state = g.v("state");
    let sel = items(&pget(&state, "selectedShapeIds")?)?;
    let ids = js_sys::Set::new(&sel);
    let loops = Array::new();
    let mut open = 0;
    let mm = jnum(&g.v("MM_TO_PIXEL"));
    for s in items(&pget(&state, "shapes")?)?.iter() {
        if !ids.has(&get(&s, "id")) {
            continue;
        }
        if !g.c("isClosedShape", &[s.clone()])?.is_truthy() {
            if get(&s, "type") != JsValue::from("image") {
                open += 1;
            }
            continue;
        }
        for p in items(&g.c("shapeToPaths", &[s.clone()])?)?.iter() {
            let pts: Array = items(&pget(&p, "pts")?)?
                .iter()
                .map(|q| obj(&[("x", (n(&q, "x") / mm).into()), ("y", (n(&q, "y") / mm).into())]))
                .collect();
            loops.push(&pts);
        }
    }
    if loops.length() == 0 {
        return say(g.t("rlf.noClosed")?);
    }
    if open > 0 {
        say(g.tw("rlf.openSkipped", &[("n", open.into())])?)?;
    }
    let loops: JsValue = loops.into();
    let b = g.c("loopBounds", &[loops.clone()])?;
    let name = g.t("rlf.vectorName")?;
    open_dialog(g, log.clone(), Src::Vector { loops, b }, "vector", "rlf.titleVector", name, "")
}
