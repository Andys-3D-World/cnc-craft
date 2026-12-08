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
use crate::gglue::*;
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
const FIELDS: [(&str, &str); 15] = [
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
];
/// Texte des Fensters (für cam3dw.rs übersetzt mitgegeben)
const CTEXTS: [&str; 42] = [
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
    tex: RefCell<Option<(String, JsValue)>>,
    preview: RefCell<JsValue>,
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
        set(&show, "c3d-dir-row", flat);
        set(&show, "c3d-rdir-row", self.rot()? == "wrap");
        set(&show, "c3d-face", flat);
        let checks = obj(&[
            ("c3d-keep", self.ov("keep")),
            ("c3d-margin", self.ov("margin")),
            ("c3d-rough", self.ov("rough")),
            ("c3d-finish", self.ov("finish")),
        ]);
        set(&sels, "c3d-dir", self.ov("dir"));
        set(&sels, "c3d-mat", self.mat.borrow().clone());
        set(&show, "c3d-rough-box", self.ov("rough"));
        set(&show, "c3d-finish-box", self.ov("finish"));
        set(&show, "c3d-fdown-row", !self.ov("rough").is_truthy());
        let v = obj(&[("vals", vals.into()), ("sels", sels.into()), ("checks", checks), ("show", show.into()), ("rhint", rhint)]);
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
        let op = |on: &str, id: &str, down: &str, over: &str, allow: JsValue| -> JsValue {
            let tl = self.tool(&self.ov(id));
            if self.ov(on).is_truthy() && tl.is_truthy() {
                obj(&[
                    ("tool", tl),
                    ("stepDown", self.ov(down)),
                    ("stepOver", self.ov(over)),
                    ("allowance", allow),
                    ("dir", self.ov("dir")),
                    ("tolerance", self.ov("tol")),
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
        Ok(obj(&[
            ("place", place),
            ("margin", self.ov("margin")),
            ("rough", op("rough", "roughTool", "roughDown", "roughOver", jmax(0.0, self.on("allow")).into())),
            ("finish", op("finish", "finishTool", "finishDown", "finishOver", 0.into())),
            ("name", self.name.clone()),
        ]))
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
        }
        Ok(w)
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
        // Schalter „Rust“: Material wie die Simulation (look.ts) – Modell unter der Oberkante zeigt die gefräste Farbe
        let look = g.c("lookOn", &[])?.is_truthy();
        let tex_key = join(&[self.mat.borrow().clone(), x0v.clone(), y0v.clone(), x1v.clone(), y1v.clone()].iter().collect(), "|")?;
        if !look && self.tex.borrow().as_ref().map(|c| c.0 != tex_key).unwrap_or(true) {
            let tex = g.c("materialTop", &[mt.clone(), b.clone()])?;
            *self.tex.borrow_mut() = Some((tex_key, tex));
        }
        let tex = if look { JsValue::UNDEFINED } else { self.tex.borrow().as_ref().map(|c| c.1.clone()).unwrap_or(JsValue::UNDEFINED) };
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
        let look_v = if look {
            obj(&[("mat", mt.clone()), ("kind", 0.into()), ("top", tt.into()), ("deep", tt.into())])
        } else {
            JsValue::UNDEFINED
        };
        let m = obj(&[
            ("pos", if plain { arr_f(&pos) } else { pos_js.into() }),
            ("nrm", arr_f(&nrm)),
            ("uv", arr_f(&uv)),
            ("tex", tex.clone()),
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
                ("tex", tex),
                ("b", b),
                ("mat", if look { mt.clone() } else { JsValue::UNDEFINED }),
                ("surface", tt.into()),
            ]);
            let ex = g.c("extrude", &[rect.into(), 0.into(), floor.into(), opt, c(0.78)?, c(0.8)?, arr3([0.0, 0.0, 0.0])])?;
            for e in items(&ex)?.iter() {
                meshes.push(&e);
            }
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
        for k in ["rough", "finish"] {
            let x = get(&j, k);
            if x.is_truthy() {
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
        aw(g.c("loadModel3d", &[self.pos_js.clone()])?).await?;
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
        let res = aw(g.c("computePaths3d", &[j.clone(), cb])?).await?;
        if !self.alive(my) {
            return Ok(());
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
            "allow" | "rcore" => 0.0,
            "rsides" => 2.0,
            _ => 0.001,
        };
        if !v.is_finite() || v < min || (k == "rsides" && v > 12.0) {
            return self.tell(obj(&[("val", Array::of2(&id.into(), &jstr(&self.ov(k)).into()).into())]));
        }
        let old = self.on(k);
        self.so(k, v);
        // Seitenverhältnis halten
        if self.ov("keep").is_truthy() && (k == "sizeX" || k == "sizeY") {
            let f = v / old;
            let other = if k == "sizeX" { "sizeY" } else { "sizeX" };
            self.so(other, fixed_num(&(self.on(other) * f).into(), 2)?);
            self.fill()?;
        }
        self.save_();
        self.stale()
    }
    fn check(&self, id: &str, on: JsValue) -> R<()> {
        let k = match id {
            "c3d-keep" => "keep",
            "c3d-margin" => "margin",
            "c3d-rough" => "rough",
            "c3d-finish" => "finish",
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
        let name = self.tw("c3d.jobName", &[("name", self.name.clone())])?;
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
            let def = g.c("postFileName", &[format!("{}-3d.gcode", jstr(&base)).into()])?;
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
        ]);
        set(&o, "rlen", fixed_num(&span[raxis as usize].into(), 2)?);
        // Werte vom letzten Mal (ohne die Maße – die gehören zum Modell)
        let saved = storage().and_then(|s| s.get_item(KEY).ok().flatten()).filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
        if let Ok(sv) = js_sys::JSON::parse(&saved) {
            if is_obj(&sv) {
                for k in ["x0", "y0", "keep", "margin", "rough", "allow", "finish", "dir", "tol", "rmode", "rcore", "rsides", "rdir"] {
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
                for k in ["roughTool", "finishTool"] {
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
            tex: RefCell::new(None),
            preview: RefCell::new(JsValue::NULL),
            me: RefCell::new(Weak::new()),
        });
        *c.me.borrow_mut() = Rc::downgrade(&c);
        c.tool_defaults(true)?;
        c.tool_defaults(false)?;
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
            ])
        };
        crate::cam3dw::open_cam3d(&spec, ctl_host)?;
        // das Fenster hält den Ablauf am Leben (über seine Rückrufe); hier eine starke Verbindung für die Dauer des Fensters
        KEEP.with(|k| *k.borrow_mut() = Some(c.clone()));
        let cv = doc().get_element_by_id("c3d-cv").map(JsValue::from).unwrap_or(JsValue::NULL);
        let class = g.v("Viewer3D");
        let viewer = Reflect::construct(class.unchecked_ref::<js_sys::Function>(), &Array::of1(&cv))?;
        *c.viewer.borrow_mut() = viewer;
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

