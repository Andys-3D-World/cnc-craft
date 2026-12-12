//! 3D-FRÄSEN: ABLAUF DES FENSTERS IN RUST – vorher src/ui/cam3dDialog.ts.
//!
//! Links: Lage und Größe auf dem Bett, Modellhöhe, Materialdicke, Werkzeug + Werte fürs Schruppen und Schlichten.
//! Rechts: 3D-Ansicht – vor dem Rechnen das Modell auf dem Bett, danach das Fräsergebnis aus dem fertigen G-Code.
//! Mit Drehachse: „Rundum“ (4. Achse gleichzeitig) oder „von mehreren Seiten“.
//! Hier: Werte merken, Warnungen, Dreiecke der Ansicht, Ablauf beim Rechnen, Laden und Speichern. Die Bahnen rechnet der
//! App-Kern (cam3d.rs / rotary3d.rs), den G-Code schreibt weiter `gcode3d` (cam3d.ts) über den host – unverändert.
//! Das Fenster zeichnet cam3dw.rs. Geladen wird nur, gestartet wird nichts.
use crate::edcmd::{aw, jnum, jstr};
use crate::fixw::{get, obj};
use crate::facepick;
use crate::gglue::*;
use crate::twoside3d::{self, Two};
use js_sys::{Array, Float32Array, Float64Array, Object, Promise, Reflect, Uint8Array};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

const KEY: &str = "cnc_craft_cam3d";
/// Ab diesem Flächenanteil warnt das Fenster: der Kugelfräser ist zu grob für das Relief
const COARSE_SHARE: f64 = 0.03;
/// Felder ↔ Werte
const FIELDS: [(&str, &str); 28] = [
    ("c3d-x0", "x0"),
    ("c3d-y0", "y0"),
    ("c3d-sx", "sizeX"),
    ("c3d-sy", "sizeY"),
    ("c3d-h", "height"),
    ("c3d-t", "thick"),
    ("c3d-rdown", "roughDown"),
    ("c3d-rover", "roughOver"),
    ("c3d-allow", "allow"),
    ("c3d-fover", "finishOver"),
    ("c3d-tol", "tol"),
    ("c3d-fdown", "finishDown"),
    ("c3d-rlen", "rlen"),
    ("c3d-rcore", "rcore"),
    ("c3d-rsides", "rsides"),
    ("c3d-angle", "angle"),
    ("c3d-fang", "fang"),
    ("c3d-fmore", "fmore"),
    ("c3d-tunder", "under"),
    ("c3d-tpart", "part"),
    ("c3d-ttabw", "tabW"),
    ("c3d-ttabh", "tabH"),
    ("c3d-tpin", "pinDia"),
    ("c3d-tpind", "pinDepth"),
    ("c3d-smin", "slopeMin"),
    ("c3d-smax", "slopeMax"),
    ("c3d-edepth", "engraveDepth"),
    ("c3d-edown", "engraveDown"),
];
/// Texte des Fensters (für cam3dw.rs übersetzt mitgegeben)
const CTEXTS: [&str; 85] = [
    "c3d.title",
    "rot.title",
    "r3d.mode.flat",
    "r3d.mode.wrap",
    "r3d.mode.index",
    "r3d.axis",
    "r3d.len",
    "rot.dia",
    "r3d.core",
    "r3d.sides",
    "r3d.offHint",
    "c3d.model",
    "c3d.posX",
    "c3d.posY",
    "c3d.sizeX",
    "c3d.sizeY",
    "c3d.keep",
    "c3d.height",
    "c3d.thick",
    "c3d.marginTip",
    "c3d.margin",
    "c3d.rough",
    "c3d.stepDown",
    "c3d.stepOver",
    "c3d.allow",
    "c3d.finish",
    "c3d.dir",
    "c3d.dirX",
    "c3d.dirY",
    "c3d.dirXY",
    "r3d.dirX",
    "r3d.dirAround",
    "c3d.tol",
    "c3d.finishStepHint",
    "c3d.toolHint",
    "c3d.compute",
    "c3d.cancel",
    "c3d.load",
    "c3d.save",
    "face.btnTip",
    "face.btn",
    "dlg.close",
    "c3d.dirAngle",
    "c3d.angle",
    "c3d.curved",
    "c3d.curvedTip",
    "c3d.flats",
    "c3d.flatsTip",
    "c3d.faces",
    "c3d.facesTip",
    "c3d.facesAngle",
    "c3d.facesMore",
    "c3d.facesClear",
    "c3d.two",
    "c3d.twoTip",
    "c3d.twoSide",
    "c3d.twoFront",
    "c3d.twoBack",
    "c3d.twoFlip",
    "c3d.twoLr",
    "c3d.twoFb",
    "c3d.twoUnder",
    "c3d.twoPart",
    "c3d.twoTabs",
    "c3d.twoTabW",
    "c3d.twoTabH",
    "c3d.twoPin",
    "c3d.twoPinDepth",
    "c3d.dirZ",
    "c3d.dirZHint",
    "c3d.dirSpiral",
    "c3d.dirRadial",
    "c3d.dirScallop",
    "c3d.dirPencil",
    "c3d.adaptive",
    "c3d.adaptiveTip",
    "c3d.restAfter",
    "c3d.restNone",
    "c3d.restTip",
    "c3d.slopeMin",
    "c3d.slopeMax",
    "c3d.slopeHint",
    "c3d.engrave",
    "c3d.engraveTip",
    "c3d.engraveDepth",
];

// ------------------------------------------------------------------ Helfer wie in JS

/// Math.max / Math.min (NaN bleibt NaN)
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
/// `Math.round` wie in JS (halbe nach oben)
fn js_round(x: f64) -> f64 {
    let r = x.ceil();
    if r - 0.5 > x {
        r - 1.0
    } else {
        r
    }
}
/// `+(v).toFixed(n)` – v wie in JS (wirft bei Werten ohne toFixed)
fn fixed_num(v: &JsValue, n: u32) -> R<f64> {
    Ok(jnum(&mc(v, "toFixed", &[n.into()])?))
}
fn fixed_str(v: f64, n: u32) -> R<JsValue> {
    mc(&v.into(), "toFixed", &[n.into()])
}
fn parse_float(v: &JsValue) -> f64 {
    jnum(&crate::edcmd::global_fn("parseFloat").call1(&JsValue::NULL, v).unwrap_or(JsValue::UNDEFINED))
}
/// Zahlen aus Float32Array/Float64Array/Array (Werte als f64, wie JS sie liest)
fn nums(v: &JsValue) -> Vec<f64> {
    if let Some(a) = v.dyn_ref::<Float32Array>() {
        return a.to_vec().into_iter().map(|x| x as f64).collect();
    }
    if v.is_null() || v.is_undefined() {
        return vec![];
    }
    Float64Array::new(v).to_vec()
}
fn arr_f(v: &[f64]) -> JsValue {
    Array::from(&Float64Array::from(v).into()).into()
}
fn arr3(a: [f64; 3]) -> JsValue {
    a.iter().map(|&x| JsValue::from(x)).collect::<Array>().into()
}
/// `x.join(sep)` für ein JS-Feld
fn join(a: &Array, sep: &str) -> R<String> {
    Ok(jstr(&mc(a, "join", &[sep.into()])?))
}
fn is_obj(v: &JsValue) -> bool {
    (v.is_object() && !v.is_null()) || v.is_function()
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}
use crate::rlfh::hypot3;

// ------------------------------------------------------------------ Zustand

struct RmCache {
    key: String,
    m: JsValue,
    rust: bool,
}
/// Linien zum Gravieren: gewählte Formen der Zeichnung in mm (Zeichnung: 2 Pixel je mm, Y wie auf dem Bett);
/// geschlossene Formen wieder bis zum Anfang
fn engrave_lines() -> Vec<Vec<[f64; 2]>> {
    let Ok(sel) = crate::selst::sel_shapes() else { return vec![] };
    let Ok(list) = items(&sel) else { return vec![] };
    let mut out = Vec::new();
    for sh in list.iter() {
        let Some(v) = js_sys::JSON::stringify(&sh).ok().and_then(|s| s.as_string()).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) else { continue };
        for p in crate::shapes::shape_to_paths(&v) {
            let mut l: Vec<[f64; 2]> = p.pts.iter().filter(|q| q.x.is_finite() && q.y.is_finite()).map(|q| [q.x / 2.0, q.y / 2.0]).collect();
            if p.closed && l.len() > 2 {
                l.push(l[0]);
            }
            if l.len() >= 2 {
                out.push(l);
            }
        }
    }
    out
}
struct C3 {
    g: G,
    log: JsValue,
    name: JsValue,
    /// Dreiecke (9 Werte je Dreieck) wie übergeben und als Zahlen
    pos_js: JsValue,
    pos: Vec<f64>,
    relief: JsValue,
    preview_pts: Option<Vec<f64>>,
    lo: [f64; 3],
    hi: [f64; 3],
    span: [f64; 3],
    tools: Vec<JsValue>,
    o: JsValue,
    keep_saved: JsValue,
    mat: RefCell<JsValue>,
    viewer: RefCell<JsValue>,
    cb: RefCell<JsValue>,
    paths: RefCell<JsValue>,
    gcode: RefCell<String>,
    running: Cell<bool>,
    run: Cell<u32>,
    closed: Cell<bool>,
    /// dasselbe Programm noch einmal für den Post-Prozessor erzeugen; null = mit Drehachse
    regen: RefCell<JsValue>,
    loss: RefCell<(String, JsValue, JsValue)>,
    rm: RefCell<Option<RmCache>>,
    preview: RefCell<JsValue>,
    /// gewählte Dreiecke (sortiert) und die Nachbarschaft dazu (beim ersten Klick gerechnet)
    picked: RefCell<Vec<u32>>,
    near: RefCell<Option<Rc<facepick::Mesh>>>,
    /// verdeckte Dreiecke (Hinterschnitt), einmal gesucht – die Fläche folgt der Größe
    uc: RefCell<Option<Vec<u32>>>,
    me: RefCell<Weak<C3>>,
}
type C = Rc<C3>;

impl C3 {
    fn rc(&self) -> C {
        self.me.borrow().upgrade().expect("cam3d window")
    }
    fn t(&self, k: &str) -> R<JsValue> {
        self.g.t(k)
    }
    fn tw(&self, k: &str, kv: &[(&str, JsValue)]) -> R<JsValue> {
        self.g.tw(k, kv)
    }
    fn ov(&self, k: &str) -> JsValue {
        get(&self.o, k)
    }
    fn on(&self, k: &str) -> f64 {
        jnum(&get(&self.o, k))
    }
    fn so(&self, k: &str, v: impl Into<JsValue>) {
        set(&self.o, k, v);
    }
    fn rotary(&self) -> R<JsValue> {
        self.g.c("rotary", &[])
    }
    fn log(&self, m: JsValue) -> R<()> {
        fcall(&self.log, &JsValue::NULL, &[m], "log").map(|_| ())
    }
    fn tool(&self, id: &JsValue) -> JsValue {
        self.tools.iter().find(|x| get(x, "id") == *id).cloned().unwrap_or(JsValue::NULL)
    }
    fn mat_of(&self) -> R<JsValue> {
        let mats = items(&self.g.v("MATERIALS"))?;
        let mat = self.mat.borrow().clone();
        let m = mats.iter().find(|x| get(x, "id") == mat);
        Ok(match m {
            Some(m) if m.is_truthy() => m,
            _ => mats.get(0),
        })
    }
    /// „Rundum“/„mehrere Seiten“ nur mit eingeschalteter Drehachse
    fn rot(&self) -> R<String> {
        Ok(if get(&self.rotary()?, "on").is_truthy() { jstr(&self.ov("rmode")) } else { "flat".into() })
    }
    // ---- Meldungen an das Fenster
    fn tell(&self, m: JsValue) -> R<()> {
        let cb = self.cb.borrow().clone();
        if cb.is_function() {
            fcall(&cb, &JsValue::NULL, &[stringify(&m)?.into()], "cb")?;
        }
        Ok(())
    }
    fn info(&self, text: JsValue) -> R<()> {
        self.tell(obj(&[("info", text)]))
    }
    fn buttons(&self) -> R<()> {
        let has = !self.gcode.borrow().is_empty();
        self.tell(obj(&[("buttons", Array::of2(&self.running.get().into(), &has.into()).into())]))
    }
    fn fill(&self) -> R<()> {
        let (vals, sels, show) = (Object::new(), Object::new(), Object::new());
        for (id, k) in FIELDS {
            set(&vals, id, jstr(&self.ov(k)));
        }
        let mut rhint = JsValue::NULL;
        let rot = self.rotary()?;
        if get(&rot, "on").is_truthy() {
            let rmode = self.ov("rmode");
            set(&sels, "c3d-rmode", rmode.clone());
            set(&sels, "c3d-raxis", jstr(&self.ov("raxis")));
            set(&sels, "c3d-rdir", self.ov("rdir"));
            set(&vals, "c3d-rdia", jstr(&get(&rot, "diameter")));
            set(&show, "c3d-rbox", rmode != JsValue::from("flat"));
            set(&show, "c3d-rsides-row", rmode == JsValue::from("index"));
            rhint = if rmode == JsValue::from("flat") {
                "".into()
            } else {
                let mut s = jstr(&self.t(if rmode == JsValue::from("wrap") { "r3d.hintWrap" } else { "r3d.hintIndex" })?);
                if get(&rot, "along") == JsValue::from("y") {
                    s += &format!(" {}", jstr(&self.t("r3d.hintAlongY")?));
                }
                s.into()
            };
        }
        let flat = self.rot()? == "flat";
        set(&show, "c3d-flatbox", flat);
        let two = self.two()?;
        set(&show, "c3d-two-all", !self.relief.is_truthy());
        set(&show, "c3d-two-box", two.is_some());
        set(&show, "c3d-faces-box", self.ov("facesOn"));
        set(&show, "c3d-flats-row", flat);
        set(&show, "c3d-curved-row", flat);
        set(&show, "c3d-angle-row", flat && self.ov("dir") == JsValue::from("angle"));
        set(&show, "c3d-z-hint", flat && self.ov("dir") == JsValue::from("z"));
        for (id, k) in [("c3d-tside", "side"), ("c3d-tflip", "flip"), ("c3d-ttabs", "tabs")] {
            set(&sels, id, jstr(&self.ov(k)));
        }
        let texts = obj(&[("c3d-fcount", self.faces_text()?), ("c3d-thint", self.two_hint()?), ("c3d-ecount", self.engrave_text()?)]);
        // nur beim flachen Fräsen: adaptiv, Reste, Neigung, Gravieren (nicht von beiden Seiten)
        set(&show, "c3d-adaptive-row", flat);
        set(&show, "c3d-rrest-row", flat);
        set(&show, "c3d-slope-row", flat);
        set(&show, "c3d-frest-row", flat);
        set(&show, "c3d-engrave-all", flat && two.is_none());
        set(&show, "c3d-engrave-box", self.ov("engrave").is_truthy());
        for (id, k) in [("c3d-rrest", "roughRest"), ("c3d-frest", "finishRest"), ("c3d-etool", "engraveTool")] {
            set(&sels, id, self.ov(k));
        }
        set(&show, "c3d-dir-row", flat);
        set(&show, "c3d-rdir-row", self.rot()? == "wrap");
        set(&show, "c3d-face", flat);
        let checks = obj(&[
            ("c3d-keep", self.ov("keep")),
            ("c3d-margin", self.ov("margin")),
            ("c3d-rough", self.ov("rough")),
            ("c3d-finish", self.ov("finish")),
            ("c3d-flats", self.ov("flats").is_truthy().into()),
            ("c3d-curved", self.ov("curved").is_truthy().into()),
            ("c3d-faces", self.ov("facesOn").is_truthy().into()),
            ("c3d-two", self.ov("two").is_truthy().into()),
            ("c3d-adaptive", self.ov("adaptive").is_truthy().into()),
            ("c3d-engrave", self.ov("engrave").is_truthy().into()),
        ]);
        set(&sels, "c3d-dir", self.ov("dir"));
        set(&sels, "c3d-mat", self.mat.borrow().clone());
        set(&show, "c3d-rough-box", self.ov("rough"));
        set(&show, "c3d-finish-box", self.ov("finish"));
        set(&show, "c3d-fdown-row", !self.ov("rough").is_truthy());
        let v = obj(&[("vals", vals.into()), ("sels", sels.into()), ("checks", checks), ("show", show.into()), ("rhint", rhint), ("texts", texts)]);
        self.tell(obj(&[("fill", v)]))
    }
    fn save_(&self) {
        let v = if self.relief.is_truthy() {
            Object::assign(&Object::assign(&Object::new(), self.o.unchecked_ref()), self.keep_saved.unchecked_ref()).into()
        } else {
            self.o.clone()
        };
        if let (Some(st), Ok(s)) = (storage(), stringify(&v)) {
            let _ = st.set_item(KEY, &s);
        }
    }
    fn job(&self) -> R<JsValue> {
        let flat = self.rot()? == "flat";
        let angled = self.ov("dir") == JsValue::from("angle");
        // Winkel, Höhenlinien und die Arten aus cam3dmore.rs gibt es nur beim flachen Fräsen
        let only_flat = ["angle", "z", "spiral", "radial", "scallop", "pencil"].iter().any(|d| self.ov("dir") == JsValue::from(*d));
        let dir = if !flat && only_flat { "x".into() } else { self.ov("dir") };
        let op = |on: &str, id: &str, down: &str, over: &str, allow: JsValue| -> JsValue {
            // was nur beim flachen Fräsen gilt
            let more = Object::new();
            if flat && on == "rough" && self.ov("flats").is_truthy() {
                set(&more, "flats", true);
            }
            if flat && on == "rough" && self.ov("adaptive").is_truthy() {
                set(&more, "adaptive", true);
            }
            // Reste nach einem größeren Fräser
            let rest = self.tool(&self.ov(if on == "rough" { "roughRest" } else { "finishRest" }));
            if flat && rest.is_truthy() {
                if let Ok(sh) = self.g.c("cutterShape", &[rest]) {
                    set(&more, "rest", sh);
                }
            }
            if flat && on == "finish" {
                let (lo, hi) = (self.on("slopeMin"), self.on("slopeMax"));
                if lo > 0.0 || hi < 90.0 {
                    set(&more, "slopeMin", lo);
                    set(&more, "slopeMax", hi);
                }
            }
            if flat && on == "finish" {
                if self.ov("curved").is_truthy() {
                    set(&more, "curved", true);
                }
                if angled {
                    set(&more, "angle", self.on("angle"));
                }
            }
            let tl = self.tool(&self.ov(id));
            if self.ov(on).is_truthy() && tl.is_truthy() {
                obj(&[
                    ("tool", tl),
                    ("stepDown", self.ov(down)),
                    ("stepOver", self.ov(over)),
                    ("allowance", allow),
                    ("dir", dir.clone()),
                    ("tolerance", self.ov("tol")),
                    ("more", more.into()),
                ])
            } else {
                JsValue::NULL
            }
        };
        let place = obj(&[
            ("x0", self.ov("x0")),
            ("y0", self.ov("y0")),
            ("sizeX", self.ov("sizeX")),
            ("sizeY", self.ov("sizeY")),
            ("height", self.ov("height")),
        ]);
        let more = Object::new();
        if flat && self.ov("facesOn").is_truthy() {
            let list: Array = self.picked.borrow().iter().map(|t| JsValue::from(*t)).collect();
            set(&more, "faces", list);
            set(&more, "facesMore", self.on("fmore"));
        }
        // Gravieren auf der Fläche: Linien der gewählten Formen (mm), Werkzeug und Tiefe; für den G-Code als eigene Arbeit
        let mut engrave = JsValue::NULL;
        let et = self.tool(&self.ov("engraveTool"));
        if self.engrave_on()? && et.is_truthy() {
            let e: JsValue = Object::assign(&Object::new(), self.g.c("cutterShape", &[et.clone()])?.unchecked_ref()).into();
            set(&e, "depth", self.ov("engraveDepth"));
            set(&e, "stepDown", self.ov("engraveDown"));
            set(&e, "tolerance", self.ov("tol"));
            let lines = Array::new();
            for l in engrave_lines() {
                lines.push(&l.iter().map(|p| Array::of2(&p[0].into(), &p[1].into())).collect::<Array>());
            }
            set(&e, "paths", lines);
            set(&more, "engrave", e);
            engrave = obj(&[
                ("tool", et),
                ("stepDown", self.ov("engraveDown")),
                ("stepOver", 0.into()),
                ("allowance", self.ov("engraveDepth")),
                ("dir", "x".into()),
                ("tolerance", self.ov("tol")),
                ("more", Object::new().into()),
            ]);
        }
        Ok(obj(&[
            ("more", more.into()),
            ("engrave", engrave),
            ("place", place),
            ("margin", self.ov("margin")),
            ("rough", op("rough", "roughTool", "roughDown", "roughOver", jmax(0.0, self.on("allow")).into())),
            ("finish", op("finish", "finishTool", "finishDown", "finishOver", 0.into())),
            ("name", self.job_name()?),
        ]))
    }

    // ---- von beiden Seiten
    /// eingestellt und gerade möglich (flach gefräst, kein Relief)?
    fn two(&self) -> R<Option<Two>> {
        if !self.ov("two").is_truthy() || self.relief.is_truthy() || self.rot()? != "flat" {
            return Ok(None);
        }
        let mut reach: f64 = 0.0;
        if self.ov("margin").is_truthy() {
            for (on, id) in [("rough", "roughTool"), ("finish", "finishTool")] {
                let tl = self.tool(&self.ov(id));
                if self.ov(on).is_truthy() && tl.is_truthy() {
                    reach = reach.max(jnum(&self.g.c("cutDiameter", &[tl])?));
                }
            }
        }
        Ok(Some(Two {
            back: self.ov("side") == JsValue::from("back"),
            lr: self.ov("flip") != JsValue::from("fb"),
            thick: self.on("thick"),
            under: self.on("under"),
            part: self.on("part"),
            overlap: 0.5,
            tabs: self.on("tabs") as u32,
            tab_w: self.on("tabW"),
            tab_h: self.on("tabH"),
            reach,
        }))
    }
    fn at(&self) -> [f64; 5] {
        ["x0", "y0", "sizeX", "sizeY", "height"].map(|k| self.on(k))
    }
    /// Vorschlag: Modell mittig im Material, Trennhöhe in seiner Mitte
    fn two_defaults(&self) -> R<()> {
        let (h, t) = (self.on("height"), self.on("thick"));
        let under = jmax(0.0, (t - h) / 2.0);
        self.so("under", fixed_num(&under.into(), 2)?);
        self.so("part", fixed_num(&(under + h / 2.0).into(), 2)?);
        Ok(())
    }
    /// Name des Auftrags, bei zwei Seiten mit der Seite dahinter
    fn job_name(&self) -> R<JsValue> {
        Ok(match self.two()? {
            Some(t) => format!("{} - {}", jstr(&self.name), jstr(&self.t(if t.back { "c3d.twoBack" } else { "c3d.twoFront" })?)).into(),
            None => self.name.clone(),
        })
    }
    /// Löcher für die Passstifte: nur auf der Vorderseite; Fräser = der zum Schruppen
    fn pins_on(&self, t: &Two) -> bool {
        !t.back && self.on("pinDia") > 0.0
    }
    fn pin_paths(&self, t: &Two) -> R<Option<Vec<Vec<[f64; 3]>>>> {
        let tl = self.tool(&self.ov("roughTool"));
        if !self.ov("rough").is_truthy() || !tl.is_truthy() {
            return Ok(None);
        }
        let d = jnum(&self.g.c("cutDiameter", &[tl])?);
        let bottom = -t.thick - jmax(0.0, self.on("pinDepth"));
        let p = twoside3d::pins(self.at(), t.lr, t.reach, self.on("pinDia"));
        Ok(p.iter().map(|c| twoside3d::pin_hole(*c, self.on("pinDia"), d, self.on("roughDown"), bottom)).collect())
    }
    /// was der Auftrag so nicht kann (Text) – dann wird nicht gerechnet
    fn two_error(&self) -> R<Option<JsValue>> {
        let Some(t) = self.two()? else { return Ok(None) };
        if let Err(e) = twoside3d::check(self.at(), &t) {
            return Ok(Some(self.t(&format!("c3d.twoErr.{e}"))?));
        }
        if self.pins_on(&t) && self.pin_paths(&t)?.is_none() {
            return Ok(Some(self.tw("c3d.twoErr.pin", &[("d", jstr(&self.ov("pinDia")).into())])?));
        }
        Ok(None)
    }
    fn two_hint(&self) -> R<JsValue> {
        let Some(t) = self.two()? else { return Ok("".into()) };
        let f = |v: f64| fixed_str(v, 1);
        let line = |p: [f64; 2]| -> R<String> { Ok(format!("X {} Y {}", jstr(&f(p[0])?), jstr(&f(p[1])?))) };
        let p = twoside3d::pins(self.at(), t.lr, t.reach, self.on("pinDia"));
        Ok(if t.back {
            self.t(if t.lr { "c3d.twoHintLr" } else { "c3d.twoHintFb" })?
        } else if self.pins_on(&t) {
            self.tw("c3d.twoHintPins", &[("a", line(p[0])?.into()), ("b", line(p[1])?.into())])?
        } else {
            self.t("c3d.twoHintFront")?
        })
    }
    /// das Modell so, wie es für diese Seite im Material liegt
    fn side(&self) -> R<Option<twoside3d::Side>> {
        let Some(t) = self.two()? else { return Ok(None) };
        Ok(twoside3d::side(&self.pos, self.at(), &t).ok())
    }

    // ---- nur gewählte Flächen
    fn faces_text(&self) -> R<JsValue> {
        let n = self.picked.borrow().len();
        if n == 0 {
            self.t("c3d.facesHint")
        } else {
            self.tw("c3d.facesN", &[("n", (n as f64).into())])
        }
    }
    /// Dreiecke an ihrer Stelle in der Ansicht (unten Z 0, Material-Oberkante = Dicke), 9 Zahlen je Dreieck
    fn view_pos(&self) -> R<Vec<f64>> {
        if let Some(s) = self.side()? {
            let t = self.on("thick");
            let n = self.pos.len() / 9;
            return Ok(s.tris.iter().take(n).flatten().flat_map(|p| [p[0], p[1], p[2] + t]).collect());
        }
        let tt = jmax(self.on("thick"), self.on("height"));
        let k = [self.on("sizeX") / self.span[0], self.on("sizeY") / self.span[1], self.on("height") / self.span[2]];
        let (x0, y0) = (self.on("x0"), self.on("y0"));
        Ok(self
            .pos
            .chunks_exact(3)
            .flat_map(|p| [(p[0] - self.lo[0]) * k[0] + x0, (p[1] - self.lo[1]) * k[1] + y0, (p[2] - self.hi[2]) * k[2] + tt])
            .collect())
    }
    /// Klick ins Bild (Stelle von −1 bis 1): Fläche dazu oder wieder weg
    fn pick(&self, aspect: f64, nx: f64, ny: f64) -> R<()> {
        if !self.ov("facesOn").is_truthy() || self.running.get() || self.rot()? != "flat" {
            return Ok(());
        }
        // im Bild steht das Fräsergebnis: erst wieder das Modell zeigen
        if !self.gcode.borrow().is_empty() {
            return self.stale();
        }
        let v = self.viewer.borrow().clone();
        let n = |k: &str| jnum(&get(&v, k));
        let c = nums(&get(&v, "center"));
        if c.len() != 3 {
            return Ok(());
        }
        let (o, d) = facepick::ray(n("yaw"), n("pitch"), n("dist"), [n("panX"), n("panY")], [c[0], c[1], c[2]], aspect, nx, ny);
        let Some(t) = facepick::hit(&self.view_pos()?, o, d) else { return Ok(()) };
        let mesh = self.near.borrow_mut().get_or_insert_with(|| Rc::new(facepick::Mesh::new(&self.pos))).clone();
        let patch = mesh.patch(t, self.on("fang"));
        facepick::toggle(&mut self.picked.borrow_mut(), t as u32, &patch);
        self.fill()?;
        self.stale()
    }
    fn clear_faces(&self) -> R<()> {
        self.picked.borrow_mut().clear();
        self.fill()?;
        self.stale()
    }
    /// gewählte Flächen farbig, eine Spur vor dem Modell
    fn picked_mesh(&self) -> R<Option<JsValue>> {
        if !self.ov("facesOn").is_truthy() || self.picked.borrow().is_empty() {
            return Ok(None);
        }
        let p = self.view_pos()?;
        let out = (self.on("sizeX").max(self.on("sizeY")) * 0.0008).max(0.03);
        let mut list = vec![];
        for &t in self.picked.borrow().iter() {
            let Some(q) = p.get(t as usize * 9..t as usize * 9 + 9) else { continue };
            let (u, v) = ([q[3] - q[0], q[4] - q[1], q[5] - q[2]], [q[6] - q[0], q[7] - q[1], q[8] - q[2]]);
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let l = hypot3(n[0], n[1], n[2]).max(1e-12);
            for k in 0..9 {
                list.push(q[k] + n[k % 3] / l * out);
            }
        }
        Ok(Some(self.tri_mesh(&Float64Array::from(&list[..]).into(), arr3([1.0, 0.55, 0.1]))))
    }
    /// Ansicht bei zwei Seiten: Modell mit Stegen im umgedrehten oder noch nicht umgedrehten Material
    fn show_side(&self, s: &twoside3d::Side, keep_view: bool, quiet: bool) -> R<()> {
        let t = self.on("thick");
        let p: Vec<f64> = s.tris.iter().flatten().flat_map(|p| [p[0], p[1], p[2] + t]).collect();
        let meshes = Array::of1(&self.tri_mesh(&Float64Array::from(&p[..]).into(), arr3(self.mat_color()?)));
        let b = s.bounds.map(JsValue::from);
        meshes.push(&self.stock_box(&b[0], &b[1], &b[2], &b[3], t)?);
        if let Some(m) = self.picked_mesh()? {
            meshes.push(&m);
        }
        self.set_meshes(meshes.into(), keep_view)?;
        if !quiet {
            self.info(self.t("c3d.hintView")?)?;
        }
        Ok(())
    }
    /// Relief: taugt der Schlicht-Fräser für die Details? (zwischengespeichert, Rechnung dauert einen Moment)
    fn relief_warnings(&self) -> R<Vec<JsValue>> {
        let ft = if self.ov("finish").is_truthy() { self.tool(&self.ov("finishTool")) } else { JsValue::NULL };
        if !ft.is_truthy() {
            return Ok(vec![self.t("rlf.warnNoFinish")?]);
        }
        let g = &self.g;
        if !g.c("isBallTip", &[ft.clone()])?.is_truthy() {
            return Ok(vec![self.tw("rlf.warnNotBall", &[("name", pget(&ft, "name")?)])?]);
        }
        let d_tip = if pget(&ft, "type")? == JsValue::from("taper") { g.c("stepDia", &[ft.clone()])? } else { g.c("cutDiameter", &[ft.clone()])? };
        let key = join(&[d_tip.clone(), self.ov("sizeX"), self.ov("sizeY"), self.ov("height")].iter().collect(), "|")?;
        if self.loss.borrow().0 != key {
            let r = g.c(
                "detailLoss",
                &[pget(&self.relief, "field")?, self.ov("sizeX"), self.ov("sizeY"), self.ov("height"), (jnum(&d_tip) / 2.0).into()],
            )?;
            *self.loss.borrow_mut() = (key, pget(&r, "share")?, pget(&r, "worst")?);
        }
        let (share, worst) = {
            let l = self.loss.borrow();
            (l.1.clone(), l.2.clone())
        };
        if jnum(&share) < COARSE_SHARE {
            return Ok(vec![]);
        }
        Ok(vec![self.tw(
            "rlf.warnCoarse",
            &[
                ("name", pget(&ft, "name")?),
                ("d", d_tip),
                ("p", js_round(jnum(&share) * 100.0).into()),
                ("w", mc(&worst, "toFixed", &[1.into()])?),
            ],
        )?])
    }
    fn warnings(&self) -> R<Vec<JsValue>> {
        let mut w = vec![];
        let g = &self.g;
        if self.rot()? != "flat" {
            // Rundum und mehrere Seiten rechnen mit einem runden Rohling
            let rot = self.rotary()?;
            let shape = get(&rot, "shape");
            if shape != JsValue::from("round") {
                let nm = self.t(&format!("rot.shape.{}", jstr(&shape)))?;
                return Ok(vec![self.tw("r3d.needRound", &[("name", nm)])?]);
            }
            let r = jnum(&get(&rot, "diameter")) / 2.0;
            if jnum(&pget(&self.rotary_mesh()?, "maxR")?) > r + 1e-6 {
                let d = fixed_str(jnum(&pget(&self.rotary_mesh()?, "maxR")?) * 2.0, 1)?;
                w.push(self.tw("r3d.warnBig", &[("d", d), ("s", get(&rot, "diameter"))])?);
            }
            if self.on("rcore") / 2.0 >= r {
                w.push(self.t("r3d.warnCore")?);
            }
            if self.rot()? == "index" && get(&rot, "axis") != JsValue::from("a") {
                w.push(self.t("r3d.needA")?);
            }
            let chk = g.c("rotaryCheck", &[])?;
            let block = pget(&chk, "block")?;
            if block.is_truthy() {
                w.push(block);
            }
            return Ok(w);
        }
        if self.on("height") > self.on("thick") + 1e-6 {
            w.push(self.t("c3d.warnThick")?);
        }
        if let Some(e) = self.two_error()? {
            w.push(e);
        }
        let mut used: Vec<JsValue> = vec![];
        for (on, id) in [("rough", "roughTool"), ("finish", "finishTool")] {
            let v = if self.ov(on).is_truthy() { self.ov(id) } else { "".into() };
            if v.is_truthy() && !used.iter().any(|u| crate::fixw::same_value_zero(u, &v)) {
                used.push(v);
            }
        }
        for id in &used {
            let tl = self.tool(id);
            if tl.is_truthy() {
                let fl = jnum(&pget(&tl, "fluteLen")?);
                if fl > 0.0 && fl < self.on("height") {
                    w.push(self.tw("c3d.warnFlute", &[("name", pget(&tl, "name")?), ("l", pget(&tl, "fluteLen")?), ("h", self.ov("height"))])?);
                }
            }
        }
        if self.relief.is_truthy() {
            w.extend(self.relief_warnings()?);
        } else if self.two()?.is_none() {
            // Hinterschnitt: von oben nicht erreichbar, bleibt stehen
            let k = crate::undercut::scale_of(&self.pos, [self.on("sizeX"), self.on("sizeY"), self.on("height")]);
            if self.uc.borrow().is_none() {
                *self.uc.borrow_mut() = Some(crate::undercut::hidden(&self.pos, k));
            }
            let a = self.uc.borrow().as_ref().map_or(0.0, |idx| crate::undercut::area_of(&self.pos, idx, k));
            if a > 1.0 {
                w.push(self.tw("c3d.warnUndercut", &[("a", fixed_str(a, 0)?.into())])?);
            }
        }
        Ok(w)
    }
    /// Gravieren eingeschaltet und hier möglich (flach, nicht von beiden Seiten)?
    fn engrave_on(&self) -> R<bool> {
        Ok(self.ov("engrave").is_truthy() && self.rot()? == "flat" && self.two()?.is_none())
    }
    /// Anzahl der Linien zum Gravieren (aus den gewählten Formen der Zeichnung)
    fn engrave_text(&self) -> R<JsValue> {
        let n = engrave_lines().len();
        if n == 0 {
            self.t("c3d.engraveNone")
        } else {
            self.tw("c3d.engraveN", &[("n", (n as f64).into())])
        }
    }
    fn show_warn(&self, extra: Vec<JsValue>) -> R<()> {
        let mut w = self.warnings()?;
        w.extend(extra);
        let n = w.len();
        let text = join(&w.into_iter().collect(), " ")?;
        self.tell(obj(&[("warn", Array::of2(&text.into(), &(n > 0).into()).into())]))
    }

    /// Modell für die Drehachse (Längsachse = X, mittig auf der Achse) – neu, wenn Achse oder Länge sich ändert
    fn rm_key(&self) -> String {
        format!("{}|{}", jstr(&self.ov("raxis")), jstr(&self.ov("rlen")))
    }
    fn rotary_mesh(&self) -> R<JsValue> {
        let key = self.rm_key();
        if self.rm.borrow().as_ref().map(|c| c.key != key).unwrap_or(true) {
            let m = self.g.c("meshForRotary", &[self.pos_js.clone(), self.ov("raxis"), jmax(0.1, self.on("rlen")).into()])?;
            *self.rm.borrow_mut() = Some(RmCache { key, m, rust: false });
        }
        Ok(self.rm.borrow().as_ref().unwrap().m.clone())
    }
    async fn rotary_mesh_job(&self) -> R<JsValue> {
        let key = self.rm_key();
        if let Some(c) = self.rm.borrow().as_ref() {
            if c.key == key && c.rust {
                return Ok(c.m.clone());
            }
        }
        let job = obj(&[("kind", "mesh".into()), ("axis", self.ov("raxis")), ("length", jmax(0.1, self.on("rlen")).into())]);
        let rr = aw(self.g.c("rotaryRun", &[job, self.pos_js.clone()])?).await?;
        let head = pget(&rr, "head")?;
        if self.rm_key() == key {
            let m = obj(&[("tris", pget(&rr, "data")?), ("maxR", pget(&head, "maxR")?), ("scale", pget(&head, "scale")?)]);
            *self.rm.borrow_mut() = Some(RmCache { key, m, rust: true });
        }
        Ok(obj(&[("tris", pget(&rr, "data")?), ("maxR", pget(&head, "maxR")?), ("scale", pget(&head, "scale")?)]))
    }
    fn tri_mesh(&self, p: &JsValue, color: JsValue) -> JsValue {
        let p = nums(p);
        let n_all = p.len();
        let step = 1usize.max(((n_all as f64) / 9.0 / 400_000.0).ceil() as usize);
        let (mut pos, mut nrm) = (vec![], vec![]);
        let mut i = 0usize;
        while i + 8 < n_all {
            let u = [p[i + 3] - p[i], p[i + 4] - p[i + 1], p[i + 5] - p[i + 2]];
            let v = [p[i + 6] - p[i], p[i + 7] - p[i + 1], p[i + 8] - p[i + 2]];
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let mut l = hypot3(n[0], n[1], n[2]);
            if l == 0.0 || l.is_nan() {
                l = 1.0;
            }
            for k in (0..9).step_by(3) {
                pos.extend_from_slice(&[p[i + k], p[i + k + 1], p[i + k + 2]]);
                nrm.extend_from_slice(&[n[0] / l, n[1] / l, n[2] / l]);
            }
            i += 9 * step;
        }
        obj(&[("pos", arr_f(&pos)), ("nrm", arr_f(&nrm)), ("color", color)])
    }
    /// Farbe des gewählten Materials – etwas aufgehellt, damit auch schwarzes Acryl vor dem dunklen Hintergrund zu sehen ist
    fn mat_color(&self) -> R<[f64; 3]> {
        let base = pget(&self.mat_of()?, "base")?;
        let mut c = [0.0; 3];
        for (i, x) in c.iter_mut().enumerate() {
            *x = (jnum(&Reflect::get_u32(&base, i as u32)?) / 255.0) * 0.8 + 0.2;
        }
        Ok(c)
    }
    /// Rohteil als Umriss: Quader über der Grundfläche, unten Z 0, oben die Materialdicke
    fn stock_box(&self, x0: &JsValue, y0: &JsValue, x1: &JsValue, y1: &JsValue, z1: f64) -> R<JsValue> {
        let c = self.mat_color()?;
        // Werte wie übergeben (aus gespeicherten Einstellungen kann Lage X/Y Text sein – wie bisher unverändert durchgereicht)
        let p = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        let pos = Array::new();
        let z0 = JsValue::from(0.0);
        let zt = JsValue::from(z1);
        for k in 0..4 {
            let (a, b) = (p[k], p[(k + 1) % 4]);
            for z in [&z0, &zt] {
                for v in [a[0], a[1], z, b[0], b[1], z] {
                    pos.push(v);
                }
            }
            for v in [a[0], a[1], &z0, a[0], a[1], &zt] {
                pos.push(v);
            }
        }
        let nrm: Vec<f64> = (0..pos.length() / 3).flat_map(|_| [0.0, 0.0, 1.0]).collect();
        Ok(obj(&[
            ("pos", pos.into()),
            ("nrm", arr_f(&nrm)),
            ("color", arr3([c[0] * 0.5 + 0.5, c[1] * 0.5 + 0.5, c[2] * 0.5 + 0.5])),
            ("lines", true.into()),
        ]))
    }
    fn set_meshes(&self, meshes: JsValue, keep: bool) -> R<()> {
        let v = self.viewer.borrow().clone();
        mc(&v, "setMeshes", &[meshes, keep.into()]).map(|_| ())
    }
    /// Modell auf dem Bett (vor dem Rechnen): Oberkante = Material-Oberkante. quiet: Hinweiszeile lassen, wie sie ist
    fn show_model(&self, keep_view: bool, quiet: bool) -> R<()> {
        let g = &self.g;
        if self.rot()? != "flat" {
            let m = self.tri_mesh(&pget(&self.rotary_mesh()?, "tris")?, arr3(self.mat_color()?));
            self.set_meshes(Array::of1(&m).into(), keep_view)?;
            if !quiet {
                self.info(self.t("c3d.hintView")?)?;
            }
            return Ok(());
        }
        if let Some(s) = self.side()? {
            return self.show_side(&s, keep_view, quiet);
        }
        let (lo, hi, span) = (self.lo, self.hi, self.span);
        let (kx, ky, kz) = (self.on("sizeX") / span[0], self.on("sizeY") / span[1], self.on("height") / span[2]);
        let tt = jmax(self.on("thick"), self.on("height"));
        // Material-Oberfläche wie in der 3D-Ansicht (scenes.ts), von oben über die Grundfläche gelegt
        let mt = self.mat_of()?;
        // `o.x0 + …` wie in JS (ein als Text gespeicherter Wert wird angehängt, nicht addiert)
        let (x0v, y0v) = (self.ov("x0"), self.ov("y0"));
        let x1v = &x0v + &JsValue::from(jmax(0.01, self.on("sizeX")));
        let y1v = &y0v + &JsValue::from(jmax(0.01, self.on("sizeY")));
        let (x0, y0, x1, y1) = (jnum(&x0v), jnum(&y0v), jnum(&x1v), jnum(&y1v));
        let b = obj(&[("x0", x0v.clone()), ("y0", y0v.clone()), ("x1", x1v.clone()), ("y1", y1v.clone())]);
        // Material wie die Simulation (look.ts) – Modell unter der Oberkante zeigt die gefräste Farbe
        let (bw, bh) = (x1 - x0, y1 - y0);
        let show: &[f64] = self.preview_pts.as_deref().unwrap_or(&self.pos);
        let step = 1usize.max(((show.len() as f64) / 9.0 / 400_000.0).ceil() as usize);
        let (mut pos, mut nrm, mut uv) = (vec![], vec![], vec![]);
        // Lage als Text (nur aus verdorbenen gespeicherten Werten): Punkte wie in JS als Text-Verkettung
        let plain = x0v.as_f64().is_some() && y0v.as_f64().is_some();
        let pos_js = Array::new();
        let mut i = 0usize;
        while i + 8 < show.len() {
            let pp: [[f64; 3]; 3] = [0usize, 1, 2].map(|k| {
                let (ax, ay) = ((show[i + k * 3] - lo[0]) * kx, (show[i + k * 3 + 1] - lo[1]) * ky);
                let az = (show[i + k * 3 + 2] - hi[2]) * kz + tt;
                if plain {
                    [ax + x0, ay + y0, az]
                } else {
                    let (px, py) = (&JsValue::from(ax) + &x0v, &JsValue::from(ay) + &y0v);
                    let r = [jnum(&px), jnum(&py), az];
                    pos_js.push(&px);
                    pos_js.push(&py);
                    pos_js.push(&az.into());
                    r
                }
            });
            let u = [pp[1][0] - pp[0][0], pp[1][1] - pp[0][1], pp[1][2] - pp[0][2]];
            let v = [pp[2][0] - pp[0][0], pp[2][1] - pp[0][1], pp[2][2] - pp[0][2]];
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let mut l = hypot3(n[0], n[1], n[2]);
            if l == 0.0 || l.is_nan() {
                l = 1.0;
            }
            for p in pp {
                if plain {
                    pos.extend_from_slice(&p);
                }
                nrm.extend_from_slice(&[n[0] / l, n[1] / l, n[2] / l]);
                uv.extend_from_slice(&[(p[0] - x0) / bw, (y1 - p[1]) / bh]);
            }
            i += 9 * step;
        }
        let look_v = obj(&[("mat", mt.clone()), ("kind", 0.into()), ("top", tt.into()), ("deep", tt.into())]);
        let m = obj(&[
            ("pos", if plain { arr_f(&pos) } else { pos_js.into() }),
            ("nrm", arr_f(&nrm)),
            ("uv", arr_f(&uv)),
            ("color", arr3(self.mat_color()?)),
            ("look", look_v),
        ]);
        let meshes = Array::of2(&m, &self.stock_box(&x0v, &y0v, &x1v, &y1v, tt)?);
        // was unter dem Modell vom Material bleibt (Materialdicke − Modellhöhe) als Platte; das Relief bringt seine Seitenwände mit
        let floor = tt - self.on("height");
        if !self.relief.is_truthy() && floor > 0.01 {
            let pt = |x: &JsValue, y: &JsValue| -> JsValue { Array::of2(x, y).into() };
            let ring: JsValue = Array::of4(&pt(&x0v, &y0v), &pt(&x1v, &y0v), &pt(&x1v, &y1v), &pt(&x0v, &y1v)).into();
            let rect = Array::of1(&Array::of1(&ring).into());
            let core = get(&mt, "core");
            let src = if core.is_null() || core.is_undefined() { pget(&mt, "base")? } else { core };
            let c = |k: f64| -> R<JsValue> {
                let mut a = [0.0; 3];
                for (i, x) in a.iter_mut().enumerate() {
                    *x = (jnum(&Reflect::get_u32(&src, i as u32)?) / 255.0) * k;
                }
                Ok(arr3(a))
            };
            let opt = obj(&[
                ("b", b),
                ("mat", mt.clone()),
                ("surface", tt.into()),
            ]);
            let ex = g.c("extrude", &[rect.into(), 0.into(), floor.into(), opt, c(0.78)?, c(0.8)?, arr3([0.0, 0.0, 0.0])])?;
            for e in items(&ex)?.iter() {
                meshes.push(&e);
            }
        }
        if let Some(m) = self.picked_mesh()? {
            meshes.push(&m);
        }
        self.set_meshes(meshes.into(), keep_view)?;
        if !quiet {
            self.info(self.t("c3d.hintView")?)?;
        }
        Ok(())
    }
    fn result_info(&self, s: &JsValue) -> R<()> {
        let n = pget(&self.paths.borrow().clone(), "length")?;
        let min = jmax(1.0, js_round(jnum(&pget(s, "minutes")?)));
        let r = mc(&pget(s, "rough")?, "toFixed", &[1.into()])?;
        let f = mc(&pget(s, "finish")?, "toFixed", &[1.into()])?;
        self.info(self.tw("c3d.result", &[("n", n), ("r", r), ("f", f), ("min", min.into())])?)
    }
    /// Fräsergebnis aus dem G-Code (Schruppen + Schlichten)
    async fn simulate(&self, keep_view: bool) -> R<()> {
        let g = &self.g;
        if self.rot()? != "flat" {
            let m = self.mat_of()?;
            // rundum: Fräsergebnis aus dem Höhenfeld auf dem Zylinder; mehrere Seiten: das Modell (wie es am Ende aussieht)
            let pr = self.preview.borrow().clone();
            if pr.is_truthy() {
                let rot = self.rotary()?;
                let job = obj(&[
                    ("kind", "preview".into()),
                    ("r", (jnum(&get(&rot, "diameter")) / 2.0).into()),
                    ("x0", pget(&pr, "x0")?),
                    ("dx", pget(&pr, "dx")?),
                    ("nx", pget(&pr, "nx")?),
                    ("nt", pget(&pr, "nt")?),
                ]);
                let rp = aw(g.c("rotaryRun", &[job, pget(&pr, "h")?])?).await?;
                // inzwischen zu oder neu gerechnet
                if self.closed.get() || !self.paths.borrow().is_truthy() || *self.preview.borrow() != pr {
                    return Ok(());
                }
                let h = pget(&rp, "head")?;
                let pv = obj(&[
                    ("nx", pget(&h, "nx")?),
                    ("ny", pget(&h, "ny")?),
                    ("x0", pget(&h, "x0")?),
                    ("y0", pget(&h, "y0")?),
                    ("cell", pget(&h, "cell")?),
                    ("h", pget(&rp, "data")?),
                    ("minZ", pget(&h, "minZ")?),
                    ("moves", pget(&h, "moves")?),
                ]);
                let sc = g.c("cylinderCarveScene", &[pv, m, get(&self.rotary()?, "diameter")])?;
                self.set_meshes(sc, keep_view)?;
            } else {
                let base = pget(&m, "base")?;
                let mut c = [0.0; 3];
                for (i, x) in c.iter_mut().enumerate() {
                    *x = jnum(&Reflect::get_u32(&base, i as u32)?) / 255.0;
                }
                let tm = self.tri_mesh(&pget(&self.rotary_mesh()?, "tris")?, arr3(c));
                self.set_meshes(Array::of1(&tm).into(), keep_view)?;
            }
            let s = g.c("stats3d", &[self.paths.borrow().clone(), self.job()?])?;
            return self.result_info(&s);
        }
        self.run.set(self.run.get() + 1);
        let my = self.run.get();
        let j = self.job()?;
        let tl = Array::new();
        // Werkzeuge in der Reihenfolge des G-Codes: nur Arbeiten mit Bahnen (Rest-Schruppen kann leer sein)
        let kinds: Vec<f64> = items(&self.paths.borrow().clone())?.iter().map(|p| jnum(&get(&p, "kind"))).collect();
        for (k, kind) in [("rough", 0.0), ("finish", 1.0), ("engrave", 2.0)] {
            let x = get(&j, k);
            if x.is_truthy() && kinds.contains(&kind) {
                tl.push(&pget(&x, "tool")?);
            }
        }
        self.info(self.tw("v3d.carving", &[("p", 0.into())])?)?;
        let lines: Array = self.gcode.borrow().split('\n').map(JsValue::from).collect();
        let me = self.rc();
        let progress = Closure::<dyn Fn(JsValue) -> JsValue>::new(move |f: JsValue| -> JsValue {
            if my != me.run.get() || me.closed.get() {
                return false.into();
            }
            match me.tw("v3d.carving", &[("p", js_round(jnum(&f) * 100.0).into())]).and_then(|t| me.info(t)) {
                Ok(()) => true.into(),
                Err(e) => wasm_bindgen::throw_val(e),
            }
        })
        .into_js_value();
        let res = aw(g.c("carve", &[lines.into(), tl.into(), progress])?).await?;
        if my != self.run.get() || self.closed.get() || !res.is_truthy() {
            return Ok(());
        }
        let m = self.mat_of()?;
        let sc = g.c("carveScene", &[res, m, jmax(self.on("thick"), 0.2).into()])?;
        self.set_meshes(sc, keep_view)?;
        let s = g.c("stats3d", &[self.paths.borrow().clone(), j])?;
        self.result_info(&s)
    }
    fn stale(&self) -> R<()> {
        if self.running.get() {
            return Ok(());
        }
        if !self.gcode.borrow().is_empty() {
            *self.paths.borrow_mut() = JsValue::NULL;
            *self.gcode.borrow_mut() = String::new();
            self.buttons()?;
        }
        self.run.set(self.run.get() + 1);
        self.show_model(true, false)?;
        self.show_warn(vec![])
    }
    fn prog(&self, my: u32, key: &'static str) -> JsValue {
        let me = self.rc();
        Closure::<dyn Fn(JsValue)>::new(move |f: JsValue| {
            if my == me.run.get() && !me.closed.get() {
                if let Err(e) = me.tw(key, &[("p", js_round(jnum(&f) * 100.0).into())]).and_then(|t| me.info(t)) {
                    wasm_bindgen::throw_val(e);
                }
            }
        })
        .into_js_value()
    }
    fn alive(&self, my: u32) -> bool {
        !self.closed.get() && my == self.run.get()
    }

    /// RUNDUM: Höhenfelder je Werkzeug → Bahnen auf der Abwicklung → G-Code → Y in A umrechnen
    async fn compute_wrap(&self, j: &JsValue, my: u32) -> R<Option<(JsValue, String, JsValue)>> {
        let g = &self.g;
        let rot = self.rotary()?;
        let r = jnum(&get(&rot, "diameter")) / 2.0;
        let c = 2.0 * std::f64::consts::PI * r;
        let core = jmax(0.0, self.on("rcore") / 2.0);
        self.info(self.t("c3d.progLoad")?)?;
        let tris = pget(&self.rotary_mesh_job().await?, "tris")?;
        aw(g.c("loadModel3d", &[tris])?).await?;
        let field = |op: JsValue, line_gap: Option<f64>, allowance: JsValue, key: &'static str| async move {
            let tool = pget(&op, "tool")?;
            let d = if pget(&tool, "type")? == JsValue::from("taper") { g.c("stepDia", &[tool.clone()])? } else { g.c("cutDiameter", &[tool.clone()])? };
            let rr = jnum(&d) / 2.0;
            let mut dx = jmin(0.5, jmax(0.1, rr / 4.0));
            let mut nt = jmax(36.0, (c / jmax(0.05, line_gap.unwrap_or(dx))).ceil());
            let mut nx = (self.on("rlen") / dx).ceil() + 1.0;
            // höchstens 4 Mio. Punkte
            while nx * nt > 4e6 {
                if line_gap.is_none() {
                    nt = (nt * 0.8).ceil();
                }
                dx *= 1.25;
                nx = (self.on("rlen") / dx).ceil() + 1.0;
            }
            dx = self.on("rlen") / (nx - 1.0);
            let shape = g.c("cutterShape", &[tool])?;
            let spec: JsValue = Object::assign(&Object::new(), shape.unchecked_ref()).into();
            for (k, v) in [
                ("allowance", allowance),
                ("x0", 0.into()),
                ("dx", dx.into()),
                ("nx", nx.into()),
                ("nt", nt.into()),
                ("core", core.into()),
            ] {
                set(&spec, k, v);
            }
            let h = aw(g.c("computeRotaryField", &[spec, self.prog(my, key)])?).await?;
            R::Ok(obj(&[("x0", 0.into()), ("dx", dx.into()), ("nx", nx.into()), ("nt", nt.into()), ("h", h)]))
        };
        let fh = |f: &JsValue| -> Vec<(&'static str, JsValue)> { vec![("x0", get(f, "x0")), ("dx", get(f, "dx")), ("nx", get(f, "nx")), ("nt", get(f, "nt"))] };
        let mut last = JsValue::NULL;
        let head = obj(&[("kind", "wrap".into()), ("r", r.into())]);
        let data = Array::new();
        let rough = get(j, "rough");
        if rough.is_truthy() {
            let tool = pget(&rough, "tool")?;
            let gap = jmin(jnum(&pget(&rough, "stepOver")?), 0.9 * jnum(&g.c("cutDiameter", &[tool])?) / 2.0);
            let f = field(rough.clone(), Some(gap), pget(&rough, "allowance")?, "c3d.progRough").await?;
            if !self.alive(my) {
                return Ok(None);
            }
            let mut kv = fh(&f);
            kv.extend([("stepDown", pget(&rough, "stepDown")?), ("core", core.into()), ("tol", 0.01.into())]);
            set(&head, "rough", obj(&kv));
            data.push(&get(&f, "h"));
            last = f;
        }
        let finish = get(j, "finish");
        if finish.is_truthy() {
            let gap = if self.ov("rdir") == JsValue::from("x") { Some(jnum(&pget(&finish, "stepOver")?)) } else { None };
            let f = field(finish.clone(), gap, 0.into(), "c3d.progFinish").await?;
            if !self.alive(my) {
                return Ok(None);
            }
            let level_step = if rough.is_truthy() { JsValue::from(0) } else { pget(&finish, "stepDown")? };
            let mut kv = fh(&f);
            kv.extend([
                ("dir", self.ov("rdir")),
                ("stepOver", pget(&finish, "stepOver")?),
                ("tol", pget(&finish, "tolerance")?),
                ("levelStep", level_step),
            ]);
            set(&head, "finish", obj(&kv));
            data.push(&get(&f, "h"));
            last = f;
        }
        // die Bahnen aus den Höhenfeldern rechnet nur Rust (rotary3d.rs)
        let mut args = vec![head];
        args.extend(data.iter());
        let rr = aw(g.c("rotaryRun", &args)?).await?;
        if !self.alive(my) {
            return Ok(None);
        }
        let made = g.c("pathsFromRaw", &[rr])?;
        let flat = g.c("gcode3d", &[made.clone(), j.clone(), obj(&[("rotary", "wrap".into())])])?;
        // Bahnen sind intern (Achse entlang X) – applyRotary dreht bei Achse entlang Y selbst auf die Maschine
        let res = g.c("applyRotary", &[flat, self.rotary()?, "internal".into()])?;
        if is_obj(&res) && Reflect::has(&res, &"error".into())? {
            self.show_warn(vec![pget(&res, "error")?])?;
            return Ok(None);
        }
        Ok(Some((made, jstr(&pget(&res, "gcode")?), last)))
    }

    /// MEHRERE SEITEN: je Seite das gedrehte Modell normal von oben fräsen, dazwischen A drehen
    async fn compute_index(&self, j: &JsValue, my: u32) -> R<Option<(JsValue, String, JsValue)>> {
        let g = &self.g;
        let rot = self.rotary()?;
        let r = jnum(&get(&rot, "diameter")) / 2.0;
        let core = jmax(0.0, self.on("rcore") / 2.0);
        let n = js_round(self.on("rsides"));
        let base = pget(&self.rotary_mesh_job().await?, "tris")?;
        let (rough, fin) = (Array::new(), Array::new());
        // Rust dreht das Modell für alle Seiten (rotary3d.rs)
        // Array.from({ length: n }): NaN und negative Werte ergeben 0 Seiten
        let nn = if n > 0.0 { n.min(1e6) as usize } else { 0 };
        let degs: Vec<f64> = (0..nn).map(|k| (k as f64 * 360.0) / n).collect();
        let degs_js: JsValue = degs.iter().map(|&d| JsValue::from(d)).collect::<Array>().into();
        let rr = aw(g.c("rotaryRun", &[obj(&[("kind", "rotate".into()), ("degs", degs_js)]), base])?).await?;
        let turned = items(&g.c("turnedFromRaw", &[rr])?)?;
        if !self.alive(my) {
            return Ok(None);
        }
        for (k, &a) in degs.iter().enumerate() {
            let pj = turned.get(k as u32);
            let p = nums(&pj);
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            let mut i = 0;
            while i < p.len() {
                for q in 0..3 {
                    let v = p.get(i + q).copied().unwrap_or(f64::NAN);
                    lo[q] = jmin(lo[q], v);
                    hi[q] = jmax(hi[q], v);
                }
                i += 3;
            }
            let top = hi[2];
            if top <= core {
                continue; // auf dieser Seite reicht das Modell nicht über den Kern
            }
            self.info(self.tw("r3d.progSide", &[("k", (k as f64 + 1.0).into()), ("n", n.into())])?)?;
            aw(g.c("loadModel3d", &[pj])?).await?;
            let side: JsValue = Object::assign(&Object::new(), j.unchecked_ref()).into();
            set(&side, "margin", true);
            set(
                &side,
                "place",
                obj(&[
                    ("x0", lo[0].into()),
                    ("y0", lo[1].into()),
                    ("sizeX", (hi[0] - lo[0]).into()),
                    ("sizeY", (hi[1] - lo[1]).into()),
                    ("height", (top - lo[2]).into()),
                ]),
            );
            // Rohteil reicht bis R über die Achse, gefräst wird quer über den ganzen Stab bis zum Kern
            set(&side, "stockTop", jmax(0.0, r - top));
            set(&side, "floor", jmin(-0.01, core - top));
            set(&side, "bounds", arr_f(&[0.0, -r, self.on("rlen"), r]));
            let me = self.rc();
            let kk = k as f64 + 1.0;
            let cb = Closure::<dyn Fn(JsValue, JsValue)>::new(move |f: JsValue, stage: JsValue| {
                if my == me.run.get() && !me.closed.get() {
                    let r = (|| -> R<()> {
                        let a = jstr(&me.tw("r3d.progSide", &[("k", kk.into()), ("n", n.into())])?);
                        let key = if stage == JsValue::from("finish") { "c3d.progFinish" } else { "c3d.progRough" };
                        let b = jstr(&me.tw(key, &[("p", js_round(jnum(&f) * 100.0).into())])?);
                        me.info(format!("{a} · {b}").into())
                    })();
                    if let Err(e) = r {
                        wasm_bindgen::throw_val(e);
                    }
                }
            })
            .into_js_value();
            let res = aw(g.c("computePaths3d", &[side, cb])?).await?;
            if !self.alive(my) {
                return Ok(None);
            }
            // Höhen: Modell-Oberkante → Z 0 = Oberkante des runden Rohteils
            let dz = top - r;
            let reverse = get(&self.rotary()?, "reverse").is_truthy();
            for p in items(&res)?.iter() {
                let pts = pget(&p, "pts")?;
                add_z(&pts, dz)?;
                set(&p, "top", jnum(&pget(&p, "top")?) + dz);
                set(&p, "a", if reverse && a != 0.0 && !a.is_nan() { -a } else { a });
                if pget(&p, "kind")? == JsValue::from(0) { rough.push(&p) } else { fin.push(&p) };
            }
        }
        let all = rough.concat(&fin);
        let mut gc = g.c("gcode3d", &[all.clone().into(), j.clone(), obj(&[("rotary", "index".into())])])?;
        // Achse entlang Y: X/Y um 90° auf die Maschine drehen (X = −Y intern, Y = X intern)
        if get(&self.rotary()?, "along") == JsValue::from("y") {
            let lines = mc(&gc, "split", &["\n".into()])?;
            gc = mc(&g.c("axesToMachine", &[lines])?, "join", &["\n".into()])?;
        }
        Ok(Some((all.into(), jstr(&gc), JsValue::NULL)))
    }

    async fn compute_inner(&self, my: u32, j: JsValue) -> R<()> {
        let g = &self.g;
        if self.rot()? != "flat" {
            let rot = self.rotary()?;
            let mut w = 0;
            for x in self.warnings()? {
                let keep = get(&rot, "shape") != JsValue::from("round")
                    || x == self.t("r3d.needA")?
                    || x == self.t("r3d.warnCore")?
                    || x == pget(&g.c("rotaryCheck", &[])?, "block")?;
                if keep {
                    w += 1;
                }
            }
            if w > 0 {
                self.running.set(false);
                self.buttons()?;
                return self.show_warn(vec![]);
            }
            let r = if self.rot()? == "wrap" { self.compute_wrap(&j, my).await? } else { self.compute_index(&j, my).await? };
            let Some((paths, gcode, preview)) = r else { return Ok(()) };
            if !self.alive(my) {
                return Ok(());
            }
            *self.paths.borrow_mut() = paths;
            *self.gcode.borrow_mut() = gcode;
            *self.preview.borrow_mut() = preview;
            self.running.set(false);
            self.buttons()?;
            self.done_log()?;
            return self.simulate(false).await;
        }
        self.info(self.t("c3d.progLoad")?)?;
        // von beiden Seiten: das Modell für diese Seite (gedreht, mit Stegen) und seine Werte
        let two = self.two()?;
        let side = self.side()?;
        let send = match &side {
            Some(s) => {
                let p: Vec<f32> = s.tris.iter().flatten().flatten().map(|v| *v as f32).collect();
                Float32Array::from(&p[..]).into()
            }
            None => self.pos_js.clone(),
        };
        aw(g.c("loadModel3d", &[send])?).await?;
        let calc = match &side {
            Some(s) => {
                let p = s.place;
                let place = obj(&[("x0", p[0].into()), ("y0", p[1].into()), ("sizeX", p[2].into()), ("sizeY", p[3].into()), ("height", p[4].into())]);
                let c: JsValue = Object::assign(&Object::new(), j.unchecked_ref()).into();
                set(&c, "place", place);
                set(&c, "stockTop", s.stock_top);
                set(&c, "floor", s.floor);
                set(&c, "bounds", arr_f(&s.bounds));
                c
            }
            None => j.clone(),
        };
        let me = self.rc();
        let cb = Closure::<dyn Fn(JsValue, JsValue)>::new(move |f: JsValue, stage: JsValue| {
            if my == me.run.get() && !me.closed.get() {
                let key = if stage == JsValue::from("finish") { "c3d.progFinish" } else { "c3d.progRough" };
                if let Err(e) = me.tw(key, &[("p", js_round(jnum(&f) * 100.0).into())]).and_then(|t| me.info(t)) {
                    wasm_bindgen::throw_val(e);
                }
            }
        })
        .into_js_value();
        let mut res = aw(g.c("computePaths3d", &[calc, cb])?).await?;
        if !self.alive(my) {
            return Ok(());
        }
        if let (Some(s), Some(t)) = (&side, &two) {
            // Höhen: Modell-Oberkante → Z 0 = Material-Oberkante; vorneweg die Löcher für die Passstifte
            let all = Array::new();
            if self.pins_on(t) {
                for (k, pts) in self.pin_paths(t)?.unwrap_or_default().iter().enumerate() {
                    let p: Vec<f32> = pts.iter().flatten().map(|v| *v as f32).collect();
                    all.push(&obj(&[("kind", 0.into()), ("layer", (20_000 + k as u32).into()), ("top", 0.into()), ("pts", Float32Array::from(&p[..]).into())]));
                }
            }
            for p in items(&res)?.iter() {
                add_z(&pget(&p, "pts")?, -s.stock_top)?;
                set(&p, "top", jnum(&pget(&p, "top")?) - s.stock_top);
                all.push(&p);
            }
            res = all.into();
        }
        *self.paths.borrow_mut() = res.clone();
        *self.gcode.borrow_mut() = jstr(&g.c("gcode3d", &[res.clone(), j.clone()])?);
        let h = g.0.clone();
        *self.regen.borrow_mut() = Closure::<dyn Fn() -> R<JsValue>>::new(move || G(h.clone()).c("gcode3d", &[res.clone(), j.clone()])).into_js_value();
        self.running.set(false);
        self.buttons()?;
        self.done_log()?;
        self.simulate(false).await
    }
    fn done_log(&self) -> R<()> {
        let n = pget(&self.paths.borrow().clone(), "length")?;
        let l = self.gcode.borrow().split('\n').count() as f64;
        self.log(self.tw("c3d.done", &[("n", n), ("l", l.into())])?)
    }
    async fn compute(&self) -> R<()> {
        let j = self.job()?;
        if self.tools.is_empty() {
            return self.show_warn(vec![self.t("c3d.noTools")?]);
        }
        if !get(&j, "rough").is_truthy() && !get(&j, "finish").is_truthy() {
            return self.show_warn(vec![self.t("c3d.noOp")?]);
        }
        if self.rot()? == "flat" {
            if self.two_error()?.is_some() {
                return self.show_warn(vec![]);
            }
            let fin = get(&j, "finish");
            if fin.is_truthy() && get(&fin, "dir") == JsValue::from("z") && !get(&j, "rough").is_truthy() {
                return self.show_warn(vec![self.t("c3d.zRough")?]);
            }
            if self.ov("facesOn").is_truthy() && self.picked.borrow().is_empty() {
                return self.show_warn(vec![self.t("c3d.noFaces")?]);
            }
            let (lo, hi) = (self.on("slopeMin"), self.on("slopeMax"));
            if fin.is_truthy() && (lo > 0.0 || hi < 90.0) && lo >= hi {
                return self.show_warn(vec![self.t("c3d.slopeBad")?]);
            }
            if self.engrave_on()? {
                if engrave_lines().is_empty() {
                    return self.show_warn(vec![self.t("c3d.engraveNone")?]);
                }
                // Gravieren beginnt an der fertigen Fläche: Schlichten überall vorher
                let full = fin.is_truthy()
                    && get(&fin, "dir") != JsValue::from("pencil")
                    && !self.ov("curved").is_truthy()
                    && !self.ov("facesOn").is_truthy()
                    && !self.tool(&self.ov("finishRest")).is_truthy()
                    && !(lo > 0.0 || hi < 90.0);
                if !full {
                    return self.show_warn(vec![self.t("c3d.engraveNeedsFinish")?]);
                }
            }
        }
        self.running.set(true);
        *self.paths.borrow_mut() = JsValue::NULL;
        *self.gcode.borrow_mut() = String::new();
        *self.preview.borrow_mut() = JsValue::NULL;
        *self.regen.borrow_mut() = JsValue::NULL;
        self.buttons()?;
        self.run.set(self.run.get() + 1);
        let my = self.run.get();
        if let Err(e) = self.compute_inner(my, j).await {
            self.running.set(false);
            self.buttons()?;
            if self.closed.get() {
                return Ok(());
            }
            let m = get(&e, "message");
            let msg = jstr(if m.is_null() || m.is_undefined() { &e } else { &m });
            let in_app = get(&web_sys::window().unwrap().into(), "__TAURI_INTERNALS__").is_truthy();
            let text = if msg.contains("cancelled") {
                self.t("c3d.cancelled")?
            } else if !in_app {
                self.t("c3d.needApp")?
            } else if msg.contains("no area") {
                self.t("c3d.errArea")?
            } else if msg.contains("engrave needs") {
                self.t("c3d.engraveNeedsFinish")?
            } else if msg.contains("invalid slope") {
                self.t("c3d.slopeBad")?
            } else {
                self.tw("c3d.error", &[("e", msg.into())])?
            };
            self.info(text)?;
        }
        Ok(())
    }
    fn close(&self) -> R<()> {
        self.closed.set(true);
        if self.running.get() {
            self.g.c("cancelPaths3d", &[])?;
        }
        let v = self.viewer.borrow().clone();
        mc(&v, "destroy", &[])?;
        crate::cam3dw::close_cam3d();
        Ok(())
    }

    // ---- Eingaben aus dem Fenster
    fn num(&self, id: &str, raw: &JsValue) -> R<()> {
        if id == "c3d-rdia" {
            let v = parse_float(raw);
            if v > 0.0 {
                self.g.c("setRotary", &[obj(&[("diameter", v.into())])])?;
            }
            self.fill()?;
            return self.stale();
        }
        let Some(k) = FIELDS.iter().find(|f| f.0 == id).map(|f| f.1) else { return Ok(()) };
        let mut v = parse_float(raw);
        if k == "rsides" {
            v = js_round(v);
        }
        let min = match k {
            "x0" | "y0" => -1e6,
            "angle" => -360.0,
            "allow" | "rcore" | "fang" | "fmore" | "under" | "pinDia" | "pinDepth" | "slopeMin" | "slopeMax" => 0.0,
            "rsides" => 2.0,
            _ => 0.001,
        };
        if !v.is_finite() || v < min || (k == "rsides" && v > 12.0) || ((k == "slopeMin" || k == "slopeMax") && v > 90.0) {
            return self.tell(obj(&[("val", Array::of2(&id.into(), &jstr(&self.ov(k)).into()).into())]));
        }
        let old = self.on(k);
        self.so(k, v);
        if k == "height" || k == "thick" {
            self.two_defaults()?;
        }
        // Seitenverhältnis halten
        if self.ov("keep").is_truthy() && (k == "sizeX" || k == "sizeY") {
            let f = v / old;
            let other = if k == "sizeX" { "sizeY" } else { "sizeX" };
            self.so(other, fixed_num(&(self.on(other) * f).into(), 2)?);
        }
        self.fill()?;
        self.save_();
        self.stale()
    }
    fn check(&self, id: &str, on: JsValue) -> R<()> {
        let k = match id {
            "c3d-keep" => "keep",
            "c3d-margin" => "margin",
            "c3d-rough" => "rough",
            "c3d-finish" => "finish",
            "c3d-flats" => "flats",
            "c3d-curved" => "curved",
            "c3d-faces" => "facesOn",
            "c3d-two" => "two",
            "c3d-adaptive" => "adaptive",
            "c3d-engrave" => "engrave",
            _ => return Ok(()),
        };
        self.so(k, on);
        self.fill()?;
        self.save_();
        self.stale()
    }
    fn tool_defaults(&self, rough: bool) -> R<()> {
        let g = &self.g;
        if rough {
            let r = self.tool(&self.ov("roughTool"));
            if r.is_truthy() {
                self.so("roughDown", fixed_num(&or1(pget(&r, "stepZ")?), 2)?);
                self.so("roughOver", fixed_num(&(jnum(&g.c("stepDia", &[r.clone()])?) * 0.4).into(), 2)?);
            }
        } else {
            let f = self.tool(&self.ov("finishTool"));
            if f.is_truthy() {
                let k = if g.c("isBallTip", &[f.clone()])?.is_truthy() { 0.1 } else { 0.4 };
                self.so("finishOver", fixed_num(&(jnum(&g.c("stepDia", &[f.clone()])?) * k).into(), 2)?);
                self.so("finishDown", fixed_num(&or1(pget(&f, "stepZ")?), 2)?);
            }
        }
        Ok(())
    }
    fn sel(&self, id: &str, v: JsValue) -> R<()> {
        let rot_on = || -> R<bool> { Ok(get(&self.rotary()?, "on").is_truthy()) };
        if id == "c3d-rtool" {
            self.so("roughTool", v);
            self.tool_defaults(true)?;
            self.fill()?;
            self.save_();
            self.stale()
        } else if id == "c3d-ftool" {
            self.so("finishTool", v);
            self.tool_defaults(false)?;
            self.fill()?;
            self.save_();
            self.stale()
        } else if id == "c3d-rmode" && rot_on()? {
            self.so("rmode", v);
            self.fill()?;
            self.save_();
            self.stale()?;
            self.show_model(false, false)
        } else if id == "c3d-raxis" && rot_on()? {
            let ax = jnum(&v);
            self.so("raxis", ax);
            let sp = if ax == 0.0 || ax == 1.0 || ax == 2.0 { self.span[ax as usize] } else { return Err(terr("Cannot read properties of undefined (reading 'toFixed')")) };
            self.so("rlen", fixed_num(&sp.into(), 2)?);
            self.fill()?;
            self.save_();
            self.stale()?;
            self.show_model(false, false)
        } else if id == "c3d-rdir" && rot_on()? {
            self.so("rdir", if v == JsValue::from("around") { "around" } else { "x" });
            self.save_();
            self.stale()
        } else if id == "c3d-dir" {
            self.so("dir", v);
            self.fill()?;
            self.save_();
            self.stale()
        } else if let Some(k) = [("c3d-tside", "side"), ("c3d-tflip", "flip"), ("c3d-ttabs", "tabs"), ("c3d-rrest", "roughRest"), ("c3d-frest", "finishRest"), ("c3d-etool", "engraveTool")]
            .iter()
            .find(|x| x.0 == id)
            .map(|x| x.1)
        {
            self.so(k, v);
            self.fill()?;
            self.save_();
            self.stale()
        } else if id == "c3d-mat" {
            *self.mat.borrow_mut() = v;
            if !self.gcode.borrow().is_empty() {
                let me = self.rc();
                // wie bisher ohne Warten (ein Fehler bleibt ein unbehandeltes Versprechen)
                let _ = promise_of(async move { me.simulate(true).await });
                Ok(())
            } else if !self.running.get() {
                self.show_model(true, true)
            } else {
                Ok(())
            }
        } else {
            Ok(())
        }
    }
    /// Rohteil vorher beidseitig planen (gegen Verzug); danach ist das Material dünner
    fn face(&self) -> R<()> {
        let me = self.rc();
        let done = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |depth: JsValue| {
            let t = jmax(0.1, me.on("thick") - 2.0 * jnum(&depth));
            me.so("thick", fixed_num(&t.into(), 2)?);
            me.two_defaults()?;
            me.fill()?;
            me.save_();
            me.stale()
        })
        .into_js_value();
        let place = obj(&[
            ("x0", self.ov("x0")),
            ("y0", self.ov("y0")),
            ("w", self.ov("sizeX")),
            ("h", self.ov("sizeY")),
            ("thick", self.ov("thick")),
            ("height", self.ov("height")),
        ]);
        self.g.c("openFacingDialog", &[place, self.log.clone(), done]).map(|_| ())
    }
    fn load(&self) -> R<()> {
        let gcode = self.gcode.borrow().clone();
        if gcode.is_empty() {
            return Ok(());
        }
        let name = self.tw("c3d.jobName", &[("name", self.job_name()?)])?;
        if self.g.c("loadGcodeFromText", &[gcode.as_str().into(), name, self.log.clone()])?.is_truthy() {
            let n = gcode.split('\n').count() as f64;
            self.log(self.tw("c3d.loaded", &[("n", n.into())])?)?;
        }
        Ok(())
    }
    async fn save(&self) -> R<()> {
        let g = &self.g;
        let gcode = self.gcode.borrow().clone();
        if gcode.is_empty() {
            return Ok(());
        }
        // Post-Prozessor: nur die Datei. GRBL in mm speichert genau den gezeigten G-Code
        let regen = self.regen.borrow().clone();
        let src = if regen.is_truthy() { g.c("withPost", &[regen])? } else { gcode.as_str().into() };
        let text = aw(g.c("postedText", &[src, self.log.clone()])?).await?;
        if text.is_null() {
            return Ok(());
        }
        let r: R<()> = async {
            let base = mc(&self.name, "replace", &[js_sys::RegExp::new("\\.[^.]+$", "").into(), "".into()])?;
            let part = match self.two()? {
                Some(t) if t.back => "-2",
                Some(_) => "-1",
                None => "",
            };
            let def = g.c("postFileName", &[format!("{}-3d{part}.gcode", jstr(&base)).into()])?;
            let filters = Array::of1(&obj(&[("name", self.t("stream.dlgFilter")?), ("extensions", g.c("postExtensions", &[])?)]));
            let opts = obj(&[("title", self.t("rp.saveGcode")?), ("defaultPath", def), ("filters", filters.into())]);
            let path = aw(g.c("save", &[opts])?).await?;
            if path.is_truthy() {
                let bytes = Uint8Array::from(jstr(&text).as_bytes());
                aw(g.c("writeFile", &[path.clone(), bytes.into()])?).await?;
                self.log(self.tw("gcw.saved", &[("p", path)])?)?;
            }
            Ok(())
        }
        .await;
        if let Err(err) = r {
            self.log(self.tw("gcw.saveError", &[("e", jstr(&err).into())])?)?;
        }
        Ok(())
    }
}

/// `(v || 1)`
fn or1(v: JsValue) -> JsValue {
    if v.is_truthy() {
        v
    } else {
        1.into()
    }
}
/// `p.pts[i] += dz` für jeden dritten Wert ab 2 (Float32Array wie in JS über f64 und zurück gerundet)
fn add_z(pts: &JsValue, dz: f64) -> R<()> {
    if let Some(a) = pts.dyn_ref::<Float32Array>() {
        let mut v = a.to_vec();
        let mut i = 2;
        while i < v.len() {
            v[i] = (v[i] as f64 + dz) as f32;
            i += 3;
        }
        a.copy_from(&v);
        return Ok(());
    }
    if let Some(a) = pts.dyn_ref::<Float64Array>() {
        let mut v = a.to_vec();
        let mut i = 2;
        while i < v.len() {
            v[i] += dz;
            i += 3;
        }
        a.copy_from(&v);
        return Ok(());
    }
    let n = jnum(&pget(pts, "length")?);
    let mut i = 2.0;
    while i < n {
        let k = i as u32;
        let old = Reflect::get_u32(pts, k)?;
        Reflect::set_u32(pts, k, &(jnum(&old) + dz).into())?;
        i += 3.0;
    }
    Ok(())
}
/// async-Ablauf sofort bis zum ersten Warten (wie JS); Ergebnis als Promise
fn promise_of(f: impl std::future::Future<Output = R<()>> + 'static) -> JsValue {
    crate::edcmd::go(f)
}

fn c1(f: impl Fn(JsValue) -> R<()> + 'static) -> JsValue {
    Closure::<dyn Fn(JsValue) -> R<()>>::new(f).into_js_value()
}
fn c2(f: impl Fn(JsValue, JsValue) -> R<()> + 'static) -> JsValue {
    Closure::<dyn Fn(JsValue, JsValue) -> R<()>>::new(f).into_js_value()
}
fn c0(f: impl Fn() -> R<JsValue> + 'static) -> JsValue {
    Closure::<dyn Fn() -> R<JsValue>>::new(f).into_js_value()
}

/// Fenster öffnen. host: Rechnungen, Ansicht, Laden/Speichern (src/ui/cam3dDialog.ts); pos: Dreiecke (9 Werte je Dreieck),
/// schon in der gewählten Blickrichtung (z = Höhe); relief: Relief aus Bild/Vektoren (bleibt im Rechteck) oder undefined
#[wasm_bindgen]
pub fn cam3d_open(host: JsValue, name: JsValue, pos: JsValue, log: JsValue, relief: JsValue) -> JsValue {
    let g = G(host);
    crate::edcmd::go(async move {
        if g.c("isLathe", &[])?.is_truthy() {
            fcall(&log, &JsValue::NULL, &[g.t("deco.onlyMill")?], "log")?;
            return Ok(());
        }
        if let Some(e) = doc().get_element_by_id("c3d-overlay") {
            e.remove();
        }
        let pv = nums(&pos);
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut i = 0;
        while i < pv.len() {
            for a in 0..3 {
                if let Some(&v) = pv.get(i + a) {
                    if v < lo[a] {
                        lo[a] = v;
                    }
                    if v > hi[a] {
                        hi[a] = v;
                    }
                }
            }
            i += 3;
        }
        let span = [0, 1, 2].map(|a| jmax(0.01, hi[a] - lo[a]));
        let tools: Vec<JsValue> = items(&g.c("getTools", &[])?)?.iter().collect();
        let pick = |types: &[&str]| -> JsValue {
            let id = tools.iter().find(|x| types.iter().any(|t| get(x, "type") == JsValue::from(*t))).map(|x| get(x, "id")).unwrap_or(JsValue::UNDEFINED);
            if id.is_truthy() {
                return id;
            }
            let id0 = tools.first().map(|x| get(x, "id")).unwrap_or(JsValue::UNDEFINED);
            if id0.is_truthy() {
                id0
            } else {
                "".into()
            }
        };
        let raxis = if span[0] >= span[1] && span[0] >= span[2] {
            0
        } else if span[1] >= span[2] {
            1
        } else {
            2
        };
        let o = obj(&[
            ("x0", 10.into()),
            ("y0", 10.into()),
            ("sizeX", fixed_num(&span[0].into(), 2)?.into()),
            ("sizeY", fixed_num(&span[1].into(), 2)?.into()),
            ("height", fixed_num(&span[2].into(), 2)?.into()),
            ("thick", (span[2] + 2.0).ceil().into()),
            ("keep", true.into()),
            ("margin", true.into()),
            ("rough", true.into()),
            ("roughTool", pick(&["endmill", "bullnose", "facemill"])),
            ("roughDown", 0.into()),
            ("roughOver", 0.into()),
            ("allow", 0.5.into()),
            ("finish", true.into()),
            ("finishTool", pick(&["ball", "taper"])),
            ("finishOver", 0.into()),
            ("dir", "x".into()),
            ("tol", 0.02.into()),
            ("finishDown", 0.into()),
            ("rmode", "flat".into()),
            ("raxis", raxis.into()),
            ("rlen", 0.into()),
            ("rcore", 6.into()),
            ("rsides", 2.into()),
            ("rdir", "x".into()),
            ("angle", 45.into()),
            ("curved", false.into()),
            ("flats", false.into()),
            ("facesOn", false.into()),
            ("fang", 12.into()),
            ("fmore", 0.into()),
            ("two", false.into()),
            ("side", "front".into()),
            ("flip", "lr".into()),
            ("under", 0.into()),
            ("part", 0.into()),
            ("tabs", "2".into()),
            ("tabW", 8.into()),
            ("tabH", 3.into()),
            ("pinDia", 0.into()),
            ("pinDepth", 8.into()),
            ("adaptive", false.into()),
            ("roughRest", "".into()),
            ("slopeMin", 0.into()),
            ("slopeMax", 90.into()),
            ("finishRest", "".into()),
            ("engrave", false.into()),
            ("engraveTool", pick(&["vbit", "taper", "chamfer", "ball"])),
            ("engraveDepth", 0.5.into()),
            ("engraveDown", 0.25.into()),
        ]);
        set(&o, "rlen", fixed_num(&span[raxis as usize].into(), 2)?);
        // Werte vom letzten Mal (ohne die Maße – die gehören zum Modell)
        let saved = storage().and_then(|s| s.get_item(KEY).ok().flatten()).filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
        if let Ok(sv) = js_sys::JSON::parse(&saved) {
            if is_obj(&sv) {
                for k in ["x0", "y0", "keep", "margin", "rough", "allow", "finish", "dir", "tol", "rmode", "rcore", "rsides", "rdir", "angle", "curved", "flats", "fang", "fmore", "flip", "tabs", "tabW", "tabH", "pinDia", "pinDepth", "adaptive", "slopeMin", "slopeMax", "engrave", "engraveDepth", "engraveDown"] {
                    if Reflect::has(&sv, &k.into()).unwrap_or(false) {
                        set(&o, k, get(&sv, k));
                    }
                }
                if !["flat", "wrap", "index"].iter().any(|m| get(&o, "rmode") == JsValue::from(*m)) {
                    set(&o, "rmode", "flat");
                }
                let rs = jnum(&get(&o, "rsides"));
                if !(rs >= 2.0 && rs <= 12.0) {
                    set(&o, "rsides", 2);
                }
                for k in ["roughTool", "finishTool", "roughRest", "finishRest", "engraveTool"] {
                    let v = get(&sv, k);
                    if tools.iter().any(|x| get(x, "id") == v) {
                        set(&o, k, v);
                    }
                }
            }
        }
        // Relief: eigene Lage und Dicke, nur im Rechteck fräsen. Die gespeicherten Werte fürs nächste STL bleiben unberührt.
        let keep_saved = obj(&[("x0", get(&o, "x0")), ("y0", get(&o, "y0")), ("margin", get(&o, "margin")), ("rmode", get(&o, "rmode"))]);
        let mut preview_pts = None;
        if relief.is_truthy() {
            set(&o, "thick", pget(&relief, "thick")?);
            set(&o, "margin", false);
            set(&o, "rmode", "flat");
            let x0 = pget(&relief, "x0")?;
            if !x0.is_undefined() {
                set(&o, "x0", x0);
            }
            let y0 = pget(&relief, "y0")?;
            if !y0.is_undefined() {
                set(&o, "y0", y0);
            }
            let pr = pget(&relief, "preview")?;
            if !pr.is_null() && !pr.is_undefined() {
                preview_pts = Some(nums(&pr));
            }
        }
        let c = Rc::new(C3 {
            g: g.clone(),
            log,
            name: name.clone(),
            pos_js: pos,
            pos: pv,
            relief,
            preview_pts,
            lo,
            hi,
            span,
            tools,
            o,
            keep_saved,
            mat: RefCell::new(JsValue::UNDEFINED),
            viewer: RefCell::new(JsValue::UNDEFINED),
            cb: RefCell::new(JsValue::UNDEFINED),
            paths: RefCell::new(JsValue::NULL),
            gcode: RefCell::new(String::new()),
            running: Cell::new(false),
            run: Cell::new(0),
            closed: Cell::new(false),
            regen: RefCell::new(JsValue::NULL),
            loss: RefCell::new((String::new(), 0.into(), 0.into())),
            rm: RefCell::new(None),
            preview: RefCell::new(JsValue::NULL),
            picked: RefCell::new(vec![]),
            near: RefCell::new(None),
            uc: RefCell::new(None),
            me: RefCell::new(Weak::new()),
        });
        *c.me.borrow_mut() = Rc::downgrade(&c);
        c.tool_defaults(true)?;
        c.tool_defaults(false)?;
        c.two_defaults()?;
        let mv = g.c("materialView", &[])?;
        let mid = get(&mv, "id");
        *c.mat.borrow_mut() = if mid.is_truthy() { mid } else { "birch".into() };

        let texts = Object::new();
        for k in CTEXTS {
            set(&texts, k, g.t(k)?);
        }
        let tl = Array::new();
        for x in &c.tools {
            let label = format!(
                "{} · Ø{} · {}",
                jstr(&pget(x, "name")?),
                jstr(&pget(x, "diameter")?),
                jstr(&g.t(&format!("tl.type.{}", jstr(&pget(x, "type")?)))?)
            );
            tl.push(&Array::of2(&pget(x, "id")?, &label.into()));
        }
        let mats = Array::new();
        let all = items(&g.v("MATERIALS"))?;
        for gr in items(&g.v("MATERIAL_GROUPS"))?.iter() {
            let list = Array::new();
            for m in all.iter().filter(|m| get(m, "group") == gr) {
                list.push(&Array::of2(&pget(&m, "id")?, &g.t(&format!("mat3d.{}", jstr(&pget(&m, "id")?)))?));
            }
            mats.push(&Array::of2(&g.t(&format!("mat3d.g.{}", jstr(&gr)))?, &list.into()));
        }
        let spec = obj(&[
            ("name", name),
            ("rotaryOn", get(&c.rotary()?, "on")),
            ("texts", texts.into()),
            ("tools", tl.into()),
            ("roughTool", c.ov("roughTool")),
            ("finishTool", c.ov("finishTool")),
            ("mats", mats.into()),
        ]);
        let spec = stringify(&spec)?;
        // wie bisher erst nach dem Laden des Rust-Teils (ein Schritt später)
        JsFuture::from(Promise::resolve(&JsValue::UNDEFINED)).await?;
        let wk = Rc::downgrade(&c);
        let up = move || wk.upgrade();
        let ctl_host = {
            let u = up.clone();
            let bind = c1(move |f| {
                if let Some(c) = u() {
                    *c.cb.borrow_mut() = f;
                }
                Ok(())
            });
            let u = up.clone();
            let num = c2(move |id, raw| u().map(|c| c.num(&jstr(&id), &raw)).unwrap_or(Ok(())));
            let u = up.clone();
            let check = c2(move |id, on| u().map(|c| c.check(&jstr(&id), on)).unwrap_or(Ok(())));
            let u = up.clone();
            let sel = c2(move |id, v| u().map(|c| c.sel(&jstr(&id), v)).unwrap_or(Ok(())));
            let u = up.clone();
            let face = c0(move || u().map(|c| c.face()).unwrap_or(Ok(())).map(|_| JsValue::UNDEFINED));
            let u = up.clone();
            let run = c0(move || {
                Ok(match u() {
                    Some(c) => promise_of(async move { c.compute().await }),
                    None => JsValue::UNDEFINED,
                })
            });
            let u = up.clone();
            let stop = c0(move || match u() {
                Some(c) => c.g.c("cancelPaths3d", &[]),
                None => Ok(JsValue::UNDEFINED),
            });
            let u = up.clone();
            let load = c0(move || u().map(|c| c.load()).unwrap_or(Ok(())).map(|_| JsValue::UNDEFINED));
            let u = up.clone();
            let save = c0(move || {
                if let Some(c) = u() {
                    let _ = promise_of(async move { c.save().await });
                }
                Ok(JsValue::UNDEFINED)
            });
            let u = up.clone();
            let close = c0(move || u().map(|c| c.close()).unwrap_or(Ok(())).map(|_| JsValue::UNDEFINED));
            let u = up.clone();
            let clear = c0(move || u().map(|c| c.clear_faces()).unwrap_or(Ok(())).map(|_| JsValue::UNDEFINED));
            obj(&[
                ("bind", bind),
                ("num", num),
                ("check", check),
                ("sel", sel),
                ("face", face),
                ("run", run),
                ("stop", stop),
                ("load", load),
                ("save", save),
                ("close", close),
                ("clear", clear),
            ])
        };
        crate::cam3dw::open_cam3d(&spec, ctl_host)?;
        // das Fenster hält den Ablauf am Leben (über seine Rückrufe); hier eine starke Verbindung für die Dauer des Fensters
        KEEP.with(|k| *k.borrow_mut() = Some(c.clone()));
        let cv = doc().get_element_by_id("c3d-cv").map(JsValue::from).unwrap_or(JsValue::NULL);
        let class = g.v("Viewer3D");
        let viewer = Reflect::construct(class.unchecked_ref::<js_sys::Function>(), &Array::of1(&cv))?;
        *c.viewer.borrow_mut() = viewer;
        // Klick (ohne zu ziehen) ins Bild: Fläche wählen
        let down = Rc::new(Cell::new((f64::NAN, f64::NAN)));
        let at = |e: &JsValue| (jnum(&get(e, "clientX")), jnum(&get(e, "clientY")));
        {
            let down = down.clone();
            crate::edcmd::listen(&cv, "mousedown", move |e| {
                let plain = jnum(&get(&e, "button")) == 0.0 && !get(&e, "shiftKey").is_truthy();
                down.set(if plain { at(&e) } else { (f64::NAN, f64::NAN) });
            });
        }
        {
            let (u, cv2) = (up.clone(), cv.clone());
            crate::edcmd::listen(&cv, "mouseup", move |e| {
                let (a, b) = (down.replace((f64::NAN, f64::NAN)), at(&e));
                let Some(c) = u() else { return };
                if !((a.0 - b.0).hypot(a.1 - b.1) < 4.0) || c.closed.get() {
                    return;
                }
                let r = (|| -> R<()> {
                    let q = mc(&cv2, "getBoundingClientRect", &[])?;
                    let n = |k: &str| jnum(&get(&q, k));
                    let (w, h) = (n("width"), n("height"));
                    if !(w > 0.0 && h > 0.0) {
                        return Ok(());
                    }
                    c.pick(w / h, (b.0 - n("left")) / w * 2.0 - 1.0, 1.0 - (b.1 - n("top")) / h * 2.0)
                })();
                if let Err(e) = r {
                    wasm_bindgen::throw_val(e);
                }
            });
        }
        c.fill()?;
        c.show_warn(vec![])?;
        c.show_model(false, false)?;
        c.buttons()?;
        Ok(())
    })
}

thread_local! {
    /// das offene Fenster (ein neues ersetzt das alte, wie das Fenster selbst)
    static KEEP: RefCell<Option<C>> = const { RefCell::new(None) };
}

/// Für den Vergleichstest: läuft gerade ein Fenster und ist es zu?
#[wasm_bindgen]
pub fn cam3d_state() -> JsValue {
    KEEP.with(|k| match k.borrow().as_ref() {
        Some(c) => obj(&[
            ("closed", c.closed.get().into()),
            ("running", c.running.get().into()),
            ("gcode", c.gcode.borrow().as_str().into()),
        ]),
        None => JsValue::NULL,
    })
}

